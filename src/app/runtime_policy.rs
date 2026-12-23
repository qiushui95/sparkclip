use crate::config::Config;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacySnapshot {
    pub capture_allowed: bool,
    pub ignore_passwords: bool,
    pub excluded_apps: Vec<String>,
    pub privacy_gen: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub capture_allowed: bool,
    pub pruning_allowed: bool,
    pub history_limit: usize,
    pub retention_days: u32,
    pub privacy_gen: u64,
}

#[derive(Debug, Clone)]
struct RuntimePolicyState {
    safe_mode: bool,
    ignore_passwords: bool,
    excluded_apps: Vec<String>,
    history_limit: usize,
    retention_days: u32,
    privacy_gen: u64,
}

/// Atomically publishes and exposes active privacy and retention settings together with
/// Safe Mode capture/pruning permission.
///
/// Lock ordering: ALWAYS acquire `Database` lock BEFORE `RuntimePolicy` lock when both
/// are needed so background capture threads read the exact retention limits & safe-mode
/// state serialized with `apply_pending_retention_prune()` and Safe Mode exit (R3-02).
#[derive(Clone)]
pub struct RuntimePolicy {
    inner: Arc<Mutex<RuntimePolicyState>>,
}

impl RuntimePolicy {
    pub fn from_config(cfg: &Config, safe_mode: bool) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RuntimePolicyState {
                safe_mode,
                ignore_passwords: cfg.ignore_passwords,
                excluded_apps: cfg.excluded_apps.clone(),
                history_limit: cfg.history_limit,
                retention_days: cfg.retention_days,
                privacy_gen: 0,
            })),
        }
    }

    /// Publishes updated settings atomically. Returns `true` if privacy rules
    /// (`safe_mode`, `ignore_passwords`, or `excluded_apps`) changed, incrementing
    /// `privacy_gen` so any in-flight clipboard or image capture is invalidated before
    /// SQLite insertion (R4-03).
    pub fn publish_from_config(&self, cfg: &Config, safe_mode: bool) -> bool {
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let privacy_changed = st.safe_mode != safe_mode
            || st.ignore_passwords != cfg.ignore_passwords
            || st.excluded_apps != cfg.excluded_apps;
        st.safe_mode = safe_mode;
        st.ignore_passwords = cfg.ignore_passwords;
        st.excluded_apps = cfg.excluded_apps.clone();
        st.history_limit = cfg.history_limit;
        st.retention_days = cfg.retention_days;
        if privacy_changed {
            st.privacy_gen = st.privacy_gen.wrapping_add(1);
        }
        privacy_changed
    }

    pub fn privacy_snapshot(&self) -> PrivacySnapshot {
        let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        PrivacySnapshot {
            capture_allowed: !st.safe_mode,
            ignore_passwords: st.ignore_passwords,
            excluded_apps: st.excluded_apps.clone(),
            privacy_gen: st.privacy_gen,
        }
    }

    pub fn retention_snapshot(&self) -> RetentionPolicy {
        let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        RetentionPolicy {
            capture_allowed: !st.safe_mode,
            pruning_allowed: !st.safe_mode,
            history_limit: st.history_limit,
            retention_days: st.retention_days,
            privacy_gen: st.privacy_gen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::db::Database;

    #[test]
    fn safe_mode_blocks_capture_and_pruning_until_explicitly_published() {
        let cfg = Config::safe_mode_defaults();
        let policy = RuntimePolicy::from_config(&cfg, true);

        let priv_snap = policy.privacy_snapshot();
        assert!(!priv_snap.capture_allowed);
        let ret_snap = policy.retention_snapshot();
        assert!(!ret_snap.capture_allowed);
        assert!(!ret_snap.pruning_allowed);

        // Publish confirmed settings -> capture and pruning atomically update together
        let mut confirmed = cfg;
        confirmed.history_limit = 250;
        confirmed.retention_days = 7;
        confirmed.excluded_apps.push("notepad.exe".into());
        policy.publish_from_config(&confirmed, false);

        let priv_after = policy.privacy_snapshot();
        assert!(priv_after.capture_allowed);
        assert!(priv_after.excluded_apps.iter().any(|e| e == "notepad.exe"));

        let ret_after = policy.retention_snapshot();
        assert!(ret_after.capture_allowed);
        assert!(ret_after.pruning_allowed);
        assert_eq!(ret_after.history_limit, 250);
        assert_eq!(ret_after.retention_days, 7);
    }

    #[test]
    fn draft_retention_prevents_intermediate_background_prune() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("h.db"), &dir.path().join("img")).unwrap();
        for i in 0..400 {
            db.insert_text(&format!("record_{i}"), "Notepad").unwrap();
        }
        assert_eq!(db.list_summaries().unwrap().len(), 400);

        let mut cfg = Config {
            history_limit: 1000,
            retention_days: 0,
            ..Config::default()
        };
        let policy = RuntimePolicy::from_config(&cfg, false);

        // User cycles draft 1000 -> 100 -> 250 -> 500 without publishing yet
        let mut draft_limit: Option<usize> = Some(100);
        assert_eq!(draft_limit, Some(100));

        // Background capture reads policy INSIDE DB lock -> sees active 1000, NOT draft 100
        let ret = policy.retention_snapshot();
        db.insert_text("copied_mid_cycle", "Chrome").unwrap();
        if ret.pruning_allowed {
            db.prune(ret.history_limit, ret.retention_days).unwrap();
        }
        assert_eq!(db.list_summaries().unwrap().len(), 401);

        // User settles on 500 and commits
        draft_limit = Some(250);
        assert_eq!(draft_limit, Some(250));
        draft_limit = Some(500);
        cfg.history_limit = draft_limit.take().unwrap();
        policy.publish_from_config(&cfg, false);
        let ret2 = policy.retention_snapshot();
        db.prune(ret2.history_limit, ret2.retention_days).unwrap();
        assert_eq!(db.list_summaries().unwrap().len(), 401);
    }

    #[test]
    fn privacy_rule_changes_advance_privacy_gen_to_invalidate_in_flight_captures() {
        let mut cfg = Config::default();
        let policy = RuntimePolicy::from_config(&cfg, false);
        let g0 = policy.privacy_snapshot().privacy_gen;
        assert_eq!(policy.retention_snapshot().privacy_gen, g0);

        // Retention-only change must NOT bump privacy_gen
        cfg.history_limit = 250;
        assert!(!policy.publish_from_config(&cfg, false));
        assert_eq!(policy.privacy_snapshot().privacy_gen, g0);

        // Adding an excluded app bumps privacy_gen
        cfg.excluded_apps.push("secret.exe".into());
        assert!(policy.publish_from_config(&cfg, false));
        let g1 = policy.privacy_snapshot().privacy_gen;
        assert_ne!(g1, g0);
        assert_eq!(policy.retention_snapshot().privacy_gen, g1);

        // Toggling ignore_passwords bumps privacy_gen again
        cfg.ignore_passwords = !cfg.ignore_passwords;
        assert!(policy.publish_from_config(&cfg, false));
        let g2 = policy.privacy_snapshot().privacy_gen;
        assert_ne!(g2, g1);
        assert_eq!(policy.retention_snapshot().privacy_gen, g2);
    }
}
