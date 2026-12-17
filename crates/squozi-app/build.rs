fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/squozi.ico");
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    println!("cargo:rerun-if-changed=Cargo.toml");

    #[cfg(target_os = "windows")]
    embed_windows_resources();
}

/// Embeds `assets/icons/squozi.ico` as icon resource ID `1` (the ID `gpui_ce_windows`
/// loads for the window class / Taskbar icon) plus Windows VersionInfo metadata.
#[cfg(target_os = "windows")]
fn embed_windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set("ProductName", "Squozi");
    res.set("FileDescription", "Squozi — Image Compressor");
    res.set("OriginalFilename", "Squozi.exe");
    res.set("InternalName", "squozi-app");
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));

    let ico_path = std::path::Path::new("../../assets/icons/squozi.ico");
    if ico_path.is_file() {
        res.set_icon_with_id("../../assets/icons/squozi.ico", "1");
    } else {
        println!("cargo:warning=assets/icons/squozi.ico not found; skipping Windows icon resource");
    }

    if let Err(err) = res.compile() {
        println!("cargo:warning=failed to embed Windows resources: {err}");
    }
}
