// Khairan on a Wear OS watch. A small app of its own: no core, no database, no account, no network; it only speaks to the phone it
// is paired with (`docs/contracts.md` §12). Built with the phone's app: `gen/android/gradlew :wear:assembleRelease`.
import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The version of the phone's app, as its own build says it.
val phone = Properties().apply { rootProject.file("app/tauri.properties").takeIf { it.exists() }?.inputStream()?.use(::load) }

android {
    namespace = "app.khairan.wrist"
    compileSdk = 37
    defaultConfig {
        // The phone's, with the same signature: the two apps only speak to each other then.
        applicationId = "app.khairan.mobile"
        // Wear OS 5, the one the app is made for.
        minSdk = 34
        targetSdk = 36
        // Two files of one app never have the same number.
        versionCode = 1_000_000_000 + phone.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = phone.getProperty("tauri.android.versionName", "1.0")
    }
    buildTypes {
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
    sourceSets.getByName("main").assets.srcDir("../words")
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
        compose = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
        allWarningsAsErrors = true
    }
}

dependencies {
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.wear.compose:compose-material3:1.7.2")
    implementation("androidx.wear.compose:compose-foundation:1.7.2")
    // The screen with the wrist down, and the recording on the watch face.
    implementation("androidx.wear:wear:1.4.0")
    implementation("androidx.wear:wear-ongoing:1.1.1")
    // The tiles, and what a watch face shows of Khairan. They only open the app.
    implementation("androidx.wear.tiles:tiles:1.6.2")
    implementation("androidx.wear.protolayout:protolayout-material3:1.4.2")
    implementation("androidx.wear.watchface:watchface-complications-data-source-ktx:1.3.0")
    // The only way there is between a watch and its phone (`PhoneLink.kt`).
    implementation("com.google.android.gms:play-services-wearable:20.0.1")
}
