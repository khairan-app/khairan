//! What Windows reads in the program to say who listens to the microphone.
#![cfg(test)]
#![cfg(windows)]

use std::process::Command;

#[test]
fn windows_calls_it_khairan() {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$v = (Get-Item -LiteralPath $env:PROGRAM).VersionInfo; $v.FileDescription; $v.ProductName; $v.FileVersion; $v.CompanyName",
        ])
        .env("PROGRAM", env!("CARGO_BIN_EXE_khairan-audio-windows"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let said: Vec<&str> = said.lines().collect();
    assert_eq!(said, ["Khairan", "Khairan", env!("CARGO_PKG_VERSION"), "The Khairan contributors <contact@khairan.app>"]);
}
