//! Manual Windows smoke fixture. Never reserve system keys during normal CI.
use std::{ptr::null_mut, time::Duration};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_SPACE,
};

#[test]
#[ignore = "temporarily reserves Ctrl+Alt+Space on an interactive Windows desktop"]
fn reserve_default() {
    let seconds = std::env::var("NEXUS_RESERVE_SECONDS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
        .min(120);
    // SAFETY: a null HWND associates this key with the calling test thread.
    let registered = unsafe {
        RegisterHotKey(
            null_mut(),
            1,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_SPACE.into(),
        )
    };
    assert_ne!(registered, 0, "Ctrl+Alt+Space is already reserved");
    println!("Reserved Ctrl+Alt+Space for {seconds} seconds");
    std::thread::sleep(Duration::from_secs(seconds));
    // SAFETY: this thread owns the registration above.
    assert_ne!(unsafe { UnregisterHotKey(null_mut(), 1) }, 0);
}
