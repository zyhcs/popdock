//! Self-update support: check GitHub Releases for a newer version, download
//! the NSIS installer with progress reporting, and launch it silently into
//! the directory PopDock is currently installed in.

use crate::log;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const API_URL: &str = "https://api.github.com/repos/zyhcs/popdock/releases/latest";
const UA: &str = "PopDock-Updater";

/// How long to wait for the first byte before giving up on a stalled network.
const FIRST_BYTE_TIMEOUT: Duration = Duration::from_secs(40);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct UpdateState {
    pub busy: AtomicBool,
    pub cancel: AtomicBool,
    pub cached: Mutex<Option<UpdateInfo>>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub notes: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(|s| s.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

fn version_gt(a: &str, b: &str) -> bool {
    let (x, y) = (parse_version(a), parse_version(b));
    let n = x.len().max(y.len());
    for i in 0..n {
        let xa = *x.get(i).unwrap_or(&0);
        let ya = *y.get(i).unwrap_or(&0);
        if xa != ya {
            return xa > ya;
        }
    }
    false
}

fn agent() -> Result<ureq::Agent, String> {
    // ureq's `native-tls` backend must be wired in explicitly; it uses the
    // Windows certificate store via schannel.
    let tls = ureq::native_tls::TlsConnector::new()
        .map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(READ_TIMEOUT)
        .timeout_write(READ_TIMEOUT)
        .build())
}

/// Fetch the latest release from GitHub and compare it with this build.
pub fn fetch_latest() -> Result<UpdateInfo, String> {
    // The env override is only used for local testing / mirrors.
    let api = std::env::var("POPDOCK_UPDATE_API").unwrap_or_else(|_| API_URL.to_string());
    let resp = agent()?
        .get(&api)
        .set("User-Agent", UA)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("更新服务器返回 HTTP {code}"),
            ureq::Error::Transport(t) => format!("无法连接更新服务器：{t}"),
        })?;
    let rel: Release = resp
        .into_json()
        .map_err(|e| format!("解析更新信息失败：{e}"))?;

    let latest = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let current = env!("CARGO_PKG_VERSION").to_string();
    let has_update = version_gt(&latest, &current);

    let lower = |a: &Asset| a.name.to_lowercase();
    let asset = rel
        .assets
        .iter()
        .find(|a| lower(a).ends_with("-setup.exe") && lower(a).contains("x64"))
        .or_else(|| rel.assets.iter().find(|a| lower(a).ends_with("-setup.exe")))
        .or_else(|| rel.assets.iter().find(|a| lower(a).ends_with(".exe")));

    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest,
        has_update,
        notes: rel.body,
        html_url: if rel.html_url.is_empty() {
            "https://github.com/zyhcs/popdock/releases".to_string()
        } else {
            rel.html_url
        },
        asset_name: asset.map(|a| a.name.clone()).unwrap_or_default(),
        asset_url: asset.map(|a| a.browser_download_url.clone()).unwrap_or_default(),
        asset_size: asset.map(|a| a.size).unwrap_or(0),
    })
}

fn update_dir() -> PathBuf {
    std::env::temp_dir().join("PopDockUpdate")
}

/// Strip anything that could escape the temp update directory.
fn safe_file_name(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    if clean.to_lowercase().ends_with(".exe") && clean.len() > 4 {
        Some(clean)
    } else {
        None
    }
}

fn emit_progress(app: &AppHandle, downloaded: u64, total: u64) {
    let _ = app.emit_to(
        "settings",
        "update-progress",
        serde_json::json!({ "downloaded": downloaded, "total": total }),
    );
}

/// Download the installer to `%TEMP%\PopDockUpdate\<name>`.
pub fn download(
    app: &AppHandle,
    state: &UpdateState,
    url: &str,
    file_name: &str,
) -> Result<PathBuf, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("下载地址无效".into());
    }
    let name = safe_file_name(file_name).ok_or_else(|| "安装包文件名无效".to_string())?;
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("已有更新正在下载".into());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let result = download_inner(app, state, url, &name);
    if let Err(e) = &result {
        log::log(format!("update download failed: {e}"));
    }
    state.busy.store(false, Ordering::SeqCst);
    result
}

fn download_inner(
    app: &AppHandle,
    state: &UpdateState,
    url: &str,
    name: &str,
) -> Result<PathBuf, String> {
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录：{e}"))?;
    let path = dir.join(name);
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }

    let resp = agent()?
        .get(url)
        .set("User-Agent", UA)
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("下载服务器返回 HTTP {code}"),
            ureq::Error::Transport(t) => format!("下载失败：{t}"),
        })?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut file = File::create(&path).map_err(|e| format!("无法写入安装包：{e}"))?;

    let mut buf = vec![0u8; 32 * 1024];
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    emit_progress(app, 0, total);

    loop {
        if state.cancel.load(Ordering::SeqCst) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err("已取消下载".into());
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = file.write_all(&buf[..n]) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("写入安装包失败：{e}"));
                }
                downloaded += n as u64;
                if last_emit.elapsed() >= Duration::from_millis(80) {
                    emit_progress(app, downloaded, total);
                    last_emit = Instant::now();
                }
            }
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(format!("下载中断：{e}"));
            }
        }
        if downloaded == 0 && started.elapsed() > FIRST_BYTE_TIMEOUT {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err("网络长时间没有响应，下载已超时".into());
        }
    }

    if let Err(e) = file.flush() {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(format!("保存安装包失败：{e}"));
    }
    drop(file);

    if downloaded == 0 {
        let _ = std::fs::remove_file(&path);
        return Err("下载内容为空".into());
    }
    if total > 0 && downloaded < total {
        let _ = std::fs::remove_file(&path);
        return Err("下载不完整，请重试".into());
    }
    emit_progress(app, downloaded, total.max(downloaded));
    log::log(format!(
        "update downloaded: {} ({} bytes)",
        path.display(),
        downloaded
    ));
    Ok(path)
}

/// Run the downloaded NSIS installer silently in the current install
/// directory and relaunch PopDock after it finishes.
pub fn install(app: &AppHandle, path: &str) -> Result<(), String> {
    let p = PathBuf::from(path);
    let dir = update_dir();
    if p.parent() != Some(dir.as_path()) {
        return Err("安装包路径无效".into());
    }
    if !p.is_file() {
        return Err("安装包不存在，请重新下载".into());
    }
    let install_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "无法定位当前安装目录".to_string())?;

    log::log(format!(
        "update: launching {} -> {}",
        p.display(),
        install_dir.display()
    ));

    // NSIS flags: /S silent, /UPDATE keep user settings & skip pages, /R
    // relaunch the app afterwards. /D= must be the last argument and must not
    // be quoted, so it is appended raw instead of through normal arg quoting.
    let mut cmd = std::process::Command::new(&p);
    cmd.raw_arg("/S /UPDATE /R");
    cmd.raw_arg(format!("/D={}", install_dir.display()));
    cmd.spawn()
        .map_err(|e| format!("启动安装程序失败：{e}"))?;

    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        app2.exit(0);
    });
    Ok(())
}
