//! Windows tells the user which program listens to the microphone: this one says that it is Khairan.

#[cfg(windows)]
#[path = "../../packaging/windows/identity.rs"]
mod identity;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    identity::write("Khairan", "khairan-audio.exe")
}

#[cfg(not(windows))]
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
}
