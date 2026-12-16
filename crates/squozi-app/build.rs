fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/squozi.ico");

    #[cfg(target_os = "windows")]
    embed_windows_icon();
}

/// Embeds `assets/icons/squozi.ico` as icon resource ID `1` (the ID `gpui_ce_windows`
/// loads for the window class / Taskbar icon). Missing icon only emits a warning.
#[cfg(target_os = "windows")]
fn embed_windows_icon() {
    let ico_path = std::path::Path::new("../../assets/icons/squozi.ico");
    if !ico_path.is_file() {
        println!("cargo:warning=assets/icons/squozi.ico not found; skipping Windows icon resource");
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon_with_id("../../assets/icons/squozi.ico", "1");
    if let Err(err) = res.compile() {
        println!("cargo:warning=failed to embed squozi.ico Windows resource: {err}");
    }
}
