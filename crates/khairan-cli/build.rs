//! On Windows, the program says that it is one of Khairan's, and what it does.

#[cfg(windows)]
#[path = "../../packaging/windows/identity.rs"]
mod identity;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    identity::write("Khairan (command line)", "khairan.exe")
}

#[cfg(not(windows))]
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
}
