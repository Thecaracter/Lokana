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
    tauri_build::build()
}
