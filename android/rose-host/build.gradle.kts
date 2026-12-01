plugins {
    id("com.android.library")
}

// The Java side of the Android app (docs/architecture.md 4.1). `nsh package` takes the
// release aar through app/nsh.json `android.libraries`. Java only: Kotlin would also need
// kotlin-stdlib in the APK.
android {
    namespace = "io.github.dohex.openrose.android"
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
    compileOnly(project(":nsh-api"))
}
