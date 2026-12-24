fn main() {
    tauri_build::build();
    manifest_for_tests();
}

/// Without the manifest that Tauri puts into the app, Windows loads an old
/// version of the common controls, and a program with Tauri in it does not
/// even start (`STATUS_ENTRYPOINT_NOT_FOUND`). Cargo passes linker arguments
/// only to the tests in `tests/`, so all tests are there.
fn manifest_for_tests() {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let manifest =
        std::path::Path::new(&target("CARGO_MANIFEST_DIR")).join("tests/windows.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-tests=/MANIFESTINPUT:{}",
        manifest.display()
    );
}
