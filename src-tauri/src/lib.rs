mod desktop;
mod ipc;
mod runtime;
mod shortcut;
use std::sync::atomic::Ordering;
use tauri::{Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

fn allowed_navigation(url: &tauri::Url, development: bool) -> bool {
    let origin = if development {
        "http://127.0.0.1:1420"
    } else {
        "https://tauri.localhost"
    };
    url.origin().ascii_serialization() == origin && matches!(url.path(), "/" | "/index.html")
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = desktop::show(app, None);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        desktop::shortcut_pressed(app)
                    }
                })
                .build(),
        )
        .manage(desktop::Desktop::default())
        .setup(|app| {
            app.manage(shortcut::Binding::init(app.handle()));
            if desktop::install_tray(app.handle()).is_err() {
                eprintln!("Tray unavailable. Closing the main window will quit NEXUS.");
            }
            for config in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(app, config)?
                    .on_navigation(|url| allowed_navigation(url, tauri::is_dev()))
                    .build()?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match (window.label(), event) {
                ("palette", WindowEvent::CloseRequested { api, .. }) => {
                    api.prevent_close();
                    let _ = desktop::dismiss(app, true);
                }
                ("palette", WindowEvent::Focused(false)) => {
                    if !window.is_focused().unwrap_or(false) {
                        let _ = desktop::dismiss(app, false);
                    }
                }
                ("main", WindowEvent::CloseRequested { api, .. }) => {
                    api.prevent_close();
                    if !app.state::<desktop::Desktop>().tray.load(Ordering::Acquire)
                        || window.hide().is_err()
                    {
                        app.exit(0)
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            ipc::get_status,
            ipc::connect_workspace,
            ipc::set_shortcut,
            ipc::open_palette,
            ipc::palette_action,
            ipc::open_menu
        ])
        .build(tauri::generate_context!())
        .expect("NEXUS could not start the desktop runtime")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                let _ = app.global_shortcut().unregister_all();
                app.remove_tray_by_id("nexus");
            }
        });
}

#[test]
fn isolates_bundled_content_from_development_and_remote_origins() {
    let allowed = |url: &str, dev| allowed_navigation(&url.parse().unwrap(), dev);
    assert!(allowed("https://tauri.localhost/", false));
    assert!(allowed("http://127.0.0.1:1420/", true));
    assert!(!allowed("http://127.0.0.1:1420/", false));
    assert!(!allowed("https://tauri.localhost.example/", false));
    assert!(!allowed("https://example.org/", true));
}
