plugins {
    id("com.android.library")
}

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
        baseline = file("lint-baseline.xml")
        lintConfig = file("lint.xml")
    }
}

dependencies {
    compileOnly(project(":nsh-api"))
    compileOnly("io.github.libxposed:api:102.0.0")
    compileOnly("androidx.annotation:annotation:1.11.0")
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
