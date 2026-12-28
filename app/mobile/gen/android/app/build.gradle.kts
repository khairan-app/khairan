import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

// The project's version, from its one place (`buildSrc`, `AppVersion.kt`). `KHAIRAN_TEST_BUILD=N` numbers a test build.
val own = appVersion(
    providers.fileContents(rootProject.layout.projectDirectory.file("../../../../Cargo.toml")).asText.get(),
    providers.environmentVariable("KHAIRAN_TEST_BUILD").orNull,
)

// The store's upload key, known only to the computer that publishes (`keystore.properties`, ignored by git). Without it,
// as in CI, a release build stays unsigned.
val upload = rootProject.file("keystore.properties").takeIf { it.exists() }
    ?.let { file -> Properties().apply { file.inputStream().use(::load) } }

android {
    compileSdk = 37
    namespace = "app.khairan.mobile"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "app.khairan.mobile"
        minSdk = 29
        targetSdk = 37
        versionCode = own.code
        versionName = own.name
    }
    signingConfigs {
        upload?.let { key ->
            create("upload") {
                storeFile = file(key.getProperty("storeFile"))
                storePassword = key.getProperty("password")
                keyAlias = key.getProperty("keyAlias")
                keyPassword = key.getProperty("password")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
        }
        getByName("release") {
            signingConfig = signingConfigs.findByName("upload")
            optimization {
               enable = true
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    packaging {
        // In every build, the one of the store too: the log names the functions of a crash with them (`write_panics`). They weigh
        // 17 MB on the phone, and 2 MB of the download.
        jniLibs.keepDebugSymbols.add("**/*.so")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    // In CI, as for the plugin: what is asked of a system that does not have it yet.
    lint {
        checkOnly += setOf("NewApi", "InlinedApi")
        warningsAsErrors = true
    }
    bundle {
        // Google Play would leave out the language the phone is not in, which the user may have chosen in the app (`Lock.kt`).
        language { enableSplit = false }
    }
    buildFeatures {
        buildConfig = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))
