use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, MessageBoxW, SystemParametersInfoW, MB_ICONERROR, MB_OK,
    SPI_GETCLIENTAREAANIMATION, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ELEVATED_TASK_NAME: &str = "SparkClipElevated";

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn read_system_dark_mode() -> bool {
    let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = w!("AppsUseLightTheme");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut hkey).is_ok() {
            let mut data: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut reg_type = REG_DWORD;
            let ok = RegQueryValueExW(
                hkey,
                value,
                None,
                Some(&mut reg_type),
                Some(&mut data as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                return data == 0;
            }
        }
    }
    true
}

/// Reads Windows DWM AccentColor (ABGR DWORD) and returns contrast-adjusted RGB for the current theme.
pub fn read_system_accent(dark: bool) -> Option<(u8, u8, u8)> {
    let subkey = w!("Software\\Microsoft\\Windows\\DWM");
    let value = w!("AccentColor");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut hkey).is_ok() {
            let mut abgr: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut reg_type = REG_DWORD;
            let ok = RegQueryValueExW(
                hkey,
                value,
                None,
                Some(&mut reg_type),
                Some(&mut abgr as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                let r = (abgr & 0xFF) as f32;
                let g = ((abgr >> 8) & 0xFF) as f32;
                let b = ((abgr >> 16) & 0xFF) as f32;
                return Some(ensure_contrast((r, g, b), dark));
            }
        }
    }
    None
}

/// Keeps Windows accent readable on dark (#20232b) or light (#f6f8fc) surfaces.
fn ensure_contrast((r, g, b): (f32, f32, f32), dark: bool) -> (u8, u8, u8) {
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if dark {
        // Lift dark accents so they pop on #20232b (>= 4.5:1)
        if lum < 155.0 {
            let mix = ((175.0 - lum) / 175.0).clamp(0.25, 0.65);
            return (
                (r + (255.0 - r) * mix).round() as u8,
                (g + (255.0 - g) * mix).round() as u8,
                (b + (255.0 - b) * mix).round() as u8,
            );
        }
    } else {
        // Darken bright accents so they stay readable on #f6f8fc
        if lum > 130.0 {
            let factor = (105.0 / lum.max(1.0)).clamp(0.35, 0.78);
            return (
                (r * factor).round() as u8,
                (g * factor).round() as u8,
                (b * factor).round() as u8,
            );
        }
    }
    (r.round() as u8, g.round() as u8, b.round() as u8)
}

pub fn read_reduce_motion() -> bool {
    unsafe {
        let mut enabled = BOOL(1);
        if SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut BOOL as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return !enabled.as_bool();
        }
    }
    false
}

pub fn is_registry_autostart_enabled() -> bool {
    let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("SparkClip");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut hkey).is_ok() {
            let mut size: u32 = 0;
            let mut reg_type = REG_SZ;
            let ok = RegQueryValueExW(
                hkey,
                name,
                None,
                Some(&mut reg_type),
                None,
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            return ok && size > 2;
        }
    }
    false
}

pub fn is_autostart_enabled() -> bool {
    is_registry_autostart_enabled()
}

fn normalize_dir_for_compare(p: &str) -> String {
    p.trim().trim_end_matches(['\\', '/']).to_ascii_lowercase()
}

fn is_msi_dir_match(cur_dir: &str, install_dir: Option<&str>, default_msi_dir: Option<&str>) -> bool {
    let cur = normalize_dir_for_compare(cur_dir);
    if let Some(dir) = install_dir {
        return cur == normalize_dir_for_compare(dir);
    }
    // Backwards compatibility with v0.1.3 MSI (before InstallDir was written):
    // only treat the default per-user MSI directory as MSI, never an arbitrary portable folder.
    if let Some(def) = default_msi_dir {
        return cur == normalize_dir_for_compare(def);
    }
    false
}

pub fn is_installed_via_msi() -> bool {
    let subkey = w!("Software\\SparkClip\\Install");
    let installed = read_reg_dword(HKEY_CURRENT_USER, subkey, w!("MsiInstalled")) == Some(1);
    if !installed {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(cur_dir) = exe.parent() else {
        return false;
    };
    if cur_dir.join("unins000.exe").is_file() {
        return false;
    }
    let install_dir = read_reg_sz(HKEY_CURRENT_USER, subkey, w!("InstallDir"));
    let default_dir = std::env::var_os("LOCALAPPDATA")
        .map(|base| Path::new(&base).join("Programs").join("SparkClip").to_string_lossy().to_string());
    is_msi_dir_match(
        &cur_dir.to_string_lossy(),
        install_dir.as_deref(),
        default_dir.as_deref(),
    )
}

fn read_reg_sz(root: HKEY, subkey: PCWSTR, name: PCWSTR) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, subkey, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut size: u32 = 0;
        let mut reg_type = REG_SZ;
        let ok = RegQueryValueExW(hkey, name, None, Some(&mut reg_type), None, Some(&mut size)).is_ok();
        if !ok || reg_type != REG_SZ || size < 2 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        let ok2 = RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok2 {
            return None;
        }
        while buf.last() == Some(&0) {
            buf.pop();
        }
        let s = String::from_utf16_lossy(&buf).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

fn read_reg_dword(root: HKEY, subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, subkey, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut reg_type = REG_DWORD;
        let ok = RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut reg_type),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok && reg_type == REG_DWORD {
            Some(data)
        } else {
            None
        }
    }
}

/// Reads a human-readable Windows version string (e.g. `Windows 11 24H2 (Build 26100.3476)`).
pub fn read_windows_version_string() -> String {
    let subkey = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let build_str = read_reg_sz(HKEY_LOCAL_MACHINE, subkey, w!("CurrentBuildNumber"));
    let display_ver = read_reg_sz(HKEY_LOCAL_MACHINE, subkey, w!("DisplayVersion"));
    let ubr = read_reg_dword(HKEY_LOCAL_MACHINE, subkey, w!("UBR"));

    let Some(build) = build_str else {
        return "Windows x64".to_string();
    };
    let build_num: u32 = build.parse().unwrap_or(0);
    let os_name = if build_num >= 22000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let full_build = match ubr {
        Some(u) => format!("{build}.{u}"),
        None => build,
    };
    match display_ver {
        Some(dv) => format!("{os_name} {dv} (Build {full_build})"),
        None => format!("{os_name} (Build {full_build})"),
    }
}

/// Returns true if the process owning `hwnd_raw` runs elevated (or denies token inspection under UIPI).
pub fn is_window_elevated(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        let mut token = HANDLE::default();
        if OpenProcessToken(proc, TOKEN_QUERY, &mut token).is_err() {
            let _ = CloseHandle(proc);
            return true;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        let _ = CloseHandle(proc);
        ok && elev.TokenIsElevated != 0
    }
}

pub fn is_running_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

pub fn is_elevated_task_enabled() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", ELEVATED_TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn build_elevated_task_xml(exe_path: &str, user_id: &str) -> String {
    let exe_esc = escape_xml(exe_path);
    let user_esc = escape_xml(user_id);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <Triggers>\r\n\
    <LogonTrigger>\r\n\
      <Enabled>true</Enabled>\r\n\
      <UserId>{user_esc}</UserId>\r\n\
    </LogonTrigger>\r\n\
  </Triggers>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
      <UserId>{user_esc}</UserId>\r\n\
      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>HighestAvailable</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>false</AllowHardTerminate>\r\n\
    <StartWhenAvailable>true</StartWhenAvailable>\r\n\
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n\
    <IdleSettings>\r\n\
      <StopOnIdleEnd>false</StopOnIdleEnd>\r\n\
      <RestartOnIdle>false</RestartOnIdle>\r\n\
    </IdleSettings>\r\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n\
    <Enabled>true</Enabled>\r\n\
    <Hidden>false</Hidden>\r\n\
    <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n\
    <WakeToRun>false</WakeToRun>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Priority>7</Priority>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{exe_esc}</Command>\r\n\
      <Arguments>--minimized</Arguments>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n"
    )
}

fn current_user_id() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    if domain.is_empty() {
        user
    } else if user.is_empty() {
        domain
    } else {
        format!("{domain}\\{user}")
    }
}

pub fn install_elevated_task(exe: &Path) -> Result<(), String> {
    let exe_str = exe.to_string_lossy().to_string();
    let user_id = current_user_id();
    if user_id.is_empty() {
        return Err("Unable to determine current Windows user".into());
    }
    let xml = build_elevated_task_xml(&exe_str, &user_id);
    let mut utf16_bytes = Vec::with_capacity(2 + xml.len() * 2);
    utf16_bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }

    let tmp_path = std::env::temp_dir().join(format!("sparkclip_task_{}.xml", std::process::id()));
    std::fs::write(&tmp_path, &utf16_bytes).map_err(|e| e.to_string())?;

    let tmp_arg = tmp_path.to_string_lossy().to_string();
    let output = Command::new("schtasks.exe")
        .args(["/Create", "/TN", ELEVATED_TASK_NAME, "/XML", &tmp_arg, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let _ = std::fs::remove_file(&tmp_path);

    let out = output.map_err(|e| e.to_string())?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        return Err(format!("schtasks /Create failed: {stdout} {stderr}").trim().to_string());
    }

    // Avoid double-launching via HKCU Run + Scheduled Task
    let _ = set_autostart(false);
    Ok(())
}

pub fn remove_elevated_task() -> Result<(), String> {
    let out = Command::new("schtasks.exe")
        .args(["/Delete", "/TN", ELEVATED_TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    // Check if it was already absent
    if !is_elevated_task_enabled() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    Err(format!("schtasks /Delete failed: {}", stderr.trim()))
}

pub fn launch_elevated_self(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let wide_exe = to_wide(&exe.to_string_lossy());
    let wide_args = to_wide(args);
    let hinst = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(wide_exe.as_ptr()),
            PCWSTR(wide_args.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    (hinst.0 as isize) > 32
}

pub fn set_autostart(enabled: bool) -> bool {
    let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("SparkClip");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_WRITE, &mut hkey).is_err() {
            return false;
        }
        let ok = if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --minimized", exe.display());
                let wide = to_wide(&cmd);
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                RegSetValueExW(hkey, name, Some(0), REG_SZ, Some(bytes)).is_ok()
            } else {
                false
            }
        } else {
            let _ = RegDeleteValueW(hkey, name);
            true
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn is_windows_clipboard_history_disabled() -> bool {
    let subkey = w!("Software\\Microsoft\\Clipboard");
    let value = w!("EnableClipboardHistory");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut hkey).is_ok() {
            let mut data: u32 = 1;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut reg_type = REG_DWORD;
            let ok = RegQueryValueExW(
                hkey,
                value,
                None,
                Some(&mut reg_type),
                Some(&mut data as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                return data == 0;
            }
        }
    }
    false
}

pub fn set_windows_clipboard_history_disabled(disable: bool) -> bool {
    let subkey = w!("Software\\Microsoft\\Clipboard");
    let value = w!("EnableClipboardHistory");
    unsafe {
        let mut hkey = HKEY::default();
        let created = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if created.is_err() {
            return false;
        }
        let val: u32 = if disable { 0 } else { 1 };
        let bytes = std::slice::from_raw_parts(
            &val as *const u32 as *const u8,
            std::mem::size_of::<u32>(),
        );
        let ok = RegSetValueExW(hkey, value, Some(0), REG_DWORD, Some(bytes)).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn show_fatal_error_dialog(title: &str, message: &str) {
    let wide_title = to_wide(title);
    let wide_msg = to_wide(message);
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(wide_msg.as_ptr()),
            PCWSTR(wide_title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn open_shell_path(path: &str) {
    let wide_path = to_wide(path);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn open_in_explorer(dir: &str, first_file: Option<&str>) {
    if let Some(file) = first_file {
        let full = format!("{dir}\\{file}");
        let args = to_wide(&format!("/select,\"{full}\""));
        unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("explorer.exe"),
                PCWSTR(args.as_ptr()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    } else {
        open_shell_path(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_battery_safe_elevated_task_xml() {
        let xml = build_elevated_task_xml(
            r"C:\Program Files\Spark & Clip\sparkclip.exe",
            r"PC\Test<User>",
        );
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<Arguments>--minimized</Arguments>"));
        assert!(xml.contains("Spark &amp; Clip\\sparkclip.exe"));
        assert!(xml.contains("PC\\Test&lt;User&gt;"));
    }

    #[test]
    fn normalizes_install_dir_paths_for_msi_match() {
        assert_eq!(
            normalize_dir_for_compare(r"C:\Users\Test\AppData\Local\Programs\SparkClip\"),
            normalize_dir_for_compare(r"c:\users\test\appdata\local\programs\sparkclip")
        );
        // Explicit InstallDir matches exact folder and rejects portable Downloads folder
        assert!(is_msi_dir_match(
            r"D:\Apps\SparkClip",
            Some(r"D:\Apps\SparkClip\"),
            Some(r"C:\Users\Test\AppData\Local\Programs\SparkClip")
        ));
        assert!(!is_msi_dir_match(
            r"C:\Users\Test\Downloads\sparkclip",
            Some(r"D:\Apps\SparkClip\"),
            Some(r"C:\Users\Test\AppData\Local\Programs\SparkClip")
        ));
        // v0.1.3 fallback (InstallDir absent): matches default MSI folder, rejects portable folder
        assert!(is_msi_dir_match(
            r"C:\Users\Test\AppData\Local\Programs\SparkClip",
            None,
            Some(r"C:\Users\Test\AppData\Local\Programs\SparkClip")
        ));
        assert!(!is_msi_dir_match(
            r"C:\Users\Test\Downloads\sparkclip",
            None,
            Some(r"C:\Users\Test\AppData\Local\Programs\SparkClip")
        ));
    }
}
