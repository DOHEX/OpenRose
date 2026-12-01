plugins {
    id("com.android.library")
}

// Compile-time stand-ins for the NSH classes rose-host uses (NshView). rose-host depends on
// this compileOnly, so nothing of it is packaged: the APK carries NSH's real classes.
android {
    namespace = "com.longbridge.nsh.api"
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
