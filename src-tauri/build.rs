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
        "get_storage_status",
        "get_preferences",
        "set_preference",
        "list_audit",
        "list_threads",
        "read_thread",
        "delete_thread",
        "rename_thread",
        "create_backup",
        "restore_backup",
        "list_models",
        "preview_snapshot",
        "start_chat",
        "cancel_chat",
        "list_apps",
        "set_app_policy",
        "request_launch",
        "deny_proposal",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to prepare NEXUS resources and permissions");
}
