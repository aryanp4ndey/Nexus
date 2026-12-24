use crate::actions::{
    types::{ActionError, ActionExecutionResult, AppEntry, CatalogId},
    ActionBroker,
};
use crate::chat::{
    types::{
        ChatError, ChatEvent, KeepAliveOption, OllamaStatus, SnapshotPreview, StartChatResponse,
    },
    ChatEngine,
};
use crate::monitor::{
    types::{MetricsSample, MonitorError, SubscriptionResponse},
    Monitor,
};
use crate::runtime::{read_status, HostStatus};
use crate::storage::{
    types::{
        AppPolicyValue, AuditPage, BackupSummary, PreferenceKey, PreferencesSnapshot, StorageError,
        StorageStatus, ThreadDetail, ThreadPage,
    },
    Storage,
};
#[cfg(test)]
use crate::voice::types::{AudioDeviceInfo, AudioDirection, TranscriptScript, VoiceState};
use crate::{
    desktop::{self, Desktop},
    shortcut::{Binding, ShortcutStatus},
    voice::{
        types::{
            SpeechSettings, TranscriptionResult, VoiceDeviceList, VoiceError, VoiceInfo,
            VoiceStatus,
        },
        VoiceEngine,
    },
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::sync::Arc;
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

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct SetPreferenceRequest {
    protocol: u8,
    key: PreferenceKey,
    value_json: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct PageRequest {
    protocol: u8,
    limit: u32,
    offset: u32,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ThreadIdRequest {
    protocol: u8,
    id: String,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupRequest {
    protocol: u8,
    name: String,
}

async fn run_storage<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Storage) -> Result<T, StorageError> + Send + 'static,
) -> Result<T, StorageError> {
    tauri::async_runtime::spawn_blocking(move || {
        let storage = app.state::<Arc<Storage>>();
        f(storage.inner())
    })
    .await
    .map_err(|_| StorageError::Unavailable)?
}

#[tauri::command]
pub async fn get_storage_status(
    app: AppHandle,
    request: StatusRequest,
) -> Result<StorageStatus, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, |s| s.status()).await
}

#[tauri::command]
pub async fn get_preferences(
    app: AppHandle,
    request: StatusRequest,
) -> Result<PreferencesSnapshot, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, |s| s.get_preferences()).await
}

#[tauri::command]
pub async fn set_preference(
    app: AppHandle,
    request: SetPreferenceRequest,
) -> Result<PreferencesSnapshot, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, move |s| {
        s.set_preference(request.key, request.value_json)
    })
    .await
}

#[tauri::command]
pub async fn list_audit(app: AppHandle, request: PageRequest) -> Result<AuditPage, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, move |s| s.list_audit(request.limit, request.offset)).await
}

#[tauri::command]
pub async fn list_threads(
    app: AppHandle,
    request: PageRequest,
) -> Result<ThreadPage, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, move |s| s.list_threads(request.limit, request.offset)).await
}

#[tauri::command]
pub async fn read_thread(
    app: AppHandle,
    request: ThreadIdRequest,
) -> Result<ThreadDetail, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, move |s| s.read_thread(request.id)).await
}

#[tauri::command]
pub async fn delete_thread(app: AppHandle, request: ThreadIdRequest) -> Result<bool, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    if app.state::<ChatEngine>().is_thread_active(&request.id) {
        return Err(StorageError::Busy);
    }
    run_storage(app, move |s| s.delete_thread(request.id)).await
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct RenameThreadRequest {
    protocol: u8,
    id: String,
    title: String,
}

#[tauri::command]
pub async fn rename_thread(
    app: AppHandle,
    request: RenameThreadRequest,
) -> Result<crate::storage::types::ThreadSummary, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, move |s| s.rename_thread(request.id, request.title)).await
}

#[tauri::command]
pub async fn create_backup(
    app: AppHandle,
    request: StatusRequest,
) -> Result<BackupSummary, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, |s| s.create_backup()).await
}

#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    request: RestoreBackupRequest,
) -> Result<StorageStatus, StorageError> {
    if request.protocol != PROTOCOL {
        return Err(StorageError::UnsupportedProtocol);
    }
    run_storage(app, move |s| s.restore_backup(request.name)).await
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct StartChatRequest {
    protocol: u8,
    model: String,
    thread_id: Option<String>,
    prompt: String,
    snapshot_id: Option<String>,
    keep_alive: Option<KeepAliveOption>,
}

#[tauri::command]
pub fn preview_snapshot(
    app: AppHandle,
    request: StatusRequest,
) -> Result<SnapshotPreview, ChatError> {
    if request.protocol != PROTOCOL {
        return Err(ChatError::UnsupportedProtocol);
    }
    let monitor = app.state::<Monitor>();
    app.state::<ChatEngine>().preview_snapshot(monitor.inner())
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct CancelChatRequest {
    protocol: u8,
    request_id: String,
}

#[tauri::command]
pub async fn list_models(
    app: AppHandle,
    request: StatusRequest,
) -> Result<OllamaStatus, ChatError> {
    if request.protocol != PROTOCOL {
        return Err(ChatError::UnsupportedProtocol);
    }
    Ok(app.state::<ChatEngine>().list_models().await)
}

#[tauri::command]
pub async fn start_chat(
    app: AppHandle,
    request: StartChatRequest,
    stream: Channel<ChatEvent>,
) -> Result<StartChatResponse, ChatError> {
    if request.protocol != PROTOCOL {
        return Err(ChatError::UnsupportedProtocol);
    }
    let storage = Arc::clone(app.state::<Arc<Storage>>().inner());
    let broker = Arc::clone(app.state::<Arc<ActionBroker>>().inner());
    app.state::<ChatEngine>()
        .start_chat(
            Some(storage),
            Some(broker),
            request.model,
            request.thread_id,
            request.prompt,
            request.snapshot_id,
            request.keep_alive,
            stream,
        )
        .await
}

#[tauri::command]
pub fn cancel_chat(app: AppHandle, request: CancelChatRequest) -> Result<(), ChatError> {
    if request.protocol != PROTOCOL {
        return Err(ChatError::UnsupportedProtocol);
    }
    app.state::<ChatEngine>().cancel_chat(&request.request_id)
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct SetAppPolicyRequest {
    protocol: u8,
    catalog_id: CatalogId,
    policy: AppPolicyValue,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct ProposalIdRequest {
    protocol: u8,
    proposal_id: String,
}

#[tauri::command]
pub async fn list_apps(
    app: AppHandle,
    request: StatusRequest,
) -> Result<Vec<AppEntry>, ActionError> {
    if request.protocol != PROTOCOL {
        return Err(ActionError::UnsupportedProtocol);
    }
    let storage = Arc::clone(app.state::<Arc<Storage>>().inner());
    let broker = Arc::clone(app.state::<Arc<ActionBroker>>().inner());
    tauri::async_runtime::spawn_blocking(move || broker.list_apps(&storage))
        .await
        .map_err(|_| ActionError::Busy)?
}

#[tauri::command]
pub async fn set_app_policy(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: SetAppPolicyRequest,
) -> Result<Vec<AppEntry>, ActionError> {
    if request.protocol != PROTOCOL {
        return Err(ActionError::UnsupportedProtocol);
    }
    let storage = Arc::clone(app.state::<Arc<Storage>>().inner());
    let broker = Arc::clone(app.state::<Arc<ActionBroker>>().inner());
    if window.label() != "main" {
        return Err(ActionError::ConfirmationUnavailable);
    }
    let owner = window
        .hwnd()
        .map_err(|_| ActionError::ConfirmationUnavailable)?
        .0 as isize;
    tauri::async_runtime::spawn_blocking(move || {
        broker.set_policy(&storage, request.catalog_id, request.policy, owner)
    })
    .await
    .map_err(|_| ActionError::Busy)?
}

#[tauri::command]
pub async fn request_launch(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: ProposalIdRequest,
) -> Result<ActionExecutionResult, ActionError> {
    if request.protocol != PROTOCOL {
        return Err(ActionError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(ActionError::ConfirmationUnavailable);
    }
    let owner_hwnd = window
        .hwnd()
        .map(|h| h.0 as isize)
        .map_err(|_| ActionError::ConfirmationUnavailable)?;
    let storage = Arc::clone(app.state::<Arc<Storage>>().inner());
    let broker = Arc::clone(app.state::<Arc<ActionBroker>>().inner());
    tauri::async_runtime::spawn_blocking(move || {
        broker.request_launch(&storage, &request.proposal_id, owner_hwnd)
    })
    .await
    .map_err(|_| ActionError::Busy)?
}

#[tauri::command]
pub async fn deny_proposal(
    app: AppHandle,
    request: ProposalIdRequest,
) -> Result<ActionExecutionResult, ActionError> {
    if request.protocol != PROTOCOL {
        return Err(ActionError::UnsupportedProtocol);
    }
    let storage = Arc::clone(app.state::<Arc<Storage>>().inner());
    let broker = Arc::clone(app.state::<Arc<ActionBroker>>().inner());
    tauri::async_runtime::spawn_blocking(move || {
        broker.deny_proposal(&storage, &request.proposal_id)
    })
    .await
    .map_err(|_| ActionError::Busy)?
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct SetVoiceDevicesRequest {
    protocol: u8,
    input_id: Option<String>,
    output_id: Option<String>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct StartVoiceRequest {
    protocol: u8,
    thread_id: Option<String>,
}

#[tauri::command]
pub fn get_voice_status(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StatusRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    app.state::<Arc<VoiceEngine>>().status()
}

#[tauri::command]
pub async fn list_audio_devices(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StatusRequest,
) -> Result<VoiceDeviceList, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    let voice = Arc::clone(app.state::<Arc<VoiceEngine>>().inner());
    tauri::async_runtime::spawn_blocking(move || voice.list_devices())
        .await
        .map_err(|_| VoiceError::Busy)?
}

#[tauri::command]
pub fn set_voice_devices(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: SetVoiceDevicesRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    app.state::<Arc<VoiceEngine>>()
        .set_devices(request.input_id, request.output_id)
}

#[tauri::command]
pub async fn start_voice_recording(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StartVoiceRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    let voice = Arc::clone(app.state::<Arc<VoiceEngine>>().inner());
    tauri::async_runtime::spawn_blocking(move || voice.start_recording(request.thread_id))
        .await
        .map_err(|_| VoiceError::Busy)?
}

#[tauri::command]
pub async fn stop_voice(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StatusRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    let voice = Arc::clone(app.state::<Arc<VoiceEngine>>().inner());
    tauri::async_runtime::spawn_blocking(move || voice.stop())
        .await
        .map_err(|_| VoiceError::Busy)?
}

#[tauri::command]
pub async fn transcribe_voice(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StartVoiceRequest,
) -> Result<TranscriptionResult, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    let voice = Arc::clone(app.state::<Arc<VoiceEngine>>().inner());
    tauri::async_runtime::spawn_blocking(move || voice.stop_and_transcribe(request.thread_id))
        .await
        .map_err(|_| VoiceError::Busy)?
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct SetSpeechSettingsRequest {
    protocol: u8,
    enabled: bool,
    voice_id: String,
    rate: f32,
    volume: f32,
}

#[tauri::command]
pub fn list_voices(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StatusRequest,
) -> Result<Vec<VoiceInfo>, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    Ok(app.state::<Arc<VoiceEngine>>().list_voices())
}

#[tauri::command]
pub fn set_speech_settings(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: SetSpeechSettingsRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    app.state::<Arc<VoiceEngine>>()
        .set_speech_settings(SpeechSettings {
            enabled: request.enabled,
            voice_id: request.voice_id,
            rate: request.rate,
            volume: request.volume,
        })
}

#[tauri::command]
pub async fn test_tts_voice(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StatusRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    let voice = Arc::clone(app.state::<Arc<VoiceEngine>>().inner());
    tauri::async_runtime::spawn_blocking(move || voice.test_tts_voice())
        .await
        .map_err(|_| VoiceError::Busy)?
}

#[tauri::command]
pub async fn play_voice_test(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StatusRequest,
) -> Result<VoiceStatus, VoiceError> {
    if request.protocol != PROTOCOL {
        return Err(VoiceError::UnsupportedProtocol);
    }
    if window.label() != "main" {
        return Err(VoiceError::PermissionDenied);
    }
    let voice = Arc::clone(app.state::<Arc<VoiceEngine>>().inner());
    tauri::async_runtime::spawn_blocking(move || voice.play_test_tone())
        .await
        .map_err(|_| VoiceError::Busy)?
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
        for perm in [
            "allow-get-storage-status",
            "allow-get-preferences",
            "allow-set-preference",
            "allow-list-audit",
            "allow-list-threads",
            "allow-read-thread",
            "allow-delete-thread",
            "allow-rename-thread",
            "allow-create-backup",
            "allow-restore-backup",
            "allow-list-models",
            "allow-preview-snapshot",
            "allow-start-chat",
            "allow-cancel-chat",
            "allow-list-apps",
            "allow-set-app-policy",
            "allow-request-launch",
            "allow-deny-proposal",
            "allow-get-voice-status",
            "allow-list-audio-devices",
            "allow-set-voice-devices",
            "allow-start-voice-recording",
            "allow-stop-voice",
            "allow-transcribe-voice",
            "allow-play-voice-test",
            "allow-list-voices",
            "allow-set-speech-settings",
            "allow-test-tts-voice",
        ] {
            assert!(!panel["permissions"]
                .as_array()
                .unwrap()
                .contains(&json!(perm)));
        }
        // No restore UI with native authorization exists yet.
        assert!(!main["permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("allow-restore-backup")));
        assert!(main.get("remote").is_none() && panel.get("remote").is_none());
    }

    #[test]
    fn bindings_match() {
        use crate::actions::types::{ActionProposal, ProposalStatus};
        use crate::chat::types::ModelInfo;
        use crate::monitor::types::{
            CpuMetrics, FieldStatus, GpuMetrics, GpuSupportState, MemoryMetrics, MetricsSnapshot,
            NetworkMetrics, StorageMetrics, StorageVolume,
        };
        use crate::storage::types::{
            AuditEventRecord, MessageRecord, MessageRole, MessageStatus, StorageHealth,
            ThreadSummary,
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
            StorageHealth::decl(),
            StorageStatus::decl(),
            StorageError::decl(),
            MessageRole::decl(),
            MessageStatus::decl(),
            ThreadSummary::decl(),
            MessageRecord::decl(),
            ThreadPage::decl(),
            ThreadDetail::decl(),
            PreferenceKey::decl(),
            PreferencesSnapshot::decl(),
            AuditEventRecord::decl(),
            AuditPage::decl(),
            BackupSummary::decl(),
            SetPreferenceRequest::decl(),
            PageRequest::decl(),
            ThreadIdRequest::decl(),
            RenameThreadRequest::decl(),
            RestoreBackupRequest::decl(),
            ChatError::decl(),
            ModelInfo::decl(),
            OllamaStatus::decl(),
            KeepAliveOption::decl(),
            SnapshotPreview::decl(),
            ChatEvent::decl(),
            StartChatResponse::decl(),
            StartChatRequest::decl(),
            CancelChatRequest::decl(),
            CatalogId::decl(),
            AppPolicyValue::decl(),
            ActionError::decl(),
            ProposalStatus::decl(),
            AppEntry::decl(),
            ActionProposal::decl(),
            ActionExecutionResult::decl(),
            SetAppPolicyRequest::decl(),
            ProposalIdRequest::decl(),
            VoiceState::decl(),
            AudioDirection::decl(),
            AudioDeviceInfo::decl(),
            VoiceDeviceList::decl(),
            VoiceStatus::decl(),
            VoiceInfo::decl(),
            SpeechSettings::decl(),
            SetSpeechSettingsRequest::decl(),
            TranscriptScript::decl(),
            TranscriptionResult::decl(),
            VoiceError::decl(),
            SetVoiceDevicesRequest::decl(),
            StartVoiceRequest::decl(),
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
