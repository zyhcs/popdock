//! Windows startup registration (HKCU\...\Run).

use crate::log;
use crate::win;

const VALUE_NAME: &str = "PopDock";

fn launch_command() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|p| format!("\"{}\"", p.to_string_lossy()))
}

/// Create or remove the HKCU Run entry so PopDock starts at sign-in.
pub fn apply(enabled: bool) -> Result<(), String> {
    if enabled {
        let cmd = launch_command().ok_or_else(|| "无法确定程序路径".to_string())?;
        win::reg_set_run_value(VALUE_NAME, &cmd)?;
        log::log(format!("autostart enabled: {cmd}"));
    } else {
        win::reg_delete_run_value(VALUE_NAME)?;
        log::log("autostart disabled");
    }
    Ok(())
}

/// True when the registry entry exists and points at the current executable.
pub fn is_enabled() -> bool {
    let Some(cmd) = launch_command() else {
        return false;
    };
    match win::reg_get_run_value(VALUE_NAME) {
        Some(v) => v.trim().eq_ignore_ascii_case(cmd.trim()),
        None => false,
    }
}

/// Heal the registry entry at startup when autostart is enabled (the exe may
/// have been moved or updated since it was first written).
pub fn sync(enabled: bool) {
    if enabled && !is_enabled() {
        if let Err(e) = apply(true) {
            log::log(format!("autostart sync failed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_value_reads_as_none_and_delete_is_idempotent() {
        // Use a name we never write so the user's real Run entries are untouched.
        let probe = "PopDockTestProbeNotUsed";
        win::reg_delete_run_value(probe).expect("delete absent value should succeed");
        assert!(win::reg_get_run_value(probe).is_none());
    }
}
