use crate::app::format::{
    format_clip_meta, format_file_title, format_size, format_summary_meta, format_summary_title,
    quantity, summary_row_height,
};
use crate::app::runtime_policy::RuntimePolicy;
use crate::app::workers::PasteErrorMailbox;
use crate::config::{AccentMode, Config, Language, ThemeMode};
use crate::diagnostics;
use crate::search::catalog::{find_glyph, GlyphGroup, GlyphItem, EMOJI_GROUPS, SYMBOL_GROUPS};
use crate::search::fuzzy::{match_score, normalize};
use crate::storage::classifier::{parse_css_color, ClipKind};
use crate::storage::db::{ClipRecord, ClipSummary, Database};
use crate::storage::image_lifecycle::ImageLifecycle;
use crate::storage::images::load_png_as_dib;
use crate::transform::is_valid_json;
use crate::updater::{ReleaseInfo, CURRENT_VERSION};
use crate::win32::clipboard::{
    current_clipboard_seq, mark_capture_boundary, write_dib, write_dib_if_ready, write_files,
    write_text, ClipboardWriteOutcome,
};
use crate::win32::dcomp_backend;
use crate::win32::paste::{capture_foreground_window, paste_into_window};
use crate::win32::service::{
    bump_history_gen, is_recording_paused, set_recording_paused, toggle_recording_paused,
    ServiceHandle,
};
use crate::win32::system::{
    is_running_elevated, is_window_elevated, read_reduce_motion, read_system_accent,
    read_system_dark_mode,
};
use crate::win32::window::{
    apply_dwm_appearance, configure_popup_window, hide_popup, position_and_show_popup,
};
use crate::{
    AppWindow, CategoryTabData, ClipRowData, GlyphCellData, GlyphRowData, I18n, PreviewData, Theme,
};

use slint::{Color, ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct SectionState {
    pub query: String,
    pub filter: String,
    pub selected_index: usize,
    pub scroll_y: f32,
}

impl SectionState {
    pub fn fresh() -> Self {
        Self {
            query: String::new(),
            filter: "all".to_string(),
            selected_index: 0,
            scroll_y: 0.0,
        }
    }
}

pub struct PickerEntry {
    pub glyph: &'static GlyphItem,
    pub group_index: usize,
    pub row_index: usize,
    pub col_index: usize,
    pub is_kaomoji_row: bool,
}

pub struct LruThumbCache {
    order: VecDeque<String>,
    map: HashMap<String, Image>,
    cap: usize,
}

impl LruThumbCache {
    pub fn new(cap: usize) -> Self {
        Self {
            order: VecDeque::with_capacity(cap),
            map: HashMap::with_capacity(cap),
            cap: cap.max(1),
        }
    }

    pub fn get_or_load(&mut self, path: &str) -> Option<Image> {
        if let Some(img) = self.map.get(path).cloned() {
            if let Some(pos) = self.order.iter().position(|k| k == path) {
                self.order.remove(pos);
            }
            self.order.push_back(path.to_string());
            return Some(img);
        }
        let img = Image::load_from_path(Path::new(path)).ok()?;
        if self.map.len() >= self.cap
            && let Some(oldest) = self.order.pop_front()
        {
            self.map.remove(&oldest);
        }
        let key = path.to_string();
        self.order.push_back(key.clone());
        self.map.insert(key, img.clone());
        Some(img)
    }

    pub fn trim_to(&mut self, max_keep: usize) {
        while self.map.len() > max_keep {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&oldest);
        }
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.map.clear();
    }
}

/// Strictly parses a 64-bit SQLite clip ID from the Slint UI without narrowing to `i32`
/// and without falling back to `selected_index` (R3-03).
pub fn parse_context_clip_id(raw: &str) -> Option<i64> {
    raw.trim().parse::<i64>().ok().filter(|&id| id > 0)
}

pub struct Controller {
    pub config: Config,
    pub db: Arc<Mutex<Database>>,
    pub service: ServiceHandle,
    pub policy: RuntimePolicy,
    pub lifecycle: ImageLifecycle,
    pub paste_error_mailbox: PasteErrorMailbox,

    pub hwnd: isize,
    pub prev_hwnd: isize,
    pub popup_visible: bool,
    pub paused: bool,

    pub section: String,
    pub views: HashMap<String, SectionState>,
    pub all_records: Vec<ClipSummary>,
    pub shown_clips: Vec<ClipSummary>,
    pub clip_y_offsets: Vec<f32>,
    pub clips_total_h: f32,
    pub virt_start: usize,
    pub virt_end: usize,
    pub shown_glyphs: Vec<PickerEntry>,
    pub picker_group_offsets: Vec<f32>,
    pub preview_item: Option<ClipRecord>,

    pub pending_undo: Option<ClipRecord>,
    pub pending_paste_error: Option<(String, Instant)>,
    pub thumb_cache: LruThumbCache,
    pub latest_release: Option<ReleaseInfo>,
    pub draft_limit: Option<usize>,
    pub draft_days: Option<u32>,
    pub ocr_seq: u64,
    pub paste_seq: Arc<AtomicU64>,

    pub notice_timer: Timer,
    pub focus_timer: Timer,
    pub trim_timer: Timer,
}

impl Controller {
    pub fn new(
        config: Config,
        db: Arc<Mutex<Database>>,
        service: ServiceHandle,
        policy: RuntimePolicy,
        lifecycle: ImageLifecycle,
        paste_error_mailbox: PasteErrorMailbox,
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
            policy,
            lifecycle,
            paste_error_mailbox,
            hwnd: 0,
            prev_hwnd: 0,
            popup_visible: false,
            paused: is_recording_paused(),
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
            pending_paste_error: None,
            thumb_cache: LruThumbCache::new(64),
            latest_release: None,
            draft_limit: None,
            draft_days: None,
            ocr_seq: 0,
            paste_seq: Arc::new(AtomicU64::new(0)),
            notice_timer: Timer::default(),
            focus_timer: Timer::default(),
            trim_timer: Timer::default(),
        }
    }

    /// Atomically expires any existing Undo record, deletes `id` from SQLite, and
    /// registers the deleted record as protected in `ImageLifecycle` inside ONE DB lock
    /// so no concurrent worker can unlink its PNG in the handoff window (R3-05).
    pub fn delete_clip_for_undo(&mut self, id: i64) -> Option<ClipRecord> {
        let prev_undo = self.pending_undo.take();
        let deleted = if let Ok(d) = self.db.lock() {
            if let Some(old) = prev_undo {
                self.lifecycle.set_pending_undo(None);
                let protected = self.lifecycle.protected_filenames();
                d.cleanup_image_files_if_unreferenced_with_protected(&old, &protected);
            }
            let rec = d.delete_by_id(id).ok().flatten();
            if let Some(ref r) = rec {
                self.lifecycle.set_pending_undo(Some(r));
            }
            rec
        } else {
            self.pending_undo = prev_undo;
            None
        };
        self.pending_undo = deleted.clone();
        deleted
    }

    /// Atomically restores `pending_undo` back into SQLite BEFORE clearing its
    /// `ImageLifecycle` protection inside ONE DB lock (R3-05).
    pub fn restore_pending_undo(&mut self) -> Option<i64> {
        let rec = self.pending_undo.take()?;
        let restored_id = rec.id;
        if let Ok(d) = self.db.lock() {
            let ok = d.restore_record(&rec).is_ok();
            self.lifecycle.set_pending_undo(None);
            if ok {
                return Some(restored_id);
            }
        } else {
            self.pending_undo = Some(rec);
        }
        None
    }

    /// Atomically clears `pending_undo` protection and deletes its PNG files if
    /// unreferenced by SQLite and other active workers inside ONE DB lock (R3-05).
    pub fn expire_pending_undo(&mut self) {
        if let Some(old) = self.pending_undo.take() {
            if let Ok(d) = self.db.lock() {
                self.lifecycle.set_pending_undo(None);
                let protected = self.lifecycle.protected_filenames();
                d.cleanup_image_files_if_unreferenced_with_protected(&old, &protected);
            } else {
                self.lifecycle.set_pending_undo(None);
            }
        }
    }

    pub fn is_uk(&self) -> bool {
        self.config.lang == Language::Uk
    }

    pub fn t<'a>(&self, uk: &'a str, en: &'a str) -> &'a str {
        if self.is_uk() { uk } else { en }
    }

    pub fn is_picker(&self) -> bool {
        self.section == "emoji" || self.section == "symbols"
    }

    pub fn view(&self) -> &SectionState {
        self.views.get(&self.section).expect("valid section state")
    }

    pub fn view_mut(&mut self) -> &mut SectionState {
        self.views
            .entry(self.section.clone())
            .or_insert_with(SectionState::fresh)
    }

    pub fn resolved_dark(&self) -> bool {
        match self.config.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => read_system_dark_mode(),
        }
    }

    pub fn apply_theme(&self, app: &AppWindow) {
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

    /// Atomically persists an explicit user setting via `Config::save_explicit()`.
    /// Never claims success or mutates `self.config` when the disk write fails (R3-01).
    /// While in Safe Mode, preserves `needs_privacy_confirmation = true` so the user's
    /// explicit edits (e.g. adding `notepad.exe` to exclusions) persist across restart
    /// while clipboard capture stays paused until explicit confirmation.
    pub fn commit_config_change(
        &mut self,
        app: &AppWindow,
        ctrl_rc: &Rc<RefCell<Controller>>,
        mutate: impl FnOnce(&mut Config),
    ) -> bool {
        let mut candidate = self.config.clone();
        mutate(&mut candidate);
        if Config::is_safe_mode() {
            candidate.needs_privacy_confirmation = true;
        }
        if candidate.save_explicit().is_err() {
            self.sync_settings_props_light(app);
            let msg = self
                .t(
                    "Не вдалося зберегти налаштування",
                    "Failed to save settings",
                )
                .to_string();
            self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
            return false;
        }
        self.config = candidate;
        let safe_mode = Config::is_safe_mode();
        if let Ok(_db_guard) = self.db.lock() {
            self.policy.publish_from_config(&self.config, safe_mode);
        } else {
            self.policy.publish_from_config(&self.config, safe_mode);
        }
        app.set_safe_mode(safe_mode);
        true
    }

    pub fn sync_settings_props(&self, app: &AppWindow) {
        self.sync_settings_props_inner(app, true);
    }

    pub fn sync_settings_props_light(&self, app: &AppWindow) {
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
        app.set_safe_mode(Config::is_safe_mode());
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
            let bytes = self.db.lock().map(|d| d.storage_bytes()).unwrap_or(0);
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

    pub fn sync_selected_clip_meta(&self, app: &AppWindow) {
        if let Some(rec) = self.shown_clips.get(self.view().selected_index) {
            app.set_selected_clip_id(rec.id.to_string().into());
            app.set_selected_clip_kind(rec.kind.as_str().into());
            app.set_selected_clip_is_json(rec.is_json);
            app.set_selected_clip_pinned(rec.pinned);
        } else {
            app.set_selected_clip_id(SharedString::default());
            app.set_selected_clip_kind(SharedString::default());
            app.set_selected_clip_is_json(false);
            app.set_selected_clip_pinned(false);
        }
    }

    pub fn apply_pending_retention_prune(
        &mut self,
        app: &AppWindow,
        ctrl_rc: Option<&Rc<RefCell<Controller>>>,
    ) {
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
        if Config::is_safe_mode() {
            candidate.needs_privacy_confirmation = true;
        }
        // Only apply destructive pruning if persisting the new config atomically succeeds!
        if candidate.save_explicit().is_err() {
            self.sync_settings_props_light(app);
            if let Some(rc) = ctrl_rc {
                let msg = self
                    .t(
                        "Не вдалося зберегти налаштування",
                        "Failed to save settings",
                    )
                    .to_string();
                self.show_notice(app, msg, true, false, app.as_weak(), rc);
            }
            return;
        }
        self.config = candidate;
        let safe_mode = Config::is_safe_mode();
        app.set_safe_mode(safe_mode);
        if let Ok(d) = self.db.lock() {
            // Publish updated limits & safe-mode state atomically INSIDE the DB lock (R3-02).
            self.policy.publish_from_config(&self.config, safe_mode);
            if !safe_mode {
                let protected = self.lifecycle.protected_filenames();
                let _ = d.prune_with_protected(
                    self.config.history_limit,
                    self.config.retention_days,
                    &protected,
                );
            }
        }
        self.reload_from_db();
        self.sync_settings_props(app);
    }

    pub fn toggle_pause_recording(
        &mut self,
        app: &AppWindow,
        ctrl_rc: &Rc<RefCell<Controller>>,
    ) {
        let currently_paused = is_recording_paused();
        if currently_paused && Config::is_safe_mode() {
            // Confirming Safe Mode explicitly clears `needs_privacy_confirmation` and writes
            // config.toml atomically first; refuse to resume if disk write fails!
            if self.config.confirm_safe_mode().is_err() {
                let msg = self
                    .t(
                        "Не вдалося зберегти налаштування",
                        "Failed to save settings",
                    )
                    .to_string();
                self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
                return;
            }
            if let Ok(_db_guard) = self.db.lock() {
                self.policy.publish_from_config(&self.config, false);
            } else {
                self.policy.publish_from_config(&self.config, false);
            }
            app.set_safe_mode(false);
            let next = set_recording_paused(false);
            self.paused = next;
            self.service.refresh_tray();
            app.set_paused(next);
            let msg = self
                .t(
                    "Налаштування підтверджено · запис відновлено",
                    "Settings confirmed · recording resumed",
                )
                .to_string();
            self.show_notice(app, msg, false, false, app.as_weak(), ctrl_rc);
            return;
        }

        let next = toggle_recording_paused();
        self.paused = next;
        self.service.refresh_tray();
        app.set_paused(next);
        if self.is_picker() || !self.paused {
            let msg = if self.paused {
                self.t("Запис на паузі", "Recording paused").to_string()
            } else {
                self.t("Запис відновлено", "Recording resumed").to_string()
            };
            self.show_notice(app, msg, false, false, app.as_weak(), ctrl_rc);
        }
    }

    pub fn clear_unpinned_items(
        &mut self,
        app: &AppWindow,
        ctrl_rc: &Rc<RefCell<Controller>>,
    ) {
        let removed = self
            .db
            .lock()
            .ok()
            .and_then(|d| {
                // Snapshot clipboard sequence boundary & bump generation INSIDE the DB lock (R3-05, R3-07).
                mark_capture_boundary(current_clipboard_seq());
                bump_history_gen();
                let protected = self.lifecycle.protected_filenames();
                d.clear_unpinned_with_protected(&protected).ok()
            })
            .unwrap_or(0);
        self.thumb_cache.clear();
        self.reload_from_db();
        self.view_mut().selected_index = 0;
        self.view_mut().scroll_y = 0.0;
        app.set_list_scroll_y(0.0);
        self.render_current_section(app);
        self.sync_settings_props(app);
        let msg = if self.is_uk() {
            format!("Видалено записів: {removed}")
        } else {
            format!("Items removed: {removed}")
        };
        self.show_notice(app, msg, false, false, app.as_weak(), ctrl_rc);
        app.invoke_focus_search();
    }

    pub fn reload_from_db(&mut self) {
        if let Ok(db) = self.db.lock()
            && let Ok(rows) = db.list_summaries()
        {
            self.all_records = rows;
        }
    }

    pub fn load_full_record(&self, id: i64) -> Option<ClipRecord> {
        self.db
            .lock()
            .ok()
            .and_then(|d| d.get_by_id(id).ok())
            .flatten()
    }

    fn load_thumb(&mut self, path: &str) -> Option<Image> {
        self.thumb_cache.get_or_load(path)
    }

    pub fn render_current_section(&mut self, app: &AppWindow) {
        self.paused = is_recording_paused();
        app.set_section(self.section.clone().into());
        app.set_paused(self.paused);
        app.set_safe_mode(Config::is_safe_mode());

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
            .filter(|(_, r)| {
                (!only_pinned || r.pinned) && (filter == "all" || r.kind.as_str() == filter)
            })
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

    pub fn sync_visible_clips(&mut self, app: &AppWindow, raw_scroll_y: f32, force: bool) {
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
                clip_id: rec.id.to_string().into(),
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
        let catalog: &'static [GlyphGroup] = if is_emoji {
            EMOJI_GROUPS
        } else {
            SYMBOL_GROUPS
        };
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

    pub fn sync_selected_glyph_footer(&self, app: &AppWindow) {
        if let Some(entry) = self.shown_glyphs.get(self.view().selected_index) {
            app.set_selected_glyph_name(entry.glyph.name(self.config.lang).into());
            app.set_selected_glyph_code(entry.glyph.unicode_label(self.config.lang).into());
            app.set_active_picker_category(entry.group_index as i32);
        } else {
            app.set_selected_glyph_name(SharedString::default());
            app.set_selected_glyph_code(SharedString::default());
        }
    }

    pub fn scroll_selected_clip_visible(&mut self, app: &AppWindow) {
        let idx = self.view().selected_index;
        let len = self.shown_clips.len();
        if idx >= len || idx >= self.clip_y_offsets.len() {
            return;
        }
        let y = if idx == 0 {
            0.0
        } else {
            self.clip_y_offsets[idx]
        };
        let mut h = summary_row_height(&self.shown_clips[idx]);
        if idx + 1 == len {
            h += 8.0;
        }
        app.invoke_scroll_clip_into_view(y, h);
        self.sync_visible_clips(app, app.get_list_scroll_y(), false);
    }

    pub fn show_notice(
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
        } else if is_error {
            Duration::from_millis(2600)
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
                    rc.borrow_mut().expire_pending_undo();
                }
            });
    }

    pub fn clear_notice(&mut self, app: &AppWindow) {
        self.notice_timer.stop();
        app.set_notice_visible(false);
        app.set_notice_has_undo(false);
        self.expire_pending_undo();
    }

    pub fn ensure_hwnd(&mut self, _app: &AppWindow) -> isize {
        if self.hwnd == 0 {
            let h = dcomp_backend::current_hwnd();
            if h != 0 {
                self.hwnd = h;
                configure_popup_window(h, self.resolved_dark(), self.config.material);
            }
        }
        self.hwnd
    }

    pub fn open_popup(
        &mut self,
        app: &AppWindow,
        target_section: &str,
        ctrl_rc: &Rc<RefCell<Controller>>,
    ) {
        let t0 = Instant::now();
        self.trim_timer.stop();
        let _ = self.ensure_hwnd(app);
        let fg = capture_foreground_window();
        if fg != 0 && fg != self.hwnd {
            self.prev_hwnd = fg;
        }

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
        if let Some((msg, at)) = self.pending_paste_error.take()
            && at.elapsed() < Duration::from_secs(30)
        {
            self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
        }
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

        self.start_focus_watcher(app, ctrl_rc);

        let _elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        #[cfg(debug_assertions)]
        eprintln!("[SparkClip] warm open: {_elapsed_ms:.2} ms");
    }

    pub fn hide_popup_window(&mut self, app: &AppWindow) {
        self.apply_pending_retention_prune(app, None);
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
        self.trim_timer
            .start(TimerMode::SingleShot, Duration::from_millis(80), || {
                dcomp_backend::trim_gpu_if_hidden();
            });
    }

    pub fn write_clip_to_clipboard(&self, rec: &ClipRecord, plain: bool) -> ClipboardWriteOutcome {
        self.paste_seq.fetch_add(1, Ordering::SeqCst);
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
                ClipboardWriteOutcome::Failed
            }
            ClipKind::File => {
                let full_paths = rec.full_file_paths();
                if !full_paths.is_empty() {
                    // Only fall back to plain text on actual write failure, NEVER after LostOwnership (R3-04).
                    match write_files(&full_paths) {
                        ClipboardWriteOutcome::Failed => {}
                        outcome => return outcome,
                    }
                }
                write_text(&rec.plain_text())
            }
            _ => write_text(&rec.text_content),
        }
    }

    pub fn paste_clip_record(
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
            let Some(path) = rec.image_path.clone().filter(|p| Path::new(p).is_file()) else {
                let msg = self
                    .t("Файл зображення не знайдено", "Image file not found")
                    .to_string();
                self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
                return;
            };
            let paste_seq_ref = Arc::clone(&self.paste_seq);
            let initial_clip_seq = current_clipboard_seq();
            let err_mailbox = Arc::clone(&self.paste_error_mailbox);
            let weak_err = app.as_weak();
            self.hide_popup_window(app);
            std::thread::spawn(move || {
                let Some(dib) = load_png_as_dib(Path::new(&path)) else {
                    if let Ok(mut q) = err_mailbox.lock() {
                        q.push_back((
                            "Не вдалося декодувати PNG".into(),
                            "Failed to decode PNG image".into(),
                        ));
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(app) = weak_err.upgrade() {
                            app.invoke_section_changed("__paste_error".into());
                        }
                    });
                    return;
                };

                // Re-verify paste generation & clipboard seq INSIDE CLIPBOARD_WRITE_LOCK + OpenClipboard (R3-04).
                match write_dib_if_ready(&dib, initial_clip_seq, || {
                    paste_seq_ref.load(Ordering::SeqCst) == my_paste_seq
                }) {
                    ClipboardWriteOutcome::Written(written_seq) => {
                        if prev != 0 {
                            let _ = paste_into_window(prev, written_seq);
                        }
                    }
                    ClipboardWriteOutcome::Failed => {
                        if let Ok(mut q) = err_mailbox.lock() {
                            q.push_back((
                                "Не вдалося скопіювати зображення в буфер".into(),
                                "Failed to copy image to clipboard".into(),
                            ));
                        }
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(app) = weak_err.upgrade() {
                                app.invoke_section_changed("__paste_error".into());
                            }
                        });
                    }
                    ClipboardWriteOutcome::LostOwnership | ClipboardWriteOutcome::Cancelled => {}
                }
            });
            return;
        }

        match self.write_clip_to_clipboard(&rec, plain) {
            ClipboardWriteOutcome::Written(seq) => {
                self.hide_popup_window(app);
                if prev != 0 {
                    std::thread::spawn(move || {
                        let _ = paste_into_window(prev, seq);
                    });
                }
            }
            ClipboardWriteOutcome::Failed => {
                let msg = self
                    .t("Не вдалося скопіювати в буфер", "Failed to copy to clipboard")
                    .to_string();
                self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
            }
            ClipboardWriteOutcome::LostOwnership | ClipboardWriteOutcome::Cancelled => {
                self.hide_popup_window(app);
            }
        }
    }

    pub fn paste_text_and_hide(
        &mut self,
        app: &AppWindow,
        text: &str,
        ctrl_rc: &Rc<RefCell<Controller>>,
    ) {
        self.paste_seq.fetch_add(1, Ordering::SeqCst);
        let prev = self.prev_hwnd;
        match write_text(text) {
            ClipboardWriteOutcome::Written(seq) => {
                self.hide_popup_window(app);
                if prev != 0 {
                    std::thread::spawn(move || {
                        let _ = paste_into_window(prev, seq);
                    });
                }
            }
            ClipboardWriteOutcome::Failed => {
                let msg = self
                    .t("Не вдалося скопіювати в буфер", "Failed to copy to clipboard")
                    .to_string();
                self.show_notice(app, msg, true, false, app.as_weak(), ctrl_rc);
            }
            ClipboardWriteOutcome::LostOwnership | ClipboardWriteOutcome::Cancelled => {
                self.hide_popup_window(app);
            }
        }
    }

    pub fn open_preview_for(&mut self, app: &AppWindow, rec: ClipRecord) {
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

        let files: Vec<SharedString> = rec
            .files
            .iter()
            .map(|f| SharedString::from(f.as_str()))
            .collect();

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
            matches!(rec.kind, ClipKind::Text | ClipKind::Code)
                && is_valid_json(&rec.text_content),
        );
        app.set_ocr_busy(false);
        app.set_preview_image_fit(true);
        app.set_preview_image_zoom(1.0);
        self.preview_item = Some(rec);
        app.set_page("preview".into());
        app.invoke_focus_search();
    }

    pub fn start_focus_watcher(&self, app: &AppWindow, ctrl_rc: &Rc<RefCell<Controller>>) {
        let our_hwnd = self.hwnd;
        let weak = app.as_weak();
        let ctrl_weak = Rc::downgrade(ctrl_rc);
        self.focus_timer
            .start(TimerMode::Repeated, Duration::from_millis(120), move || {
                let fg_now = capture_foreground_window();
                if fg_now != 0
                    && fg_now != our_hwnd
                    && let (Some(app), Some(rc)) = (weak.upgrade(), ctrl_weak.upgrade())
                {
                    let mut c = rc.borrow_mut();
                    if c.popup_visible {
                        c.hide_popup_window(&app);
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_clip_id_parser_preserves_full_i64_and_rejects_invalid() {
        assert_eq!(parse_context_clip_id("42"), Some(42));
        // Value above i32::MAX (would overflow i32 narrowing!)
        let big = (i32::MAX as i64) + 123_456;
        assert_eq!(parse_context_clip_id(&big.to_string()), Some(big));
        assert_eq!(parse_context_clip_id(""), None);
        assert_eq!(parse_context_clip_id("-1"), None);
        assert_eq!(parse_context_clip_id("0"), None);
        assert_eq!(parse_context_clip_id("abc"), None);
    }
}
