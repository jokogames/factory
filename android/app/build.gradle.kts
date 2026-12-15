// Minimal Android app: a NativeActivity loading libfactory.so (built from Rust
// by cargo-ndk into src/main/jniLibs). No Java/Kotlin code.
plugins {
    id("com.android.application")
}

val versionCodeProp = (project.findProperty("factoryVersionCode") as String?)?.toInt() ?: 1
val versionNameProp = (project.findProperty("factoryVersionName") as String?) ?: "0.1.0-dev"

android {
    namespace = "com.jokogames.neonforge"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.jokogames.neonforge"
        minSdk = 26
        targetSdk = 35
        versionCode = versionCodeProp
        versionName = versionNameProp
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    // Shared, committed test key: every new APK installs over the previous one
    // without uninstalling (keeping the profile and worlds).
    signingConfigs {
        create("dev") {
            storeFile = file("../dev.keystore")
            storePassword = "neonforge"
            keyAlias = "neonforge"
            keyPassword = "neonforge"
        }
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("dev")
        }
        getByName("debug") {
            signingConfig = signingConfigs.getByName("dev")
        }
    }

    packaging {
        jniLibs {
            // Compressed native library in the APK: ~3x smaller download.
            useLegacyPackaging = true
        }
    }
}
