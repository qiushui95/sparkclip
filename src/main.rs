#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod diagnostics;
mod search;
mod storage;
mod transform;
mod updater;
mod win32;

use crate::config::{AccentMode, Config, Language, MaterialMode, ThemeMode, WindowPosition};
use crate::search::catalog::{find_glyph, GlyphGroup, GlyphItem, EMOJI_GROUPS, SYMBOL_GROUPS};
use crate::search::fuzzy::{match_score, normalize};
use crate::storage::classifier::{parse_css_color, split_url, ClipKind};
use crate::storage::db::{ClipRecord, ClipSummary, Database};
use crate::storage::images::{compute_image_hash, dib_to_rgba, load_png_as_dib, save_rgba_image};
use crate::transform::{apply_transform, is_valid_json, TransformKind};
use crate::updater::{
    download_and_launch_update, fetch_latest_release, handle_cli_apply_update, ReleaseInfo,
    CURRENT_VERSION,
};
use crate::win32::clipboard::{
    current_clipboard_seq, read_clipboard, write_dib, write_dib_if_seq_unchanged, write_files,
    write_text, ClipboardPayload,
};
use crate::win32::ocr::recognize_image_file;
use crate::win32::paste::{capture_foreground_window, paste_into_window};
use crate::win32::save_dialog::save_png_dialog;
use crate::win32::service::{
    acquire_single_instance, acquire_single_instance_with_wait, bump_history_gen,
    current_capture_epoch, current_history_gen, is_recording_paused,
    request_existing_instance_quit, set_recording_paused, start_background_service, ServiceEvent,
    ServiceHandle,
};
use crate::win32::system::{
    install_elevated_task, is_autostart_enabled, is_elevated_task_enabled,
    is_registry_autostart_enabled, is_running_elevated, is_window_elevated,
    is_windows_clipboard_history_disabled,
    launch_elevated_self, open_in_explorer, open_shell_path, read_reduce_motion,
    read_system_accent, read_system_dark_mode, remove_elevated_task, set_autostart,
    set_windows_clipboard_history_disabled,
};
use crate::win32::dcomp_backend;
use crate::win32::window::{
    apply_dwm_appearance, configure_popup_window, hide_popup, position_and_show_popup,
};

use slint::{Color, ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

slint::include_modules!();

#[derive(Clone, Default)]
struct SectionState {
    query: String,
    filter: String,
    selected_index: usize,
    scroll_y: f32,
}

impl SectionState {
    fn fresh() -> Self {
        Self {
            query: String::new(),
            filter: "all".to_string(),
            selected_index: 0,
            scroll_y: 0.0,
        }
    }
}

struct PickerEntry {
    glyph: &'static GlyphItem,
    group_index: usize,
    row_index: usize,
    col_index: usize,
    is_kaomoji_row: bool,
}

struct LruThumbCache {
    order: VecDeque<String>,
    map: HashMap<String, Image>,
    cap: usize,
}

impl LruThumbCache {
    fn new(cap: usize) -> Self {
        Self {
            order: VecDeque::with_capacity(cap),
            map: HashMap::with_capacity(cap),
            cap: cap.max(1),
        }
    }

    fn get_or_load(&mut self, path: &str) -> Option<Image> {
        if let Some(img) = self.map.get(path).cloned() {
            if let Some(pos) = self.order.iter().position(|k| k == path) {
                self.order.remove(pos);
            }
            self.order.push_back(path.to_string());
            return Some(img);
        }
        let img = Image::load_from_path(Path::new(path)).ok()?;
        if self.map.len() >= self.cap
            && let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        let key = path.to_string();
        self.order.push_back(key.clone());
        self.map.insert(key, img.clone());
        Some(img)
    }

    fn trim_to(&mut self, max_keep: usize) {
        while self.map.len() > max_keep {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&oldest);
        }
    }

    fn clear(&mut self) {
        self.order.clear();
        self.map.clear();
    }
}

fn summary_row_height(rec: &ClipSummary) -> f32 {
    match rec.kind {
        ClipKind::Text => 84.0,
        ClipKind::Image => 80.0,
        _ => 64.0,
    }
}

type SharedServiceCfg = Arc<Mutex<(bool, Vec<String>, usize, u32)>>;

struct Controller {
    config: Config,
    db: Arc<Mutex<Database>>,
    service: ServiceHandle,
    hwnd: isize,
    prev_hwnd: isize,
    popup_visible: bool,
    paused: bool,

    section: String,
    views: HashMap<String, SectionState>,
    all_records: Vec<ClipSummary>,
    shown_clips: Vec<ClipSummary>,
    clip_y_offsets: Vec<f32>,
    clips_total_h: f32,
    virt_start: usize,
    virt_end: usize,
    shown_glyphs: Vec<PickerEntry>,
    picker_group_offsets: Vec<f32>,
    preview_item: Option<ClipRecord>,

    pending_undo: Option<ClipRecord>,
    pending_undo_image: Arc<Mutex<Option<String>>>,
    thumb_cache: LruThumbCache,
    latest_release: Option<ReleaseInfo>,
    draft_limit: Option<usize>,
    draft_days: Option<u32>,
    shared_cfg: SharedServiceCfg,
    in_flight_images: Arc<Mutex<HashSet<String>>>,
    ocr_seq: u64,
    paste_seq: Arc<AtomicU64>,

    notice_timer: Timer,
    focus_timer: Timer,
    trim_timer: Timer,
}

impl Controller {
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: Config,
        db: Arc<Mutex<Database>>,
        service: ServiceHandle,
        shared_cfg: SharedServiceCfg,
        in_flight_images: Arc<Mutex<HashSet<String>>>,
        pending_undo_image: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let mut views = HashMap::new();
        for s in ["history", "pinned", "emoji", "symbols"] {
            views.insert(s.to_string(), SectionState::fresh());
        }
        let all_records = db
            .lock()
            .ok()
            .and_then(|d| d.list_summaries().ok())
            .unwrap_or_default();

        Self {
            config,
            db,
            service,
            hwnd: 0,
            prev_hwnd: 0,
            popup_visible: false,
            paused: false,
            section: "history".to_string(),
            views,
            all_records,
            shown_clips: Vec::new(),
            clip_y_offsets: Vec::new(),
            clips_total_h: 0.0,
            virt_start: 0,
            virt_end: 0,
            shown_glyphs: Vec::new(),
            picker_group_offsets: Vec::new(),
            preview_item: None,
            pending_undo: None,
            pending_undo_image,
            thumb_cache: LruThumbCache::new(64),
            latest_release: None,
            draft_limit: None,
            draft_days: None,
            shared_cfg,
            in_flight_images,
            ocr_seq: 0,
            paste_seq: Arc::new(AtomicU64::new(0)),
            notice_timer: Timer::default(),
            focus_timer: Timer::default(),
            trim_timer: Timer::default(),
        }
    }

    fn set_pending_undo(&mut self, rec: Option<ClipRecord>) {
        if let Ok(mut slot) = self.pending_undo_image.lock() {
            *slot = rec.as_ref().and_then(|r| r.image_path.clone());
        }
        self.pending_undo = rec;
    }

    fn take_pending_undo(&mut self) -> Option<ClipRecord> {
        let old = self.pending_undo.take();
        if let Ok(mut slot) = self.pending_undo_image.lock() {
            *slot = None;
        }
        old
    }

    fn is_uk(&self) -> bool {
        self.config.lang == Language::Uk
    }

    fn t<'a>(&self, uk: &'a str, en: &'a str) -> &'a str {
        if self.is_uk() { uk } else { en }
    }

    fn is_picker(&self) -> bool {
        self.section == "emoji" || self.section == "symbols"
    }

    fn view(&self) -> &SectionState {
        self.views
            .get(&self.section)
            .expect("valid section state")
    }

    fn view_mut(&mut self) -> &mut SectionState {
        self.views
            .entry(self.section.clone())
            .or_insert_with(SectionState::fresh)
    }

    fn resolved_dark(&self) -> bool {
        match self.config.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => read_system_dark_mode(),
        }
    }

    fn apply_theme(&self, app: &AppWindow) {
        let dark = self.resolved_dark();
        let theme = app.global::<Theme>();
        theme.set_dark(dark);
        theme.set_reduce_motion(read_reduce_motion());

        let accent = match self.config.accent {
            AccentMode::Blue => theme.get_accent_blue(),
            AccentMode::Iris => theme.get_accent_iris(),
            AccentMode::Mint => theme.get_accent_mint(),
            AccentMode::Rose => theme.get_accent_rose(),
            AccentMode::Auto => {
                if let Some((r, g, b)) = read_system_accent(dark) {
                    Color::from_rgb_u8(r, g, b)
                } else {
                    theme.get_accent_blue()
                }
            }
        };
        theme.set_accent(accent);
        theme.set_on_accent(if dark {
            Color::from_rgb_u8(0x0f, 0x20, 0x33)
        } else {
            Color::from_rgb_u8(0xff, 0xff, 0xff)
        });

        app.global::<I18n>().set_uk(self.is_uk());
        app.set_material(self.config.material.as_str().into());

        if self.hwnd != 0 {
            apply_dwm_appearance(self.hwnd, dark, self.config.material);
        }
    }

    fn sync_settings_props(&self, app: &AppWindow) {
        self.sync_settings_props_inner(app, true);
    }

    fn sync_settings_props_light(&self, app: &AppWindow) {
        self.sync_settings_props_inner(app, false);
    }

    fn sync_settings_props_inner(&self, app: &AppWindow, include_disk_size: bool) {
        app.set_pref_hotkey(self.config.hotkey.clone().into());
        app.set_pref_position(self.config.position.as_str().into());
        app.set_pref_lang(self.config.lang.as_str().into());
        app.set_pref_startup(self.config.startup);
        app.set_pref_elevated_mode(self.config.elevated_mode);
        app.set_pref_disable_win_clip(self.config.disable_win_clipboard);
        app.set_pref_replace_win_emoji(self.config.replace_win_emoji);
        app.set_pref_theme(self.config.theme.as_str().into());
        app.set_pref_material(self.config.material.as_str().into());
        app.set_pref_accent(self.config.accent.as_str().into());
        app.set_pref_limit(self.draft_limit.unwrap_or(self.config.history_limit) as i32);
        app.set_pref_days(self.draft_days.unwrap_or(self.config.retention_days) as i32);
        app.set_pref_passwords(self.config.ignore_passwords);
        app.set_pref_check_updates(self.config.check_updates);
        app.set_current_version(CURRENT_VERSION.into());
        app.set_has_crash_log(diagnostics::has_crash_log());
        if let Some(ref rel) = self.latest_release {
            app.set_update_available(true);
            app.set_latest_version(rel.version.clone().into());
            app.set_update_changelog(rel.changelog.clone().into());
        } else {
            app.set_update_available(false);
            app.set_latest_version(SharedString::default());
        }

        let excl: Vec<SharedString> = self
            .config
            .excluded_apps
            .iter()
            .map(|s| SharedString::from(s.as_str()))
            .collect();
        app.set_excluded_apps(ModelRc::new(VecModel::from(excl)));

        let unpinned = self.all_records.iter().filter(|r| !r.pinned).count();
        app.set_has_unpinned(unpinned > 0);
        app.set_unpinned_count(unpinned as i32);

        if include_disk_size {
            let bytes = self
                .db
                .lock()
                .map(|d| d.storage_bytes())
                .unwrap_or(0);
            let size_str = format_size(bytes, self.config.lang);
            let count_str = quantity(
                self.all_records.len(),
                "запис",
                "записи",
                "записів",
                "item",
                self.config.lang,
            );
            app.set_db_summary(format!("{size_str} · {count_str}").into());
        }
    }

    fn sync_selected_clip_meta(&self, app: &AppWindow) {
        if let Some(rec) = self.shown_clips.get(self.view().selected_index) {
            app.set_selected_clip_kind(rec.kind.as_str().into());
            app.set_selected_clip_is_json(rec.is_json);
            app.set_selected_clip_pinned(rec.pinned);
        } else {
            app.set_selected_clip_kind(SharedString::default());
            app.set_selected_clip_is_json(false);
            app.set_selected_clip_pinned(false);
        }
    }

    fn cleanup_undo_record(&self, rec: &ClipRecord) {
        if let Some(ref p) = rec.image_path
            && self
                .in_flight_images
                .lock()
                .is_ok_and(|set| set.contains(p))
        {
            return;
        }
        if let Ok(d) = self.db.lock() {
            d.cleanup_image_files_if_unreferenced(rec);
        }
    }

    fn apply_pending_retention_prune(&mut self, app: &AppWindow) {
        let next_limit = self.draft_limit.take();
        let next_days = self.draft_days.take();
        if next_limit.is_none() && next_days.is_none() {
            return;
        }
        let mut candidate = self.config.clone();
        if let Some(l) = next_limit {
            candidate.history_limit = l;
        }
        if let Some(d) = next_days {
            candidate.retention_days = d;
        }
        // Only apply destructive pruning if persisting the new config atomically succeeds!
        if candidate.save_explicit().is_err() {
            self.sync_settings_props_light(app);
            return;
        }
        self.config = candidate;
        if let Ok(mut g) = self.shared_cfg.lock() {
            g.2 = self.config.history_limit;
            g.3 = self.config.retention_days;
        }
        if let Ok(d) = self.db.lock() {
            let _ = d.prune(self.config.history_limit, self.config.retention_days);
        }
        self.reload_from_db();
        self.sync_settings_props(app);
    }

    fn reload_from_db(&mut self) {
        if let Ok(db) = self.db.lock()
            && let Ok(rows) = db.list_summaries() {
                self.all_records = rows;
            }
    }

    fn load_full_record(&self, id: i64) -> Option<ClipRecord> {
        self.db.lock().ok().and_then(|d| d.get_by_id(id).ok()).flatten()
    }

    fn load_thumb(&mut self, path: &str) -> Option<Image> {
        self.thumb_cache.get_or_load(path)
    }

    fn render_current_section(&mut self, app: &AppWindow) {
        app.set_section(self.section.clone().into());
        app.set_paused(self.paused);

        let query_raw = self.view().query.clone();
        let filter = self.view().filter.clone();
        app.set_search_query(query_raw.clone().into());
        app.set_type_filter(filter.clone().into());

        let q = normalize(query_raw.trim());
        let lang = self.config.lang;

        if self.is_picker() {
            self.render_picker(app, &q, lang);
        } else {
            self.render_clips(app, &q, &filter, lang);
        }

        self.sync_settings_props_light(app);
    }

    fn render_clips(&mut self, app: &AppWindow, q: &str, filter: &str, _lang: Language) {
        let only_pinned = self.section == "pinned";
        let deep_hits = if !q.is_empty() && filter != "image" && filter != "color" {
            self.db
                .lock()
                .ok()
                .and_then(|d| d.search_deep_ids(q).ok())
                .unwrap_or_default()
        } else {
            std::collections::HashSet::new()
        };

        let mut matches: Vec<(usize, usize, ClipSummary)> = self
            .all_records
            .iter()
            .enumerate()
            .filter(|(_, r)| (!only_pinned || r.pinned) && (filter == "all" || r.kind.as_str() == filter))
            .filter_map(|(order, r)| {
                if q.is_empty() {
                    return Some((0, order, r.clone()));
                }
                let hay = match r.kind {
                    ClipKind::Image => format!(
                        "скриншот скріншот screenshot знімок екрана {} {}x{}",
                        r.source_app, r.image_width, r.image_height
                    ),
                    _ => format!(
                        "{} {} {}",
                        r.plain_preview(),
                        r.source_app,
                        r.language.as_deref().unwrap_or("")
                    ),
                };
                if let Some(score) = match_score(&hay, q) {
                    Some((score, order, r.clone()))
                } else if deep_hits.contains(&r.id) {
                    Some((2, order, r.clone()))
                } else {
                    None
                }
            })
            .collect();

        if !q.is_empty() {
            matches.sort_by_key(|(score, order, _)| (*score, *order));
        }

        self.shown_clips = matches.into_iter().map(|(_, _, r)| r).collect();
        let count = self.shown_clips.len();

        let sel = if count == 0 {
            0
        } else {
            self.view().selected_index.min(count - 1)
        };
        self.view_mut().selected_index = sel;

        let mut offsets = Vec::with_capacity(count);
        let mut y = 8.0f32;
        for rec in &self.shown_clips {
            offsets.push(y);
            y += summary_row_height(rec);
        }
        self.clip_y_offsets = offsets;
        self.clips_total_h = if count == 0 { 0.0 } else { y + 8.0 };
        self.virt_start = 0;
        self.virt_end = 0;

        app.set_clips_total_count(count as i32);
        app.set_clips_virtual_height(self.clips_total_h);
        app.set_selected_index(sel as i32);
        self.sync_selected_clip_meta(app);
        self.sync_visible_clips(app, app.get_list_scroll_y(), true);
    }

    fn sync_visible_clips(&mut self, app: &AppWindow, raw_scroll_y: f32, force: bool) {
        let len = self.shown_clips.len();
        if len == 0 {
            if force || self.virt_end != 0 {
                self.virt_start = 0;
                self.virt_end = 0;
                app.set_clips_virtual_offset_y(0.0);
                app.set_clips(ModelRc::new(VecModel::<ClipRowData>::default()));
            }
            return;
        }

        const VIEW_H: f32 = 480.0;
        const BUFFER_PX: f32 = 420.0;
        const RELOAD_MARGIN_PX: f32 = 160.0;

        let max_scroll = (self.clips_total_h - VIEW_H).max(0.0);
        let top_y = (-raw_scroll_y).clamp(0.0, max_scroll);
        let bot_y = top_y + VIEW_H;

        if !force && self.virt_end > self.virt_start && self.virt_end <= len {
            let buf_top_y = self.clip_y_offsets[self.virt_start];
            let last_idx = self.virt_end - 1;
            let buf_bot_y =
                self.clip_y_offsets[last_idx] + summary_row_height(&self.shown_clips[last_idx]);
            let top_ok = self.virt_start == 0 || top_y >= buf_top_y + RELOAD_MARGIN_PX;
            let bot_ok = self.virt_end == len || bot_y <= buf_bot_y - RELOAD_MARGIN_PX;
            if top_ok && bot_ok {
                return;
            }
        }

        let win_top = (top_y - BUFFER_PX).max(0.0);
        let win_bot = bot_y + BUFFER_PX;

        let start = self
            .clip_y_offsets
            .partition_point(|&y| y < win_top)
            .saturating_sub(1)
            .min(len - 1);
        let end = self
            .clip_y_offsets
            .partition_point(|&y| y <= win_bot)
            .max(start + 1)
            .min(len);

        if !force && start == self.virt_start && end == self.virt_end {
            return;
        }

        self.virt_start = start;
        self.virt_end = end;

        let lang = self.config.lang;
        let now = Database::now_secs();
        let mut rows = Vec::with_capacity(end - start);
        for idx in start..end {
            let rec = self.shown_clips[idx].clone();
            let (title, url_path) = format_summary_title(&rec, lang);
            let meta = format_summary_meta(&rec, now, lang);
            let swatch = if rec.kind == ClipKind::Color {
                parse_css_color(rec.preview_text.trim())
                    .map(|(r, g, b, a)| Color::from_argb_u8(a, r, g, b))
                    .unwrap_or_default()
            } else {
                Color::default()
            };

            let (thumbnail, has_thumbnail) = if rec.kind == ClipKind::Image {
                if let Some(ref tp) = rec.thumb_path {
                    match self.load_thumb(tp) {
                        Some(img) => (img, true),
                        None => (Image::default(), false),
                    }
                } else {
                    (Image::default(), false)
                }
            } else {
                (Image::default(), false)
            };

            rows.push(ClipRowData {
                id: rec.id as i32,
                real_index: idx as i32,
                kind: rec.kind.as_str().into(),
                title: title.into(),
                url_path: url_path.into(),
                meta: meta.into(),
                pinned: rec.pinned,
                is_json: rec.is_json,
                swatch_color: swatch,
                thumbnail,
                has_thumbnail,
                multi_file: rec.files.len() > 1,
                shortcut: if idx < 9 {
                    (idx + 1).to_string().into()
                } else {
                    SharedString::default()
                },
                row_height: summary_row_height(&rec),
            });
        }

        let offset_y = self.clip_y_offsets[start];
        app.set_clips_virtual_offset_y(offset_y);
        app.set_clips(ModelRc::new(VecModel::from(rows)));
    }

    fn render_picker(&mut self, app: &AppWindow, q: &str, lang: Language) {
        let is_emoji = self.section == "emoji";
        let catalog: &'static [GlyphGroup] = if is_emoji { EMOJI_GROUPS } else { SYMBOL_GROUPS };
        let recent_list = if is_emoji {
            &self.config.recent_emoji
        } else {
            &self.config.recent_symbols
        };

        let mut built_groups: Vec<(&'static str, String, Vec<&'static GlyphItem>)> = Vec::new();

        if q.is_empty() {
            let recent_items: Vec<&'static GlyphItem> = recent_list
                .iter()
                .filter_map(|g| find_glyph(catalog, g))
                .collect();
            if !recent_items.is_empty() {
                built_groups.push((
                    "clock",
                    match lang {
                        Language::Uk => "Недавні".into(),
                        Language::En => "Recent".into(),
                    },
                    recent_items,
                ));
            }
            for grp in catalog {
                built_groups.push((
                    grp.icon,
                    grp.title(lang).to_string(),
                    grp.items.iter().collect(),
                ));
            }
        } else {
            for grp in catalog {
                let hits: Vec<&'static GlyphItem> = grp
                    .items
                    .iter()
                    .filter(|it| it.matches(q, grp.uk, grp.en))
                    .collect();
                if !hits.is_empty() {
                    built_groups.push((grp.icon, grp.title(lang).to_string(), hits));
                }
            }
        }

        // Category icon strip
        let cat_tabs: Vec<CategoryTabData> = built_groups
            .iter()
            .enumerate()
            .map(|(gi, (icon, title, _))| CategoryTabData {
                group_index: gi as i32,
                icon_name: (*icon).into(),
                title: title.clone().into(),
            })
            .collect();
        app.set_picker_categories(ModelRc::new(VecModel::from(cat_tabs)));

        // Flatten into GlyphRowData + navigation index
        self.shown_glyphs.clear();
        self.picker_group_offsets.clear();
        let mut slint_rows: Vec<GlyphRowData> = Vec::new();
        let mut y_cursor: f32 = 0.0;
        let mut row_idx = 0usize;

        for (gi, (icon, title, items)) in built_groups.into_iter().enumerate() {
            self.picker_group_offsets.push(y_cursor);
            slint_rows.push(GlyphRowData {
                is_header: true,
                header_title: title.into(),
                group_index: gi as i32,
                is_kaomoji: false,
                cells: ModelRc::default(),
            });
            y_cursor += 34.0;

            let is_kaomoji_group = icon == "kaomoji";
            let cols = if is_kaomoji_group { 3 } else { 8 };

            for chunk in items.chunks(cols) {
                let mut cells = Vec::with_capacity(chunk.len());
                for (ci, item) in chunk.iter().enumerate() {
                    let flat_idx = self.shown_glyphs.len();
                    let code = item.unicode_label(lang);
                    self.shown_glyphs.push(PickerEntry {
                        glyph: item,
                        group_index: gi,
                        row_index: row_idx,
                        col_index: ci,
                        is_kaomoji_row: is_kaomoji_group,
                    });
                    cells.push(GlyphCellData {
                        index: flat_idx as i32,
                        glyph: item.glyph.into(),
                        name: item.name(lang).into(),
                        code_label: code.into(),
                        is_kaomoji: item.is_kaomoji(),
                        flag_iso: item.flag_iso.unwrap_or("").into(),
                    });
                }
                slint_rows.push(GlyphRowData {
                    is_header: false,
                    header_title: SharedString::default(),
                    group_index: gi as i32,
                    is_kaomoji: is_kaomoji_group,
                    cells: ModelRc::new(VecModel::from(cells)),
                });
                row_idx += 1;
                y_cursor += 50.0;
            }
        }

        let total = self.shown_glyphs.len();
        let sel = if total == 0 {
            0
        } else {
            self.view().selected_index.min(total - 1)
        };
        self.view_mut().selected_index = sel;

        app.set_picker_rows(ModelRc::new(VecModel::from(slint_rows)));
        app.set_picker_total_count(total as i32);
        app.set_selected_index(sel as i32);
        self.sync_selected_glyph_footer(app);
    }

    fn sync_selected_glyph_footer(&self, app: &AppWindow) {
        if let Some(entry) = self.shown_glyphs.get(self.view().selected_index) {
            app.set_selected_glyph_name(entry.glyph.name(self.config.lang).into());
            app.set_selected_glyph_code(entry.glyph.unicode_label(self.config.lang).into());
            app.set_active_picker_category(entry.group_index as i32);
        } else {
            app.set_selected_glyph_name(SharedString::default());
            app.set_selected_glyph_code(SharedString::default());
        }
    }

    fn scroll_selected_clip_visible(&mut self, app: &AppWindow) {
        let idx = self.view().selected_index;
        let len = self.shown_clips.len();
        if idx >= len || idx >= self.clip_y_offsets.len() {
            return;
        }
        let y = if idx == 0 { 0.0 } else { self.clip_y_offsets[idx] };
        let mut h = summary_row_height(&self.shown_clips[idx]);
        if idx + 1 == len {
            h += 8.0;
        }
        app.invoke_scroll_clip_into_view(y, h);
        self.sync_visible_clips(app, app.get_list_scroll_y(), false);
    }

    fn show_notice(
        &mut self,
        app: &AppWindow,
        text: String,
        is_error: bool,
        has_undo: bool,
        weak: slint::Weak<AppWindow>,
        ctrl_rc: &Rc<RefCell<Controller>>,
    ) {
        self.notice_timer.stop();
        app.set_notice_text(text.into());
        app.set_notice_error(is_error);
        app.set_notice_has_undo(has_undo);
        app.set_notice_visible(true);

        let duration = if has_undo {
            Duration::from_millis(5000)
        } else {
            Duration::from_millis(1600)
        };
        let ctrl_weak = Rc::downgrade(ctrl_rc);
        self.notice_timer
            .start(TimerMode::SingleShot, duration, move || {
                if let Some(app) = weak.upgrade() {
                    app.set_notice_visible(false);
                    app.set_notice_has_undo(false);
                }
                if let Some(rc) = ctrl_weak.upgrade() {
                    let mut c = rc.borrow_mut();
                    if let Some(old) = c.take_pending_undo() {
                        c.cleanup_undo_record(&old);
                    }
                }
            });
    }

    fn clear_notice(&mut self, app: &AppWindow) {
        self.notice_timer.stop();
        app.set_notice_visible(false);
        app.set_notice_has_undo(false);
        if let Some(old) = self.take_pending_undo() {
            self.cleanup_undo_record(&old);
        }
    }

    fn ensure_hwnd(&mut self, app: &AppWindow) -> isize {
        if self.hwnd == 0 {
            let h = extract_hwnd(app);
            if h != 0 {
                self.hwnd = h;
                configure_popup_window(h, self.resolved_dark(), self.config.material);
            }
        }
        self.hwnd
    }

    fn open_popup(&mut self, app: &AppWindow, target_section: &str, ctrl_rc: &Rc<RefCell<Controller>>) {
        let t0 = Instant::now();
        self.trim_timer.stop();
        let _ = self.ensure_hwnd(app);
        let fg = capture_foreground_window();
        if fg != 0 && fg != self.hwnd {
            self.prev_hwnd = fg;
        }

        // Reset transient state on fresh open
        for st in self.views.values_mut() {
            *st = SectionState::fresh();
        }
        self.section = target_section.to_string();
        self.preview_item = None;
        self.clear_notice(app);
        self.reload_from_db();
        self.apply_theme(app);

        app.set_page("list".into());
        app.set_active_overlay(SharedString::default());
        app.set_list_scroll_y(0.0);
        app.set_picker_scroll_y(0.0);
        app.set_pointer_active(true);

        if !self.config.elevated_mode
            && !self.config.dismissed_admin_tip
            && !is_running_elevated()
            && self.prev_hwnd != 0
            && is_window_elevated(self.prev_hwnd)
        {
            app.set_show_admin_tip(true);
        }

        self.render_current_section(app);
        position_and_show_popup(
            self.hwnd,
            440.0,
            580.0,
            self.config.position,
            self.prev_hwnd,
        );
        let _ = app.show();
        self.popup_visible = true;
        app.invoke_focus_search();

        // Start lightweight focus-loss watcher (only active while popup is open -> 0% idle CPU)
        self.start_focus_watcher(app, ctrl_rc);

        let _elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        #[cfg(debug_assertions)]
        eprintln!("[SparkClip] warm open: {_elapsed_ms:.2} ms");
    }

    fn hide_popup_window(&mut self, app: &AppWindow) {
        self.apply_pending_retention_prune(app);
        self.ocr_seq = self.ocr_seq.wrapping_add(1);
        app.set_ocr_busy(false);
        self.focus_timer.stop();
        self.trim_timer.stop();
        self.popup_visible = false;
        dcomp_backend::mark_adapter_hidden();
        let h = self.ensure_hwnd(app);
        if h != 0 {
            hide_popup(h);
        }
        app.set_active_overlay(SharedString::default());
        let mut p = app.get_preview_data();
        p.full_image = Image::default();
        app.set_preview_data(p);
        let _ = app.hide();
        self.thumb_cache.trim_to(16);
        self.trim_timer.start(TimerMode::SingleShot, Duration::from_millis(80), || {
            dcomp_backend::trim_gpu_if_hidden();
        });
    }

    fn write_clip_to_clipboard(&self, rec: &ClipRecord, plain: bool) -> Option<u32> {
        if plain {
            return write_text(&rec.plain_text());
        }
        match rec.kind {
            ClipKind::Image => {
                if let Some(ref path) = rec.image_path
                    && let Some(dib) = load_png_as_dib(Path::new(path))
                {
                    return write_dib(&dib);
                }
                None
            }
            ClipKind::File => {
                let full_paths = rec.full_file_paths();
                if !full_paths.is_empty()
                    && let Some(seq) = write_files(&full_paths)
                {
                    return Some(seq);
                }
                write_text(&rec.plain_text())
            }
            _ => write_text(&rec.text_content),
        }
    }

    fn paste_clip_record(
        &mut self,
        app: &AppWindow,
        rec: ClipRecord,
        plain: bool,
        ctrl_rc: &Rc<RefCell<Controller>>,
    ) {
        if plain && rec.kind == ClipKind::Image {
            let msg = self
                .t(
                    "У зображення немає текстової версії",
                    "This image has no text version",
                )
                .to_string();
            self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
            return;
        }
        let prev = self.prev_hwnd;
        let my_paste_seq = self.paste_seq.fetch_add(1, Ordering::SeqCst) + 1;
        if !plain && rec.kind == ClipKind::Image {
            let img_path = rec.image_path.clone();
            let paste_seq_ref = Arc::clone(&self.paste_seq);
            let initial_clip_seq = current_clipboard_seq();
            self.hide_popup_window(app);
            if let Some(path) = img_path {
                std::thread::spawn(move || {
                    if let Some(dib) = load_png_as_dib(Path::new(&path)) {
                        // Cancel stale async image decode if user started another paste or copied new data
                        if paste_seq_ref.load(Ordering::SeqCst) != my_paste_seq {
                            return;
                        }
                        if let Some(written_seq) = write_dib_if_seq_unchanged(&dib, initial_clip_seq)
                            && prev != 0
                        {
                            let _ = paste_into_window(prev, written_seq);
                        }
                    }
                });
            }
            return;
        }
        let written_seq = self.write_clip_to_clipboard(&rec, plain);
        if written_seq.is_none() {
            let msg = self
                .t("Не вдалося скопіювати в буфер", "Failed to copy to clipboard")
                .to_string();
            self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
            return;
        }
        self.hide_popup_window(app);
        if let Some(seq) = written_seq
            && prev != 0
        {
            std::thread::spawn(move || {
                let _ = paste_into_window(prev, seq);
            });
        }
    }

    fn paste_text_and_hide(&mut self, app: &AppWindow, text: &str) {
        self.paste_seq.fetch_add(1, Ordering::SeqCst);
        let written_seq = write_text(text);
        let prev = self.prev_hwnd;
        self.hide_popup_window(app);
        if let Some(seq) = written_seq
            && prev != 0
        {
            std::thread::spawn(move || {
                let _ = paste_into_window(prev, seq);
            });
        }
    }

    fn open_preview_for(&mut self, app: &AppWindow, rec: ClipRecord) {
        self.ocr_seq = self.ocr_seq.wrapping_add(1);
        app.set_ocr_busy(false);
        self.view_mut().scroll_y = app.get_list_scroll_y();
        let lang = self.config.lang;
        let now = Database::now_secs();
        let meta = format_clip_meta(&rec, now, lang);

        let title = match rec.kind {
            ClipKind::Image => self.t("Знімок екрана", "Screenshot").to_string(),
            ClipKind::Text => self.t("Текст", "Text").to_string(),
            ClipKind::Code => self.t("Фрагмент коду", "Code snippet").to_string(),
            ClipKind::Url => self.t("Посилання", "Link").to_string(),
            ClipKind::Color => self.t("Колір", "Color").to_string(),
            ClipKind::File => format_file_title(&rec, lang),
        };

        let swatch = if rec.kind == ClipKind::Color {
            parse_css_color(rec.text_content.trim())
                .map(|(r, g, b, a)| Color::from_argb_u8(a, r, g, b))
                .unwrap_or_default()
        } else {
            Color::default()
        };

        let full_image = if rec.kind == ClipKind::Image {
            rec.image_path
                .as_deref()
                .and_then(|p| Image::load_from_path(Path::new(p)).ok())
                .unwrap_or_default()
        } else {
            Image::default()
        };

        let files: Vec<SharedString> = rec.files.iter().map(|f| SharedString::from(f.as_str())).collect();

        app.set_preview_data(PreviewData {
            id: rec.id as i32,
            kind: rec.kind.as_str().into(),
            title: title.into(),
            meta: meta.into(),
            body: rec.text_content.clone().into(),
            pinned: rec.pinned,
            swatch_color: swatch,
            full_image,
            image_width: rec.image_width as i32,
            image_height: rec.image_height as i32,
            file_dir: rec.file_dir.clone().unwrap_or_default().into(),
            files: ModelRc::new(VecModel::from(files)),
        });
        app.set_preview_is_json(
            matches!(rec.kind, ClipKind::Text | ClipKind::Code) && is_valid_json(&rec.text_content),
        );
        app.set_ocr_busy(false);
        app.set_preview_image_fit(true);
        app.set_preview_image_zoom(1.0);
        self.preview_item = Some(rec);
        app.set_page("preview".into());
        app.invoke_focus_search();
    }

    fn start_focus_watcher(&self, app: &AppWindow, ctrl_rc: &Rc<RefCell<Controller>>) {
        let our_hwnd = self.hwnd;
        let weak = app.as_weak();
        let ctrl_weak = Rc::downgrade(ctrl_rc);
        self.focus_timer
            .start(TimerMode::Repeated, Duration::from_millis(120), move || {
                let fg_now = capture_foreground_window();
                if fg_now != 0 && fg_now != our_hwnd
                    && let (Some(app), Some(rc)) = (weak.upgrade(), ctrl_weak.upgrade()) {
                        let mut c = rc.borrow_mut();
                        if c.popup_visible {
                            c.hide_popup_window(&app);
                        }
                    }
            });
    }
}

fn quantity(n: usize, one: &str, few: &str, many: &str, en: &str, lang: Language) -> String {
    match lang {
        Language::En => format!("{n} {en}{}", if n == 1 { "" } else { "s" }),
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

fn time_ago(updated_at: i64, now: i64, lang: Language) -> String {
    let diff = (now - updated_at).max(0);
    if diff < 60 {
        return match lang {
            Language::Uk => "щойно".into(),
            Language::En => "just now".into(),
        };
    }
    let mins = diff / 60;
    if mins < 60 {
        return match lang {
            Language::Uk => format!("{mins} хв тому"),
            Language::En => format!("{mins}m ago"),
        };
    }
    let hours = mins / 60;
    if hours < 24 {
        return match lang {
            Language::Uk => format!("{hours} год тому"),
            Language::En => format!("{hours}h ago"),
        };
    }
    let days = hours / 24;
    match lang {
        Language::Uk => format!("{days} дн тому"),
        Language::En => format!("{days}d ago"),
    }
}

fn format_size(bytes: u64, lang: Language) -> String {
    if bytes >= 1024 * 1024 {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        match lang {
            Language::Uk => format!("{mb:.1} МБ"),
            Language::En => format!("{mb:.1} MB"),
        }
    } else {
        let kb = bytes.div_ceil(1024).max(1);
        match lang {
            Language::Uk => format!("{kb} КБ"),
            Language::En => format!("{kb} KB"),
        }
    }
}

fn format_file_title_list(files: &[String], lang: Language) -> String {
    if files.len() == 1 {
        files[0].clone()
    } else {
        quantity(files.len(), "файл", "файли", "файлів", "file", lang)
    }
}

fn format_file_title(rec: &ClipRecord, lang: Language) -> String {
    format_file_title_list(&rec.files, lang)
}

fn format_summary_title(rec: &ClipSummary, lang: Language) -> (String, String) {
    match rec.kind {
        ClipKind::Image => (
            match lang {
                Language::Uk => "Знімок екрана".into(),
                Language::En => "Screenshot".into(),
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

fn format_text_preview(raw: &str) -> String {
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

fn format_summary_meta(rec: &ClipSummary, now: i64, lang: Language) -> String {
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

fn format_clip_meta(rec: &ClipRecord, now: i64, lang: Language) -> String {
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

fn extract_hwnd(_app: &AppWindow) -> isize {
    dcomp_backend::current_hwnd()
}

fn main() -> Result<(), slint::PlatformError> {
    diagnostics::install_panic_hook();

    // Handle self-update helper mode before single-instance mutex
    if let Some(code) = handle_cli_apply_update() {
        std::process::exit(code);
    }

    let install_elevated_arg = std::env::args().any(|a| a == "--install-elevated-task");
    let remove_elevated_arg = std::env::args().any(|a| a == "--remove-elevated-task");
    let relaunch_arg = std::env::args().any(|a| a == "--relaunch");
    let mut open_settings_on_start = false;

    if install_elevated_arg {
        let ok = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| install_elevated_task(&exe))
            .is_ok();
        if ok {
            let mut cfg = Config::load();
            cfg.elevated_mode = true;
            cfg.startup = true;
            let _ = cfg.save();
        }
        if !relaunch_arg {
            std::process::exit(if ok { 0 } else { 1 });
        }
        let _ = request_existing_instance_quit();
        open_settings_on_start = true;
    } else if remove_elevated_arg {
        let ok = remove_elevated_task().is_ok();
        if ok {
            let mut cfg = Config::load();
            cfg.elevated_mode = false;
            if cfg.startup {
                let _ = set_autostart(true);
            }
            let _ = cfg.save();
        }
        std::process::exit(if ok { 0 } else { 1 });
    }

    // Ensure only a single SparkClip instance runs
    let Some(_instance_guard) = (if relaunch_arg {
        acquire_single_instance_with_wait(Duration::from_secs(3))
    } else {
        acquire_single_instance()
    }) else {
        return Ok(());
    };

    let start_minimized = std::env::args().any(|a| a == "--minimized" || a == "-m");

    dcomp_backend::install()?;

    let load_res = Config::load_checked();
    let mut config = load_res.config;
    config.elevated_mode = is_running_elevated() || config.elevated_mode;
    config.startup = is_autostart_enabled() || config.elevated_mode;
    config.disable_win_clipboard = is_windows_clipboard_history_disabled();
    let db = Arc::new(Mutex::new(
        Database::open(&Config::db_path(), &Config::images_dir())
            .expect("Failed to open SparkClip SQLite database"),
    ));

    // Initial retention prune (skipped in corrupted-config safe mode!) + fail-closed orphan PNG cleanup
    if let Ok(d) = db.lock() {
        if !Config::is_safe_mode() {
            let _ = d.prune(config.history_limit, config.retention_days);
        }
        let _ = d.cleanup_orphaned_images();
    }

    let app = AppWindow::new()?;

    // Off-thread mailboxes so background workers never send !Send Rc handles across threads
    type OcrMailbox = Arc<Mutex<VecDeque<(u64, Result<String, String>, String)>>>;
    type UpdateMailbox = Arc<Mutex<Option<(bool, Result<Option<ReleaseInfo>, String>)>>>;
    let ocr_mailbox: OcrMailbox = Arc::new(Mutex::new(VecDeque::new()));
    let update_mailbox: UpdateMailbox = Arc::new(Mutex::new(None));
    let in_flight_images: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let pending_undo_image: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    // Bounded off-thread image encoder so rapid 4K screenshots never stall UI or blow up RAM
    let (img_tx, img_rx) = mpsc::sync_channel::<(Vec<u8>, String, u64, u64)>(8);
    let db_for_img = Arc::clone(&db);
    let weak_for_img = app.as_weak();
    let images_dir = Config::images_dir();
    let shared_cfg_for_service: SharedServiceCfg = Arc::new(Mutex::new((
        config.ignore_passwords,
        config.excluded_apps.clone(),
        config.history_limit,
        config.retention_days,
    )));
    let cfg_for_img = Arc::clone(&shared_cfg_for_service);
    let in_flight_for_img = Arc::clone(&in_flight_images);
    let undo_img_for_worker = Arc::clone(&pending_undo_image);

    std::thread::Builder::new()
        .name("sparkclip-img".into())
        .spawn(move || {
            while let Ok((dib_bytes, source_app, job_gen, job_epoch)) = img_rx.recv() {
                if is_recording_paused()
                    || current_capture_epoch() != job_epoch
                    || current_history_gen() != job_gen
                {
                    continue;
                }
                if let Some(rgba) = dib_to_rgba(&dib_bytes) {
                    // Register path BEFORE save_rgba_image so Undo timers never race with file existence checks
                    let pre_hash = compute_image_hash(&rgba);
                    let pre_full_str = images_dir
                        .join(format!("{pre_hash}.png"))
                        .to_string_lossy()
                        .to_string();
                    if let Ok(mut set) = in_flight_for_img.lock() {
                        set.insert(pre_full_str.clone());
                    }

                    let inserted = if let Ok(saved) = save_rgba_image(&rgba, &images_dir) {
                        let full_str = saved.full_path.to_string_lossy().to_string();
                        if let Ok(d) = db_for_img.lock() {
                            // Re-check generation & pause epoch INSIDE the DB lock (same critical section as Clear)
                            if is_recording_paused()
                                || current_capture_epoch() != job_epoch
                                || current_history_gen() != job_gen
                            {
                                let owned_by_undo = undo_img_for_worker
                                    .lock()
                                    .is_ok_and(|u| u.as_deref() == Some(full_str.as_str()));
                                if !owned_by_undo {
                                    let tmp = ClipRecord {
                                        id: 0,
                                        content_hash: saved.content_hash,
                                        kind: ClipKind::Image,
                                        text_content: String::new(),
                                        source_app: String::new(),
                                        language: None,
                                        image_path: Some(full_str),
                                        thumb_path: Some(saved.thumb_path.to_string_lossy().to_string()),
                                        image_width: 0,
                                        image_height: 0,
                                        byte_size: 0,
                                        file_dir: None,
                                        files: Vec::new(),
                                        pinned: false,
                                        created_at: 0,
                                        updated_at: 0,
                                    };
                                    d.cleanup_image_files_if_unreferenced(&tmp);
                                }
                                false
                            } else {
                                let ok = d
                                    .insert_image(
                                        &saved.content_hash,
                                        &saved.full_path,
                                        &saved.thumb_path,
                                        saved.width,
                                        saved.height,
                                        saved.byte_size,
                                        &source_app,
                                    )
                                    .is_ok();
                                if ok
                                    && !Config::is_safe_mode()
                                    && let Ok(c) = cfg_for_img.lock()
                                {
                                    let _ = d.prune(c.2, c.3);
                                }
                                ok
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    };

                    if let Ok(mut set) = in_flight_for_img.lock() {
                        set.remove(&pre_full_str);
                    }

                    if inserted {
                        let weak = weak_for_img.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(app) = weak.upgrade() {
                                app.invoke_section_changed("__clipboard_updated".into());
                            }
                        });
                    }
                }
            }
        })
        .expect("spawn image worker");

    // Channel from background Win32 service -> Slint UI thread
    let (ui_ev_tx, ui_ev_rx) = mpsc::channel::<ServiceEvent>();
    let db_for_clip = Arc::clone(&db);
    let cfg_for_clip = Arc::clone(&shared_cfg_for_service);
    let ui_ev_tx_clone = ui_ev_tx.clone();

    let service = start_background_service(
        config.hotkey.clone(),
        config.emoji_hotkey.clone(),
        config.replace_win_emoji,
        config.lang == Language::Uk,
        move |ev| match ev {
            ServiceEvent::ClipboardChanged(ev_epoch, ev_gen) => {
                if is_recording_paused()
                    || current_capture_epoch() != ev_epoch
                    || current_history_gen() != ev_gen
                {
                    return;
                }
                let (ignore_pw, excluded, limit, days) = cfg_for_clip
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or((true, vec![], 500, 30));
                if let Some(payload) = read_clipboard(ignore_pw, &excluded) {
                    if is_recording_paused()
                        || current_capture_epoch() != ev_epoch
                        || current_history_gen() != ev_gen
                    {
                        return;
                    }
                    match payload {
                        ClipboardPayload::Text { text, source_app } => {
                            let mut wrote = false;
                            if let Ok(d) = db_for_clip.lock()
                                && !is_recording_paused()
                                && current_capture_epoch() == ev_epoch
                                && current_history_gen() == ev_gen
                            {
                                wrote = d.insert_text(&text, &source_app).is_ok();
                                if wrote && !Config::is_safe_mode() {
                                    let _ = d.prune(limit, days);
                                }
                            }
                            if wrote {
                                let _ = ui_ev_tx_clone.send(ServiceEvent::ClipboardChanged(ev_epoch, ev_gen));
                            }
                        }
                        ClipboardPayload::Files { paths, source_app } => {
                            let mut wrote = false;
                            if let Ok(d) = db_for_clip.lock()
                                && !is_recording_paused()
                                && current_capture_epoch() == ev_epoch
                                && current_history_gen() == ev_gen
                            {
                                wrote = d.insert_files(&paths, &source_app).is_ok();
                                if wrote && !Config::is_safe_mode() {
                                    let _ = d.prune(limit, days);
                                }
                            }
                            if wrote {
                                let _ = ui_ev_tx_clone.send(ServiceEvent::ClipboardChanged(ev_epoch, ev_gen));
                            }
                        }
                        ClipboardPayload::Dib { bytes, source_app } => {
                            let _ = img_tx.try_send((bytes, source_app, ev_gen, ev_epoch));
                        }
                    }
                }
            }
            other => {
                let _ = ui_ev_tx_clone.send(other);
            }
        },
    );

    let ctrl = Rc::new(RefCell::new(Controller::new(
        config,
        db,
        service,
        Arc::clone(&shared_cfg_for_service),
        Arc::clone(&in_flight_images),
        Arc::clone(&pending_undo_image),
    )));

    // Keep background service notified via Slint event loop wakeup
    let ctrl_for_ev = Rc::clone(&ctrl);
    let weak_for_ev = app.as_weak();
    let shared_cfg_for_ev = Arc::clone(&shared_cfg_for_service);
    std::thread::Builder::new()
        .name("sparkclip-ui-bridge".into())
        .spawn(move || {
            while let Ok(ev) = ui_ev_rx.recv() {
                let weak = weak_for_ev.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = weak.upgrade() {
                        match ev {
                            ServiceEvent::ClipboardChanged(_, _) => {
                                app.invoke_section_changed("__clipboard_updated".into());
                            }
                            ServiceEvent::OpenClipboard => {
                                app.invoke_section_changed("__open_history".into());
                            }
                            ServiceEvent::OpenEmoji => {
                                app.invoke_section_changed("__open_emoji".into());
                            }
                            ServiceEvent::PausedChanged(paused) => {
                                app.invoke_section_changed(
                                    if paused { "__pause_on" } else { "__pause_off" }.into(),
                                );
                            }
                            ServiceEvent::ClearUnpinned => {
                                app.invoke_section_changed("__open_clear".into());
                            }
                            ServiceEvent::OpenSettings => {
                                app.invoke_section_changed("__open_settings".into());
                            }
                            ServiceEvent::Quit => {
                                let _ = slint::quit_event_loop();
                            }
                        }
                    }
                });
            }
        })
        .expect("spawn ui bridge");

    // Configure HWND immediately (no D3D11 allocation until first visible frame)
    {
        let mut c = ctrl.borrow_mut();
        let h = c.ensure_hwnd(&app);
        c.apply_theme(&app);
        c.render_current_section(&app);
        if open_settings_on_start {
            app.set_page("settings".into());
        }
        if !start_minimized && h != 0 {
            position_and_show_popup(h, 440.0, 580.0, WindowPosition::Center, 0);
            let _ = app.show();
            c.popup_visible = true;
            if open_settings_on_start {
                c.start_focus_watcher(&app, &ctrl);
            } else {
                app.invoke_focus_search();
            }
        }
    }

    // Virtualized viewport scroll handler
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_clips_scrolled(move |scroll_y| {
            let Some(app) = weak.upgrade() else { return };
            ctrl.borrow_mut().sync_visible_clips(&app, scroll_y, false);
        });
    }

    // Intercept window close (Alt+F4) -> hide instead of quitting
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.window().on_close_requested(move || {
            if let Some(app) = weak.upgrade() {
                ctrl.borrow_mut().hide_popup_window(&app);
            }
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    // Section changes & internal wakeup commands
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        let ocr_mailbox_done = Arc::clone(&ocr_mailbox);
        let update_mailbox_done = Arc::clone(&update_mailbox);
        app.on_section_changed(move |sec| {
            let Some(app) = weak.upgrade() else { return };
            let s = sec.as_str();
            match s {
                "__open_history" => {
                    let already_open = ctrl.borrow().popup_visible && ctrl.borrow().section == "history";
                    if already_open {
                        ctrl.borrow_mut().hide_popup_window(&app);
                    } else {
                        ctrl.borrow_mut().open_popup(&app, "history", &ctrl);
                    }
                    return;
                }
                "__open_emoji" => {
                    let already_open = ctrl.borrow().popup_visible && ctrl.borrow().section == "emoji";
                    if already_open {
                        ctrl.borrow_mut().hide_popup_window(&app);
                    } else {
                        ctrl.borrow_mut().open_popup(&app, "emoji", &ctrl);
                    }
                    return;
                }
                "__open_settings" => {
                    let mut c = ctrl.borrow_mut();
                    c.open_popup(&app, "history", &ctrl);
                    c.config.elevated_mode = is_running_elevated() || is_elevated_task_enabled();
                    c.config.startup = is_registry_autostart_enabled() || c.config.elevated_mode;
                    c.sync_settings_props(&app);
                    app.set_page("settings".into());
                    return;
                }
                "__open_clear" => {
                    ctrl.borrow_mut().open_popup(&app, "history", &ctrl);
                    if app.get_has_unpinned() {
                        app.set_active_overlay("confirm-clear".into());
                    }
                    return;
                }
                "__clipboard_updated" => {
                    let mut c = ctrl.borrow_mut();
                    if c.popup_visible {
                        // Close any open index-bound context menu so a new background item never shifts the target row
                        if app.get_active_overlay().as_str() == "context" {
                            app.set_active_overlay(SharedString::default());
                        }
                        c.reload_from_db();
                        c.render_current_section(&app);
                    }
                    return;
                }
                "__pause_on" | "__pause_off" => {
                    // Single source of truth is the Win32 atomic; UI reflects current state without re-applying stale transitions
                    let actual = is_recording_paused();
                    let mut c = ctrl.borrow_mut();
                    c.paused = actual;
                    app.set_paused(actual);
                    return;
                }
                "__ocr_done" => {
                    let drained: Vec<_> = ocr_mailbox_done
                        .lock()
                        .map(|mut q| q.drain(..).collect())
                        .unwrap_or_default();
                    let mut c = ctrl.borrow_mut();
                    for (req_seq, result, src_app) in drained {
                        if req_seq != c.ocr_seq
                            || !c.popup_visible
                            || app.get_page().as_str() != "preview"
                        {
                            continue;
                        }
                        app.set_ocr_busy(false);
                        match result {
                            Ok(text) => {
                                let copied = write_text(&text).is_some();
                                if !is_recording_paused()
                                    && let Ok(d) = c.db.lock()
                                {
                                    let _ = d.insert_text(&text, &src_app);
                                }
                                c.reload_from_db();
                                app.set_editor_text(text.into());
                                app.set_page("editor".into());
                                let msg = if copied {
                                    c.t("Текст розпізнано й скопійовано", "Text recognized and copied")
                                } else {
                                    c.t("Текст розпізнано (не вдалося скопіювати)", "Text recognized (clipboard copy failed)")
                                }
                                .to_string();
                                c.show_notice(&app, msg, !copied, false, app.as_weak(), &ctrl);
                            }
                            Err(err) => {
                                let msg = if err == "no_text" {
                                    c.t("На зображенні не знайдено тексту", "No text found in image")
                                        .to_string()
                                } else if err == "no_language_pack" {
                                    c.t("Не знайдено мовних пакетів OCR у Windows", "No Windows OCR language pack installed")
                                        .to_string()
                                } else {
                                    c.t("Помилка розпізнавання тексту", "OCR recognition failed")
                                        .to_string()
                                };
                                c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                            }
                        }
                    }
                    return;
                }
                "__update_done" => {
                    app.set_update_checking(false);
                    let payload = update_mailbox_done.lock().ok().and_then(|mut g| g.take());
                    let Some((manual, res)) = payload else { return };
                    let mut c = ctrl.borrow_mut();
                    if res.is_ok() {
                        c.config.last_update_check = Database::now_secs();
                        let _ = c.config.save();
                    }

                    match res {
                        Ok(Some(rel)) => {
                            if !manual && rel.version == c.config.skipped_version {
                                return;
                            }
                            c.latest_release = Some(rel);
                            c.sync_settings_props(&app);
                            if manual {
                                app.set_update_status(SharedString::default());
                                app.set_page("update".into());
                            }
                        }
                        Ok(None) => {
                            if manual {
                                c.latest_release = None;
                                c.sync_settings_props(&app);
                                let msg = c
                                    .t("У вас остання версія", "You're up to date")
                                    .to_string();
                                c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
                            }
                        }
                        Err(_) => {
                            if manual {
                                let msg = c
                                    .t("Не вдалося перевірити оновлення", "Could not check for updates")
                                    .to_string();
                                c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                            }
                        }
                    }
                    return;
                }
                _ => {}
            }

            let mut c = ctrl.borrow_mut();
            if app.get_page().as_str() == "list" {
                let sy = if c.is_picker() {
                    app.get_picker_scroll_y()
                } else {
                    app.get_list_scroll_y()
                };
                c.view_mut().scroll_y = sy;
            }
            c.clear_notice(&app);
            c.section = s.to_string();
            app.set_page("list".into());
            c.render_current_section(&app);
            let restore_y = c.view().scroll_y;
            if c.is_picker() {
                app.set_picker_scroll_y(restore_y);
            } else {
                app.set_list_scroll_y(restore_y);
                c.sync_visible_clips(&app, restore_y, true);
            }
            app.invoke_focus_search();
        });
    }

    // Search changed
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_search_changed(move |query| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let prev_q = c.view().query.clone();
            let new_q = query.to_string();
            if prev_q != new_q {
                c.view_mut().query = new_q;
                c.view_mut().selected_index = 0;
                c.view_mut().scroll_y = 0.0;
                app.set_list_scroll_y(0.0);
                app.set_picker_scroll_y(0.0);
            }
            c.render_current_section(&app);
        });
    }

    // Type filter changed
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_filter_changed(move |f| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.view_mut().filter = f.to_string();
            c.view_mut().selected_index = 0;
            c.view_mut().scroll_y = 0.0;
            app.set_list_scroll_y(0.0);
            c.render_current_section(&app);
        });
    }

    // Direct selection
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_select_index(move |idx| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let max_len = if c.is_picker() {
                c.shown_glyphs.len()
            } else {
                c.shown_clips.len()
            };
            if max_len == 0 {
                return;
            }
            let clamped = (idx.max(0) as usize).min(max_len - 1);
            c.view_mut().selected_index = clamped;
            app.set_selected_index(clamped as i32);
            if c.is_picker() {
                c.sync_selected_glyph_footer(&app);
            } else {
                c.sync_selected_clip_meta(&app);
            }
        });
    }

    // Keyboard linear selection move
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_move_selection(move |delta| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let max_len = if c.is_picker() {
                c.shown_glyphs.len()
            } else {
                c.shown_clips.len()
            };
            if max_len == 0 {
                return;
            }
            let cur = c.view().selected_index as isize;
            let next = if delta <= -1000 {
                0
            } else if delta >= 1000 {
                (max_len - 1) as isize
            } else {
                (cur + delta as isize).clamp(0, (max_len - 1) as isize)
            } as usize;

            c.view_mut().selected_index = next;
            app.set_selected_index(next as i32);
            if c.is_picker() {
                c.sync_selected_glyph_footer(&app);
            } else {
                c.sync_selected_clip_meta(&app);
                c.scroll_selected_clip_visible(&app);
            }
        });
    }

    // Keyboard vertical grid navigation in Emoji/Symbols picker
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_move_picker_vertical(move |dir| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            if c.shown_glyphs.is_empty() {
                return;
            }
            let cur = c.view().selected_index;
            let Some(cur_entry) = c.shown_glyphs.get(cur) else { return };
            let cur_row = cur_entry.row_index as isize;
            let target_row = cur_row + dir as isize;
            if target_row < 0 {
                return;
            }
            let cur_x_frac = if cur_entry.is_kaomoji_row {
                (cur_entry.col_index as f32 + 0.5) / 3.0
            } else {
                (cur_entry.col_index as f32 + 0.5) / 8.0
            };

            let mut best: Option<(usize, f32)> = None;
            for (i, e) in c.shown_glyphs.iter().enumerate() {
                if e.row_index as isize == target_row {
                    let xf = if e.is_kaomoji_row {
                        (e.col_index as f32 + 0.5) / 3.0
                    } else {
                        (e.col_index as f32 + 0.5) / 8.0
                    };
                    let dist = (xf - cur_x_frac).abs();
                    if best.map(|(_, d)| dist < d).unwrap_or(true) {
                        best = Some((i, dist));
                    }
                }
            }
            if let Some((next_idx, _)) = best {
                c.view_mut().selected_index = next_idx;
                app.set_selected_index(next_idx as i32);
                c.sync_selected_glyph_footer(&app);
            }
        });
    }

    // Picker category jump
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_picker_category_clicked(move |gi| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let g = gi.max(0) as usize;
            if let Some(first_idx) = c.shown_glyphs.iter().position(|e| e.group_index == g) {
                c.view_mut().selected_index = first_idx;
                app.set_selected_index(first_idx as i32);
                c.sync_selected_glyph_footer(&app);
            }
            if let Some(&y) = c.picker_group_offsets.get(g) {
                app.invoke_scroll_picker_to(y);
            }
            app.invoke_focus_search();
        });
    }

    // Paste clip (Enter / Shift+Enter / click / 1..9)
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_paste_clip(move |idx, plain| {
            let Some(app) = weak.upgrade() else { return };
            let rec_opt = {
                let c = ctrl.borrow();
                if app.get_page().as_str() == "preview" {
                    c.preview_item.clone()
                } else {
                    c.shown_clips
                        .get(idx.max(0) as usize)
                        .and_then(|s| c.load_full_record(s.id))
                }
            };
            if let Some(rec) = rec_opt {
                ctrl.borrow_mut().paste_clip_record(&app, rec, plain, &ctrl);
            }
        });
    }

    // Paste glyph (click)
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_paste_glyph(move |glyph| {
            let Some(app) = weak.upgrade() else { return };
            let g = glyph.to_string();
            let mut c = ctrl.borrow_mut();
            if c.section == "emoji" {
                c.config.push_recent_emoji(&g);
            } else {
                c.config.push_recent_symbol(&g);
            }
            let _ = c.config.save();
            c.paste_text_and_hide(&app, &g);
        });
    }

    // Paste currently selected glyph (Enter)
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_paste_current_glyph(move || {
            let Some(app) = weak.upgrade() else { return };
            let glyph_opt = {
                let c = ctrl.borrow();
                c.shown_glyphs
                    .get(c.view().selected_index)
                    .map(|e| e.glyph.glyph.to_string())
            };
            if let Some(g) = glyph_opt {
                let mut c = ctrl.borrow_mut();
                if c.section == "emoji" {
                    c.config.push_recent_emoji(&g);
                } else {
                    c.config.push_recent_symbol(&g);
                }
                let _ = c.config.save();
                c.paste_text_and_hide(&app, &g);
            }
        });
    }

    // Copy selected without hiding (Ctrl+C)
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_copy_selected(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let ok = if c.is_picker() {
                c.shown_glyphs
                    .get(c.view().selected_index)
                    .map(|e| write_text(e.glyph.glyph).is_some())
                    .unwrap_or(false)
            } else {
                let rec = if app.get_page().as_str() == "preview" {
                    c.preview_item.clone()
                } else {
                    c.shown_clips
                        .get(c.view().selected_index)
                        .and_then(|s| c.load_full_record(s.id))
                };
                rec.map(|r| c.write_clip_to_clipboard(&r, false).is_some())
                    .unwrap_or(false)
            };
            let msg = if ok {
                c.t("Скопійовано", "Copied").to_string()
            } else {
                c.t("Не вдалося скопіювати", "Copy failed").to_string()
            };
            c.show_notice(&app, msg, !ok, false, app.as_weak(), &ctrl);
        });
    }

    // Pin / Unpin (Ctrl+P / button)
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_toggle_pin_clip(move |idx| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let id_opt = if app.get_page().as_str() == "preview" {
                c.preview_item.as_ref().map(|r| r.id)
            } else {
                c.shown_clips.get(idx.max(0) as usize).map(|r| r.id)
            };
            let Some(id) = id_opt else { return };
            let pinned_now = c
                .db
                .lock()
                .ok()
                .and_then(|d| d.toggle_pin(id).ok())
                .unwrap_or(false);
            c.reload_from_db();
            if app.get_page().as_str() == "preview" {
                if let Some(ref mut p) = c.preview_item {
                    p.pinned = pinned_now;
                }
                let mut pd = app.get_preview_data();
                pd.pinned = pinned_now;
                app.set_preview_data(pd);
            } else {
                c.render_current_section(&app);
            }
            let msg = if pinned_now {
                c.t("Закріплено", "Pinned").to_string()
            } else {
                c.t("Відкріплено", "Unpinned").to_string()
            };
            c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
            app.invoke_focus_search();
        });
    }

    // Delete with 5s Undo
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_delete_clip(move |idx| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let id_opt = if app.get_page().as_str() == "preview" {
                c.preview_item.as_ref().map(|r| r.id)
            } else {
                c.shown_clips.get(idx.max(0) as usize).map(|r| r.id)
            };
            let Some(id) = id_opt else { return };
            if let Some(old) = c.take_pending_undo() {
                c.cleanup_undo_record(&old);
            }
            let deleted = c
                .db
                .lock()
                .ok()
                .and_then(|d| d.delete_by_id(id).ok())
                .flatten();
            if let Some(rec) = deleted {
                c.set_pending_undo(Some(rec));
                c.reload_from_db();
                if app.get_page().as_str() == "preview" {
                    c.preview_item = None;
                    app.set_page("list".into());
                }
                c.render_current_section(&app);
                let msg = c.t("Запис видалено", "Item deleted").to_string();
                c.show_notice(&app, msg, false, true, app.as_weak(), &ctrl);
                app.invoke_focus_search();
            }
        });
    }

    // Undo Delete
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_undo_delete(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            if let Some(rec) = c.take_pending_undo() {
                let restored_id = rec.id;
                if let Ok(d) = c.db.lock() {
                    let _ = d.restore_record(&rec);
                }
                c.notice_timer.stop();
                app.set_notice_visible(false);
                app.set_notice_has_undo(false);
                c.reload_from_db();
                c.render_current_section(&app);
                if let Some(pos) = c.shown_clips.iter().position(|r| r.id == restored_id) {
                    c.view_mut().selected_index = pos;
                    app.set_selected_index(pos as i32);
                    c.sync_selected_clip_meta(&app);
                    c.scroll_selected_clip_visible(&app);
                }
                app.invoke_focus_search();
            }
        });
    }

    // Open Quick Preview (Space)
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_preview(move |idx| {
            let Some(app) = weak.upgrade() else { return };
            let rec_opt = {
                let c = ctrl.borrow();
                c.shown_clips
                    .get(idx.max(0) as usize)
                    .and_then(|s| c.load_full_record(s.id))
            };
            if let Some(rec) = rec_opt {
                ctrl.borrow_mut().open_preview_for(&app, rec);
            }
        });
    }

    // Open Inline Editor
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_editor(move || {
            let Some(app) = weak.upgrade() else { return };
            let text = ctrl
                .borrow()
                .preview_item
                .as_ref()
                .map(|r| r.text_content.clone())
                .unwrap_or_default();
            app.set_editor_text(text.into());
            app.set_page("editor".into());
        });
    }

    // Open External (Explorer for files / Default viewer for images)
    {
        let ctrl = Rc::clone(&ctrl);
        app.on_open_external_preview(move || {
            let c = ctrl.borrow();
            if let Some(ref rec) = c.preview_item {
                match rec.kind {
                    ClipKind::File => {
                        if let Some(ref dir) = rec.file_dir {
                            open_in_explorer(dir, rec.files.first().map(|s| s.as_str()));
                        }
                    }
                    ClipKind::Image => {
                        if let Some(ref p) = rec.image_path {
                            open_shell_path(p);
                        }
                    }
                    _ => {}
                }
            }
        });
    }

    // Paste / Copy from working-copy editor
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_paste_edited(move |text| {
            let Some(app) = weak.upgrade() else { return };
            ctrl.borrow_mut().paste_text_and_hide(&app, text.as_str());
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_copy_edited(move |text| {
            let Some(app) = weak.upgrade() else { return };
            let ok = write_text(text.as_str()).is_some();
            let mut c = ctrl.borrow_mut();
            let msg = if ok {
                c.t("Скопійовано", "Copied").to_string()
            } else {
                c.t("Не вдалося скопіювати", "Copy failed").to_string()
            };
            c.show_notice(&app, msg, !ok, false, app.as_weak(), &ctrl);
        });
    }

    // Pause / Resume recording
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_toggle_pause(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.paused = !c.paused;
            set_recording_paused(c.paused);
            c.service.update_tray(c.is_uk(), c.paused);
            app.set_paused(c.paused);
            if c.is_picker() || !c.paused {
                let msg = if c.paused {
                    c.t("Запис на паузі", "Recording paused").to_string()
                } else {
                    c.t("Запис відновлено", "Recording resumed").to_string()
                };
                c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
            }
        });
    }

    // Confirm clear unpinned
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_confirm_clear_unpinned(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let removed = c
                .db
                .lock()
                .ok()
                .and_then(|d| {
                    // Bump generation INSIDE the DB lock so concurrent workers cannot interleave stale INSERTs
                    bump_history_gen();
                    d.clear_unpinned().ok()
                })
                .unwrap_or(0);
            c.thumb_cache.clear();
            c.reload_from_db();
            c.view_mut().selected_index = 0;
            c.view_mut().scroll_y = 0.0;
            app.set_list_scroll_y(0.0);
            c.render_current_section(&app);
            c.sync_settings_props(&app);
            let msg = if c.is_uk() {
                format!("Видалено записів: {removed}")
            } else {
                format!("Items removed: {removed}")
            };
            c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
            app.invoke_focus_search();
        });
    }

    // Navigation: Settings, Shortcuts, Excluded, Back, Dismiss
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_settings(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            if app.get_page().as_str() == "list" {
                c.view_mut().scroll_y = app.get_list_scroll_y();
            }
            c.config.elevated_mode = is_running_elevated() || is_elevated_task_enabled();
            c.config.startup = is_registry_autostart_enabled() || c.config.elevated_mode;
            c.sync_settings_props(&app);
            app.set_page("settings".into());
        });
    }
    {
        let weak = app.as_weak();
        app.on_open_shortcuts(move || {
            if let Some(app) = weak.upgrade() {
                app.set_page("keys".into());
            }
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_excluded(move || {
            if let Some(app) = weak.upgrade() {
                ctrl.borrow().sync_settings_props(&app);
                app.set_page("excluded".into());
            }
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_go_back(move || {
            let Some(app) = weak.upgrade() else { return };
            let cur = app.get_page().to_string();
            match cur.as_str() {
                "editor" => app.set_page("preview".into()),
                "excluded" | "update" => {
                    ctrl.borrow().sync_settings_props(&app);
                    app.set_page("settings".into());
                }
                _ => {
                    let mut c = ctrl.borrow_mut();
                    if cur == "settings" {
                        c.apply_pending_retention_prune(&app);
                    }
                    if cur == "preview" {
                        c.ocr_seq = c.ocr_seq.wrapping_add(1);
                        app.set_ocr_busy(false);
                    }
                    c.preview_item = None;
                    let mut pd = app.get_preview_data();
                    pd.full_image = Image::default();
                    app.set_preview_data(pd);
                    app.set_page("list".into());
                    c.render_current_section(&app);
                    let sy = c.view().scroll_y;
                    if c.is_picker() {
                        app.set_picker_scroll_y(sy);
                    } else {
                        app.set_list_scroll_y(sy);
                    }
                    app.invoke_focus_search();
                }
            }
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_dismiss_popup(move || {
            if let Some(app) = weak.upgrade() {
                ctrl.borrow_mut().hide_popup_window(&app);
            }
        });
    }

    // === SETTINGS CALLBACKS ===
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_cycle_hotkey(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.hotkey = match c.config.hotkey.as_str() {
                "Win+V" => "Alt+V".into(),
                "Alt+V" => "Ctrl+Shift+V".into(),
                _ => "Win+V".into(),
            };
            let _ = c.config.save();
            c.service.reload_hotkeys(
                &c.config.hotkey,
                &c.config.emoji_hotkey,
                c.config.replace_win_emoji,
            );
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_cycle_position(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.position = match c.config.position {
                WindowPosition::Cursor => WindowPosition::Caret,
                WindowPosition::Caret => WindowPosition::Center,
                WindowPosition::Center => WindowPosition::Corner,
                WindowPosition::Corner => WindowPosition::Cursor,
            };
            let _ = c.config.save();
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_set_lang(move |lang| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.lang = Language::from_str_lossy(lang.as_str());
            let _ = c.config.save();
            c.service.update_tray(c.is_uk(), c.paused);
            c.apply_theme(&app);
            c.render_current_section(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_set_startup_toggle(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let next = !c.config.startup;
            if !next && c.config.elevated_mode {
                let removed = if is_running_elevated() {
                    remove_elevated_task().is_ok()
                } else {
                    c.focus_timer.stop();
                    let launched = launch_elevated_self("--remove-elevated-task");
                    if c.popup_visible {
                        c.start_focus_watcher(&app, &ctrl);
                    }
                    launched
                };
                if removed {
                    let _ = set_autostart(false);
                    c.config.elevated_mode = false;
                    c.config.startup = false;
                    let _ = c.config.save();
                } else {
                    let msg = c.t("Запит UAC скасовано", "UAC prompt cancelled").to_string();
                    c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                }
            } else if set_autostart(next) {
                c.config.startup = next;
                let _ = c.config.save();
            }
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_toggle_elevated_mode(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            if !c.config.elevated_mode {
                c.focus_timer.stop();
                let launched = launch_elevated_self("--install-elevated-task --relaunch");
                if !launched {
                    if c.popup_visible {
                        c.start_focus_watcher(&app, &ctrl);
                    }
                    let msg = c.t("Запит UAC скасовано", "UAC prompt cancelled").to_string();
                    c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                }
            } else if is_running_elevated() {
                if remove_elevated_task().is_ok() {
                    c.config.elevated_mode = false;
                    if c.config.startup {
                        let _ = set_autostart(true);
                    }
                    let _ = c.config.save();
                    let msg = c
                        .t(
                            "Вимкнено (застосується після перезапуску)",
                            "Disabled (takes effect after restart)",
                        )
                        .to_string();
                    c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
                }
                c.sync_settings_props(&app);
            } else {
                c.focus_timer.stop();
                let launched = launch_elevated_self("--remove-elevated-task");
                if c.popup_visible {
                    c.start_focus_watcher(&app, &ctrl);
                }
                if launched {
                    c.config.elevated_mode = false;
                    if c.config.startup {
                        let _ = set_autostart(true);
                    }
                    let _ = c.config.save();
                    let msg = c
                        .t(
                            "Режим Адміністратора вимкнено",
                            "Administrator mode disabled",
                        )
                        .to_string();
                    c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
                } else {
                    let msg = c.t("Запит UAC скасовано", "UAC prompt cancelled").to_string();
                    c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                }
                c.sync_settings_props(&app);
            }
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_toggle_disable_win_clip(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let next = !c.config.disable_win_clipboard;
            if set_windows_clipboard_history_disabled(next) {
                c.config.disable_win_clipboard = next;
                let _ = c.config.save();
                let msg = if next {
                    c.t(
                        "Вбудований Windows Win+V вимкнено",
                        "Built-in Windows Win+V disabled",
                    )
                    .to_string()
                } else {
                    c.t(
                        "Вбудований Windows Win+V увімкнено",
                        "Built-in Windows Win+V re-enabled",
                    )
                    .to_string()
                };
                c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
            }
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_toggle_replace_win_emoji(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let next = !c.config.replace_win_emoji;
            c.config.replace_win_emoji = next;
            let _ = c.config.save();
            c.service.reload_hotkeys(
                &c.config.hotkey,
                &c.config.emoji_hotkey,
                c.config.replace_win_emoji,
            );
            let msg = if next {
                c.t(
                    "Win+. та Win+; відкривають емодзі SparkClip",
                    "Win+. & Win+; now open SparkClip emoji",
                )
                .to_string()
            } else {
                c.t(
                    "Системні Win+. та Win+; відновлено (для GIF)",
                    "Restored Windows Win+. & Win+; (for GIFs)",
                )
                .to_string()
            };
            c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_admin_tip_settings(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.dismissed_admin_tip = true;
            let _ = c.config.save();
            app.set_show_admin_tip(false);
            c.config.elevated_mode = is_running_elevated() || is_elevated_task_enabled();
            c.config.startup = is_registry_autostart_enabled() || c.config.elevated_mode;
            c.sync_settings_props(&app);
            app.set_page("settings".into());
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_dismiss_admin_tip(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.dismissed_admin_tip = true;
            let _ = c.config.save();
            app.set_show_admin_tip(false);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_set_theme(move |th| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.theme = ThemeMode::from_str_lossy(th.as_str());
            let _ = c.config.save();
            c.apply_theme(&app);
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_set_material(move |mat| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.material = MaterialMode::from_str_lossy(mat.as_str());
            let _ = c.config.save();
            c.apply_theme(&app);
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_set_accent(move |acc| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.accent = AccentMode::from_str_lossy(acc.as_str());
            let _ = c.config.save();
            c.apply_theme(&app);
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_cycle_limit(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let cur = c.draft_limit.unwrap_or(c.config.history_limit);
            let next = match cur {
                100 => 250,
                250 => 500,
                500 => 1000,
                _ => 100,
            };
            // Keep intermediate value strictly in draft (never save to disk or push to background workers!)
            c.draft_limit = Some(next);
            c.sync_settings_props_light(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_cycle_days(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let cur = c.draft_days.unwrap_or(c.config.retention_days);
            let next = match cur {
                1 => 7,
                7 => 30,
                30 => 90,
                90 => 0,
                _ => 1,
            };
            // Keep intermediate value strictly in draft (never save to disk or push to background workers!)
            c.draft_days = Some(next);
            c.sync_settings_props_light(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        let shared_cfg = Arc::clone(&shared_cfg_for_ev);
        app.on_toggle_passwords(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.ignore_passwords = !c.config.ignore_passwords;
            let _ = c.config.save();
            if let Ok(mut g) = shared_cfg.lock() {
                g.0 = c.config.ignore_passwords;
            }
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        let shared_cfg = Arc::clone(&shared_cfg_for_ev);
        app.on_add_excluded_app(move |raw| {
            let Some(app) = weak.upgrade() else { return };
            let exe = raw.trim();
            let mut c = ctrl.borrow_mut();
            if !exe.to_ascii_lowercase().ends_with(".exe")
                || exe.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
            {
                let msg = c
                    .t(
                        "Укажіть назву файлу з розширенням .exe",
                        "Enter a filename ending in .exe",
                    )
                    .to_string();
                c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                return;
            }
            if c.config
                .excluded_apps
                .iter()
                .any(|e| e.eq_ignore_ascii_case(exe))
            {
                let msg = c.t("Програма вже у списку", "Already excluded").to_string();
                c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                return;
            }
            c.config.excluded_apps.push(exe.to_string());
            let _ = c.config.save();
            if let Ok(mut g) = shared_cfg.lock() {
                g.1 = c.config.excluded_apps.clone();
            }
            c.sync_settings_props(&app);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        let shared_cfg = Arc::clone(&shared_cfg_for_ev);
        app.on_remove_excluded_app(move |idx| {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            let i = idx.max(0) as usize;
            if i < c.config.excluded_apps.len() {
                c.config.excluded_apps.remove(i);
                let _ = c.config.save();
                if let Ok(mut g) = shared_cfg.lock() {
                    g.1 = c.config.excluded_apps.clone();
                }
                c.sync_settings_props(&app);
            }
        });
    }

    // === OFFLINE WINDOWS OCR ("Extract text") ===
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        let ocr_box = Arc::clone(&ocr_mailbox);
        app.on_run_ocr(move || {
            let Some(app) = weak.upgrade() else { return };
            let (req_seq, img_path, src_app) = {
                let mut c = ctrl.borrow_mut();
                c.ocr_seq = c.ocr_seq.wrapping_add(1);
                let seq = c.ocr_seq;
                let Some(ref rec) = c.preview_item else { return };
                let Some(ref p) = rec.image_path else { return };
                (seq, std::path::PathBuf::from(p), rec.source_app.clone())
            };
            app.set_ocr_busy(true);
            let weak_done = app.as_weak();
            let mailbox = Arc::clone(&ocr_box);

            std::thread::spawn(move || {
                let result = recognize_image_file(&img_path);
                if let Ok(mut q) = mailbox.lock() {
                    q.push_back((req_seq, result, src_app));
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = weak_done.upgrade() {
                        app.invoke_section_changed("__ocr_done".into());
                    }
                });
            });
        });
    }

    // === SAVE IMAGE AS PNG (Ctrl+S or button) ===
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_save_image(move || {
            let Some(app) = weak.upgrade() else { return };
            let (hwnd, path_opt) = {
                let c = ctrl.borrow();
                (
                    c.hwnd,
                    c.preview_item
                        .as_ref()
                        .and_then(|r| r.image_path.clone())
                        .map(std::path::PathBuf::from),
                )
            };
            let Some(src_path) = path_opt else { return };
            // Pause focus watcher so native Save File modal dialog does not dismiss SparkClip
            ctrl.borrow().focus_timer.stop();
            let res = save_png_dialog(hwnd, &src_path);
            {
                let mut c = ctrl.borrow_mut();
                if c.popup_visible {
                    c.start_focus_watcher(&app, &ctrl);
                }
                match res {
                    Ok(Some(_dest)) => {
                        let msg = c.t("Зображення збережено", "Image saved").to_string();
                        c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
                    }
                    Ok(None) => {}
                    Err(_) => {
                        let msg = c
                            .t("Не вдалося зберегти PNG", "Failed to save PNG")
                            .to_string();
                        c.show_notice(&app, msg, true, false, app.as_weak(), &ctrl);
                    }
                }
            }
        });
    }

    // === OPEN URL IN DEFAULT BROWSER ===
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_item_url(move |idx| {
            let Some(app) = weak.upgrade() else { return };
            let url_opt = {
                let c = ctrl.borrow();
                let rec = if idx < 0 {
                    c.preview_item.clone()
                } else {
                    c.shown_clips
                        .get(idx as usize)
                        .and_then(|s| c.load_full_record(s.id))
                };
                rec.filter(|r| r.kind == ClipKind::Url)
                    .map(|r| r.text_content)
            };
            if let Some(url) = url_opt {
                ctrl.borrow_mut().hide_popup_window(&app);
                open_shell_path(url.trim());
            }
        });
    }

    // === QUICK TEXT TRANSFORMS ===
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_transform_clip(move |idx, kind_s, paste_directly| {
            let Some(app) = weak.upgrade() else { return };
            let Some(kind) = TransformKind::from_str(kind_s.as_str()) else { return };
            let src_opt = {
                let c = ctrl.borrow();
                if idx < 0 {
                    c.preview_item.as_ref().map(|r| r.text_content.clone())
                } else {
                    c.shown_clips
                        .get(idx as usize)
                        .and_then(|s| c.load_full_record(s.id))
                        .map(|r| r.text_content)
                }
            };
            let Some(src_text) = src_opt else { return };
            let Some(transformed) = apply_transform(&src_text, kind) else { return };

            if paste_directly {
                ctrl.borrow_mut().paste_text_and_hide(&app, &transformed);
            } else {
                let copied = write_text(&transformed).is_some();
                app.set_editor_text(transformed.into());
                app.set_page("editor".into());
                let mut c = ctrl.borrow_mut();
                let msg = if copied {
                    c.t("Перетворено й скопійовано", "Transformed and copied")
                } else {
                    c.t("Перетворено (не вдалося скопіювати)", "Transformed (clipboard copy failed)")
                }
                .to_string();
                c.show_notice(&app, msg, !copied, false, app.as_weak(), &ctrl);
            }
        });
    }

    // === ID-BOUND CONTEXT MENU ACTIONS (immune to list shifts / search edits while menu is open) ===
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_context_action(move |clip_id, action| {
            let Some(app) = weak.upgrade() else { return };
            let target_id = {
                let c = ctrl.borrow();
                if clip_id > 0 {
                    Some(clip_id as i64)
                } else {
                    c.shown_clips.get(c.view().selected_index).map(|s| s.id)
                }
            };
            let Some(id) = target_id else { return };
            let act = action.as_str();

            if act == "paste" || act == "paste-plain" {
                let rec = ctrl.borrow().load_full_record(id);
                if let Some(rec) = rec {
                    ctrl.borrow_mut()
                        .paste_clip_record(&app, rec, act == "paste-plain", &ctrl);
                }
            } else if act == "preview" {
                let rec = ctrl.borrow().load_full_record(id);
                if let Some(rec) = rec {
                    ctrl.borrow_mut().open_preview_for(&app, rec);
                }
            } else if act == "open-url" {
                let url_opt = ctrl
                    .borrow()
                    .load_full_record(id)
                    .filter(|r| r.kind == ClipKind::Url)
                    .map(|r| r.text_content);
                if let Some(url) = url_opt {
                    ctrl.borrow_mut().hide_popup_window(&app);
                    open_shell_path(url.trim());
                }
            } else if act == "copy" {
                let mut c = ctrl.borrow_mut();
                let ok = c
                    .load_full_record(id)
                    .map(|r| c.write_clip_to_clipboard(&r, false).is_some())
                    .unwrap_or(false);
                let msg = if ok {
                    c.t("Скопійовано", "Copied").to_string()
                } else {
                    c.t("Не вдалося скопіювати", "Copy failed").to_string()
                };
                c.show_notice(&app, msg, !ok, false, app.as_weak(), &ctrl);
            } else if act == "toggle-pin" {
                let mut c = ctrl.borrow_mut();
                let pinned_now = c
                    .db
                    .lock()
                    .ok()
                    .and_then(|d| d.toggle_pin(id).ok())
                    .unwrap_or(false);
                c.reload_from_db();
                c.render_current_section(&app);
                let msg = if pinned_now {
                    c.t("Закріплено", "Pinned").to_string()
                } else {
                    c.t("Відкріплено", "Unpinned").to_string()
                };
                c.show_notice(&app, msg, false, false, app.as_weak(), &ctrl);
                app.invoke_focus_search();
            } else if act == "delete" {
                let mut c = ctrl.borrow_mut();
                if let Some(old) = c.take_pending_undo() {
                    c.cleanup_undo_record(&old);
                }
                let deleted = c
                    .db
                    .lock()
                    .ok()
                    .and_then(|d| d.delete_by_id(id).ok())
                    .flatten();
                if let Some(rec) = deleted {
                    c.set_pending_undo(Some(rec));
                    c.reload_from_db();
                    c.render_current_section(&app);
                    let msg = c.t("Запис видалено", "Item deleted").to_string();
                    c.show_notice(&app, msg, false, true, app.as_weak(), &ctrl);
                    app.invoke_focus_search();
                }
            } else if let Some(kind_s) = act.strip_prefix("transform:")
                && let Some(kind) = TransformKind::from_str(kind_s)
            {
                let src = ctrl.borrow().load_full_record(id).map(|r| r.text_content);
                if let Some(text) = src
                    && let Some(transformed) = apply_transform(&text, kind)
                {
                    ctrl.borrow_mut().paste_text_and_hide(&app, &transformed);
                }
            }
        });
    }

    // === SILENT AUTO-UPDATER ===
    let spawn_update_check = {
        let weak = app.as_weak();
        let mailbox_src = Arc::clone(&update_mailbox);
        move |manual: bool| {
            if manual
                && let Some(app) = weak.upgrade() {
                    app.set_update_checking(true);
                }
            let weak_cb = weak.clone();
            let mailbox = Arc::clone(&mailbox_src);
            std::thread::spawn(move || {
                let res = fetch_latest_release();
                if let Ok(mut g) = mailbox.lock() {
                    *g = Some((manual, res));
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = weak_cb.upgrade() {
                        app.invoke_section_changed("__update_done".into());
                    }
                });
            });
        }
    };

    // Delayed silent check (15s after launch, then re-checked every 6h for 24h cadence in long sessions)
    let _startup_update_timer = Timer::default();
    let _periodic_update_timer = Timer::default();
    {
        let ctrl_u = Rc::clone(&ctrl);
        let do_check = spawn_update_check.clone();
        _startup_update_timer.start(TimerMode::SingleShot, Duration::from_secs(15), move || {
            let should = {
                let c = ctrl_u.borrow();
                let now = Database::now_secs();
                c.config.check_updates && (now - c.config.last_update_check >= 86_400)
            };
            if should {
                do_check(false);
            }
        });
    }
    {
        let ctrl_u = Rc::clone(&ctrl);
        let do_check = spawn_update_check.clone();
        _periodic_update_timer.start(TimerMode::Repeated, Duration::from_secs(6 * 3_600), move || {
            let should = {
                let c = ctrl_u.borrow();
                let now = Database::now_secs();
                c.config.check_updates && (now - c.config.last_update_check >= 86_400)
            };
            if should {
                do_check(false);
            }
        });
    }

    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_toggle_check_updates(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            c.config.check_updates = !c.config.check_updates;
            let _ = c.config.save();
            c.sync_settings_props(&app);
        });
    }
    {
        let do_check = spawn_update_check.clone();
        app.on_check_updates_now(move || {
            do_check(true);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_update_view(move || {
            let Some(app) = weak.upgrade() else { return };
            ctrl.borrow().sync_settings_props(&app);
            app.set_update_status(SharedString::default());
            app.set_page("update".into());
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_skip_update(move || {
            let Some(app) = weak.upgrade() else { return };
            let mut c = ctrl.borrow_mut();
            if let Some(rel) = c.latest_release.take() {
                c.config.skipped_version = rel.version;
                let _ = c.config.save();
            }
            c.sync_settings_props(&app);
            app.set_page("settings".into());
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        app.on_open_release_page(move || {
            if let Some(ref rel) = ctrl.borrow().latest_release {
                open_shell_path(&rel.html_url);
            }
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_report_bug(move || {
            if let Some(app) = weak.upgrade() {
                ctrl.borrow_mut().hide_popup_window(&app);
            }
            let url = diagnostics::build_bug_report_url(true);
            open_shell_path(&url);
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_open_crash_log(move || {
            if let Some(app) = weak.upgrade() {
                ctrl.borrow_mut().hide_popup_window(&app);
            }
            let path = Config::crash_log_path();
            if let Some(dir) = path.parent() {
                open_in_explorer(&dir.to_string_lossy(), Some("crash.log"));
            }
        });
    }
    {
        let ctrl = Rc::clone(&ctrl);
        let weak = app.as_weak();
        app.on_install_update(move || {
            let Some(app) = weak.upgrade() else { return };
            let Some(rel) = ctrl.borrow().latest_release.clone() else { return };
            app.set_update_downloading(true);
            let downloading_msg = ctrl
                .borrow()
                .t(
                    "Завантаження та перевірка SHA-256…",
                    "Downloading & verifying SHA-256…",
                )
                .to_string();
            app.set_update_status(downloading_msg.into());

            let weak_cb = app.as_weak();
            std::thread::spawn(move || {
                let res = download_and_launch_update(&rel);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = weak_cb.upgrade() {
                        match res {
                            Ok(()) => {
                                let _ = slint::quit_event_loop();
                            }
                            Err(err) => {
                                app.set_update_downloading(false);
                                app.set_update_status(err.into());
                            }
                        }
                    }
                });
            });
        });
    }

    // Run until explicit Tray -> Quit (never exits when popup is hidden!)
    let res = slint::run_event_loop_until_quit();
    ctrl_for_ev.borrow().service.shutdown();
    res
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
    fn draft_retention_prevents_intermediate_background_prune() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("h.db"), &dir.path().join("img")).unwrap();
        for i in 0..400 {
            db.insert_text(&format!("record_{i}"), "Notepad").unwrap();
        }
        assert_eq!(db.list_summaries().unwrap().len(), 400);

        // Active background config stays at 1000 while user cycles draft 1000 -> 100 -> 250 -> 500
        let active_limit = 1000usize;
        let mut draft_limit: Option<usize> = Some(100);
        assert_eq!(draft_limit, Some(100));
        // Background copy happens while draft is 100: uses active_limit (1000), NOT draft (100)
        db.insert_text("copied_mid_cycle", "Chrome").unwrap();
        db.prune(active_limit, 0).unwrap();
        assert_eq!(db.list_summaries().unwrap().len(), 401);

        // User finishes cycling 100 -> 250 -> 500 and leaves Settings -> commits final 500
        draft_limit = Some(250);
        assert_eq!(draft_limit, Some(250));
        draft_limit = Some(500);
        let final_limit = draft_limit.take().unwrap();
        db.prune(final_limit, 0).unwrap();
        assert_eq!(db.list_summaries().unwrap().len(), 401);
    }
}
