plugins {
    id("com.android.library")
}

// Java only: a Kotlin library would also need kotlin-stdlib listed in nsh.json.
android {
    namespace = "io.github.dohex.openrose.spike.host"
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }
    buildToolsVersion = "37.0.0"
    defaultConfig {
        minSdk = 26
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // NshView for QuickPanelActivity; the packaged APK carries NSH's own classes.
    compileOnly(files("../../../android-host/app/libs/nsh.aar"))
    // Provided by the LSPosed framework at runtime.
    compileOnly("io.github.libxposed:api:102.0.0")
}
