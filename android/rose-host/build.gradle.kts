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
    lint {
        // The findings from before lint ran in CI; new ones fail the build.
        // `./gradlew :rose-host:updateLintBaseline` after fixing some.
        baseline = file("lint-baseline.xml")
    }
}

dependencies {
    // NshView for QuickPanelActivity; the packaged APK carries NSH's own classes.
    compileOnly(project(":nsh-api"))
    // The LSPosed entry (docs/architecture.md 5); the framework provides it at runtime.
    compileOnly("io.github.libxposed:api:102.0.0")
    // The app's side of LSPosed: the framework's service interface, through which the app hands
    // the hooks the addresses to wake for (remote preferences; RoseXposedProvider). Not the
    // `service` library on top of it: `nsh package` cannot dex its record class. `nsh package`
    // takes no Maven dependencies, so copyXposedInterface puts the aar beside this one for
    // app/nsh.json `android.libraries`.
    implementation("io.github.libxposed:interface:102.0.0")
}

val xposedInterface = configurations.create("xposedInterface") {
    isCanBeConsumed = false
    isTransitive = false
    attributes {
        attribute(Usage.USAGE_ATTRIBUTE, objects.named(Usage.JAVA_RUNTIME))
        attribute(Category.CATEGORY_ATTRIBUTE, objects.named(Category.LIBRARY))
    }
}

dependencies {
    xposedInterface("io.github.libxposed:interface:102.0.0")
}

val copyXposedInterface = tasks.register<Copy>("copyXposedInterface") {
    from(xposedInterface)
    into(layout.buildDirectory.dir("outputs/aar"))
    rename { "libxposed-interface.aar" }
}

tasks.named { it == "assembleRelease" }.configureEach { dependsOn(copyXposedInterface) }
