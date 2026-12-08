-keep class com.flopercin.flopytubem.core.NativeBridge { *; }
-keep class com.flopercin.flopytubem.core.NativeBridge$* { *; }
-keepclassmembers class com.flopercin.flopytubem.core.BotGuardHost$JsBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keep class org.rustls.** { *; }
-keepattributes *Annotation*
