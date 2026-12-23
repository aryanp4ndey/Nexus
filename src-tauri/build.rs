fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "get_status",
        "connect_workspace",
        "set_shortcut",
        "open_palette",
        "palette_action",
        "open_menu",
        "subscribe_metrics",
        "unsubscribe_metrics",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to prepare NEXUS resources and permissions");
}
