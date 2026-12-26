//! A locked Android phone, for who hides what is sensitive there, shows the public version of a notification: the words
//! Rust chose for that, which hold no name. The notifications of the app are built in these two files.
#![cfg(test)]

#[test]
fn every_notification_that_says_something_has_a_version_for_a_locked_screen() {
    let files = [
        ("Notices.kt", include_str!("../plugin/android/src/main/java/Notices.kt")),
        ("Outside.kt", include_str!("../plugin/android/src/main/java/Outside.kt")),
    ];
    for (file, kotlin) in files {
        assert!(!kotlin.contains("VISIBILITY_PUBLIC"), "{file}: shown whole on a locked screen");
        assert!(kotlin.contains("Notification.VISIBILITY_PRIVATE"), "{file}");
        assert!(kotlin.contains(".setPublicVersion("), "{file}: a locked screen would not say what happens");
    }
}
