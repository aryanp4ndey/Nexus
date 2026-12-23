use crate::ipc::{DesktopError, PaletteAction};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{
    ipc::Channel,
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
        SetForegroundWindow,
    },
};

#[derive(Default)]
pub struct Desktop {
    pub workspace: Mutex<Option<Channel<PaletteAction>>>,
    previous: Mutex<Option<Foreground>>,
    pub tray: AtomicBool,
}

// Opaque native identifiers never cross the IPC boundary.
struct Foreground {
    handle: usize,
    pid: u32,
    center: (f64, f64),
}
impl Foreground {
    fn capture() -> Option<Self> {
        let mut rect = RECT::default();
        let mut pid = 0;
        // SAFETY: Windows supplies the handle and both output buffers are valid for the call.
        unsafe {
            let handle = GetForegroundWindow();
            if handle.is_null()
                || GetWindowRect(handle, &mut rect) == 0
                || GetWindowThreadProcessId(handle, &mut pid) == 0
            {
                return None;
            }
            Some(Self {
                handle: handle as usize,
                pid,
                center: (
                    (f64::from(rect.left) + f64::from(rect.right)) / 2.,
                    (f64::from(rect.top) + f64::from(rect.bottom)) / 2.,
                ),
            })
        }
    }
    fn restore(self) {
        let handle = self.handle as HWND;
        let mut pid = 0;
        // SAFETY: check visibility and owner again. Disappeared windows are ignored.
        unsafe {
            if IsWindowVisible(handle) != 0
                && GetWindowThreadProcessId(handle, &mut pid) != 0
                && pid == self.pid
            {
                SetForegroundWindow(handle);
            }
        }
    }
}

fn bounds(
    origin: (i32, i32),
    area: (u32, u32),
    scale: f64,
) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let dimension = |logical: f64, available: u32| {
        let inset = ((32. * scale).round() as u32).min(available / 8);
        ((logical * scale).round() as u32)
            .min(available - inset)
            .max(1)
    };
    let w = dimension(650., area.0);
    let h = dimension(432., area.1);
    (
        PhysicalPosition::new(
            origin.0 + (area.0.saturating_sub(w) / 2) as i32,
            origin.1 + (area.1.saturating_sub(h) / 2) as i32,
        ),
        PhysicalSize::new(w, h),
    )
}

fn position(panel: &WebviewWindow, previous: Option<&Foreground>) -> tauri::Result<()> {
    let active = previous.and_then(|p| {
        panel
            .monitor_from_point(p.center.0, p.center.1)
            .ok()
            .flatten()
    });
    let pointer = || {
        panel
            .cursor_position()
            .ok()
            .and_then(|p| panel.monitor_from_point(p.x, p.y).ok().flatten())
    };
    if let Some(m) = active.or_else(pointer).or(panel.primary_monitor()?) {
        let area = m.work_area();
        let (point, size) = bounds(
            (area.position.x, area.position.y),
            (area.size.width, area.size.height),
            m.scale_factor(),
        );
        // Move first so the target monitor owns subsequent DPI changes.
        panel.set_position(point)?;
        panel.set_size(size)?;
    } else {
        panel.center()?
    }
    Ok(())
}

fn window(app: &AppHandle, label: &str) -> Result<WebviewWindow, DesktopError> {
    app.get_webview_window(label)
        .ok_or(DesktopError::WindowUnavailable)
}

pub fn dismiss(app: &AppHandle, restore: bool) -> Result<(), DesktopError> {
    let panel = window(app, "palette")?;
    let previous = app
        .state::<Desktop>()
        .previous
        .lock()
        .map_err(|_| DesktopError::Busy)?
        .take();
    if panel.is_visible()? {
        let owned = restore && panel.is_focused()?;
        panel.hide()?;
        if let Some(target) = previous.filter(|_| owned) {
            target.restore()
        }
    }
    Ok(())
}

pub fn palette(app: &AppHandle, toggle: bool) -> Result<(), DesktopError> {
    let panel = window(app, "palette")?;
    if panel.is_visible()? {
        if toggle {
            return dismiss(app, true);
        }
    } else {
        let previous = Foreground::capture();
        position(&panel, previous.as_ref())?;
        *app.state::<Desktop>()
            .previous
            .lock()
            .map_err(|_| DesktopError::Busy)? = previous;
        panel.show()?;
    }
    if panel.set_focus().is_err() {
        dismiss(app, false)?;
        return Err(DesktopError::WindowUnavailable);
    }
    Ok(())
}

pub fn show(app: &AppHandle, action: Option<PaletteAction>) -> Result<(), DesktopError> {
    let main = window(app, "main")?;
    dismiss(app, false)?;
    if main.is_minimized()? {
        main.unminimize()?;
    }
    main.show()?;
    main.set_focus()?;
    app.state::<crate::monitor::Monitor>().set_visible(true);
    if let Some(command) = action {
        let channel = app
            .state::<Desktop>()
            .workspace
            .lock()
            .map_err(|_| DesktopError::Busy)?
            .clone();
        channel
            .ok_or(DesktopError::WindowUnavailable)?
            .send(command)?;
    }
    Ok(())
}

pub fn shortcut_pressed(app: &AppHandle) {
    if palette(app, true).is_err() {
        let _ = show(app, None);
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("show", "Show NEXUS")
        .text("palette", "Open command palette")
        .text("settings", "Open settings")
        .separator()
        .text("quit", "Quit NEXUS")
        .build()?;
    let icon = app
        .default_window_icon()
        .ok_or(tauri::Error::AssetNotFound("icon".into()))?;
    TrayIconBuilder::with_id("nexus")
        .tooltip("NEXUS")
        .icon(icon.clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = show(tray.app_handle(), None);
            }
        })
        .build(app)?;
    app.on_menu_event(|app, event| {
        let result = match event.id().as_ref() {
            "show" => show(app, None),
            "settings" => show(app, Some(PaletteAction::Settings)),
            "palette" => palette(app, false),
            "quit" => {
                app.exit(0);
                return;
            }
            _ => return,
        };
        if result.is_err() {
            let _ = show(app, None);
        }
    });
    app.manage(menu);
    app.state::<Desktop>().tray.store(true, Ordering::Release);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn centers_on_offset_work_area_at_fractional_dpi() {
        let (p, s) = bounds((-1920, -200), (1920, 1040), 1.25);
        assert_eq!(s, PhysicalSize::new(813, 540));
        assert_eq!(p, PhysicalPosition::new(-1367, 50));
    }
    #[test]
    fn clamps_both_dimensions_on_small_displays() {
        let (p, s) = bounds((24, 42), (800, 600), 2.);
        assert_eq!(s, PhysicalSize::new(736, 536));
        assert_eq!(p, PhysicalPosition::new(56, 74));
    }
}
