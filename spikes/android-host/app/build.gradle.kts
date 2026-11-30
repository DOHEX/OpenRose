plugins {
    id("com.android.application")
}

android {
    namespace = "org.openrose.spike"
    compileSdk {
        // ~/Android/Sdk/platforms/android-37.2
        version = release(37) {
            minorApiLevel = 2
        }
    }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        applicationId = "org.openrose.spike"
        minSdk = 26 // nsh.aar requires API 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.0.1"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
}

dependencies {
    // Fetched by scripts/fetch-nsh-aar.sh (longbridge/nsh v0.7.2 release asset nsh-embed-android.zip).
    implementation(files("libs/nsh.aar"))
    // Modern Xposed API: provided by the LSPosed framework at runtime.
    compileOnly("io.github.libxposed:api:102.0.0")
}
