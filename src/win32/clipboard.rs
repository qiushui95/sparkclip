use crate::win32::privacy::{
    clipboard_source_app_info, is_app_excluded, is_open_clipboard_sensitive,
};
use crate::win32::service::service_hwnd;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};

/// Tracks SparkClip's own clipboard writes precisely via Windows clipboard sequence number
/// (never suppresses the first user copy after startup or subsequent external copies).
static SELF_WRITE_ACTIVE: AtomicBool = AtomicBool::new(false);
static HAS_SELF_SEQ: AtomicBool = AtomicBool::new(false);
static LAST_SELF_SEQ: AtomicU32 = AtomicU32::new(0);

fn should_suppress_sequence(active: bool, has_seq: bool, last_seq: u32, current_seq: u32) -> bool {
    active || (has_seq && current_seq == last_seq)
}

pub fn is_self_capture_suppressed() -> bool {
    let cur = unsafe { GetClipboardSequenceNumber() };
    should_suppress_sequence(
        SELF_WRITE_ACTIVE.load(Ordering::SeqCst),
        HAS_SELF_SEQ.load(Ordering::SeqCst),
        LAST_SELF_SEQ.load(Ordering::SeqCst),
        cur,
    )
}

struct SelfWriteGuard {
    committed: bool,
}

pub fn current_clipboard_seq() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

impl SelfWriteGuard {
    fn begin() -> Self {
        SELF_WRITE_ACTIVE.store(true, Ordering::SeqCst);
        Self { committed: false }
    }

    /// Finalizes a completed clipboard write AFTER `CloseClipboard()` so any Windows
    /// synthesized formats (e.g. `CF_TEXT` / `CF_OEMTEXT` added during `CloseClipboard`)
    /// are reflected in the final sequence number, while verifying via `GetClipboardOwner()`
    /// that no external process replaced our clipboard entry in between.
    fn commit_after_close(mut self, owner: Option<HWND>, pre_close_seq: u32) -> Option<u32> {
        let post_seq = unsafe { GetClipboardSequenceNumber() };
        let still_ours = match owner {
            Some(our_hwnd) => unsafe { GetClipboardOwner().ok() == Some(our_hwnd) },
            None => post_seq.wrapping_sub(pre_close_seq) <= 3,
        };
        if still_ours {
            LAST_SELF_SEQ.store(post_seq, Ordering::SeqCst);
            HAS_SELF_SEQ.store(true, Ordering::SeqCst);
            self.committed = true;
            SELF_WRITE_ACTIVE.store(false, Ordering::SeqCst);
            Some(post_seq)
        } else {
            SELF_WRITE_ACTIVE.store(false, Ordering::SeqCst);
            None
        }
    }

    fn cancel(self) {
        SELF_WRITE_ACTIVE.store(false, Ordering::SeqCst);
    }
}

impl Drop for SelfWriteGuard {
    fn drop(&mut self) {
        SELF_WRITE_ACTIVE.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone)]
pub enum ClipboardPayload {
    Text { text: String, source_app: String },
    Dib { bytes: Vec<u8>, source_app: String },
    Files { paths: Vec<String>, source_app: String },
}

fn open_clipboard_with_retry(owner: Option<HWND>) -> bool {
    for _ in 0..8 {
        unsafe {
            if OpenClipboard(owner).is_ok() {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    false
}

pub fn read_clipboard(ignore_passwords: bool, excluded_apps: &[String]) -> Option<ClipboardPayload> {
    if is_self_capture_suppressed() {
        return None;
    }

    if !open_clipboard_with_retry(service_hwnd()) {
        return None;
    }

    // Re-check suppression and inspect clipboard owner WHILE holding the clipboard lock
    // so owner + privacy markers + payload all belong to the exact same clipboard snapshot.
    let result = unsafe {
        if is_self_capture_suppressed() {
            None
        } else {
            let (exe, friendly_app) = clipboard_source_app_info();
            if exe.eq_ignore_ascii_case("sparkclip.exe")
                || is_app_excluded(&exe, excluded_apps)
                || (ignore_passwords && is_open_clipboard_sensitive())
            {
                None
            } else if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
                read_hdrop().map(|paths| ClipboardPayload::Files {
                    paths,
                    source_app: friendly_app.clone(),
                })
            } else if IsClipboardFormatAvailable(CF_DIBV5.0 as u32).is_ok() {
                read_global_bytes(CF_DIBV5.0 as u32).map(|bytes| ClipboardPayload::Dib {
                    bytes,
                    source_app: friendly_app.clone(),
                })
            } else if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
                read_global_bytes(CF_DIB.0 as u32).map(|bytes| ClipboardPayload::Dib {
                    bytes,
                    source_app: friendly_app.clone(),
                })
            } else if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
                read_unicode_text().and_then(|text| {
                    if text.trim().is_empty() {
                        None
                    } else {
                        Some(ClipboardPayload::Text {
                            text,
                            source_app: friendly_app,
                        })
                    }
                })
            } else {
                None
            }
        }
    };

    unsafe {
        let _ = CloseClipboard();
    }
    result
}

pub fn read_text_simple() -> Option<String> {
    if !open_clipboard_with_retry(None) {
        return None;
    }
    let out = unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            read_unicode_text()
        } else {
            None
        }
    };
    unsafe {
        let _ = CloseClipboard();
    }
    out
}

const MAX_CLIPBOARD_DIB_BYTES: usize = 64 * 1024 * 1024;

unsafe fn read_global_bytes(format: u32) -> Option<Vec<u8>> {
    let handle = GetClipboardData(format).ok()?;
    let hmem = HGLOBAL(handle.0);
    let size = GlobalSize(hmem);
    if size == 0 || size > MAX_CLIPBOARD_DIB_BYTES {
        return None;
    }
    let ptr = GlobalLock(hmem) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let slice = std::slice::from_raw_parts(ptr, size);
    let bytes = slice.to_vec();
    let _ = GlobalUnlock(hmem);
    Some(bytes)
}

unsafe fn read_unicode_text() -> Option<String> {
    let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
    let hmem = HGLOBAL(handle.0);
    let size = GlobalSize(hmem);
    if size < 2 {
        return None;
    }
    let ptr = GlobalLock(hmem) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let max_u16 = size / 2;
    let slice = std::slice::from_raw_parts(ptr, max_u16);
    let len = slice.iter().position(|&c| c == 0).unwrap_or(max_u16);
    let text = String::from_utf16_lossy(&slice[..len]);
    let _ = GlobalUnlock(hmem);
    Some(text)
}

unsafe fn read_hdrop() -> Option<Vec<String>> {
    let handle = GetClipboardData(CF_HDROP.0 as u32).ok()?;
    let hdrop = HDROP(handle.0);
    let count = DragQueryFileW(hdrop, u32::MAX, None);
    if count == 0 {
        return None;
    }
    let mut paths = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let len = DragQueryFileW(hdrop, idx, None);
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        DragQueryFileW(hdrop, idx, Some(&mut buf));
        paths.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    if paths.is_empty() {
        None
    } else {
        Some(paths)
    }
}

pub fn write_text(text: &str) -> Option<u32> {
    let owner = service_hwnd();
    if !open_clipboard_with_retry(owner) {
        return None;
    }
    let guard = SelfWriteGuard::begin();
    let pre_seq = unsafe {
        if EmptyClipboard().is_err() {
            None
        } else {
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let byte_len = wide.len() * std::mem::size_of::<u16>();
            match GlobalAlloc(GMEM_MOVEABLE, byte_len) {
                Ok(hmem) => {
                    let ptr = GlobalLock(hmem) as *mut u16;
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                        let _ = GlobalUnlock(hmem);
                        if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hmem.0))).is_ok() {
                            Some(GetClipboardSequenceNumber())
                        } else {
                            let _ = GlobalFree(Some(hmem));
                            None
                        }
                    } else {
                        let _ = GlobalFree(Some(hmem));
                        None
                    }
                }
                Err(_) => None,
            }
        }
    };
    unsafe {
        let _ = CloseClipboard();
    }
    match pre_seq {
        Some(seq) => guard.commit_after_close(owner, seq),
        None => {
            guard.cancel();
            None
        }
    }
}

pub fn write_dib(dib: &[u8]) -> Option<u32> {
    write_dib_inner(dib, None)
}

/// Writes a DIB image ONLY if the clipboard sequence number still matches `expected_seq`
/// (prevents a slow async PNG decode from overwriting newer user copies).
pub fn write_dib_if_seq_unchanged(dib: &[u8], expected_seq: u32) -> Option<u32> {
    write_dib_inner(dib, Some(expected_seq))
}

fn write_dib_inner(dib: &[u8], expected_seq: Option<u32>) -> Option<u32> {
    let owner = service_hwnd();
    if !open_clipboard_with_retry(owner) {
        return None;
    }
    if let Some(exp) = expected_seq
        && unsafe { GetClipboardSequenceNumber() } != exp
    {
        unsafe {
            let _ = CloseClipboard();
        }
        return None;
    }
    let guard = SelfWriteGuard::begin();
    let pre_seq = unsafe {
        if EmptyClipboard().is_err() {
            None
        } else {
            match GlobalAlloc(GMEM_MOVEABLE, dib.len()) {
                Ok(hmem) => {
                    let ptr = GlobalLock(hmem) as *mut u8;
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr, dib.len());
                        let _ = GlobalUnlock(hmem);
                        if SetClipboardData(CF_DIB.0 as u32, Some(HANDLE(hmem.0))).is_ok() {
                            Some(GetClipboardSequenceNumber())
                        } else {
                            let _ = GlobalFree(Some(hmem));
                            None
                        }
                    } else {
                        let _ = GlobalFree(Some(hmem));
                        None
                    }
                }
                Err(_) => None,
            }
        }
    };
    unsafe {
        let _ = CloseClipboard();
    }
    match pre_seq {
        Some(seq) => guard.commit_after_close(owner, seq),
        None => {
            guard.cancel();
            None
        }
    }
}

pub fn write_files(paths: &[String]) -> Option<u32> {
    if paths.is_empty() {
        return None;
    }
    let owner = service_hwnd();
    if !open_clipboard_with_retry(owner) {
        return None;
    }
    let guard = SelfWriteGuard::begin();
    let pre_seq = unsafe {
        if EmptyClipboard().is_err() {
            None
        } else {
            let mut wide_list: Vec<u16> = Vec::new();
            for p in paths {
                wide_list.extend(p.encode_utf16());
                wide_list.push(0);
            }
            wide_list.push(0); // double-null terminator

            let header_size = std::mem::size_of::<DROPFILES>();
            let total_bytes = header_size + wide_list.len() * std::mem::size_of::<u16>();

            match GlobalAlloc(GMEM_MOVEABLE, total_bytes) {
                Ok(hmem) => {
                    let ptr = GlobalLock(hmem) as *mut u8;
                    if !ptr.is_null() {
                        let drop = DROPFILES {
                            pFiles: header_size as u32,
                            fWide: windows::core::BOOL(1),
                            ..Default::default()
                        };
                        std::ptr::copy_nonoverlapping(
                            &drop as *const DROPFILES as *const u8,
                            ptr,
                            header_size,
                        );
                        std::ptr::copy_nonoverlapping(
                            wide_list.as_ptr() as *const u8,
                            ptr.add(header_size) as *mut c_void as *mut u8,
                            wide_list.len() * std::mem::size_of::<u16>(),
                        );
                        let _ = GlobalUnlock(hmem);
                        if SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(hmem.0))).is_ok() {
                            Some(GetClipboardSequenceNumber())
                        } else {
                            let _ = GlobalFree(Some(hmem));
                            None
                        }
                    } else {
                        let _ = GlobalFree(Some(hmem));
                        None
                    }
                }
                Err(_) => None,
            }
        }
    };
    unsafe {
        let _ = CloseClipboard();
    }
    match pre_seq {
        Some(seq) => guard.commit_after_close(owner, seq),
        None => {
            guard.cancel();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_suppression_never_drops_first_copy_or_external_copies() {
        // Fresh startup: no self-write yet, even if sequence is 0
        assert!(!should_suppress_sequence(false, false, 0, 0));
        // Mid-write: suppressed
        assert!(should_suppress_sequence(true, false, 0, 12));
        // Exact self-write sequence: suppressed
        assert!(should_suppress_sequence(false, true, 42, 42));
        // Immediately following external copy (seq incremented): NOT suppressed
        assert!(!should_suppress_sequence(false, true, 42, 43));
    }
}
