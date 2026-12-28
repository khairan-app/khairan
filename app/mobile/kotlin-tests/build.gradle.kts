// The Kotlin of the phone's app and of the watch's that needs nothing of Android, with its tests: no Android SDK, no NDK, no
// app to build. From `app/mobile`: `gen/android/gradlew -p kotlin-tests test`.
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("jvm") version "2.2.10"
}

repositories {
    mavenCentral()
}

kotlin {
    compilerOptions {
        allWarningsAsErrors = true
        jvmTarget = JvmTarget.JVM_17
    }
}

java {
    targetCompatibility = JavaVersion.VERSION_17
    sourceCompatibility = JavaVersion.VERSION_17
}

sourceSets {
    main {
        kotlin.srcDir("../watch/wear/src/main/java/logic")
        kotlin.srcDir("../plugin/android/src/main/java")
        kotlin.srcDir("../gen/android/buildSrc/src/main/java")
        // Of the plugin, only what the widgets show, a microphone kept silent, the end of a call, which way up the app is held,
        // the alarms of the reminders, the lock and what is said with it on, what a touch of the tile asks for, what another
        // app shares, what the engine of the page can do; of the app's build, the version it gives.
        kotlin.include {
            val plugin = listOf("Glance.kt", "Interruption.kt", "Silence.kt", "Turns.kt", "Reminding.kt", "Locking.kt", "Discreet.kt", "TileTouch.kt", "Shared.kt", "Engine.kt")
            it.isDirectory || it.name in plugin + "AppVersion.kt" || it.file.parentFile.name == "logic"
        }
    }
    test {
        kotlin.srcDir("../watch/wear/src/test/java")
        kotlin.srcDir("../plugin/android/src/test/java")
    }
}

dependencies {
    // What Android has of its own.
    implementation("org.json:json:20250517")
    testImplementation("junit:junit:4.13.2")
}

tasks.test {
    // Where the tests of the plugin run in the app's own build.
    workingDir = file("../plugin/android")
    testLogging {
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
    }
}
