mod actions;
mod chat;
mod desktop;
mod ipc;
mod monitor;
mod runtime;
mod shortcut;
mod storage;
mod voice;
use std::sync::{atomic::Ordering, Arc};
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
        .manage(monitor::Monitor::start())
        .setup(|app| {
            let db_path = app.path().app_local_data_dir()?.join("nexus.db");
            app.manage(Arc::new(storage::Storage::open_at(db_path)));
            app.manage(Arc::new(actions::ActionBroker::new()));
            let voice_engine = Arc::new(voice::VoiceEngine::new());
            app.manage(Arc::clone(&voice_engine));
            let chat_engine =
                chat::ChatEngine::new().expect("NEXUS could not initialize local AI client");
            chat_engine.set_voice(voice_engine);
            app.manage(chat_engine);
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
                    } else {
                        app.state::<monitor::Monitor>().set_visible(false);
                    }
                }
                ("main", WindowEvent::Resized(_)) | ("main", WindowEvent::Focused(_)) => {
                    let visible = window.is_visible().unwrap_or(false)
                        && !window.is_minimized().unwrap_or(false);
                    app.state::<monitor::Monitor>().set_visible(visible);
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
            ipc::open_menu,
            ipc::subscribe_metrics,
            ipc::unsubscribe_metrics,
            ipc::get_storage_status,
            ipc::get_preferences,
            ipc::set_preference,
            ipc::list_audit,
            ipc::list_threads,
            ipc::read_thread,
            ipc::delete_thread,
            ipc::rename_thread,
            ipc::create_backup,
            ipc::restore_backup,
            ipc::list_models,
            ipc::preview_snapshot,
            ipc::start_chat,
            ipc::cancel_chat,
            ipc::list_apps,
            ipc::set_app_policy,
            ipc::request_launch,
            ipc::deny_proposal,
            ipc::get_voice_status,
            ipc::list_audio_devices,
            ipc::set_voice_devices,
            ipc::start_voice_recording,
            ipc::stop_voice,
            ipc::transcribe_voice,
            ipc::play_voice_test,
            ipc::list_voices,
            ipc::set_speech_settings,
            ipc::test_tts_voice
        ])
        .build(tauri::generate_context!())
        .expect("NEXUS could not start the desktop runtime")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                // 1-2: Reject new requests, invalidate pending proposals, and close any open dialog.
                let chat = app.state::<chat::ChatEngine>();
                let broker = app.state::<Arc<actions::ActionBroker>>();
                chat.begin_shutdown();
                broker.begin_shutdown();
                // 3-4: Bounded wait for active chat finalization and in-flight action dispatch/audit.
                if !chat.shutdown_and_wait(std::time::Duration::from_secs(3)) {
                    eprintln!("Chat drain incomplete. Check interrupted turns on restart.");
                }
                if !broker.wait_in_flight(std::time::Duration::from_secs(2)) {
                    eprintln!("Action drain incomplete. Check Activity on restart.");
                }
                // 5-6: Stop background monitoring and audio, then drain and close SQLite.
                app.state::<Arc<voice::VoiceEngine>>().shutdown();
                app.state::<monitor::Monitor>().shutdown();
                if app.state::<Arc<storage::Storage>>().shutdown().is_err() {
                    eprintln!("Storage shutdown incomplete.");
                }
                // 7-8: Release global shortcuts and tray icon.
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
