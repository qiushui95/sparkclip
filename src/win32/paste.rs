use crate::win32::window::force_foreground;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow};

pub fn capture_foreground_window() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Sleeps with ~1 ms precision using `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`
/// instead of Windows' default ~15.6 ms `thread::sleep` quantum.
fn precise_sleep(ms: u32) {
    if ms == 0 {
        return;
    }
    unsafe {
        if let Ok(timer) = CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        ) {
            let due_time = -(ms as i64) * 10_000;
            if SetWaitableTimer(timer, &due_time, 0, None, None, false).is_ok() {
                let _ = WaitForSingleObject(timer, INFINITE);
                let _ = CloseHandle(timer);
                return;
            }
            let _ = CloseHandle(timer);
        }
    }
    std::thread::sleep(Duration::from_millis(ms as u64));
}

/// Restores focus to `prev_hwnd` and synthesizes a clean `Ctrl+V` keystroke.
/// Returns `false` (leaving the item safely in the clipboard) if focus cannot be confirmed
/// on `prev_hwnd`, if interfering modifiers remain held, or if the clipboard sequence
/// changed from `expected_seq` while waiting.
pub fn paste_into_window(prev_hwnd_raw: isize, expected_seq: u32) -> bool {
    if prev_hwnd_raw == 0 {
        return false;
    }
    let target = HWND(prev_hwnd_raw as *mut c_void);

    let already_fg = unsafe {
        if !IsWindow(Some(target)).as_bool() {
            return false;
        }
        GetForegroundWindow() == target
    };

    if !already_fg {
        force_foreground(target);
        let fg_start = Instant::now();
        while fg_start.elapsed() < Duration::from_millis(60) {
            if unsafe { GetForegroundWindow() == target } {
                break;
            }
            precise_sleep(2);
        }
    }

    // Avoid colliding with physically held Shift/Alt/Win modifiers
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(140) {
        if !any_interfering_modifier_down() {
            break;
        }
        precise_sleep(3);
    }

    if any_interfering_modifier_down() {
        return false;
    }

    // Tiny settle window so the target app's message loop finishes WM_ACTIVATE before Ctrl+V
    precise_sleep(5);

    // Re-verify target window focus, modifiers, and clipboard sequence right before synthesizing Ctrl+V
    let safe_to_paste = unsafe {
        !any_interfering_modifier_down()
            && IsWindow(Some(target)).as_bool()
            && GetForegroundWindow() == target
            && GetClipboardSequenceNumber() == expected_seq
    };
    if !safe_to_paste {
        return false;
    }

    send_ctrl_v()
}

fn is_key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn any_interfering_modifier_down() -> bool {
    is_key_down(VK_LSHIFT)
        || is_key_down(VK_RSHIFT)
        || is_key_down(VK_LMENU)
        || is_key_down(VK_RMENU)
        || is_key_down(VK_LWIN)
        || is_key_down(VK_RWIN)
}

fn send_ctrl_v() -> bool {
    let inputs = [
        kbd_input(VK_CONTROL, false),
        kbd_input(VK_V, false),
        kbd_input(VK_V, true),
        kbd_input(VK_CONTROL, true),
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    sent == inputs.len() as u32
}

fn kbd_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_res_waitable_sleep_completes_quickly() {
        let t0 = Instant::now();
        precise_sleep(5);
        assert!(
            t0.elapsed() < Duration::from_millis(45),
            "precise_sleep(5) took {:?}",
            t0.elapsed()
        );
    }
}
