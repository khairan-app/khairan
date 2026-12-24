fn main() {
    // No command for the page: the app calls the native side from Rust (src/lib.rs).
    tauri_plugin::Builder::new(&[]).android_path("android").ios_path("ios").build();
}
