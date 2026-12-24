use crate::config::Language;
use crate::win32::system::to_wide;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, HOT_KEY_MODIFIERS, INPUT,
    INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_NONAME, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, LoadIconW,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    SetWindowsHookExW, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, HHOOK,
    IDI_APPLICATION, KBDLLHOOKSTRUCT, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    WH_KEYBOARD_LL, WM_APP, WM_CLIPBOARDUPDATE, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONUP, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW,
};

const CLASS_NAME: PCWSTR = w!("SparkClipMsgWindow");
const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_APP_WAKE: u32 = WM_APP + 2;
const WM_APP_HOTKEY_MAIN: u32 = WM_APP + 3;
const WM_APP_HOTKEY_EMOJI: u32 = WM_APP + 4;
const WM_APP_RELOAD_KEYS: u32 = WM_APP + 5;
const WM_APP_UPDATE_TRAY: u32 = WM_APP + 6;
const WM_APP_SHUTDOWN: u32 = WM_APP + 7;
const WM_APP_QUIT_APP: u32 = WM_APP + 8;
const WM_APP_TRAY_BALLOON: u32 = WM_APP + 9;

const HOTKEY_ID_MAIN: i32 = 1;
const HOTKEY_ID_EMOJI: i32 = 2;

const MENU_OPEN: usize = 1001;
const MENU_PAUSE: usize = 1002;
const MENU_CLEAR: usize = 1003;
const MENU_SETTINGS: usize = 1004;
const MENU_QUIT: usize = 1005;
const MENU_RESUME: usize = 1006;

#[derive(Debug, Clone)]
pub enum ServiceEvent {
    ClipboardChanged(u64, u64, u64), // (capture_epoch, history_gen, privacy_gen)
    OpenClipboard,
    OpenEmoji,
    ShowSafeModeWarning,
    PausedChanged(bool),
    ClearUnpinned,
    OpenSettings,
    HotkeyRegisterFailed(String),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u32,
}

impl ParsedHotkey {
    pub fn parse(spec: &str) -> Option<Self> {
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut win = false;
        let mut vk: Option<u32> = None;

        for raw in spec.split('+') {
            let token = raw.trim();
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                "win" | "meta" | "super" => win = true,
                "period" | "." => vk = Some(0xBE), // VK_OEM_PERIOD
                "semicolon" | ";" => vk = Some(0xBA), // VK_OEM_1
                "comma" | "," => vk = Some(0xBC),  // VK_OEM_COMMA
                "`" | "~" | "backquote" | "grave" | "tilde" => vk = Some(0xC0), // VK_OEM_3
                "space" => vk = Some(0x20),
                other => {
                    if other.len() == 1 {
                        let ch = other.chars().next().unwrap().to_ascii_uppercase();
                        if ch.is_ascii_alphanumeric() {
                            vk = Some(ch as u32);
                        }
                    } else if let Some(num) = other.strip_prefix('f')
                        && let Ok(n) = num.parse::<u32>()
                            && (1..=12).contains(&n) {
                                vk = Some(0x6F + n); // VK_F1 = 0x70
                            }
                }
            }
        }

        let vk = vk?;
        if !(ctrl || alt || win) {
            return None;
        }
        Some(Self {
            ctrl,
            alt,
            shift,
            win,
            vk,
        })
    }

    fn to_register_mods(self) -> HOT_KEY_MODIFIERS {
        let mut m = MOD_NOREPEAT;
        if self.ctrl {
            m |= MOD_CONTROL;
        }
        if self.alt {
            m |= MOD_ALT;
        }
        if self.shift {
            m |= MOD_SHIFT;
        }
        if self.win {
            m |= MOD_WIN;
        }
        m
    }

    fn pack_u32(self) -> u32 {
        let mut bits = self.vk & 0xFFFF;
        if self.ctrl {
            bits |= 1 << 16;
        }
        if self.alt {
            bits |= 1 << 17;
        }
        if self.shift {
            bits |= 1 << 18;
        }
        if self.win {
            bits |= 1 << 19;
        }
        bits
    }

    fn unpack_u32(bits: u32) -> Option<Self> {
        let vk = bits & 0xFFFF;
        if vk == 0 {
            return None;
        }
        Some(Self {
            ctrl: (bits & (1 << 16)) != 0,
            alt: (bits & (1 << 17)) != 0,
            shift: (bits & (1 << 18)) != 0,
            win: (bits & (1 << 19)) != 0,
            vk,
        })
    }
}

static MSG_HWND: AtomicIsize = AtomicIsize::new(0);
static HOOK_MAIN_KEY: AtomicU32 = AtomicU32::new(0);
static HOOK_EMOJI_KEY: AtomicU32 = AtomicU32::new(0);
static HOOK_WIN_EMOJI: AtomicBool = AtomicBool::new(false);
static TRAY_LANG: AtomicU8 = AtomicU8::new(0);
static TRAY_PAUSED: AtomicBool = AtomicBool::new(false);
static EVENT_TX: OnceLock<mpsc::Sender<ServiceEvent>> = OnceLock::new();
static CURRENT_KEYS: std::sync::Mutex<(String, String, bool)> =
    std::sync::Mutex::new((String::new(), String::new(), true));
static PENDING_BALLOON: std::sync::Mutex<Option<(String, String, bool)>> =
    std::sync::Mutex::new(None);

static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static CAPTURE_EPOCH: AtomicU64 = AtomicU64::new(0);
static HISTORY_GEN: AtomicU64 = AtomicU64::new(0);
static PRIVACY_GEN: AtomicU64 = AtomicU64::new(0);
static HOOK_MAIN_HELD: AtomicBool = AtomicBool::new(false);
static HOOK_EMOJI_CUSTOM_HELD: AtomicBool = AtomicBool::new(false);
static HOOK_WIN_DOT_HELD: AtomicBool = AtomicBool::new(false);
static HOOK_WIN_SEMI_HELD: AtomicBool = AtomicBool::new(false);

pub fn service_hwnd() -> Option<HWND> {
    let raw = MSG_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut c_void))
    }
}

pub fn is_recording_paused() -> bool {
    TRAY_PAUSED.load(Ordering::SeqCst)
}

pub fn current_capture_epoch() -> u64 {
    CAPTURE_EPOCH.load(Ordering::SeqCst)
}

pub fn current_history_gen() -> u64 {
    HISTORY_GEN.load(Ordering::SeqCst)
}

pub fn bump_history_gen() -> u64 {
    HISTORY_GEN.fetch_add(1, Ordering::SeqCst) + 1
}

pub fn current_privacy_gen() -> u64 {
    PRIVACY_GEN.load(Ordering::SeqCst)
}

pub fn bump_privacy_gen() -> u64 {
    PRIVACY_GEN.fetch_add(1, Ordering::SeqCst) + 1
}

static PAUSE_MUTATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sets recording pause state explicitly (idempotent; avoids blind toggle races between
/// tray and UI — R4-05).
pub fn set_recording_paused(paused: bool) -> bool {
    let _guard = PAUSE_MUTATION_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = TRAY_PAUSED.load(Ordering::SeqCst);
    if prev != paused {
        if !paused {
            // Snapshot clipboard sequence BEFORE unpausing so any queued WM_CLIPBOARDUPDATE
            // from before Resume is dropped (R3-07).
            let seq = crate::win32::clipboard::current_clipboard_seq();
            crate::win32::clipboard::mark_capture_boundary(seq);
        }
        TRAY_PAUSED.store(paused, Ordering::SeqCst);
        CAPTURE_EPOCH.fetch_add(1, Ordering::SeqCst);
    }
    paused
}

pub struct SingleInstanceGuard {
    handle: isize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut c_void));
            }
            self.handle = 0;
        }
    }
}

/// Ensures only one SparkClip instance runs. If another is already running, wakes it and returns None.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    unsafe {
        if std::env::var_os("SPARKCLIP_DATA_DIR").is_some_and(|v| !v.is_empty()) {
            let name = format!("Local\\SparkClip_Bench_{}", std::process::id());
            let wname = to_wide(&name);
            let handle = CreateMutexW(None, true, PCWSTR(wname.as_ptr())).ok()?;
            return Some(SingleInstanceGuard {
                handle: handle.0 as isize,
            });
        }
        let handle = CreateMutexW(None, true, w!("Local\\SparkClip_SingleInstance_V1")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if let Ok(existing) = FindWindowW(CLASS_NAME, PCWSTR::null())
                && !existing.0.is_null() {
                    let _ = PostMessageW(Some(existing), WM_APP_WAKE, WPARAM(0), LPARAM(0));
                }
            return None;
        }
        Some(SingleInstanceGuard {
            handle: handle.0 as isize,
        })
    }
}

fn try_acquire_single_instance_raw() -> Result<SingleInstanceGuard, bool> {
    unsafe {
        let handle = CreateMutexW(None, true, w!("Local\\SparkClip_SingleInstance_V1"))
            .map_err(|_| false)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return Err(true);
        }
        Ok(SingleInstanceGuard {
            handle: handle.0 as isize,
        })
    }
}

pub fn request_existing_instance_quit() -> bool {
    unsafe {
        if let Ok(existing) = FindWindowW(CLASS_NAME, PCWSTR::null())
            && !existing.0.is_null() {
                let _ = PostMessageW(Some(existing), WM_APP_QUIT_APP, WPARAM(0), LPARAM(0));
                return true;
            }
    }
    false
}

pub fn acquire_single_instance_with_wait(max_wait: std::time::Duration) -> Option<SingleInstanceGuard> {
    let deadline = std::time::Instant::now() + max_wait;
    loop {
        match try_acquire_single_instance_raw() {
            Ok(guard) => return Some(guard),
            Err(true) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

pub struct ServiceHandle {
    hwnd: isize,
}

impl ServiceHandle {
    pub fn reload_hotkeys(&self, main_key: &str, emoji_key: &str, replace_win_emoji: bool) {
        if let Ok(mut g) = CURRENT_KEYS.lock() {
            *g = (main_key.to_string(), emoji_key.to_string(), replace_win_emoji);
        }
        let hwnd = HWND(self.hwnd as *mut c_void);
        if !hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_RELOAD_KEYS, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Updates ONLY the tray language and triggers a tooltip/menu refresh.
    /// Intentionally never mutates `TRAY_PAUSED` (R3-06).
    pub fn update_tray_language(&self, lang: Language) {
        TRAY_LANG.store(lang.to_u8(), Ordering::SeqCst);
        self.refresh_tray();
    }

    pub fn refresh_tray(&self) {
        let hwnd = HWND(self.hwnd as *mut c_void);
        if !hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_UPDATE_TRAY, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Shows a non-intrusive Windows tray notification without stealing window focus
    /// (used when an async background operation such as PNG paste or Ctrl+V injection
    /// fails while the popup is hidden).
    pub fn show_tray_notice(&self, title: &str, message: &str, is_error: bool) {
        if let Ok(mut g) = PENDING_BALLOON.lock() {
            *g = Some((title.to_string(), message.to_string(), is_error));
        }
        let hwnd = HWND(self.hwnd as *mut c_void);
        if !hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_TRAY_BALLOON, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn shutdown(&self) {
        let hwnd = HWND(self.hwnd as *mut c_void);
        if !hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_SHUTDOWN, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn start_background_service(
    main_hotkey: String,
    emoji_hotkey: String,
    replace_win_emoji: bool,
    lang: Language,
    on_event: impl Fn(ServiceEvent) + Send + 'static,
) -> ServiceHandle {
    TRAY_LANG.store(lang.to_u8(), Ordering::SeqCst);
    if let Ok(mut g) = CURRENT_KEYS.lock() {
        *g = (main_hotkey, emoji_hotkey, replace_win_emoji);
    }

    let (tx, rx) = mpsc::channel::<ServiceEvent>();
    let _ = EVENT_TX.set(tx);

    // Event dispatcher thread so Win32 message loop never stalls on DB/UI callbacks
    std::thread::Builder::new()
        .name("sparkclip-events".into())
        .spawn(move || {
            while let Ok(ev) = rx.recv() {
                on_event(ev);
            }
        })
        .expect("spawn event thread");

    let (ready_tx, ready_rx) = mpsc::channel::<isize>();

    std::thread::Builder::new()
        .name("sparkclip-win32".into())
        .spawn(move || unsafe {
            run_win32_loop(ready_tx);
        })
        .expect("spawn win32 thread");

    let hwnd = ready_rx.recv().unwrap_or(0);
    ServiceHandle { hwnd }
}

unsafe fn run_win32_loop(ready_tx: mpsc::Sender<isize>) {
    let hinst = GetModuleHandleW(None).unwrap_or_default();
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    RegisterClassW(&wc);

    let hwnd = CreateWindowExW(
        Default::default(),
        CLASS_NAME,
        w!("SparkClip"),
        Default::default(),
        0,
        0,
        0,
        0,
        None,
        None,
        Some(hinst.into()),
        None,
    )
    .unwrap_or_default();

    MSG_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    let _ = ready_tx.send(hwnd.0 as isize);

    if hwnd.0.is_null() {
        return;
    }

    WM_TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::SeqCst);
    let _ = AddClipboardFormatListener(hwnd);
    add_tray_icon(hwnd);

    let mut ll_hook: Option<HHOOK> = None;
    apply_hotkeys(hwnd, &mut ll_hook);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if msg.message == WM_APP_RELOAD_KEYS {
            apply_hotkeys(hwnd, &mut ll_hook);
            continue;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if let Some(h) = ll_hook.take() {
        let _ = UnhookWindowsHookEx(h);
    }
    let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID_MAIN);
    let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID_EMOJI);
    let _ = RemoveClipboardFormatListener(hwnd);
    remove_tray_icon(hwnd);
}

unsafe fn apply_hotkeys(hwnd: HWND, ll_hook: &mut Option<HHOOK>) {
    let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID_MAIN);
    let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID_EMOJI);
    HOOK_MAIN_KEY.store(0, Ordering::SeqCst);
    HOOK_EMOJI_KEY.store(0, Ordering::SeqCst);
    HOOK_MAIN_HELD.store(false, Ordering::SeqCst);
    HOOK_EMOJI_CUSTOM_HELD.store(false, Ordering::SeqCst);
    HOOK_WIN_DOT_HELD.store(false, Ordering::SeqCst);
    HOOK_WIN_SEMI_HELD.store(false, Ordering::SeqCst);

    let (main_s, emoji_s, replace_win_emoji) = CURRENT_KEYS
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| (String::new(), String::new(), false));

    HOOK_WIN_EMOJI.store(replace_win_emoji, Ordering::SeqCst);
    let mut needs_hook = replace_win_emoji;

    if let Some(hk) = ParsedHotkey::parse(&main_s) {
        if hk.win {
            HOOK_MAIN_KEY.store(hk.pack_u32(), Ordering::SeqCst);
            needs_hook = true;
        } else if RegisterHotKey(Some(hwnd), HOTKEY_ID_MAIN, hk.to_register_mods(), hk.vk).is_err()
        {
            emit(ServiceEvent::HotkeyRegisterFailed(main_s.clone()));
        }
    }

    if let Some(hk) = ParsedHotkey::parse(&emoji_s) {
        if hk.win {
            HOOK_EMOJI_KEY.store(hk.pack_u32(), Ordering::SeqCst);
            needs_hook = true;
        } else {
            let _ = RegisterHotKey(Some(hwnd), HOTKEY_ID_EMOJI, hk.to_register_mods(), hk.vk);
        }
    }

    if needs_hook && ll_hook.is_none() {
        if let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0) {
            *ll_hook = Some(h);
        }
    } else if !needs_hook
        && let Some(h) = ll_hook.take() {
            let _ = UnhookWindowsHookEx(h);
        }
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode;
        let msg = wparam.0 as u32;

        if msg == WM_KEYUP || msg == WM_SYSKEYUP {
            let main_bits = HOOK_MAIN_KEY.load(Ordering::Relaxed);
            if let Some(hk) = ParsedHotkey::unpack_u32(main_bits) && vk == hk.vk {
                HOOK_MAIN_HELD.store(false, Ordering::Relaxed);
            }
            let emoji_bits = HOOK_EMOJI_KEY.load(Ordering::Relaxed);
            if let Some(hk) = ParsedHotkey::unpack_u32(emoji_bits) && vk == hk.vk {
                HOOK_EMOJI_CUSTOM_HELD.store(false, Ordering::Relaxed);
            }
            if vk == 0xBE {
                HOOK_WIN_DOT_HELD.store(false, Ordering::Relaxed);
            } else if vk == 0xBA {
                HOOK_WIN_SEMI_HELD.store(false, Ordering::Relaxed);
            }
        } else if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let main_bits = HOOK_MAIN_KEY.load(Ordering::Relaxed);
            if let Some(hk) = ParsedHotkey::unpack_u32(main_bits)
                && vk == hk.vk
                && modifiers_match(hk)
            {
                if !HOOK_MAIN_HELD.swap(true, Ordering::Relaxed) {
                    suppress_win_start_menu();
                    let hwnd = HWND(MSG_HWND.load(Ordering::Relaxed) as *mut c_void);
                    let _ = PostMessageW(Some(hwnd), WM_APP_HOTKEY_MAIN, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }

            let emoji_bits = HOOK_EMOJI_KEY.load(Ordering::Relaxed);
            if let Some(hk) = ParsedHotkey::unpack_u32(emoji_bits)
                && vk == hk.vk
                && modifiers_match(hk)
            {
                if !HOOK_EMOJI_CUSTOM_HELD.swap(true, Ordering::Relaxed) {
                    suppress_win_start_menu();
                    let hwnd = HWND(MSG_HWND.load(Ordering::Relaxed) as *mut c_void);
                    let _ = PostMessageW(Some(hwnd), WM_APP_HOTKEY_EMOJI, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }

            if HOOK_WIN_EMOJI.load(Ordering::Relaxed)
                && is_win_emoji_vk(vk)
                && modifiers_match(ParsedHotkey {
                    ctrl: false,
                    alt: false,
                    shift: false,
                    win: true,
                    vk,
                })
            {
                let held = if vk == 0xBE {
                    &HOOK_WIN_DOT_HELD
                } else {
                    &HOOK_WIN_SEMI_HELD
                };
                if !held.swap(true, Ordering::Relaxed) {
                    suppress_win_start_menu();
                    let hwnd = HWND(MSG_HWND.load(Ordering::Relaxed) as *mut c_void);
                    let _ = PostMessageW(Some(hwnd), WM_APP_HOTKEY_EMOJI, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

fn is_win_emoji_vk(vk: u32) -> bool {
    // VK_OEM_PERIOD (Win+.) and VK_OEM_1 (Win+;) both open Windows 11 Emoji panel
    vk == 0xBE || vk == 0xBA
}

unsafe fn key_down(vk: VIRTUAL_KEY) -> bool {
    (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0
}

unsafe fn modifiers_match(hk: ParsedHotkey) -> bool {
    let win = key_down(VK_LWIN) || key_down(VK_RWIN);
    let ctrl = key_down(VK_CONTROL) || key_down(VK_LCONTROL) || key_down(VK_RCONTROL);
    let alt = key_down(VK_MENU) || key_down(VK_LMENU) || key_down(VK_RMENU);
    let shift = key_down(VK_SHIFT) || key_down(VK_LSHIFT) || key_down(VK_RSHIFT);
    win == hk.win && ctrl == hk.ctrl && alt == hk.alt && shift == hk.shift
}

unsafe fn suppress_win_start_menu() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_NONAME,
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_NONAME,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
}

unsafe fn make_tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let hinst = GetModuleHandleW(None).unwrap_or_default();
    // MAKEINTRESOURCEW(1): winresource embeds the app icon at ordinal 1 (must NOT use dangling::<u16>() which is 2!)
    let icon = LoadIconW(
        Some(hinst.into()),
        PCWSTR(std::ptr::without_provenance::<u16>(1)),
    )
    .or_else(|_| LoadIconW(None, IDI_APPLICATION))
    .unwrap_or_default();

    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: icon,
        ..Default::default()
    };

    let paused = TRAY_PAUSED.load(Ordering::Relaxed);
    let lang = Language::from_u8(TRAY_LANG.load(Ordering::Relaxed));
    let tip = match (lang, paused) {
        (Language::Uk, true) => "SparkClip — запис на паузі",
        (Language::Uk, false) => "SparkClip — менеджер буфера обміну",
        (Language::En, true) => "SparkClip — recording paused",
        (Language::En, false) => "SparkClip — clipboard manager",
        (Language::Zh, true) => "SparkClip — 已暂停记录",
        (Language::Zh, false) => "SparkClip — 剪贴板管理器",
    };
    let wide = to_wide(tip);
    let len = wide.len().min(nid.szTip.len());
    nid.szTip[..len].copy_from_slice(&wide[..len]);
    nid
}

unsafe fn add_tray_icon(hwnd: HWND) {
    let nid = make_tray_data(hwnd);
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn modify_tray_icon(hwnd: HWND) {
    let nid = make_tray_data(hwnd);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn show_tray_balloon(hwnd: HWND, title: &str, message: &str, is_error: bool) {
    let mut nid = make_tray_data(hwnd);
    nid.uFlags |= NIF_INFO;
    nid.dwInfoFlags = if is_error { NIIF_ERROR } else { NIIF_INFO };

    let wide_title = to_wide(title);
    let tlen = wide_title.len().min(nid.szInfoTitle.len());
    nid.szInfoTitle[..tlen].copy_from_slice(&wide_title[..tlen]);
    if tlen == nid.szInfoTitle.len() && !nid.szInfoTitle.is_empty() {
        nid.szInfoTitle[tlen - 1] = 0;
    }

    let wide_msg = to_wide(message);
    let mlen = wide_msg.len().min(nid.szInfo.len());
    nid.szInfo[..mlen].copy_from_slice(&wide_msg[..mlen]);
    if mlen == nid.szInfo.len() && !nid.szInfo.is_empty() {
        nid.szInfo[mlen - 1] = 0;
    }

    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let lang = Language::from_u8(TRAY_LANG.load(Ordering::Relaxed));
    let paused = TRAY_PAUSED.load(Ordering::Relaxed);

    let open_lbl = to_wide(match lang {
        Language::Uk => "Відкрити SparkClip",
        Language::En => "Open SparkClip",
        Language::Zh => "打开 SparkClip",
    });
    let pause_lbl = to_wide(match (lang, paused) {
        (Language::Uk, true) => "Відновити запис",
        (Language::Uk, false) => "Призупинити запис",
        (Language::En, true) => "Resume recording",
        (Language::En, false) => "Pause recording",
        (Language::Zh, true) => "恢复记录",
        (Language::Zh, false) => "暂停记录",
    });
    let clear_lbl = to_wide(match lang {
        Language::Uk => "Очистити незакріплене",
        Language::En => "Clear unpinned",
        Language::Zh => "清空未固定项",
    });
    let settings_lbl = to_wide(match lang {
        Language::Uk => "Налаштування",
        Language::En => "Settings",
        Language::Zh => "设置",
    });
    let quit_lbl = to_wide(match lang {
        Language::Uk => "Вийти",
        Language::En => "Quit",
        Language::Zh => "退出",
    });

    let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, PCWSTR(open_lbl.as_ptr()));
    let pause_cmd = if paused { MENU_RESUME } else { MENU_PAUSE };
    let _ = AppendMenuW(menu, MF_STRING, pause_cmd, PCWSTR(pause_lbl.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, MENU_CLEAR, PCWSTR(clear_lbl.as_ptr()));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, PCWSTR(settings_lbl.as_ptr()));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, PCWSTR(quit_lbl.as_ptr()));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        Some(0),
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
}

fn emit(ev: ServiceEvent) {
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.send(ev);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            if !TRAY_PAUSED.load(Ordering::SeqCst)
                && !crate::config::Config::is_safe_mode()
                && !crate::win32::clipboard::is_current_clipboard_blocked_by_boundary()
            {
                let epoch = CAPTURE_EPOCH.load(Ordering::SeqCst);
                let hgen = HISTORY_GEN.load(Ordering::SeqCst);
                let pgen = PRIVACY_GEN.load(Ordering::SeqCst);
                emit(ServiceEvent::ClipboardChanged(epoch, hgen, pgen));
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_ID_MAIN => emit(ServiceEvent::OpenClipboard),
                HOTKEY_ID_EMOJI => emit(ServiceEvent::OpenEmoji),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_HOTKEY_MAIN | WM_APP_WAKE => {
            emit(ServiceEvent::OpenClipboard);
            LRESULT(0)
        }
        WM_APP_HOTKEY_EMOJI => {
            emit(ServiceEvent::OpenEmoji);
            LRESULT(0)
        }
        WM_APP_UPDATE_TRAY => {
            modify_tray_icon(hwnd);
            LRESULT(0)
        }
        WM_APP_TRAY_BALLOON => {
            if let Some((title, message, is_error)) =
                PENDING_BALLOON.lock().ok().and_then(|mut g| g.take())
            {
                show_tray_balloon(hwnd, &title, &message, is_error);
            }
            LRESULT(0)
        }
        WM_APP_SHUTDOWN => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_APP_QUIT_APP => {
            emit(ServiceEvent::Quit);
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                emit(ServiceEvent::OpenClipboard);
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                MENU_OPEN => emit(ServiceEvent::OpenClipboard),
                MENU_PAUSE => {
                    // Explicit Pause (idempotent): never resumes if already paused (R4-05).
                    let next = set_recording_paused(true);
                    modify_tray_icon(hwnd);
                    emit(ServiceEvent::PausedChanged(next));
                }
                MENU_RESUME => {
                    if crate::config::Config::is_safe_mode() {
                        // Do not silently unpause capture in corrupted-config Safe Mode,
                        // and NEVER toggle-hide an already-open popup: always surface the
                        // Safe Mode warning banner & toast (R4-01).
                        emit(ServiceEvent::ShowSafeModeWarning);
                    } else {
                        let next = set_recording_paused(false);
                        modify_tray_icon(hwnd);
                        emit(ServiceEvent::PausedChanged(next));
                    }
                }
                MENU_CLEAR => emit(ServiceEvent::ClearUnpinned),
                MENU_SETTINGS => emit(ServiceEvent::OpenSettings),
                MENU_QUIT => emit(ServiceEvent::Quit),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            let tb = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
            if tb != 0 && msg == tb {
                add_tray_icon(hwnd);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotkeys_cleanly() {
        let win_v = ParsedHotkey::parse("Win+V").unwrap();
        assert!(win_v.win && !win_v.alt && win_v.vk == 'V' as u32);

        let alt_dot = ParsedHotkey::parse("Alt+Period").unwrap();
        assert!(alt_dot.alt && alt_dot.vk == 0xBE);

        let win_semi = ParsedHotkey::parse("Win+;").unwrap();
        assert!(win_semi.win && win_semi.vk == 0xBA);
        assert!(is_win_emoji_vk(0xBE));
        assert!(is_win_emoji_vk(0xBA));
        assert!(!is_win_emoji_vk('V' as u32));

        let cs_v = ParsedHotkey::parse("Ctrl+Shift+V").unwrap();
        assert!(cs_v.ctrl && cs_v.shift && cs_v.vk == 'V' as u32);

        let ctrl_grave = ParsedHotkey::parse("Ctrl+`").unwrap();
        assert!(
            ctrl_grave.ctrl
                && !ctrl_grave.alt
                && !ctrl_grave.shift
                && !ctrl_grave.win
                && ctrl_grave.vk == 0xC0
        );
        for alias in ["Ctrl+~", "Ctrl+Backquote", "Ctrl+Grave", "Ctrl+Tilde"] {
            assert_eq!(ParsedHotkey::parse(alias), Some(ctrl_grave));
        }

        assert!(ParsedHotkey::parse("V").is_none());
        assert!(ParsedHotkey::parse("`").is_none());
    }

    #[test]
    fn tray_icon_ordinal_is_strictly_one() {
        assert_eq!(std::ptr::without_provenance::<u16>(1) as usize, 1);
    }

    #[test]
    fn explicit_pause_is_idempotent_and_privacy_gen_advances() {
        set_recording_paused(false);
        let e0 = current_capture_epoch();
        set_recording_paused(true);
        let e1 = current_capture_epoch();
        assert!(e1 > e0);
        assert!(is_recording_paused());

        // Calling Pause again when already paused (e.g. tray paused while UI showed "Pause")
        // MUST stay paused and NOT accidentally toggle back to unpaused (R4-05).
        assert!(set_recording_paused(true));
        assert!(is_recording_paused());
        assert_eq!(current_capture_epoch(), e1);

        // Updating tray language must NEVER clobber TRAY_PAUSED (R3-06)
        let dummy_handle = ServiceHandle { hwnd: 0 };
        dummy_handle.update_tray_language(Language::En);
        assert!(is_recording_paused());
        dummy_handle.update_tray_language(Language::Uk);
        assert!(is_recording_paused());
        dummy_handle.update_tray_language(Language::Zh);
        assert!(is_recording_paused());

        // Privacy generation monotonically advances
        let p0 = current_privacy_gen();
        let p1 = bump_privacy_gen();
        assert!(p1 > p0);
        assert_eq!(current_privacy_gen(), p1);

        set_recording_paused(false);
        let e2 = current_capture_epoch();
        assert!(e2 > e1);
        assert!(!is_recording_paused());
    }
}
