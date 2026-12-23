mod ipc;
mod runtime;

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
        .setup(|app| {
            let config = &app.config().app.windows[0];
            tauri::WebviewWindowBuilder::from_config(app, config)?
                .on_navigation(|url| allowed_navigation(url, tauri::is_dev()))
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ipc::get_status])
        .run(tauri::generate_context!())
        .expect("NEXUS could not start the desktop runtime");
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
