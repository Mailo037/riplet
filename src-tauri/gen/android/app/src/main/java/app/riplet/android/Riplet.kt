package app.riplet.android

import android.app.Application

/** Starts before the window or the keyboard, whichever the person opens first. */
class Riplet : Application() {
    override fun onCreate() {
        super.onCreate()
        System.loadLibrary("riplet_lib")
        Host.context = this
        Host.start(this, dataDir.path, applicationInfo.nativeLibraryDir, cacheDir.path)
    }
}
