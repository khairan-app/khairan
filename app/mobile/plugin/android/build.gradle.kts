import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "app.khairan.phone"
    compileSdk = 37

    defaultConfig {
        minSdk = 29
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }

    // `lintDebug`, in CI: what is asked of a system that does not have it yet ends the app there, and compiles all the same.
    lint {
        checkOnly += setOf("NewApi", "InlinedApi")
        warningsAsErrors = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
        allWarningsAsErrors = true
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.9.0")
    implementation("androidx.appcompat:appcompat:1.6.0")
    implementation(project(":tauri-android"))
    // The fold of the screen, which the page cannot know (`ScreenShape.kt`).
    implementation("androidx.window:window:1.5.0")
    // The only way there is between a phone and a Wear OS watch (`Wrist.kt`).
    implementation("com.google.android.gms:play-services-wearable:20.0.1")
    testImplementation("junit:junit:4.13.2")
    // Android's own `org.json`, for the tests that run on the computer.
    testImplementation("org.json:json:20250517")
}
