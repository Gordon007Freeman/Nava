//! Embeds the Windows application manifest (Common Controls v6, DPI awareness,
//! long path support) and the executable icon into every executable.

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let manifest_dir = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).to_path_buf();
    let manifest = manifest_dir.join("windows").join("app.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());

    // The resource script refers to the manifest by absolute path so the resource
    // compiler finds it regardless of its working directory. Forward slashes are
    // accepted by both windres and rc.exe.
    let icon = manifest_dir.join("assets").join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let out_dir = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).to_path_buf();
    let script = out_dir.join("app.rc");
    let manifest_path = manifest.to_string_lossy().replace('\\', "/");
    let icon_path = icon.to_string_lossy().replace('\\', "/");
    fs::write(&script, format!("1 24 \"{manifest_path}\"\n1 ICON \"{icon_path}\"\n"))
        .expect("write resource script");

    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_required()
        .expect("the application manifest must be embedded");
}
