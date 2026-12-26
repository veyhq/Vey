# Keep kotlinx.serialization generated serializers.
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class su.vey.app.data.**$$serializer { *; }
-keepclassmembers class su.vey.app.data.** {
    *** Companion;
}
-keepclasseswithmembers class su.vey.app.data.** {
    kotlinx.serialization.KSerializer serializer(...);
}
