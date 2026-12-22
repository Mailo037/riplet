# Rust and the page on the keyboard find these methods by name.
-keep class app.riplet.android.Host { *; }
-keepclassmembers class app.riplet.android.** { @android.webkit.JavascriptInterface <methods>; }
