use sherpa_onnx_sys as _;

fn main() {
    // The build dependency ensures the versioned native runtime is ready before packaging.
    // Copy it into a predictable resource directory for the Windows installer.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("Cargo OUT_DIR"));
        let profile_name = std::env::var_os("PROFILE").expect("Cargo profile name");
        let profile = out
            .ancestors()
            .find(|directory| directory.file_name() == Some(profile_name.as_os_str()))
            .expect("Cargo profile directory");
        let runtime = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("native-runtime");
        std::fs::create_dir_all(&runtime).expect("native runtime directory");
        let test_runtime = profile.join("deps");
        std::fs::create_dir_all(&test_runtime).expect("test runtime directory");
        for name in [
            "onnxruntime.dll",
            "onnxruntime_providers_shared.dll",
            "sherpa-onnx-c-api.dll",
            "sherpa-onnx-cxx-api.dll",
        ] {
            let source = profile.join(name);
            let bytes = std::fs::read(&source).unwrap_or_else(|error| {
                panic!(
                    "Could not read native runtime DLL {}: {error}",
                    source.display()
                );
            });
            // Integration tests execute in deps/. Keep the pinned DLLs beside
            // them so an unrelated ONNX Runtime on PATH cannot shadow our ABI.
            for directory in [&runtime, &test_runtime] {
                let target = directory.join(name);
                if std::fs::read(&target).ok().as_deref() != Some(bytes.as_slice()) {
                    std::fs::write(target, &bytes).expect("Could not copy native runtime");
                }
            }
        }
    }
    tauri_build::build()
}
