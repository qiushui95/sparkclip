use crate::app::runtime_policy::RuntimePolicy;
use crate::config::{Config, Language};
use crate::storage::db::Database;
use crate::storage::image_lifecycle::ImageLifecycle;
use crate::storage::images::{
    compute_image_hash, dib_to_rgba, image_paths_for_hash, save_rgba_image_with_hash,
};
use crate::updater::ReleaseInfo;
use crate::win32::clipboard::{read_clipboard, ClipboardPayload};
use crate::win32::service::{
    current_capture_epoch, current_history_gen, is_recording_paused, start_background_service,
    ServiceEvent, ServiceHandle,
};
use crate::AppWindow;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub type OcrMailbox = Arc<Mutex<VecDeque<(u64, Result<String, String>, String)>>>;
pub type UpdateMailbox = Arc<Mutex<Option<(bool, Result<Option<ReleaseInfo>, String>)>>>;
pub type PasteErrorMailbox = Arc<Mutex<VecDeque<(String, String)>>>;

struct ImageJob {
    dib_bytes: Vec<u8>,
    source_app: String,
    job_gen: u64,
    job_epoch: u64,
}

/// Spawns the bounded off-thread image encoder so rapid 4K screenshots never stall UI or blow up RAM.
/// Computes SHA-256 ONCE per screenshot and coordinates PNG ownership centrally via `ImageLifecycle`.
fn spawn_image_worker(
    db: Arc<Mutex<Database>>,
    policy: RuntimePolicy,
    lifecycle: ImageLifecycle,
    images_dir: PathBuf,
    weak_app: slint::Weak<AppWindow>,
) -> mpsc::SyncSender<ImageJob> {
    let (img_tx, img_rx) = mpsc::sync_channel::<ImageJob>(8);

    std::thread::Builder::new()
        .name("sparkclip-img".into())
        .spawn(move || {
            while let Ok(job) = img_rx.recv() {
                if is_recording_paused()
                    || current_capture_epoch() != job.job_epoch
                    || current_history_gen() != job.job_gen
                    || !policy.privacy_snapshot().capture_allowed
                {
                    continue;
                }
                let Some(rgba) = dib_to_rgba(&job.dib_bytes) else {
                    continue;
                };

                // Hash ONCE and register both paths with ImageLifecycle BEFORE writing to disk (R3-05).
                let hash_hex = compute_image_hash(&rgba);
                let (full_path, thumb_path) = image_paths_for_hash(&images_dir, &hash_hex);
                let full_str = full_path.to_string_lossy().to_string();
                let thumb_str = thumb_path.to_string_lossy().to_string();
                let guard = lifecycle.begin_in_flight(&full_path, &thumb_path);

                let inserted = match save_rgba_image_with_hash(&rgba, &images_dir, hash_hex) {
                    Ok(saved) => {
                        if let Ok(d) = db.lock() {
                            // Read retention/safe-mode policy atomically INSIDE the DB lock (R3-02).
                            let ret = policy.retention_snapshot();
                            let cancelled = !ret.capture_allowed
                                || is_recording_paused()
                                || current_capture_epoch() != job.job_epoch
                                || current_history_gen() != job.job_gen;
                            if cancelled {
                                let remaining_protected = guard.release_and_snapshot_protected();
                                d.delete_image_pair_if_unreferenced(
                                    Some(&full_str),
                                    Some(&thumb_str),
                                    &remaining_protected,
                                );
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
                                        &job.source_app,
                                    )
                                    .is_ok();
                                let remaining_protected = guard.release_and_snapshot_protected();
                                if !ok {
                                    // DB insert failed: clean up newly written unreferenced files immediately.
                                    d.delete_image_pair_if_unreferenced(
                                        Some(&full_str),
                                        Some(&thumb_str),
                                        &remaining_protected,
                                    );
                                    false
                                } else {
                                    if ret.pruning_allowed {
                                        let _ = d.prune_with_protected(
                                            ret.history_limit,
                                            ret.retention_days,
                                            &remaining_protected,
                                        );
                                    }
                                    true
                                }
                            }
                        } else {
                            drop(guard);
                            false
                        }
                    }
                    Err(_) => {
                        // Partial write (e.g. full PNG saved, thumb failed): remove unreferenced files safely.
                        if let Ok(d) = db.lock() {
                            let remaining_protected = guard.release_and_snapshot_protected();
                            d.delete_image_pair_if_unreferenced(
                                Some(&full_str),
                                Some(&thumb_str),
                                &remaining_protected,
                            );
                        } else {
                            drop(guard);
                        }
                        false
                    }
                };

                if inserted {
                    let weak = weak_app.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(app) = weak.upgrade() {
                            app.invoke_section_changed("__clipboard_updated".into());
                        }
                    });
                }
            }
        })
        .expect("spawn image worker");

    img_tx
}

/// Spawns a one-shot background cursor-based migration worker for legacy `search_norm` rows
/// ONLY when unmigrated rows actually exist (zero idle threads on already-migrated databases).
pub fn spawn_search_norm_backfill_worker(db: Arc<Mutex<Database>>) {
    let needs_backfill = db
        .lock()
        .ok()
        .and_then(|d| d.has_pending_search_norm_backfill().ok())
        .unwrap_or(false);
    if !needs_backfill {
        return;
    }

    let _ = std::thread::Builder::new()
        .name("sparkclip-migrate".into())
        .spawn(move || {
            let mut cursor = 0i64;
            loop {
                let next = {
                    let Ok(d) = db.lock() else { break };
                    d.backfill_search_norm_batch(cursor, 25)
                };
                match next {
                    Ok(Some(last_id)) if last_id > cursor => {
                        cursor = last_id;
                        // Release DB lock and yield briefly so UI/clipboard writes never stall
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    _ => break,
                }
            }
        });
}

/// Starts the Win32 clipboard/hotkey/tray service, image worker, and UI event bridge.
pub fn start_workers(
    config: &Config,
    db: Arc<Mutex<Database>>,
    policy: RuntimePolicy,
    lifecycle: ImageLifecycle,
    weak_app: slint::Weak<AppWindow>,
) -> ServiceHandle {
    let img_tx = spawn_image_worker(
        Arc::clone(&db),
        policy.clone(),
        lifecycle.clone(),
        Config::images_dir(),
        weak_app.clone(),
    );

    let (ui_ev_tx, ui_ev_rx) = mpsc::channel::<ServiceEvent>();
    let db_for_clip = Arc::clone(&db);
    let policy_for_clip = policy.clone();
    let lifecycle_for_clip = lifecycle.clone();
    let ui_ev_tx_clone = ui_ev_tx.clone();

    let service = start_background_service(
        config.hotkey.clone(),
        config.emoji_hotkey.clone(),
        config.replace_win_emoji,
        config.lang == Language::Uk,
        move |ev| match ev {
            ServiceEvent::ClipboardChanged(ev_epoch, ev_gen) => {
                let privacy = policy_for_clip.privacy_snapshot();
                if !privacy.capture_allowed
                    || is_recording_paused()
                    || current_capture_epoch() != ev_epoch
                    || current_history_gen() != ev_gen
                {
                    return;
                }
                if let Some(payload) =
                    read_clipboard(privacy.ignore_passwords, &privacy.excluded_apps)
                {
                    if is_recording_paused()
                        || current_capture_epoch() != ev_epoch
                        || current_history_gen() != ev_gen
                    {
                        return;
                    }
                    match payload {
                        ClipboardPayload::Text { text, source_app } => {
                            let mut wrote = false;
                            if let Ok(d) = db_for_clip.lock() {
                                // Atomically read active retention & safe-mode state INSIDE DB lock (R3-02).
                                let ret = policy_for_clip.retention_snapshot();
                                if ret.capture_allowed
                                    && !is_recording_paused()
                                    && current_capture_epoch() == ev_epoch
                                    && current_history_gen() == ev_gen
                                {
                                    wrote = d.insert_text(&text, &source_app).is_ok();
                                    if wrote && ret.pruning_allowed {
                                        let protected = lifecycle_for_clip.protected_filenames();
                                        let _ = d.prune_with_protected(
                                            ret.history_limit,
                                            ret.retention_days,
                                            &protected,
                                        );
                                    }
                                }
                            }
                            if wrote {
                                let _ = ui_ev_tx_clone
                                    .send(ServiceEvent::ClipboardChanged(ev_epoch, ev_gen));
                            }
                        }
                        ClipboardPayload::Files { paths, source_app } => {
                            let mut wrote = false;
                            if let Ok(d) = db_for_clip.lock() {
                                let ret = policy_for_clip.retention_snapshot();
                                if ret.capture_allowed
                                    && !is_recording_paused()
                                    && current_capture_epoch() == ev_epoch
                                    && current_history_gen() == ev_gen
                                {
                                    wrote = d.insert_files(&paths, &source_app).is_ok();
                                    if wrote && ret.pruning_allowed {
                                        let protected = lifecycle_for_clip.protected_filenames();
                                        let _ = d.prune_with_protected(
                                            ret.history_limit,
                                            ret.retention_days,
                                            &protected,
                                        );
                                    }
                                }
                            }
                            if wrote {
                                let _ = ui_ev_tx_clone
                                    .send(ServiceEvent::ClipboardChanged(ev_epoch, ev_gen));
                            }
                        }
                        ClipboardPayload::Dib { bytes, source_app } => {
                            let _ = img_tx.try_send(ImageJob {
                                dib_bytes: bytes,
                                source_app,
                                job_gen: ev_gen,
                                job_epoch: ev_epoch,
                            });
                        }
                    }
                }
            }
            other => {
                let _ = ui_ev_tx_clone.send(other);
            }
        },
    );

    spawn_ui_bridge(ui_ev_rx, weak_app);
    service
}

fn spawn_ui_bridge(ui_ev_rx: mpsc::Receiver<ServiceEvent>, weak_app: slint::Weak<AppWindow>) {
    std::thread::Builder::new()
        .name("sparkclip-ui-bridge".into())
        .spawn(move || {
            while let Ok(ev) = ui_ev_rx.recv() {
                let weak = weak_app.clone();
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
}
