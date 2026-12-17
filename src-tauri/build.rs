fn main() {
    // Semantic embedding (fastembed/ONNX Runtime) is enabled everywhere
    // except Windows x86/ARM64, where prebuilt ort binaries are not
    // relied on; those builds recall via SQLite FTS5 only.
    println!("cargo::rustc-check-cfg=cfg(lokana_semantic)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if !(os == "windows" && arch != "x86_64") {
        println!("cargo::rustc-cfg=lokana_semantic");
    }
    // v0.3.7 B5: custom Windows manifest with
    // dpiAwareness=PerMonitorV2 (tauri-build's default manifest
    // has no DPI awareness at all). The Excel glue maps CSS to
    // physical pixels; a DPI-virtualized process would make
    // every rect wrong at 125%/150%. CI parses RT_MANIFEST out
    // of the built exe and fails the build if this is absent.
    println!("cargo:rerun-if-changed=windows-app-manifest.xml");
    let windows = tauri_build::WindowsAttributes::new()
        .app_manifest(include_str!("windows-app-manifest.xml"));
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}
