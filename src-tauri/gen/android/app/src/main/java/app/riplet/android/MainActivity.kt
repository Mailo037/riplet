package app.riplet.android

import android.Manifest
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
    private val microphone = registerForActivityResult(ActivityResultContracts.RequestPermission()) { Host.asked.offer("") }
    private val audio = registerForActivityResult(ActivityResultContracts.GetContent()) { file: Uri? -> Host.asked.offer(file?.toString() ?: "") }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        val again = !first
        if (first) Host.beforeWindow()
        first = false
        super.onCreate(savedInstanceState)
        Host.window = this
        if (again) Host.reopen()
        // The page draws behind the bars of the system, but not behind a keyboard.
        val content = findViewById<View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
            val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            view.setPadding(0, 0, 0, keyboard)
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val density = resources.displayMetrics.density
            Bars.now = "[${bars.top / density}, ${if (keyboard > 0) 0f else bars.bottom / density}]"
            page?.evaluateJavascript("window.ripletBars?.(${Bars.now})", null)
            insets
        }
    }

    private var page: WebView? = null

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        page = webView
        webView.addJavascriptInterface(Bars, "RipletBars")
    }

    /** The space that the bars of the system take. The web view learns it late, and an old one never. */
    private object Bars {
        @Volatile var now = "[0, 0]"
        @JavascriptInterface fun get() = now
        /** The page says whether it is dark, so the clock and the battery stay readable on it. */
        @JavascriptInterface fun dark(on: Boolean) {
            val window = Host.window ?: return
            window.runOnUiThread {
                WindowCompat.getInsetsController(window.window, window.window.decorView).apply {
                    isAppearanceLightStatusBars = !on
                    isAppearanceLightNavigationBars = !on
                }
            }
        }
    }

    override fun onDestroy() {
        if (Host.window === this) Host.window = null
        page = null
        super.onDestroy()
    }

    fun askForMicrophone() = microphone.launch(Manifest.permission.RECORD_AUDIO)

    fun pickAudio() = audio.launch("audio/*")

    private companion object {
        var first = true
    }
}
