use crate::monitor::{
    types::{MetricsSample, MonitorError, SubscriptionResponse},
    Monitor,
};
use crate::runtime::{read_status, HostStatus};
use crate::{
    desktop::{self, Desktop},
    shortcut::{Binding, ShortcutStatus},
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use tauri::{ipc::Channel, AppHandle, Manager};

const PROTOCOL: u8 = 1;

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct StatusRequest {
    protocol: u8,
}

#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusError {
    UnsupportedProtocol,
}

#[tauri::command]
pub(crate) async fn get_status(request: StatusRequest) -> Result<HostStatus, StatusError> {
    validate(request)?;
    Ok(read_status(PROTOCOL))
}

fn validate(request: StatusRequest) -> Result<(), StatusError> {
    if request.protocol != PROTOCOL {
        return Err(StatusError::UnsupportedProtocol);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PaletteAction {
    Assistant,
    Activity,
    Settings,
    Inspector,
    Monitor,
    Refresh,
    Navigation,
    Shortcut,
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DesktopError {
    UnsupportedProtocol,
    Busy,
    WindowUnavailable,
    InvalidShortcut,
    InUse,
    RegistrationFailed,
    NotSaved,
}

impl From<tauri::Error> for DesktopError {
    fn from(_: tauri::Error) -> Self {
        Self::WindowUnavailable
    }
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ActionRequest {
    protocol: u8,
    action: PaletteAction,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ShortcutRequest {
    protocol: u8,
    chord: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DesktopStatus {
    shortcut: ShortcutStatus,
    tray: bool,
}

fn check(version: u8) -> Result<(), DesktopError> {
    if version != PROTOCOL {
        return Err(DesktopError::UnsupportedProtocol);
    }
    Ok(())
}

#[tauri::command]
pub fn connect_workspace(
    app: AppHandle,
    request: StatusRequest,
    commands: Channel<PaletteAction>,
) -> Result<DesktopStatus, DesktopError> {
    check(request.protocol)?;
    let desktop = app.state::<Desktop>();
    *desktop.workspace.lock().map_err(|_| DesktopError::Busy)? = Some(commands);
    Ok(DesktopStatus {
        shortcut: app.state::<Binding>().current()?,
        tray: desktop.tray.load(Ordering::Acquire),
    })
}

#[tauri::command]
pub async fn set_shortcut(
    app: AppHandle,
    request: ShortcutRequest,
) -> Result<ShortcutStatus, DesktopError> {
    check(request.protocol)?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Binding>().set(&app, request.chord))
        .await
        .map_err(|_| DesktopError::RegistrationFailed)?
}

#[tauri::command]
pub fn open_palette(app: AppHandle, request: StatusRequest) -> Result<(), DesktopError> {
    check(request.protocol)?;
    desktop::palette(&app, false)
}

#[tauri::command]
pub fn open_menu(window: tauri::WebviewWindow, request: StatusRequest) -> Result<(), DesktopError> {
    check(request.protocol)?;
    let menu = window
        .try_state::<tauri::menu::Menu<tauri::Wry>>()
        .ok_or(DesktopError::WindowUnavailable)?;
    window.popup_menu(menu.inner())?;
    Ok(())
}

#[tauri::command]
pub fn palette_action(app: AppHandle, request: ActionRequest) -> Result<(), DesktopError> {
    check(request.protocol)?;
    if request.action == PaletteAction::Dismiss {
        desktop::dismiss(&app, true)
    } else {
        desktop::show(&app, Some(request.action))
    }
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct UnsubscribeRequest {
    protocol: u8,
    subscription_id: String,
}

#[tauri::command]
pub fn subscribe_metrics(
    app: AppHandle,
    request: StatusRequest,
    stream: Channel<MetricsSample>,
) -> Result<SubscriptionResponse, MonitorError> {
    if request.protocol != PROTOCOL {
        return Err(MonitorError::UnsupportedProtocol);
    }
    app.state::<Monitor>().subscribe(stream)
}

#[tauri::command]
pub fn unsubscribe_metrics(
    app: AppHandle,
    request: UnsubscribeRequest,
) -> Result<(), MonitorError> {
    if request.protocol != PROTOCOL {
        return Err(MonitorError::UnsupportedProtocol);
    }
    if request.subscription_id.is_empty() || request.subscription_id.len() > 32 {
        return Err(MonitorError::Unavailable);
    }
    app.state::<Monitor>().unsubscribe(&request.subscription_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts_rs::TS;

    #[test]
    fn valid_request_returns_this_process() {
        let status =
            tauri::async_runtime::block_on(get_status(StatusRequest { protocol: 1 })).unwrap();
        assert_eq!(status.process_id, std::process::id());
        assert_eq!(status.protocol, 1);
        assert_eq!(status.platform, std::env::consts::OS);
    }

    #[test]
    fn rejects_unknown_versions_and_malformed_payloads() {
        assert_eq!(
            validate(StatusRequest { protocol: 2 }),
            Err(StatusError::UnsupportedProtocol)
        );
        for input in [
            r#"{}"#,
            r#"{"protocol":"1"}"#,
            r#"{"protocol":1,"path":"x"}"#,
        ] {
            assert!(serde_json::from_str::<StatusRequest>(input).is_err());
        }
    }

    #[test]
    fn desktop_inputs_are_closed_and_versioned() {
        assert_eq!(check(0), Err(DesktopError::UnsupportedProtocol));
        for json in [
            r#"{"protocol":1,"action":"future-chat"}"#,
            r#"{"protocol":1,"action":"settings","path":"x"}"#,
            r#"{"protocol":1,"action":"launch"}"#,
        ] {
            assert!(serde_json::from_str::<ActionRequest>(json).is_err());
        }
        assert!(serde_json::from_str::<ShortcutRequest>(
            r#"{"protocol":1,"chord":"Ctrl+Alt+Space","extra":1}"#
        )
        .is_err());
        assert!(serde_json::from_str::<UnsubscribeRequest>(
            r#"{"protocol":1,"subscriptionId":"1","extra":true}"#
        )
        .is_err());
    }

    #[test]
    fn capabilities_isolate_palette_from_workspace() {
        use serde_json::{json, Value};
        let panel: Value =
            serde_json::from_str(include_str!("../../capabilities/palette.json")).unwrap();
        let main: Value =
            serde_json::from_str(include_str!("../../capabilities/desktop.json")).unwrap();
        assert_eq!(panel["windows"], json!(["palette"]));
        assert_eq!(panel["permissions"], json!(["allow-palette-action"]));
        assert_eq!(main["windows"], json!(["main"]));
        assert!(!main["permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("allow-palette-action")));
        assert!(!panel["permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("allow-subscribe-metrics")));
        assert!(!panel["permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("allow-unsubscribe-metrics")));
        assert!(main.get("remote").is_none() && panel.get("remote").is_none());
    }

    #[test]
    fn bindings_match() {
        use crate::monitor::types::{
            CpuMetrics, FieldStatus, GpuMetrics, GpuSupportState, MemoryMetrics, MetricsSnapshot,
            NetworkMetrics, StorageMetrics, StorageVolume,
        };
        let mut expected =
            String::from("// Generated by the Rust bindings_match test. Do not edit.\n");
        for binding in [
            StatusRequest::decl(),
            HostStatus::decl(),
            StatusError::decl(),
            DesktopError::decl(),
            ShortcutStatus::decl(),
            DesktopStatus::decl(),
            ShortcutRequest::decl(),
            PaletteAction::decl(),
            ActionRequest::decl(),
            UnsubscribeRequest::decl(),
            FieldStatus::decl(),
            GpuSupportState::decl(),
            CpuMetrics::decl(),
            MemoryMetrics::decl(),
            StorageVolume::decl(),
            StorageMetrics::decl(),
            NetworkMetrics::decl(),
            GpuMetrics::decl(),
            MetricsSample::decl(),
            MetricsSnapshot::decl(),
            SubscriptionResponse::decl(),
            MonitorError::decl(),
        ] {
            expected.push_str(&format!("export {binding}\n"));
        }
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/shared/ipc/bindings.ts");
        if std::env::var("NEXUS_WRITE_BINDINGS").as_deref() == Ok("1") {
            std::fs::write(&path, &expected).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"),
            expected
        );
    }
}
