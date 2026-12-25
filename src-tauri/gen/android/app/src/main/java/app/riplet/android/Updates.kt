package app.riplet.android

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageInstaller.SessionParams
import android.os.Build
import androidx.core.content.IntentCompat
import java.io.File
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/**
 * Installs a new version from inside Riplet. Android asks the person the first time. Once Riplet has
 * installed itself, Android 12 and newer do it without a question.
 */
class Updates : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        // This is already the new version.
        if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            val folder = File(context.cacheDir, "update")
            if (!folder.exists()) return
            folder.deleteRecursively()
            // Android may keep an app from opening itself. Then the person opens it.
            runCatching { Host.openRiplet() }
            return
        }
        when (val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val question = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
                runCatching { context.startActivity(question!!.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                    .onFailure { results.offer("Android could not ask: $it") }
            }
            PackageInstaller.STATUS_SUCCESS -> results.offer("installed")
            PackageInstaller.STATUS_FAILURE_ABORTED -> results.offer("cancelled")
            else -> results.offer("$status ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
        }
    }

    companion object {
        private val results = LinkedBlockingQueue<String>()

        /** Waits for the answer, so never call it on the main thread. */
        fun install(context: Context, file: File): String = runCatching {
            val installer = context.packageManager.packageInstaller
            // What is left of an earlier try would only take space.
            installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
            val params = SessionParams(SessionParams.MODE_FULL_INSTALL)
            params.setAppPackageName(context.packageName)
            params.setSize(file.length())
            if (Build.VERSION.SDK_INT >= 31) params.setRequireUserAction(SessionParams.USER_ACTION_NOT_REQUIRED)
            val id = installer.createSession(params)
            installer.openSession(id).use { session ->
                session.openWrite("riplet", 0, file.length()).use { target ->
                    file.inputStream().use { it.copyTo(target) }
                    session.fsync(target)
                }
                results.clear()
                // Android writes its answer into this intent.
                val mutable = if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                val answer = PendingIntent.getBroadcast(context, id, Intent(context, Updates::class.java), PendingIntent.FLAG_UPDATE_CURRENT or mutable)
                session.commit(answer.intentSender)
            }
            // A question that nobody answers must not block the button for ever.
            results.poll(5, TimeUnit.MINUTES) ?: "cancelled"
        }.getOrElse { it.toString() }
    }
}
