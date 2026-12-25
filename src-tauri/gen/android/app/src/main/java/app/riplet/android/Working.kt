package app.riplet.android

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/** Runs during a download. Otherwise Android cuts the network when the screen goes off. */
class Working : Service() {
    private var awake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    @SuppressLint("WakelockTimeout")
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (awake != null) return START_NOT_STICKY
        // Newer phones only allow this while Riplet is in front. Then the download goes on without it.
        if (runCatching { show() }.isFailure) {
            stopSelf()
            return START_NOT_STICKY
        }
        awake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "riplet:download").apply { acquire() }
        @Suppress("DEPRECATION") // The newer kind only works while the screen is on.
        wifi = applicationContext.getSystemService(WifiManager::class.java)
            ?.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "riplet:download")?.apply { acquire() }
        return START_NOT_STICKY
    }

    private fun show() {
        val name = getString(R.string.app_name)
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val note = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(name)
            .setProgress(0, 0, true)
            .setOngoing(true)
            .setContentIntent(open)
            .build()
        if (Build.VERSION.SDK_INT >= 29) startForeground(1, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        else startForeground(1, note)
    }

    /** Android allows this for six hours a day. What is there by then is kept. */
    override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

    override fun onDestroy() {
        awake?.release()
        wifi?.release()
        super.onDestroy()
    }

    private companion object {
        const val CHANNEL = "download"
    }
}
