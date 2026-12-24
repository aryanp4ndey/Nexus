use super::types::CatalogId;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc, Arc,
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetDlgItem,
        GetForegroundWindow, GetMessageW, GetWindowRect, IsDialogMessageW, IsIconic, IsWindow,
        IsWindowVisible, KillTimer, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW,
        SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, BM_SETSTYLE,
        BS_DEFPUSHBUTTON, BS_PUSHBUTTON, HWND_TOPMOST, MSG, SWP_NOSIZE, SW_SHOW, WM_ACTIVATE,
        WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_KEYDOWN, WM_SETFONT, WM_TIMER, WNDCLASSW,
        WS_CAPTION, WS_CHILD, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    },
};
const VK_ESCAPE: usize = 0x1B;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmOutcome {
    Approved,
    Denied,
    Expired,
    OwnerUnavailable,
}

#[derive(Clone, Debug)]
pub struct ConfirmPrompt {
    #[allow(dead_code)]
    pub catalog_id: CatalogId,
    pub app_name: String,
    pub reenable: bool,
    pub resolved_path: String,
    pub owner_hwnd: isize,
    pub timeout_ms: u32,
    pub shutting_down: Arc<AtomicBool>,
    pub active_dialog: Arc<AtomicIsize>,
}

pub fn close_active_dialog(active_dialog: &AtomicIsize) {
    let raw = active_dialog.load(Ordering::Acquire);
    if raw != 0 {
        // SAFETY: raw is a live HWND cleared on WM_DESTROY; PostMessageW is thread-safe.
        unsafe {
            let _ = PostMessageW(raw as HWND, WM_CLOSE, 0, 0);
        }
    }
}

pub trait ConfirmAdapter: Send + Sync {
    fn confirm(&self, prompt: ConfirmPrompt) -> ConfirmOutcome;
}

pub struct NativeConfirmDialog;

const ID_APPROVE: usize = 101;
const ID_DENY: usize = 102;
const TIMER_EXPIRY: usize = 1;
const TIMER_OWNER_CHECK: usize = 2;

struct DialogState {
    outcome: ConfirmOutcome,
    owner: HWND,
    closing: bool,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWLP_USERDATA,
    };
    match msg {
        WM_CREATE => {
            let cs =
                &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
            if !state.is_null() {
                if id == ID_APPROVE
                    && lparam != 0
                    && lparam as HWND == GetDlgItem(hwnd, ID_APPROVE as i32)
                    && wparam >> 16 == 0
                    && GetForegroundWindow() == hwnd
                    && IsIconic((*state).owner) == 0
                    && IsWindow((*state).owner) != 0
                    && IsWindowVisible((*state).owner) != 0
                {
                    (*state).closing = true;
                    (*state).outcome = ConfirmOutcome::Approved;
                    DestroyWindow(hwnd);
                } else if id == ID_DENY {
                    (*state).outcome = ConfirmOutcome::Denied;
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE {
                let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
                if !state.is_null() {
                    (*state).outcome = ConfirmOutcome::Denied;
                }
                DestroyWindow(hwnd);
            }
            0
        }
        WM_TIMER => {
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
            if wparam == TIMER_EXPIRY {
                if !state.is_null() {
                    (*state).closing = true;
                    (*state).outcome = ConfirmOutcome::Expired;
                }
                DestroyWindow(hwnd);
            } else if wparam == TIMER_OWNER_CHECK && !state.is_null() {
                let owner = (*state).owner;
                if IsWindow(owner) == 0 || IsWindowVisible(owner) == 0 || IsIconic(owner) != 0 {
                    (*state).closing = true;
                    (*state).outcome = ConfirmOutcome::OwnerUnavailable;
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_ACTIVATE if (wparam & 0xFFFF) == 0 => {
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
            if !state.is_null() && !(*state).closing {
                (*state).outcome = ConfirmOutcome::Denied;
                (*state).closing = true;
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE => {
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
            if !state.is_null() {
                (*state).outcome = ConfirmOutcome::Denied;
            }
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            KillTimer(hwnd, TIMER_EXPIRY);
            KillTimer(hwnd, TIMER_OWNER_CHECK);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl ConfirmAdapter for NativeConfirmDialog {
    fn confirm(&self, prompt: ConfirmPrompt) -> ConfirmOutcome {
        let (tx, rx) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let outcome = run_win32_dialog(prompt);
            let _ = tx.send(outcome);
        });
        rx.recv().unwrap_or(ConfirmOutcome::Denied)
    }
}

fn run_win32_dialog(prompt: ConfirmPrompt) -> ConfirmOutcome {
    let owner = prompt.owner_hwnd as HWND;
    // SAFETY: owner is verified as a live visible window before proceeding.
    unsafe {
        if prompt.shutting_down.load(Ordering::Acquire)
            || owner.is_null()
            || IsWindow(owner) == 0
            || IsIconic(owner) != 0
            || IsWindowVisible(owner) == 0
        {
            return ConfirmOutcome::OwnerUnavailable;
        }

        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("NEXUS_ConfirmDialog");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: (windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW + 1) as _,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let mut state = Box::new(DialogState {
            closing: false,
            outcome: ConfirmOutcome::Denied,
            owner,
        });

        let title = wide(if prompt.reenable {
            "NEXUS — Change Application Policy"
        } else {
            "NEXUS — Confirm Application Launch"
        });
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            100,
            100,
            460,
            210,
            owner,
            std::ptr::null_mut(),
            hinstance,
            (&mut *state as *mut DialogState).cast(),
        );

        if hwnd.is_null() {
            return ConfirmOutcome::Denied;
        }

        let font = GetStockObject(DEFAULT_GUI_FONT);
        let static_cls = wide("STATIC");
        let body = if prompt.reenable {
            wide(&format!("Restore Ask every time for {}?\n\nRequested from Settings. Each launch will still require separate approval. This change expires if unanswered for 30 seconds.",prompt.app_name))
        } else {
            wide(&format!(
            "Allow NEXUS to launch {}?\n\nTarget: {}\n\nAssistant proposal. Single use. Expires in up to {} seconds.",
            prompt.app_name, prompt.resolved_path, prompt.timeout_ms.div_ceil(1000)
        ))
        };
        let label = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            body.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            20,
            18,
            404,
            96,
            hwnd,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        SendMessageW(label, WM_SETFONT, font as WPARAM, 1);

        let btn_cls = wide("BUTTON");
        let deny_text = wide("Deny");
        let deny_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            deny_text.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            220,
            126,
            96,
            30,
            hwnd,
            ID_DENY as _,
            hinstance,
            std::ptr::null(),
        );
        SendMessageW(deny_btn, WM_SETFONT, font as WPARAM, 1);
        SendMessageW(deny_btn, BM_SETSTYLE, BS_DEFPUSHBUTTON as WPARAM, 1);

        let approve_text = wide(if prompt.reenable {
            "Restore Ask"
        } else {
            "Allow once"
        });
        let approve_btn = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            approve_text.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
            326,
            126,
            98,
            30,
            hwnd,
            ID_APPROVE as _,
            hinstance,
            std::ptr::null(),
        );
        SendMessageW(approve_btn, WM_SETFONT, font as WPARAM, 1);

        if !owner.is_null() {
            let mut rect = std::mem::zeroed();
            if GetWindowRect(owner, &mut rect) != 0 {
                let x = rect.left + ((rect.right - rect.left) - 460) / 2;
                let y = rect.top + ((rect.bottom - rect.top) - 210) / 2;
                SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE);
            }
        }

        if label.is_null()
            || deny_btn.is_null()
            || approve_btn.is_null()
            || SetTimer(hwnd, TIMER_EXPIRY, prompt.timeout_ms, None) == 0
            || SetTimer(hwnd, TIMER_OWNER_CHECK, 250, None) == 0
        {
            DestroyWindow(hwnd);
            return ConfirmOutcome::Denied;
        }
        prompt.active_dialog.store(hwnd as isize, Ordering::Release);
        if prompt.shutting_down.load(Ordering::Acquire) {
            prompt.active_dialog.store(0, Ordering::Release);
            DestroyWindow(hwnd);
            return ConfirmOutcome::OwnerUnavailable;
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        // Keep the safe default reachable even when a child button owns focus.
        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(deny_btn);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE {
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        prompt.active_dialog.store(0, Ordering::Release);

        state.outcome
    }
}
