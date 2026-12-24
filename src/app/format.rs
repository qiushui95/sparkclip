use crate::config::Language;
use crate::storage::classifier::{split_url, ClipKind};
use crate::storage::db::{ClipRecord, ClipSummary};

pub fn summary_row_height(rec: &ClipSummary) -> f32 {
    match rec.kind {
        ClipKind::Text => 84.0,
        ClipKind::Image => 80.0,
        _ => 64.0,
    }
}

pub fn quantity(n: usize, one: &str, few: &str, many: &str, en: &str, lang: Language) -> String {
    match lang {
        Language::En => format!("{n} {en}{}", if n == 1 { "" } else { "s" }),
        Language::Zh => {
            let unit = match en {
                "file" => "个文件",
                "line" => "行",
                "character" => "个字符",
                "item" => "条",
                _ => en,
            };
            format!("{n} {unit}")
        }
        Language::Uk => {
            let m100 = n % 100;
            let m10 = n % 10;
            let form = if (11..=14).contains(&m100) {
                many
            } else if m10 == 1 {
                one
            } else if (2..=4).contains(&m10) {
                few
            } else {
                many
            };
            format!("{n} {form}")
        }
    }
}

pub fn time_ago(updated_at: i64, now: i64, lang: Language) -> String {
    let diff = (now - updated_at).max(0);
    if diff < 60 {
        return match lang {
            Language::Uk => "щойно".into(),
            Language::En => "just now".into(),
            Language::Zh => "刚刚".into(),
        };
    }
    let mins = diff / 60;
    if mins < 60 {
        return match lang {
            Language::Uk => format!("{mins} хв тому"),
            Language::En => format!("{mins}m ago"),
            Language::Zh => format!("{mins} 分钟前"),
        };
    }
    let hours = mins / 60;
    if hours < 24 {
        return match lang {
            Language::Uk => format!("{hours} год тому"),
            Language::En => format!("{hours}h ago"),
            Language::Zh => format!("{hours} 小时前"),
        };
    }
    let days = hours / 24;
    match lang {
        Language::Uk => format!("{days} дн тому"),
        Language::En => format!("{days}d ago"),
        Language::Zh => format!("{days} 天前"),
    }
}

pub fn format_size(bytes: u64, lang: Language) -> String {
    if bytes >= 1024 * 1024 {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        match lang {
            Language::Uk => format!("{mb:.1} МБ"),
            Language::En => format!("{mb:.1} MB"),
            Language::Zh => format!("{mb:.1} MB"),
        }
    } else {
        let kb = bytes.div_ceil(1024).max(1);
        match lang {
            Language::Uk => format!("{kb} КБ"),
            Language::En => format!("{kb} KB"),
            Language::Zh => format!("{kb} KB"),
        }
    }
}

pub fn format_file_title_list(files: &[String], lang: Language) -> String {
    if files.len() == 1 {
        files[0].clone()
    } else {
        quantity(files.len(), "файл", "файли", "файлів", "file", lang)
    }
}

pub fn format_file_title(rec: &ClipRecord, lang: Language) -> String {
    format_file_title_list(&rec.files, lang)
}

pub fn format_summary_title(rec: &ClipSummary, lang: Language) -> (String, String) {
    match rec.kind {
        ClipKind::Image => (
            match lang {
                Language::Uk => "Знімок екрана".into(),
                Language::En => "Screenshot".into(),
                Language::Zh => "截图".into(),
            },
            String::new(),
        ),
        ClipKind::File => (format_file_title_list(&rec.files, lang), String::new()),
        ClipKind::Color => (rec.preview_text.trim().to_string(), String::new()),
        ClipKind::Code => {
            let first = rec.preview_text.lines().next().unwrap_or("").trim();
            (first.to_string(), String::new())
        }
        ClipKind::Url => split_url(&rec.preview_text),
        ClipKind::Text => (format_text_preview(&rec.preview_text), String::new()),
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    let slice = &chars[..max_chars.saturating_sub(1)];
    let cut = slice
        .iter()
        .rposition(|c| c.is_whitespace())
        .filter(|&pos| pos >= max_chars / 2)
        .unwrap_or(slice.len());
    let mut out: String = slice[..cut].iter().collect();
    out.push('…');
    out
}

pub fn format_text_preview(raw: &str) -> String {
    let non_empty: Vec<&str> = raw
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if non_empty.is_empty() {
        return String::new();
    }
    if non_empty.len() == 1 || non_empty[0].chars().count() > 34 {
        let mut s = truncate_chars(non_empty[0], 58);
        if non_empty.len() > 1 && !s.ends_with('…') {
            s.push('…');
        }
        return s;
    }
    let l1 = truncate_chars(non_empty[0], 30);
    let mut l2 = truncate_chars(non_empty[1], 30);
    if non_empty.len() > 2 && !l2.ends_with('…') {
        l2.push('…');
    }
    format!("{l1}\n{l2}")
}

pub fn format_summary_meta(rec: &ClipSummary, now: i64, lang: Language) -> String {
    let age = time_ago(rec.updated_at, now, lang);
    match rec.kind {
        ClipKind::Image => {
            let kb = format_size(rec.byte_size, lang);
            format!("{}×{} · {kb} · {age}", rec.image_width, rec.image_height)
        }
        ClipKind::File => {
            let dir = rec.file_dir.as_deref().unwrap_or("");
            if dir.is_empty() {
                age
            } else {
                format!("{dir} · {age}")
            }
        }
        ClipKind::Text => {
            let lines = rec.line_count;
            let metric = if lines > 2 {
                quantity(lines, "рядок", "рядки", "рядків", "line", lang)
            } else {
                quantity(
                    rec.text_chars,
                    "символ",
                    "символи",
                    "символів",
                    "character",
                    lang,
                )
            };
            format!("{} · {metric} · {age}", rec.source_app)
        }
        _ => {
            if let Some(ref code_lang) = rec.language {
                format!("{} · {code_lang} · {age}", rec.source_app)
            } else {
                format!("{} · {age}", rec.source_app)
            }
        }
    }
}

pub fn format_clip_meta(rec: &ClipRecord, now: i64, lang: Language) -> String {
    let age = time_ago(rec.updated_at, now, lang);
    match rec.kind {
        ClipKind::Image => {
            let kb = format_size(rec.byte_size, lang);
            format!("{}×{} · {kb} · {age}", rec.image_width, rec.image_height)
        }
        ClipKind::File => {
            let dir = rec.file_dir.as_deref().unwrap_or("");
            if dir.is_empty() {
                age
            } else {
                format!("{dir} · {age}")
            }
        }
        ClipKind::Text => {
            let lines = rec.text_content.lines().count();
            let metric = if lines > 2 {
                quantity(lines, "рядок", "рядки", "рядків", "line", lang)
            } else {
                quantity(
                    rec.text_content.chars().count(),
                    "символ",
                    "символи",
                    "символів",
                    "character",
                    lang,
                )
            };
            format!("{} · {metric} · {age}", rec.source_app)
        }
        _ => {
            if let Some(ref code_lang) = rec.language {
                format!("{} · {code_lang} · {age}", rec.source_app)
            } else {
                format!("{} · {age}", rec.source_app)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_preview_stays_within_two_lines_and_never_overflows() {
        let long = "Знайшов декілька багів, це чомусь внизу а не зліва. А це ще що? Завантаження просто слово? Ні скелета ні оптимізацій так на всіх табах. Тут взагалі якийсь текст дуже довгий без переносу рядків.";
        let preview = format_text_preview(long);
        assert_eq!(preview.lines().count(), 1);
        assert!(preview.chars().count() <= 59);
        assert!(preview.ends_with('…'));

        let multi = "Перший короткий рядок\nДругий рядок теж є\nТретій рядок зайвий\nЧетвертий рядок";
        let multi_prev = format_text_preview(multi);
        assert_eq!(multi_prev.lines().count(), 2);
        assert!(multi_prev.ends_with('…'));
    }

    #[test]
    fn chinese_quantity_time_size_and_file_titles() {
        assert_eq!(
            quantity(3, "файл", "файли", "файлів", "file", Language::Zh),
            "3 个文件"
        );
        assert_eq!(
            quantity(5, "рядок", "рядки", "рядків", "line", Language::Zh),
            "5 行"
        );
        assert_eq!(
            quantity(12, "символ", "символи", "символів", "character", Language::Zh),
            "12 个字符"
        );
        assert_eq!(
            quantity(20, "запис", "записи", "записів", "item", Language::Zh),
            "20 条"
        );

        assert_eq!(time_ago(1_000, 1_030, Language::Zh), "刚刚");
        assert_eq!(time_ago(1_000, 1_300, Language::Zh), "5 分钟前");
        assert_eq!(time_ago(1_000, 8_200, Language::Zh), "2 小时前");
        assert_eq!(time_ago(1_000, 260_200, Language::Zh), "3 天前");

        assert_eq!(format_size(512, Language::Zh), "1 KB");
        assert_eq!(format_size(2 * 1024 * 1024, Language::Zh), "2.0 MB");

        let one = vec!["report.pdf".to_string()];
        assert_eq!(format_file_title_list(&one, Language::Zh), "report.pdf");
        let two = vec!["a.txt".to_string(), "b.txt".to_string()];
        assert_eq!(format_file_title_list(&two, Language::Zh), "2 个文件");
    }
}
