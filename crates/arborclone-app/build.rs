fn main() {
    // tauri-build embeds this icon in the .exe, but reruns only when the
    // config changes: a new drawing in the same file must rebuild too
    // (D-085).
    println!("cargo:rerun-if-changed=icons/app/arborclone.ico");
    #[cfg(any(windows, target_os = "macos"))]
    tauri_build::build();
}
