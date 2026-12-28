//! What `docs/privacy-policy.md` says of the access Khairan asks for: all of it, in both languages. The App Store and Google Play
//! compare the page with the app.
#![cfg(test)]

const PAGES: [&str; 2] = [include_str!("../../../docs/privacy-policy.md"), include_str!("../../../docs/privacy-policy.fr.md")];

const APPS: [(&str, &str); 5] = [
    ("the phone app on Android", include_str!("../gen/android/app/src/main/AndroidManifest.xml")),
    ("its plugin", include_str!("../plugin/android/src/main/AndroidManifest.xml")),
    ("the watch app on Wear OS", include_str!("../watch/wear/src/main/AndroidManifest.xml")),
    ("the phone app on iPhone", include_str!("../gen/apple/project.yml")),
    ("the watch app on Apple Watch", include_str!("../watch/apple/project.yml")),
];

/// What the user is asked, and the line that says what for, in English and in French.
const ASKED: [(&str, [&str; 2]); 11] = [
    ("RECORD_AUDIO", ["| Microphone |", "| Micro |"]),
    ("NSMicrophoneUsageDescription", ["| Microphone |", "| Micro |"]),
    ("READ_CALENDAR", ["| Calendar |", "| Agenda |"]),
    ("NSCalendarsFullAccessUsageDescription", ["| Calendar |", "| Agenda |"]),
    ("CAMERA", ["| Camera |", "| Appareil photo |"]),
    ("NSCameraUsageDescription", ["| Camera |", "| Appareil photo |"]),
    (
        "ACCESS_LOCAL_NETWORK",
        ["| Local network (iPhone, and Android 17 or later) |", "| Réseau local (iPhone, et Android 17 ou plus récent) |"],
    ),
    ("NSLocalNetworkUsageDescription", ["| Local network (iPhone", "| Réseau local (iPhone"]),
    ("POST_NOTIFICATIONS", ["| Notifications |", "| Notifications |"]),
    ("NSPhotoLibraryAddUsageDescription", ["| Adding to your photos (iPhone) |", "| Ajout à vos photos (iPhone) |"]),
    ("USE_BIOMETRIC", ["| Face or fingerprint (Android) |", "| Visage ou empreinte (Android) |"]),
];

/// What the system gives without asking them: it opens nothing of theirs.
const NOT_ASKED: [&str; 11] = [
    "INTERNET",
    "ACCESS_NETWORK_STATE",
    "WAKE_LOCK",
    "VIBRATE",
    "RECEIVE_BOOT_COMPLETED",
    "POST_PROMOTED_NOTIFICATIONS",
    "FOREGROUND_SERVICE",
    "FOREGROUND_SERVICE_MICROPHONE",
    "FOREGROUND_SERVICE_MEDIA_PROCESSING",
    "FOREGROUND_SERVICE_DATA_SYNC",
    // Apple wants the sentence, no part of the app asks (`project.yml`).
    "NSSpeechRecognitionUsageDescription",
];

/// The names of what `app` declares.
fn declared(app: &str) -> Vec<&str> {
    let android = app.split(r#"<uses-permission android:name="android.permission."#).skip(1).filter_map(|s| s.split('"').next());
    let apple = app.lines().filter_map(|l| l.trim().split_once(':')).map(|(key, _)| key).filter(|key| key.ends_with("UsageDescription"));
    android.chain(apple).collect()
}

#[test]
fn the_privacy_policy_says_what_each_access_is_for() {
    for (app, file) in APPS {
        let names = declared(file);
        assert!(!names.is_empty(), "{app}: nothing was read");
        for name in names {
            let said = ASKED.iter().any(|(asked, _)| *asked == name);
            assert!(said != NOT_ASKED.contains(&name), "{app}: say in docs/privacy-policy.md what « {name} » is for");
        }
    }
    for (name, lines) in ASKED {
        assert!(APPS.iter().any(|(_, file)| declared(file).contains(&name)), "« {name} » is not asked any more");
        for (page, line) in PAGES.iter().zip(lines) {
            assert!(page.contains(&format!("\n{line}")), "« {name} »: no line starts with « {line} »");
        }
    }
}

/// The page says so.
#[test]
fn android_sends_google_nothing_of_how_its_web_view_is_used() {
    let off = r#"<meta-data android:name="android.webkit.WebView.MetricsOptOut" android:value="true" />"#;
    assert!(APPS[0].1.contains(off));
}

/// A library of Android would ask Google Play services for a font of emoji each time one of the apps starts, and they keep note of it.
/// The system has its own. What the WebView asks for by itself is in the page, since no app can turn it off.
#[test]
fn neither_app_asks_google_for_a_font_itself() {
    let off = r#"<meta-data android:name="androidx.emoji2.text.EmojiCompatInitializer" tools:node="remove" />"#;
    for (app, manifest) in [APPS[0], APPS[2]] {
        assert!(manifest.contains(off), "{app}");
    }
    assert!(PAGES[0].contains("that component still asks") && PAGES[1].contains("ce composant demande tout de même"));
}
