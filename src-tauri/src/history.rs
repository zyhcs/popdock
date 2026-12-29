//! Persistent action history (copy / cut / paste / links / edits).
//!
//! Stored as a JSON array in `<install dir>\history\history.json` by default,
//! or in a custom directory configured by the user. Entries older than the
//! retention window or beyond the max count are pruned automatically.

use crate::config::Config;
use crate::log;
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const FILE_NAME: &str = "history.json";
const MAX_TEXT_CHARS: usize = 20_000;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Entry {
    pub id: u64,
    /// Unix epoch milliseconds.
    pub ts: u64,
    /// copy | cut | paste | link | search | translate | pin | edit | speak
    pub kind: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

pub struct HistoryStore {
    pub dir: PathBuf,
    /// Newest first.
    pub entries: Vec<Entry>,
    pub next_id: u64,
}

impl HistoryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            entries: Vec::new(),
            next_id: 1,
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Default location: `<install dir>/history`, unless the user configured a
/// custom directory.
pub fn resolve_dir(cfg: &Config) -> PathBuf {
    let custom = cfg.history_dir.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir);
    base.join("history")
}

fn prune(entries: &mut Vec<Entry>, cfg: &Config) {
    let days = cfg.history_retention_days.clamp(1, 3650) as u64;
    let cutoff = now_ms().saturating_sub(days * 86_400_000);
    entries.retain(|e| e.ts >= cutoff);
    let max = cfg.history_max_entries.clamp(10, 100_000);
    if entries.len() > max {
        entries.truncate(max);
    }
}

fn save_locked(h: &HistoryStore) {
    if let Err(e) = std::fs::create_dir_all(&h.dir) {
        log::log(format!("history: create_dir_all failed: {e}"));
        return;
    }
    let file = h.dir.join(FILE_NAME);
    let tmp = h.dir.join("history.json.tmp");
    match serde_json::to_vec_pretty(&h.entries) {
        Ok(data) => {
            if std::fs::write(&tmp, &data).is_err() || std::fs::rename(&tmp, &file).is_err() {
                // Rename can fail on some filesystems if the target exists.
                let _ = std::fs::remove_file(&file);
                if std::fs::rename(&tmp, &file).is_err() {
                    let _ = std::fs::write(&file, &data);
                }
            }
        }
        Err(e) => log::log(format!("history: serialize failed: {e}")),
    }
}

fn load_into(h: &mut HistoryStore) {
    let file = h.dir.join(FILE_NAME);
    if let Ok(s) = std::fs::read_to_string(&file) {
        if let Ok(mut list) = serde_json::from_str::<Vec<Entry>>(&s) {
            list.sort_by(|a, b| b.ts.cmp(&a.ts));
            h.next_id = list.iter().map(|e| e.id).max().unwrap_or(0) + 1;
            h.entries = list;
        } else {
            log::log("history: failed to parse history.json, starting fresh");
        }
    }
}

/// Reload from the configured directory (if it changed), prune and persist.
pub fn sync(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let dir = resolve_dir(cfg);
    let st = app.state::<AppState>();
    let mut h = st.history.lock().unwrap();
    if h.dir != dir {
        h.dir = dir.clone();
        h.entries.clear();
        h.next_id = 1;
        load_into(&mut h);
        log::log(format!("history: switched dir to {}", dir.display()));
    }
    if let Err(e) = std::fs::create_dir_all(&h.dir) {
        return Err(format!("无法创建历史目录：{e}"));
    }
    let before = h.entries.len();
    prune(&mut h.entries, cfg);
    save_locked(&h);
    log::log(format!(
        "history: synced {} entries ({} -> {}) in {}",
        h.entries.len(),
        before,
        h.entries.len(),
        h.dir.display()
    ));
    let _ = app.emit_to("history", "history-changed", ());
    Ok(())
}

pub fn add(app: &AppHandle, kind: &str, text: &str, url: Option<&str>) -> Result<(), String> {
    let cfg = {
        let st = app.state::<AppState>();
        let c = st.config.lock().unwrap().clone();
        c
    };
    if !cfg.history_enabled {
        return Ok(());
    }
    if text.trim().is_empty() {
        return Ok(());
    }
    let text: String = if text.chars().count() > MAX_TEXT_CHARS {
        text.chars().take(MAX_TEXT_CHARS).collect()
    } else {
        text.to_string()
    };
    let url = url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());

    let dir = resolve_dir(&cfg);
    let st = app.state::<AppState>();
    let mut h = st.history.lock().unwrap();
    if h.dir != dir {
        drop(h);
        sync(app, &cfg)?;
        h = st.history.lock().unwrap();
    }

    let now = now_ms();
    // Collapse repeats of the same entry: move it to the top and refresh time.
    if let Some(pos) = h.entries.iter().position(|e| e.kind == kind && e.text == text) {
        let mut e = h.entries.remove(pos);
        e.ts = now;
        if url.is_some() {
            e.url = url;
        }
        h.entries.insert(0, e);
    } else {
        let id = h.next_id;
        h.next_id += 1;
        h.entries.insert(
            0,
            Entry {
                id,
                ts: now,
                kind: kind.to_string(),
                text,
                url,
            },
        );
    }
    prune(&mut h.entries, &cfg);
    save_locked(&h);
    let _ = app.emit_to("history", "history-changed", ());
    Ok(())
}

pub fn list(app: &AppHandle) -> Vec<Entry> {
    app.state::<AppState>().history.lock().unwrap().entries.clone()
}

pub fn delete(app: &AppHandle, id: u64) {
    let st = app.state::<AppState>();
    let mut h = st.history.lock().unwrap();
    let before = h.entries.len();
    h.entries.retain(|e| e.id != id);
    if h.entries.len() != before {
        save_locked(&h);
        let _ = app.emit_to("history", "history-changed", ());
    }
}

pub fn clear(app: &AppHandle) {
    let st = app.state::<AppState>();
    let mut h = st.history.lock().unwrap();
    h.entries.clear();
    save_locked(&h);
    log::log("history: cleared");
    let _ = app.emit_to("history", "history-changed", ());
}

pub fn dir_string(app: &AppHandle) -> String {
    app.state::<AppState>()
        .history
        .lock()
        .unwrap()
        .dir
        .to_string_lossy()
        .to_string()
}

pub fn open_dir(app: &AppHandle) -> Result<(), String> {
    let dir = app.state::<AppState>().history.lock().unwrap().dir.clone();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建历史目录：{e}"))?;
    open::that(&dir).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "popdock_history_test_{}_{}_{}",
            tag,
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn entry(id: u64, ts: u64, text: &str) -> Entry {
        Entry {
            id,
            ts,
            kind: "copy".into(),
            text: text.into(),
            url: None,
        }
    }

    #[test]
    fn resolve_dir_defaults_to_exe_sibling_history() {
        let cfg = Config::default();
        let dir = resolve_dir(&cfg);
        assert_eq!(dir.file_name().and_then(|s| s.to_str()), Some("history"));
        assert_eq!(dir.parent(), std::env::current_exe().unwrap().parent());

        let custom = Config {
            history_dir: "  D://custom//hist  ".into(),
            ..Config::default()
        };
        assert_eq!(resolve_dir(&custom), PathBuf::from("D://custom//hist"));
    }

    #[test]
    fn prune_drops_expired_entries() {
        let now = now_ms();
        let day = 86_400_000;
        let mut entries = vec![
            entry(1, now, "fresh"),
            entry(2, now - 10 * day, "ten days"),
            entry(3, now - 31 * day, "expired"),
            entry(4, now - 365 * day, "ancient"),
        ];
        let cfg = Config::default(); // 30 days, 1000 entries
        prune(&mut entries, &cfg);
        assert_eq!(
            entries.iter().map(|e| e.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
    }

    #[test]
    fn prune_enforces_max_entries_keeping_newest() {
        let now = now_ms();
        let mut entries: Vec<Entry> = (0..25)
            .map(|i| entry(i + 1, now - (25 - i) * 1000, &format!("item-{i}")))
            .collect();
        // Newest first, like the store keeps them.
        entries.sort_by(|a, b| b.ts.cmp(&a.ts));
        let cfg = Config {
            history_max_entries: 10,
            ..Config::default()
        };
        prune(&mut entries, &cfg);
        assert_eq!(entries.len(), 10);
        assert_eq!(entries.first().unwrap().text, "item-24");
        assert_eq!(entries.last().unwrap().text, "item-15");
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tmp_dir("roundtrip");
        let mut h = HistoryStore::new(dir.clone());
        h.entries = vec![
            Entry {
                id: 7,
                ts: 1_700_000_000_000,
                kind: "link".into(),
                text: "https://example.com".into(),
                url: Some("https://example.com".into()),
            },
            entry(3, 1_699_000_000_000, "older"),
        ];
        h.next_id = 8;
        save_locked(&h);
        assert!(dir.join("history.json").exists());
        assert!(!dir.join("history.json.tmp").exists());

        let mut loaded = HistoryStore::new(dir.clone());
        load_into(&mut loaded);
        assert_eq!(loaded.entries.len(), 2);
        assert_eq!(loaded.entries[0].id, 7);
        assert_eq!(loaded.entries[0].kind, "link");
        assert_eq!(loaded.entries[0].url.as_deref(), Some("https://example.com"));
        assert_eq!(loaded.next_id, 8);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_ignores_corrupt_file() {
        let dir = tmp_dir("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("history.json"), b"{ not json").unwrap();
        let mut h = HistoryStore::new(dir.clone());
        load_into(&mut h);
        assert!(h.entries.is_empty());
        assert_eq!(h.next_id, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
