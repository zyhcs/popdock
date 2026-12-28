//! Tiny file logger so the tray app can be diagnosed without a console.
//! Log file: %TEMP%\popdock.log

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

pub fn log_path() -> std::path::PathBuf {
    std::env::temp_dir().join("popdock.log")
}

pub fn init() {
    START.get_or_init(Instant::now);
    let _ = std::fs::write(
        log_path(),
        format!("=== PopDock {} ===\n", env!("CARGO_PKG_VERSION")),
    );
}

pub fn log(msg: impl AsRef<str>) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(f, "[{t:8.3}s] {}", msg.as_ref());
    }
}
