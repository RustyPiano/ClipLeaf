use std::{env, fs, path::PathBuf, process::Command};

fn xcrun(args: &[&str]) -> PathBuf {
    let output = Command::new("xcrun").args(args).output().expect("xcrun");
    assert!(
        output.status.success(),
        "xcrun {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
}

fn build_pocket() {
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        arch => panic!("Unsupported macOS architecture: {arch}"),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sdk = xcrun(&["--sdk", "macosx", "--show-sdk-path"]);
    let compiler = xcrun(&["--find", "swiftc"]);
    let libs = compiler
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("lib/swift/macosx");
    let mut sources: Vec<_> = fs::read_dir("macos/pocket")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "swift"))
        .collect();
    sources.sort();
    println!("cargo:rerun-if-changed=macos/pocket");
    println!("cargo:rustc-env=MACOSX_DEPLOYMENT_TARGET=13.3");
    let status = Command::new("xcrun")
        .args([
            "swiftc",
            "-emit-library",
            "-static",
            "-module-name",
            "ClipLeafPocket",
            "-target",
            &format!("{arch}-apple-macosx13.3"),
            "-O",
            "-swift-version",
            "5",
            "-warnings-as-errors",
            "-sdk",
        ])
        .arg(&sdk)
        .args(sources)
        .arg("-o")
        .arg(out.join("libClipLeafPocket.a"))
        .status()
        .expect("xcrun swiftc");
    assert!(status.success(), "Pocket compilation failed: {status}");
    for path in [&out, &libs, &sdk.join("usr/lib/swift")] {
        println!("cargo:rustc-link-search=native={}", path.display());
    }
    println!("cargo:rustc-link-lib=static=ClipLeafPocket");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
}

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        build_pocket();
    }
    tauri_build::build()
}
