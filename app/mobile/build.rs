//! Tauri's own step, and the speech library (sherpa-onnx) put where Xcode and Gradle take it to ship it in the app:
//! `sherpa-onnx-sys` downloads it into the target folder, and nothing else there knows of these two projects.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    tauri_build::build();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../Cargo.lock");
    let generated = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("gen");
    match env::var("CARGO_CFG_TARGET_OS")?.as_str() {
        "ios" => {
            let simulator = env::var("CARGO_CFG_TARGET_ABI")? == "sim";
            let (slice, sdk) = if simulator { ("ios-arm64_x86_64-simulator", "iphonesimulator") } else { ("ios-arm64", "iphoneos") };
            let built = prebuilt()?.join(format!("sherpa-onnx-v{}-ios-shared-onnxruntime-static", version()?));
            let framework = Path::new("SherpaOnnxC.framework");
            // As `project.yml` says.
            let to = generated.join("apple/Externals/speech").join(sdk).join(framework);
            for file in ["SherpaOnnxC", "Info.plist"] {
                copy(&built.join("SherpaOnnxC.xcframework").join(slice).join(framework).join(file), &to.join(file))?;
            }
        }
        "android" => {
            let arch = env::var("CARGO_CFG_TARGET_ARCH")?;
            let abi = match arch.as_str() {
                "aarch64" => "arm64-v8a",
                "arm" => "armeabi-v7a",
                same => same,
            };
            let from = prebuilt()?.join("jniLibs").join(abi);
            let to = generated.join("android/app/src/main/jniLibs").join(abi);
            for file in ["libsherpa-onnx-c-api.so", "libonnxruntime.so"] {
                copy(&from.join(file), &to.join(file))?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Where `sherpa-onnx-sys` unpacks what it downloads.
fn prebuilt() -> Result<PathBuf, Box<dyn Error>> {
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let target = env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
    let target = target.or_else(|| out.ancestors().find(|p| p.ends_with("target")).map(Path::to_path_buf)).ok_or("no target folder")?;
    Ok(target.join("sherpa-onnx-prebuilt"))
}

/// Of `sherpa-onnx-sys`, as locked.
fn version() -> Result<String, Box<dyn Error>> {
    let lock = fs::read_to_string("../../Cargo.lock")?;
    let (_, after) = lock.split_once("name = \"sherpa-onnx-sys\"\nversion = \"").ok_or("sherpa-onnx-sys is not locked")?;
    Ok(after.split('"').next().unwrap_or_default().to_owned())
}

/// Leaves a file that is already the same alone: Xcode and Gradle would build again.
fn copy(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
    if fs::read(to).is_ok_and(|there| there == bytes) {
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    Ok(fs::write(to, bytes)?)
}
