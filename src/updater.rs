use crate::i18n::{self, Language};
use crate::win32::system::to_wide;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API_URL: &str = "https://api.github.com/repos/rostikowb/sparkclip/releases/latest";
const MAX_API_BYTES: usize = 512 * 1024;
const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub changelog: String,
    pub html_url: String,
    pub msi_url: Option<String>,
    pub msi_name: Option<String>,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub portable_url: Option<String>,
    pub portable_name: Option<String>,
    pub checksums_url: Option<String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    draft: Option<bool>,
    prerelease: Option<bool>,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

pub fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_semver(candidate), parse_semver(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

pub fn clean_changelog(raw: &str) -> String {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !lines.last().is_some_and(|l: &String| l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches('#')
            .trim_start()
            .replace("**", "")
            .replace('`', "");
        lines.push(cleaned);
    }
    lines.join("\n").trim().to_string()
}

pub fn parse_sha256sums(content: &str, filename: &str) -> Option<String> {
    let target = filename.trim().to_ascii_lowercase();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hex = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if hex.len() == 64 && name.to_ascii_lowercase() == target {
            return Some(hex.to_ascii_lowercase());
        }
    }
    None
}

pub fn is_installed_via_setup() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("unins000.exe").exists()))
        .unwrap_or(false)
}

pub fn fetch_latest_release() -> Result<Option<ReleaseInfo>, String> {
    let bytes = winhttp_get_bytes(RELEASES_API_URL, MAX_API_BYTES, true)?;
    let gh: GitHubRelease = serde_json::from_slice(&bytes).map_err(|e| format!("parse release: {e}"))?;
    if gh.draft.unwrap_or(false) || gh.prerelease.unwrap_or(false) {
        return Ok(None);
    }
    let version = gh.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    if !is_newer(&version, CURRENT_VERSION) {
        return Ok(None);
    }

    let mut msi_url = None;
    let mut msi_name = None;
    let mut installer_url = None;
    let mut installer_name = None;
    let mut portable_url = None;
    let mut portable_name = None;
    let mut checksums_url = None;

    for asset in gh.assets {
        let lower = asset.name.to_ascii_lowercase();
        if lower == "sha256sums.txt" {
            checksums_url = Some(asset.browser_download_url);
        } else if lower.starts_with("sparkclip-") && lower.ends_with(".msi") {
            msi_name = Some(asset.name);
            msi_url = Some(asset.browser_download_url);
        } else if lower.starts_with("sparkclip-setup-") && lower.ends_with(".exe") {
            installer_name = Some(asset.name);
            installer_url = Some(asset.browser_download_url);
        } else if lower == "sparkclip.exe" {
            portable_name = Some(asset.name);
            portable_url = Some(asset.browser_download_url);
        }
    }

    let changelog = gh
        .body
        .as_deref()
        .map(clean_changelog)
        .unwrap_or_default();

    Ok(Some(ReleaseInfo {
        version,
        tag: gh.tag_name,
        changelog,
        html_url: gh.html_url,
        msi_url,
        msi_name,
        installer_url,
        installer_name,
        portable_url,
        portable_name,
        checksums_url,
    }))
}

pub fn download_and_launch_update(info: &ReleaseInfo, lang: Language) -> Result<(), String> {
    let text = lang.text();
    let download = |url: &str, limit| {
        winhttp_get_bytes(url, limit, false)
            .map_err(|e| i18n::format(text.update_download_failed, &[("error", &e)]))
    };
    let save_error = |e: std::io::Error| i18n::format(text.update_save_failed, &[("error", &e)]);
    let launch_error = |e: std::io::Error| i18n::format(text.update_launch_failed, &[("error", &e)]);
    let use_msi = crate::win32::system::is_installed_via_msi() && info.msi_url.is_some();
    let use_installer = !use_msi && is_installed_via_setup() && info.installer_url.is_some();

    let (asset_url, asset_name) = if use_msi {
        (
            info.msi_url.as_deref().ok_or(text.update_missing_package)?,
            info.msi_name.as_deref().ok_or(text.update_missing_package)?,
        )
    } else if use_installer {
        (
            info.installer_url.as_deref().ok_or(text.update_missing_package)?,
            info.installer_name.as_deref().ok_or(text.update_missing_package)?,
        )
    } else {
        (
            info.portable_url.as_deref().ok_or(text.update_missing_package)?,
            info.portable_name.as_deref().unwrap_or("sparkclip.exe"),
        )
    };

    let sums_url = info
        .checksums_url
        .as_deref()
        .ok_or(text.update_missing_manifest)?;

    let sums_bytes = download(sums_url, MAX_API_BYTES)?;
    let sums_str = String::from_utf8_lossy(&sums_bytes);
    let expected_sha = parse_sha256sums(&sums_str, asset_name)
        .ok_or_else(|| i18n::format(text.update_missing_checksum, &[("file", &asset_name)]))?;

    let binary_bytes = download(asset_url, MAX_ASSET_BYTES)?;
    let actual_sha = format!("{:x}", Sha256::digest(&binary_bytes));
    if actual_sha != expected_sha {
        return Err(text.update_hash_mismatch.into());
    }

    let tmp_dir = std::env::temp_dir();
    let downloaded_path = tmp_dir.join(format!("sparkclip-update-{}-{asset_name}", info.tag));
    {
        let mut f = fs::File::create(&downloaded_path).map_err(save_error)?;
        f.write_all(&binary_bytes).map_err(save_error)?;
    }

    if use_msi {
        Command::new("msiexec.exe")
            .args([
                "/i",
                &downloaded_path.to_string_lossy(),
                "/passive",
                "/norestart",
            ])
            .spawn()
            .map_err(launch_error)?;
    } else if use_installer {
        Command::new(&downloaded_path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
            .spawn()
            .map_err(launch_error)?;
    } else {
        let current_exe = std::env::current_exe().map_err(launch_error)?;
        let helper_exe = tmp_dir.join("sparkclip-updater.exe");
        fs::copy(&current_exe, &helper_exe).map_err(save_error)?;
        let pid = std::process::id().to_string();
        Command::new(&helper_exe)
            .args([
                "--apply-update",
                &current_exe.to_string_lossy(),
                &downloaded_path.to_string_lossy(),
                &pid,
            ])
            .spawn()
            .map_err(launch_error)?;
    }

    Ok(())
}

/// Runs in the temporary helper process when launched with `--apply-update <target> <source> <pid>`.
pub fn handle_cli_apply_update() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) != Some("--apply-update") {
        return None;
    }
    if args.len() < 5 {
        return Some(1);
    }
    let target = Path::new(&args[2]);
    let source = Path::new(&args[3]);
    let pid: u32 = args[4].parse().unwrap_or(0);

    if pid != 0 {
        unsafe {
            if let Ok(proc) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let _ = WaitForSingleObject(proc, 10_000);
                let _ = CloseHandle(proc);
            }
        }
    } else {
        std::thread::sleep(std::time::Duration::from_millis(800));
    }

    let backup = PathBuf::from(format!("{}.bak", target.display()));
    let _ = fs::remove_file(&backup);

    // Retry briefly in case antivirus holds the newly closed exe
    let mut swapped = false;
    for _ in 0..10 {
        if fs::rename(target, &backup).is_ok() {
            if fs::copy(source, target).is_ok() {
                swapped = true;
                break;
            } else {
                let _ = fs::rename(&backup, target);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }

    if !swapped {
        return Some(1);
    }
    let _ = fs::remove_file(source);
    match Command::new(target).arg("--minimized").spawn() {
        Ok(_) => {
            let _ = fs::remove_file(&backup);
            Some(0)
        }
        Err(_) => {
            // Roll back to previous working executable if the new binary fails to start
            let _ = fs::remove_file(target);
            if fs::rename(&backup, target).is_ok() {
                let _ = Command::new(target).arg("--minimized").spawn();
            }
            Some(1)
        }
    }
}

fn winhttp_get_bytes(url: &str, max_bytes: usize, is_api: bool) -> Result<Vec<u8>, String> {
    let wide_url = to_wide(url);
    let mut host_buf = [0u16; 256];
    let mut path_buf = [0u16; 2048];
    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };

    unsafe {
        WinHttpCrackUrl(&wide_url[..wide_url.len() - 1], 0, &mut comps)
            .map_err(|e| format!("crack url: {e}"))?;

        let host = String::from_utf16_lossy(&host_buf[..comps.dwHostNameLength as usize]);
        let path = String::from_utf16_lossy(&path_buf[..comps.dwUrlPathLength as usize]);
        let wide_host = to_wide(&host);
        let wide_path = to_wide(&path);

        let ua = to_wide(&format!("SparkClip/{CURRENT_VERSION}"));
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".into());
        }

        let port = if comps.nPort != 0 { comps.nPort } else { 443 };
        let conn = WinHttpConnect(session, PCWSTR(wide_host.as_ptr()), port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".into());
        }

        let flags = if port == 443 {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = WinHttpOpenRequest(
            conn,
            w!("GET"),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".into());
        }

        let headers = if is_api {
            to_wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n")
        } else {
            to_wide("Accept: */*\r\n")
        };

        let sent = WinHttpSendRequest(
            req,
            Some(&headers[..headers.len() - 1]),
            None,
            0,
            0,
            0,
        )
        .is_ok();

        if !sent || WinHttpReceiveResponse(req, std::ptr::null_mut()).is_err() {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("HTTP request failed (offline or blocked)".into());
        }

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status_code >= 400 {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err(format!("HTTP {status_code}"));
        }

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                break;
            }
            if out.len() + avail as usize > max_bytes {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(conn);
                let _ = WinHttpCloseHandle(session);
                return Err("Response exceeded maximum allowed size".into());
            }
            let chunk_len = (avail as usize).min(65536);
            let mut buf = vec![0u8; chunk_len];
            let mut read: u32 = 0;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, chunk_len as u32, &mut read).is_err()
                || read == 0
            {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
        }

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn parses_sha256_manifest() {
        let manifest = "\
a53818bbb4cb1f05cbc9328c37fef4257a1cbaa903abc221c4ec37a31ca29311  SparkClip-v0.2.0-x64.msi
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  SparkClip-Setup-v0.2.0.exe
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  sparkclip.exe
";
        assert_eq!(
            parse_sha256sums(manifest, "SparkClip-v0.2.0-x64.msi").as_deref(),
            Some("a53818bbb4cb1f05cbc9328c37fef4257a1cbaa903abc221c4ec37a31ca29311")
        );
        assert_eq!(
            parse_sha256sums(manifest, "SparkClip-Setup-v0.2.0.exe").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_sha256sums(manifest, "SPARKCLIP.EXE").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert!(parse_sha256sums(manifest, "missing.zip").is_none());
    }

    #[test]
    fn cleans_markdown_changelog() {
        let raw = "### Highlights\n- **Added** `Win+V` OCR\n\n- Fixed bug";
        assert_eq!(clean_changelog(raw), "Highlights\n- Added Win+V OCR\n\n- Fixed bug");
    }
}
