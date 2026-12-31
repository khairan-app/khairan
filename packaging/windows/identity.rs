//! What a program of Khairan says of itself to Windows: its name, its publisher, its version and its icon. Windows shows them to
//! the user: by the clock and in its settings, which program listens to the microphone; in the task manager, whose they are.
//! Without them, it shows the name of the file. Tauri writes them into `khairan-app.exe`, from `tauri.conf.json`; the build
//! scripts of the three other programs do the same with this file.

use std::error::Error;
use std::path::PathBuf;

/// Into the programs of the package that is being built: `name` is what Windows shows, `file` the program once installed.
///
/// # Errors
///
/// Fails when `tauri.conf.json` does not say one of them, or without the resource compiler of the Windows SDK.
pub(crate) fn write(name: &str, file: &str) -> Result<(), Box<dyn Error>> {
    let app = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?).join("../../app/src-tauri");
    let (config, icon) = (app.join("tauri.conf.json"), app.join("icons/icon.ico"));
    println!("cargo::rerun-if-changed={}", config.display());
    println!("cargo::rerun-if-changed={}", icon.display());
    let config: serde_json::Value = serde_json::from_slice(&std::fs::read(config)?)?;
    let said = |of: &str| config.pointer(of).and_then(|v| v.as_str()).ok_or_else(|| format!("tauri.conf.json: no {of}"));
    // The version is the package's.
    let mut resource = tauri_winres::WindowsResource::new();
    resource
        .set("ProductName", said("/productName")?)
        .set("CompanyName", said("/bundle/publisher")?)
        .set("LegalCopyright", said("/bundle/copyright")?)
        .set("FileDescription", name)
        .set("OriginalFilename", file)
        .set_icon(&icon.display().to_string());
    resource.compile()?;
    Ok(())
}
