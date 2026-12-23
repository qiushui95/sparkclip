use crate::config::Config;
use crate::updater::CURRENT_VERSION;
use crate::win32::system::{
    is_installed_via_msi, is_running_elevated, read_windows_version_string,
};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const CRASH_HEADER: &str = "--- SparkClip Crash ---";
const MAX_CRASH_LOG_BYTES: usize = 32 * 1024;
const MAX_URL_LOG_CHARS: usize = 700;
const NEW_ISSUE_BASE: &str = "https://github.com/rostikowb/sparkclip/issues/new";

/// Detects how SparkClip is currently installed (matches GitHub Issue Form dropdown values).
pub fn install_mode_label() -> &'static str {
    if is_installed_via_msi() {
        return "MSI installer";
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && dir.join("unins000.exe").is_file()
    {
        return "Inno Setup (.exe)";
    }
    "Portable (.zip / .exe)"
}

/// Installs a privacy-safe local panic hook that records ONLY structured technical metadata
/// (UTC time, version, Windows build, install mode, elevated flag, thread name, and source file:line).
/// Raw panic payloads are intentionally omitted so user text (e.g. from string-slice errors) can never
/// end up in `crash.log` or a prefilled issue URL. Never sends anything over the network.
pub fn install_panic_hook() {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());

        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();

        let entry = format_crash_entry(
            now_unix_secs(),
            CURRENT_VERSION,
            &read_windows_version_string(),
            install_mode_label(),
            is_running_elevated(),
            &thread,
            &location,
        );

        let _ = append_crash_entry(&Config::crash_log_path(), &entry);
        prev_hook(info);
    }));
}

fn format_crash_entry(
    unix_secs: u64,
    version: &str,
    os: &str,
    install_mode: &str,
    elevated: bool,
    thread: &str,
    location: &str,
) -> String {
    let ts = format_utc_timestamp(unix_secs);
    format!(
        "{CRASH_HEADER}\n\
         Time: {ts}\n\
         Version: v{version}\n\
         OS: {os}\n\
         Install: {install_mode} (elevated={elevated})\n\
         Thread: {thread}\n\
         Location: {location}\n\n"
    )
}

fn append_crash_entry(path: &Path, entry: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let existing_len = fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
    if existing_len + entry.len() > MAX_CRASH_LOG_BYTES {
        let existing = fs::read_to_string(path).unwrap_or_default();
        let mut combined = String::with_capacity(existing.len() + entry.len());
        combined.push_str(&existing);
        combined.push_str(entry);

        let trimmed = trim_to_recent_entries(&combined, MAX_CRASH_LOG_BYTES);
        return fs::write(path, trimmed);
    }

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(entry.as_bytes())
}

fn trim_to_recent_entries(content: &str, max_bytes: usize) -> &str {
    if content.len() <= max_bytes {
        return content;
    }
    let start_bound = content.len() - max_bytes;
    let mut start = start_bound;
    while start < content.len() && !content.is_char_boundary(start) {
        start += 1;
    }
    if let Some(rel) = content[start..].find(CRASH_HEADER) {
        &content[start + rel..]
    } else {
        &content[start..]
    }
}

pub fn has_crash_log() -> bool {
    fs::metadata(Config::crash_log_path())
        .map(|m| m.len() > 0)
        .unwrap_or(false)
}

const ALLOWED_CRASH_LINE_PREFIXES: &[&str] = &[
    CRASH_HEADER,
    "Time: ",
    "Version: ",
    "OS: ",
    "Install: ",
    "Thread: ",
    "Location: ",
];

pub fn read_latest_crash_entry(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let latest = match trimmed.rfind(CRASH_HEADER) {
        Some(idx) => trimmed[idx..].trim(),
        None => trimmed,
    };
    // Strictly whitelist structured metadata lines so legacy `Message:` or arbitrary text
    // can never be injected into a prefilled GitHub URL.
    let sanitized: Vec<&str> = latest
        .lines()
        .map(str::trim)
        .filter(|line| {
            ALLOWED_CRASH_LINE_PREFIXES
                .iter()
                .any(|prefix| line.starts_with(prefix))
        })
        .collect();
    if sanitized.is_empty() {
        return None;
    }
    let joined = sanitized.join("\n");
    let mut out = String::new();
    for ch in joined.chars().take(MAX_URL_LOG_CHARS) {
        out.push(ch);
    }
    if joined.chars().count() > MAX_URL_LOG_CHARS {
        out.push_str("\n...(truncated)");
    }
    Some(out)
}

/// Builds a pre-filled GitHub Issue URL for `bug_report.yml`.
/// Nothing is sent automatically; the user reviews everything in their browser before submitting.
pub fn build_bug_report_url(include_crash_log: bool) -> String {
    let os = read_windows_version_string();
    let mode = install_mode_label();
    let crash_entry = if include_crash_log {
        read_latest_crash_entry(&Config::crash_log_path())
    } else {
        None
    };
    build_bug_report_url_with(CURRENT_VERSION, &os, mode, crash_entry.as_deref())
}

fn build_bug_report_url_with(
    version: &str,
    os: &str,
    install_mode: &str,
    crash_entry: Option<&str>,
) -> String {
    let mut url = format!(
        "{NEW_ISSUE_BASE}?template=bug_report.yml&version={}&os={}&install_mode={}",
        percent_encode(&format!("v{version}")),
        percent_encode(os),
        percent_encode(install_mode),
    );
    if let Some(log) = crash_entry.filter(|s| !s.trim().is_empty()) {
        url.push_str("&logs=");
        url.push_str(&percent_encode(log));
    }
    url
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Formats a Unix timestamp as `YYYY-MM-DD HH:MM:SS UTC` using Howard Hinnant's civil-from-days algorithm.
pub fn format_utc_timestamp(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// RFC 3986 percent-encoding for URL query values.
pub fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len() + 16);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_utc_timestamps() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc_timestamp(1_700_000_000), "2023-11-14 22:13:20 UTC");
        assert_eq!(format_utc_timestamp(1_709_164_800), "2024-02-29 00:00:00 UTC");
    }

    #[test]
    fn percent_encodes_spaces_newlines_and_unicode() {
        assert_eq!(
            percent_encode("Windows 11 (24H2)\nOK"),
            "Windows%2011%20%2824H2%29%0AOK"
        );
        assert_eq!(percent_encode("v0.1.3-alpha_1~test"), "v0.1.3-alpha_1~test");
    }

    #[test]
    fn writes_reads_latest_crash_entry_and_caps_log_size() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("crash.log");

        let e1 = format_crash_entry(
            1_700_000_000,
            "0.1.3",
            "Windows 11 24H2",
            "MSI installer",
            false,
            "main",
            "src/main.rs:10:5",
        );
        let e2 = format_crash_entry(
            1_700_000_060,
            "0.1.3",
            "Windows 11 24H2",
            "MSI installer",
            true,
            "sparkclip-img",
            "src/storage/images.rs:42:9",
        );

        append_crash_entry(&path, &e1).expect("append e1");
        append_crash_entry(&path, &e2).expect("append e2");

        let latest = read_latest_crash_entry(&path).expect("latest entry");
        assert!(latest.contains("src/storage/images.rs:42:9"));
        assert!(!latest.contains("src/main.rs:10:5"));
        assert!(latest.contains("elevated=true"));

        // Verify cap holds when flooded with many entries
        for i in 0..250 {
            let entry = format_crash_entry(
                1_700_000_100 + i,
                "0.1.3",
                "Windows 11 24H2",
                "MSI installer",
                false,
                "main",
                &format!("src/main.rs:{}:1", 100 + i),
            );
            append_crash_entry(&path, &entry).expect("append flood");
        }
        let len = fs::metadata(&path).expect("meta").len() as usize;
        assert!(len <= MAX_CRASH_LOG_BYTES);
        let newest = read_latest_crash_entry(&path).expect("newest");
        assert!(newest.contains("src/main.rs:349:1"));

        // Legacy Message: lines must be stripped by the strict whitelist
        let legacy = "--- SparkClip Crash ---\nTime: 2026-12-23 00:00:00 UTC\nLocation: src/x.rs:1:1\nMessage: super_secret_clipboard_text\n";
        fs::write(&path, legacy).expect("write legacy");
        let safe = read_latest_crash_entry(&path).expect("safe");
        assert!(safe.contains("Location: src/x.rs:1:1"));
        assert!(!safe.contains("super_secret_clipboard_text"));
        assert!(!safe.contains("Message:"));
    }

    #[test]
    fn builds_prefilled_github_issue_url() {
        let url = build_bug_report_url_with(
            "0.1.3",
            "Windows 11 24H2 (Build 26100.3476)",
            "MSI installer",
            Some("--- SparkClip Crash ---\nLocation: src/main.rs:42:9"),
        );
        assert!(url.starts_with("https://github.com/rostikowb/sparkclip/issues/new?template=bug_report.yml"));
        assert!(url.contains("&version=v0.1.3"));
        assert!(url.contains("&os=Windows%2011%2024H2%20%28Build%2026100.3476%29"));
        assert!(url.contains("&install_mode=MSI%20installer"));
        assert!(url.contains("&logs=---%20SparkClip%20Crash%20---%0ALocation%3A%20src%2Fmain.rs%3A42%3A9"));
    }
}
