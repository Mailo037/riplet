package app.riplet.android

import android.Manifest
import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import android.webkit.MimeTypeMap
import java.io.File
import java.util.concurrent.FutureTask
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/**
 * What Rust needs from Android. The other side is `src/platform/android/host.rs`. Rust finds the
 * methods by name. All of them take and return texts, and run on a thread of Rust.
 */
@SuppressLint("StaticFieldLeak")
object Host {
    lateinit var context: Context
    var window: MainActivity? = null
    /** The answer to a question that Android shows, such as the one for the microphone. */
    val asked = LinkedBlockingQueue<String>()

    private val main = Handler(Looper.getMainLooper())
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK).build()

    @JvmStatic external fun start(context: Context, data: String, engines: String, cache: String)
    @JvmStatic external fun beforeWindow()
    @JvmStatic external fun reopen()
    @JvmStatic external fun invoke(command: String, target: Int): String
    @JvmStatic external fun asset(path: String): ByteArray?

    private fun <T> onMain(work: () -> T): T? {
        val task = FutureTask(work)
        main.post(task)
        return runCatching { task.get(3, TimeUnit.SECONDS) }.getOrNull()
    }

    private fun waitFor(question: (MainActivity) -> Unit): String? {
        val window = window ?: return null
        asked.clear()
        onMain { question(window) }
        return asked.poll(5, TimeUnit.MINUTES)?.ifEmpty { null }
    }

    /** Sends an event to the page on the keyboard. */
    @JvmStatic fun send(event: String, payload: String): String? {
        main.post { Keyboard.current?.send(event, payload) }
        return null
    }

    /** Returns null if the text field is gone. */
    @JvmStatic fun insert(target: String, text: String): String? =
        onMain { Keyboard.current?.insert(target.toInt(), text) }?.takeIf { it }?.let { "" }

    @JvmStatic fun openRiplet(): String? {
        context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        return null
    }

    /** Keeps a download alive while Riplet is not in front, see `Working.kt`. */
    @JvmStatic fun keepWorking(state: String): String? {
        val service = Intent(context, Working::class.java)
        // Without it the download still runs as long as Riplet is open.
        runCatching { if (state == "on") context.startService(service) else context.stopService(service) }
        return null
    }

    /** Returns "installed", "cancelled" or what went wrong. */
    @JvmStatic fun installUpdate(file: String): String = Updates.install(context, File(file))

    @JvmStatic fun language(): String = context.resources.configuration.locales[0].toLanguageTag()

    @JvmStatic fun copy(text: String): String? {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Riplet", text))
        return null
    }

    private val keyboards get() = context.getSystemService(InputMethodManager::class.java)
    private val turnedOn get() = keyboards.enabledInputMethodList.any { it.packageName == context.packageName }
    private val chosen get() = context.packageName == if (Build.VERSION.SDK_INT >= 34) keyboards.currentInputMethodInfo?.packageName
        else Settings.Secure.getString(context.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)?.substringBefore('/')

    @JvmStatic fun permission(name: String): String = when {
        name == "typing" -> if (turnedOn && chosen) "granted" else if (turnedOn) "denied" else "open"
        context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED -> "granted"
        else -> "open"
    }

    @JvmStatic fun ask(permission: String): String? {
        if (permission == "microphone") waitFor { it.askForMicrophone() }
        // A keyboard is turned on in the settings first. Then the person picks it from a list.
        else if (turnedOn) onMain { keyboards.showInputMethodPicker() }
        else context.startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        return null
    }

    /** Returns a copy of the chosen file, because Rust cannot read the original. Rust needs its ending. */
    @JvmStatic fun pickAudio(): String? {
        val file = Uri.parse(waitFor { it.pickAudio() } ?: return null)
        val name = context.contentResolver.query(file, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null }.orEmpty()
        val ending = name.substringAfterLast('.', "").ifEmpty {
            MimeTypeMap.getSingleton().getExtensionFromMimeType(context.contentResolver.getType(file)).orEmpty()
        }
        val copy = File(context.cacheDir, "import." + ending.filter { it.isLetterOrDigit() })
        context.contentResolver.openInputStream(file)?.use { from -> copy.outputStream().use { from.copyTo(it) } } ?: return null
        return copy.path
    }

    @JvmStatic fun lowerOtherAudio(state: String): String? {
        val audio = context.getSystemService(AudioManager::class.java)
        if (state == "on") audio.requestAudioFocus(focus) else audio.abandonAudioFocusRequest(focus)
        return null
    }
}
