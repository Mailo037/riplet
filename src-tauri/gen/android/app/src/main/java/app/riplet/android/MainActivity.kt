package app.riplet.android

import android.Manifest
import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
    private val microphone = registerForActivityResult(ActivityResultContracts.RequestPermission()) { Host.asked.offer("") }
    private val audio = registerForActivityResult(ActivityResultContracts.GetContent()) { file: Uri? -> Host.asked.offer(file?.toString() ?: "") }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        if (first) Host.beforeWindow()
        first = false
        super.onCreate(savedInstanceState)
        Host.window = this
        // The page draws behind the bars of the system, but not behind a keyboard.
        val content = findViewById<View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
            view.setPadding(0, 0, 0, insets.getInsets(WindowInsetsCompat.Type.ime()).bottom)
            insets
        }
    }

    override fun onDestroy() {
        if (Host.window === this) Host.window = null
        super.onDestroy()
    }

    fun askForMicrophone() = microphone.launch(Manifest.permission.RECORD_AUDIO)

    fun pickAudio() = audio.launch("audio/*")

    private companion object {
        var first = true
    }
}
