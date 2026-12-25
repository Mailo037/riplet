package app.riplet.android

import android.annotation.SuppressLint
import android.graphics.Color
import android.inputmethodservice.InputMethodService
import android.text.InputType
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.util.concurrent.Executors

/**
 * Riplet as an Android keyboard. That way it types into every app without special rights, and other
 * keyboards can open it with their microphone key. It shows `src/Keyboard.tsx`, so its look and its
 * texts come from the same place as those of the app. `src/keyboardBridge.ts` is the page's side.
 */
class Keyboard : InputMethodService() {
    private var page: WebView? = null
    private val work = Executors.newCachedThreadPool()
    /** Changes with every text field, so a text never lands in another one. */
    private var field = 0

    override fun onCreate() {
        super.onCreate()
        current = this
    }

    override fun onDestroy() {
        // This still closes the text field, which needs everything below.
        super.onDestroy()
        if (current === this) current = null
        page?.destroy()
        page = null
        work.shutdown()
    }

    /** The page can ask once more while the keyboard ends. */
    private fun ask(command: String, target: Int = 0, done: (String) -> Unit = {}) {
        runCatching { work.execute { done(Host.invoke(command, target)) } }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreateInputView(): View {
        page?.destroy()
        val web = WebView(this)
        page = web
        web.setBackgroundColor(Color.TRANSPARENT)
        // It shows up once it is dark. Before that it would flash.
        web.alpha = 0f
        web.settings.javaScriptEnabled = true
        web.isVerticalScrollBarEnabled = false
        web.webViewClient = Files
        web.addJavascriptInterface(Bridge(), "RipletKeyboard")
        web.loadUrl("https://$HOST/index.html#/keyboard")
        val density = resources.displayMetrics.density
        return FrameLayout(this).apply {
            setBackgroundColor(BACKGROUND)
            addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, (HEIGHT * density).toInt()))
            // The system draws its own keys below a keyboard.
            ViewCompat.setOnApplyWindowInsetsListener(this) { view, insets ->
                view.setPadding(0, 0, 0, insets.getInsets(WindowInsetsCompat.Type.systemBars()).bottom)
                insets
            }
        }
    }

    // Landscape would cover the whole app with an empty text field.
    override fun onEvaluateFullscreenMode() = false

    override fun onStartInputView(info: EditorInfo, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        if (!restarting) field += 1
        send("keyboard-field", describe(info))
        ask("prepare")
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        super.onFinishInputView(finishingInput)
        field += 1
        // What was said so far goes to the history.
        ask("finish_dictation")
    }

    fun send(event: String, payload: String) {
        page?.evaluateJavascript("window.ripletKeyboard?.event(${JSONObject.quote(event)}, $payload)", null)
    }

    /** Returns false if the person has moved on to another text field. */
    fun insert(target: Int, text: String): Boolean {
        val input = currentInputConnection
        if (target != field || input == null) return false
        return input.commitText(spaced(input.getTextBeforeCursor(1, 0)?.lastOrNull(), text), 1)
    }

    private fun press(key: String) {
        when (key) {
            "space" -> currentInputConnection?.commitText(" ", 1)
            "delete" -> sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
            // Sends, searches or goes on where the app asks for it, otherwise a new line.
            "enter" -> if (!sendDefaultEditorAction(true)) currentInputConnection?.commitText("\n", 1)
            "keyboards" -> if (!switchToPreviousInputMethod()) getSystemService(InputMethodManager::class.java).showInputMethodPicker()
            "riplet" -> Host.openRiplet()
        }
    }

    private inner class Bridge {
        /** Rust answers. The answer goes back to the page under the same number. */
        @JavascriptInterface
        fun invoke(id: Int, command: String) {
            ask(command, field) { answer ->
                page?.post { page?.evaluateJavascript("window.ripletKeyboard?.answer($id, $answer)", null) }
            }
        }

        @JavascriptInterface
        fun press(key: String) {
            page?.post { this@Keyboard.press(key) }
        }

        @JavascriptInterface
        fun field(): String = describe(currentInputEditorInfo)
    }

    /** Riplet's own pages from the app. Nothing here ever loads from the internet. */
    private object Files : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            val file = request.url.path.orEmpty().removePrefix("/")
            val content = if (request.url.host == HOST) Host.asset(file) else null
            val type = when (val end = file.substringAfterLast('.')) {
                "js" -> "text/javascript"
                "woff2" -> "font/woff2"
                else -> MimeTypeMap.getSingleton().getMimeTypeFromExtension(end)
            }
            return WebResourceResponse(type, "utf-8", ByteArrayInputStream(content ?: ByteArray(0))).apply {
                if (content == null) setStatusCodeAndReasonPhrase(404, "Not found")
            }
        }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

        override fun onPageFinished(view: WebView, url: String) {
            view.alpha = 1f
        }

        /** Android ends the page when memory runs out. Without this answer it would end all of Riplet. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            current?.run { if (page === view) setInputView(onCreateInputView()) else view.destroy() } ?: view.destroy()
            return true
        }
    }

    companion object {
        var current: Keyboard? = null
        private const val HOST = "riplet.localhost"
        /** In points. The page fills it, see `.keyboard` in `src/keyboard.css`. */
        private const val HEIGHT = 264
        /** `--app` of the dark theme in `src/tokens.css`, only until the page is there. */
        private const val BACKGROUND = 0xFF0D0D0E.toInt()

        private fun describe(info: EditorInfo?) = JSONObject().put("password", info != null && isPassword(info)).toString()

        private fun isPassword(info: EditorInfo): Boolean {
            val variation = info.inputType and InputType.TYPE_MASK_VARIATION
            return when (info.inputType and InputType.TYPE_MASK_CLASS) {
                InputType.TYPE_CLASS_TEXT -> variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                    variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                InputType.TYPE_CLASS_NUMBER -> variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
                else -> false
            }
        }

        /** Adds the space between the old text and the new one, except in languages without spaces. */
        private fun spaced(before: Char?, text: String): String {
            val first = text.firstOrNull() ?: return text
            val joins = before == null || before.isWhitespace() || before in "([{„“\"'¿¡/" || !first.isLetterOrDigit() || first.code in 0x3040..0x9FFF
            return if (joins) text else " $text"
        }
    }
}
