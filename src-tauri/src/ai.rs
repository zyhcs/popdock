//! AI actions backend.
//!
//! Three interchangeable providers, all streaming text back through the same
//! `on_delta` callback:
//! - `api`: OpenAI-compatible Chat Completions over HTTPS (SSE streaming).
//! - `cli`: any local command line; prompt via stdin, or as one argument where
//!   `{prompt}` appears.
//! - `acp`: Agent Client Protocol agents (JSON-RPC 2.0 over stdio:
//!   `initialize` -> `session/new` -> `session/prompt`, text streamed through
//!   `session/update` -> `agent_message_chunk`).
//!
//! PopDock itself never stores the text or the reply; the caller chooses what
//! (if anything) to record in history.

use crate::config::{AiPreset, Config};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Largest selection sent to an AI action (characters).
pub const MAX_AI_CHARS: usize = 20_000;
const API_CONNECT_TIMEOUT_SECS: u64 = 8;
const API_READ_TIMEOUT_SECS: u64 = 120;
const CLI_TIMEOUT_SECS: u64 = 300;
const ACP_HANDSHAKE_TIMEOUT_SECS: u64 = 60;
const ACP_PROMPT_TIMEOUT_SECS: u64 = 300;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, serde::Serialize, Debug)]
pub struct AiResult {
    pub text: String,
    /// Short display name of the backend (model name, `CLI · exe`, `ACP · exe`).
    pub provider: String,
    /// "api" | "cli" | "acp"
    pub provider_id: String,
    pub preset: String,
    pub preset_id: String,
    pub elapsed_ms: u64,
}

/// Streaming chunk sent to the bar window while a request is running.
#[derive(Clone, serde::Serialize, Debug)]
pub struct AiDelta {
    pub request_id: String,
    pub delta: String,
}

pub struct RunCtx<'a> {
    pub cfg: &'a Config,
    pub preset: &'a AiPreset,
    pub text: &'a str,
    pub key: Option<&'a str>,
    pub cancel: &'a AtomicBool,
    pub on_delta: &'a mut dyn FnMut(&str),
}

fn clip(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.trim().chars().enumerate() {
        if i >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn compact_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Fill a prompt template. `{text}` is replaced by the selection; when the
/// template has no placeholder the selection is appended after a blank line.
pub fn fill_prompt(template: &str, text: &str) -> String {
    let t = template.trim();
    if t.is_empty() {
        return text.to_string();
    }
    if t.contains("{text}") {
        t.replace("{text}", text)
    } else {
        format!("{t}\n\n{text}")
    }
}

pub fn chat_endpoint(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.is_empty() {
        return "https://api.openai.com/v1/chat/completions".into();
    }
    if b.ends_with("/chat/completions") {
        return b.to_string();
    }
    format!("{b}/chat/completions")
}

/// Run the configured AI provider for one preset + selection.
pub fn run(ctx: RunCtx<'_>) -> Result<AiResult, String> {
    let started = Instant::now();
    let RunCtx {
        cfg,
        preset,
        text,
        key,
        cancel,
        on_delta,
    } = ctx;
    let text = text.trim();
    if text.is_empty() {
        return Err("没有可处理的文字".into());
    }
    let count = text.chars().count();
    if count > MAX_AI_CHARS {
        return Err(format!(
            "选中的文字有 {count} 字，AI 动作目前最多处理 {MAX_AI_CHARS} 字，请分段选中后再试"
        ));
    }
    let prompt = fill_prompt(&preset.prompt, text);
    let provider_key = cfg.ai_provider.trim();
    let (out, provider, provider_id) = match provider_key {
        "cli" => (
            run_cli(cfg, &prompt, cancel, on_delta)?,
            cli_display(cfg),
            "cli",
        ),
        "acp" => (
            run_acp(cfg, &prompt, cancel, on_delta)?,
            acp_display(cfg),
            "acp",
        ),
        _ => (
            run_api(cfg, &prompt, key.unwrap_or("").trim(), cancel, on_delta)?,
            api_display(cfg),
            "api",
        ),
    };
    let text = out.trim().to_string();
    if text.is_empty() {
        return Err("AI 没有返回任何文本".into());
    }
    Ok(AiResult {
        text,
        provider,
        provider_id: provider_id.into(),
        preset: preset.name.clone(),
        preset_id: preset.id.clone(),
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// Settings "测试连接": sends a tiny prompt through the configured provider.
pub fn test(cfg: &Config, key: Option<&str>) -> Result<String, String> {
    let preset = AiPreset {
        id: "ai_test".into(),
        name: "测试".into(),
        prompt: "请只回复四个字：连接成功。不要解释。\n\n{text}".into(),
        builtin: false,
    };
    let cancel = AtomicBool::new(false);
    let mut sink = |_: &str| {};
    let res = run(RunCtx {
        cfg,
        preset: &preset,
        text: "测试",
        key,
        cancel: &cancel,
        on_delta: &mut sink,
    })?;
    Ok(clip(&res.text, 120))
}

// ---------------------------------------------------------------------------
// Provider display helpers
// ---------------------------------------------------------------------------

fn api_display(cfg: &Config) -> String {
    let m = cfg.ai_model.trim();
    if m.is_empty() {
        "API".into()
    } else {
        m.to_string()
    }
}

fn cli_display(cfg: &Config) -> String {
    let exe = first_exe(cfg.ai_cli_command.trim());
    if exe.is_empty() {
        "CLI".into()
    } else {
        format!("CLI · {exe}")
    }
}

fn acp_display(cfg: &Config) -> String {
    let exe = first_exe(cfg.ai_acp_command.trim());
    if exe.is_empty() {
        "ACP".into()
    } else {
        format!("ACP · {exe}")
    }
}

fn first_exe(cmd: &str) -> String {
    if cmd.is_empty() {
        return String::new();
    }
    let first = match split_command_line(cmd) {
        Ok(t) => t.into_iter().next().unwrap_or_default(),
        Err(_) => cmd.split_whitespace().next().unwrap_or("").to_string(),
    };
    let clean = first.trim_matches('"');
    clean
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(clean)
        .to_string()
}

// ---------------------------------------------------------------------------
// OpenAI-compatible API
// ---------------------------------------------------------------------------

fn api_agent() -> Result<ureq::Agent, String> {
    // native-tls must be wired in explicitly (same as the updater / translate).
    let tls = ureq::native_tls::TlsConnector::new()
        .map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(API_CONNECT_TIMEOUT_SECS))
        .timeout_read(Duration::from_secs(API_READ_TIMEOUT_SECS))
        .user_agent("PopDock")
        .build())
}

fn api_net_error(e: ureq::Transport) -> String {
    let what = match e.kind() {
        ureq::ErrorKind::ConnectionFailed => "无法连接",
        ureq::ErrorKind::Dns => "域名解析失败",
        ureq::ErrorKind::Io => "连接中断或超时",
        _ => "网络错误",
    };
    format!("AI 接口{what}")
}

fn api_error_message(v: &Value) -> Option<String> {
    let err = &v["error"];
    err.get("message")
        .and_then(Value::as_str)
        .or_else(|| err.as_str())
        .or_else(|| v.get("message").and_then(Value::as_str))
        .or_else(|| v.get("detail").and_then(Value::as_str))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn api_status_error(code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| api_error_message(&v))
        .map(|m| clip(&m, 180));
    let suffix = detail
        .as_deref()
        .map(|d| format!("：{d}"))
        .unwrap_or_default();
    match code {
        401 | 403 => {
            if detail.is_none() {
                format!("API 密钥无效或未填写（HTTP {code}）")
            } else {
                format!("API 密钥无效或未填写（HTTP {code}）{suffix}")
            }
        }
        404 => format!("接口地址或模型不存在（HTTP 404）{suffix}"),
        429 => format!("请求过于频繁或额度不足（HTTP 429）{suffix}"),
        _ => format!("AI 接口返回 HTTP {code}{suffix}"),
    }
}

/// Parse one `data:` payload of a Chat Completions SSE stream.
pub fn parse_openai_stream_chunk(data: &str) -> Option<String> {
    let v: Value = serde_json::from_str(data).ok()?;
    let choice = &v["choices"][0];
    let delta = &choice["delta"]["content"];
    if let Some(s) = delta.as_str() {
        return Some(s.to_string());
    }
    if let Some(arr) = delta.as_array() {
        let mut out = String::new();
        for part in arr {
            if let Some(t) = part.get("text").and_then(Value::as_str) {
                out.push_str(t);
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    if let Some(s) = choice["message"]["content"].as_str() {
        return Some(s.to_string());
    }
    None
}

/// Parse a non-streaming Chat Completions JSON body.
pub fn parse_openai_json(body: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(body)
        .map_err(|_| format!("AI 接口返回的不是 JSON：{}", clip(body, 160)))?;
    if v.get("error").is_some() {
        if let Some(msg) = api_error_message(&v) {
            return Err(format!("AI 接口报错：{}", clip(&msg, 200)));
        }
    }
    let content = &v["choices"][0]["message"]["content"];
    if let Some(s) = content.as_str() {
        if !s.trim().is_empty() {
            return Ok(s.to_string());
        }
    }
    if let Some(arr) = content.as_array() {
        let mut out = String::new();
        for part in arr {
            if let Some(t) = part.get("text").and_then(Value::as_str) {
                out.push_str(t);
            }
        }
        if !out.trim().is_empty() {
            return Ok(out);
        }
    }
    Err("AI 接口的返回中没有文本内容（请确认该地址兼容 OpenAI Chat Completions）".into())
}

fn run_api(
    cfg: &Config,
    prompt: &str,
    key: &str,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let model = cfg.ai_model.trim();
    if model.is_empty() {
        return Err(
            "尚未填写模型名称：请到「设置 → 通用 → AI 动作」填写模型，或选择 API 服务预设"
                .into(),
        );
    }
    let base = cfg.ai_base_url.trim();
    if !base.is_empty()
        && !(base.starts_with("http://") || base.starts_with("https://"))
    {
        return Err("API 地址需要以 http:// 或 https:// 开头".into());
    }
    let url = chat_endpoint(base);
    let agent = api_agent()?;
    let mut req = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Accept", "text/event-stream, application/json");
    if !key.is_empty() {
        req = req.set("Authorization", &format!("Bearer {key}"));
    }
    let body = json!({
        "model": model,
        "stream": true,
        "messages": [{ "role": "user", "content": prompt }],
    });
    if cancel.load(Ordering::SeqCst) {
        return Err("已停止生成".into());
    }
    let resp = match req.send_json(body) {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let body = r.into_string().unwrap_or_default();
            return Err(api_status_error(code, &body));
        }
        Err(ureq::Error::Transport(t)) => return Err(api_net_error(t)),
    };
    let ctype = resp
        .header("content-type")
        .unwrap_or("")
        .to_ascii_lowercase();
    if ctype.contains("text/event-stream") {
        let mut reader = BufReader::new(resp.into_reader());
        let mut line = String::new();
        let mut full = String::new();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("已停止生成".into());
            }
            line.clear();
            let n = reader
                .read_line(&mut line)
                .map_err(|e| format!("读取 AI 响应中断：{e}"))?;
            if n == 0 {
                break;
            }
            let trimmed = line.trim();
            let Some(data) = trimmed.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                break;
            }
            if let Some(delta) = parse_openai_stream_chunk(data) {
                if !delta.is_empty() {
                    full.push_str(&delta);
                    on_delta(&delta);
                }
            }
        }
        if full.trim().is_empty() {
            return Err("AI 返回了空内容".into());
        }
        Ok(full)
    } else {
        let body = resp
            .into_string()
            .map_err(|e| format!("读取 AI 响应失败：{e}"))?;
        let out = parse_openai_json(&body)?;
        on_delta(&out);
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Generic local CLI
// ---------------------------------------------------------------------------

/// Split a Windows command line into arguments, honouring double and single
/// quotes. `\"` and `\\` are unescaped inside double quotes.
pub fn split_command_line(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_double = false;
    let mut in_single = false;
    let mut has = false;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if !in_single => {
                in_double = !in_double;
                has = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                has = true;
            }
            '\\' if in_double => match chars.peek() {
                Some('"') => {
                    cur.push('"');
                    chars.next();
                }
                Some('\\') => {
                    cur.push('\\');
                    chars.next();
                }
                _ => cur.push('\\'),
            },
            c if c.is_whitespace() && !in_double && !in_single => {
                if !cur.is_empty() || has {
                    tokens.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => cur.push(c),
        }
    }
    if in_double || in_single {
        return Err("命令中的引号没有闭合".into());
    }
    if !cur.is_empty() || has {
        tokens.push(cur);
    }
    Ok(tokens)
}

fn home_dir() -> String {
    std::env::var("USERPROFILE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| ".".into())
}

/// Resolve `exe` against PATH + PATHEXT so `.cmd` scripts (`npx`, `claude`,
/// `gemini`, …) work without the user spelling out the extension.
fn resolve_exe(exe: &str) -> String {
    let has_path = exe.contains('\\') || exe.contains('/');
    if has_path || std::path::Path::new(exe).extension().is_some() {
        return exe.to_string();
    }
    let Ok(paths) = std::env::var("PATH") else {
        return exe.to_string();
    };
    let pathext = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    for dir in std::env::split_paths(&paths) {
        for ext in pathext.split(';').filter(|e| !e.trim().is_empty()) {
            let cand = dir.join(format!("{exe}{}", ext.trim().to_ascii_lowercase()));
            if cand.is_file() {
                return cand.to_string_lossy().into_owned();
            }
        }
    }
    exe.to_string()
}

fn build_command(exe: &str, args: &[String]) -> Command {
    let resolved = resolve_exe(exe);
    let lower = resolved.to_ascii_lowercase();
    let mut cmd = if lower.ends_with(".cmd") || lower.ends_with(".bat") {
        let mut c = Command::new("cmd.exe");
        c.arg("/D").arg("/C").arg(&resolved);
        c
    } else {
        Command::new(&resolved)
    };
    cmd.args(args);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.current_dir(home_dir());
    cmd
}

fn spawn_cmd(cmd: &mut Command, exe: &str) -> Result<Child, String> {
    cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!(
            "找不到命令「{exe}」：请确认已安装并在 PATH 中，或填写完整路径"
        ),
        std::io::ErrorKind::PermissionDenied => format!("没有权限执行命令「{exe}」"),
        _ => format!("无法启动命令「{exe}」：{e}"),
    })
}

fn drain_to_string(mut r: impl Read + Send + 'static, buf: Arc<Mutex<String>>) {
    let mut tmp = [0u8; 1024];
    loop {
        match r.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut g = buf.lock().unwrap();
                if g.len() < 8192 {
                    g.push_str(&String::from_utf8_lossy(&tmp[..n]));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Installed-tool detection for the settings page
// ---------------------------------------------------------------------------

/// Like `resolve_exe`, but returns `None` instead of falling back to the raw
/// name when the executable cannot be found on PATH (or an explicitly written
/// path does not exist).
pub fn locate_exe(exe: &str) -> Option<String> {
    let has_path = exe.contains('\\') || exe.contains('/');
    if has_path || std::path::Path::new(exe).extension().is_some() {
        return if std::path::Path::new(exe).is_file() {
            Some(exe.to_string())
        } else {
            None
        };
    }
    let Ok(paths) = std::env::var("PATH") else {
        return None;
    };
    let pathext = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    for dir in std::env::split_paths(&paths) {
        for ext in pathext.split(';').filter(|e| !e.trim().is_empty()) {
            let cand = dir.join(format!("{exe}{}", ext.trim().to_ascii_lowercase()));
            if cand.is_file() {
                return Some(cand.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// A locally installed AI tool PopDock knows how to drive, shown as a chip in
/// the settings page so the user can fill the command with one click.
#[derive(Clone, serde::Serialize, Debug)]
pub struct DetectedTool {
    pub id: String,
    pub name: String,
    pub note: String,
    /// Where the executable was found (absolute path when on PATH).
    pub path: String,
    /// Recommended command for the "cli" provider, when applicable.
    pub cli: Option<String>,
    /// Recommended command for the "acp" provider, when applicable.
    pub acp: Option<String>,
}

/// Known tools: (exe, display name, note, recommended CLI command, recommended
/// ACP command). `{prompt}` in a command is replaced by the selection as a
/// single argument; without it the prompt is piped through stdin.
const KNOWN_TOOLS: &[(&str, &str, &str, Option<&str>, Option<&str>)] = &[
    (
        "agy",
        "Antigravity（Gemini）",
        "Antigravity 自带的 Gemini CLI，-p 直接提问（print 模式）；如需 ACP 可手动填 agy acp 试试，需 Antigravity 服务可用",
        Some("agy -p {prompt}"),
        None,
    ),
    (
        "opencode",
        "OpenCode",
        "开源编码 Agent，支持 run 子命令与原生 ACP",
        Some("opencode run {prompt}"),
        Some("opencode acp"),
    ),
    (
        "claude",
        "Claude Code",
        "Anthropic 的 Claude CLI（ACP 需另装适配器，见下方单独条目）",
        Some("claude -p {prompt}"),
        None,
    ),
    (
        "claude-code-acp",
        "Claude Code · ACP 适配器",
        "Claude Code 的 ACP 适配器（npm install -g @zed-industries/claude-code-acp）",
        None,
        Some("claude-code-acp"),
    ),
    (
        "gemini",
        "Gemini CLI",
        "Google 官方 Gemini CLI（npm install -g @google/gemini-cli）",
        Some("gemini -p {prompt}"),
        Some("gemini --experimental-acp"),
    ),
    (
        "codex",
        "Codex CLI",
        "OpenAI 的 Codex CLI",
        Some("codex exec {prompt}"),
        None,
    ),
    (
        "qwen",
        "Qwen Code",
        "通义千问 Qwen Code CLI",
        Some("qwen -p {prompt}"),
        Some("qwen --experimental-acp"),
    ),
    (
        "iflow",
        "iFlow CLI",
        "心流 iFlow CLI",
        Some("iflow -p {prompt}"),
        None,
    ),
    (
        "crush",
        "Crush",
        "Charm 的 Crush CLI",
        Some("crush run {prompt}"),
        None,
    ),
    (
        "goose",
        "Goose",
        "Block 的 Goose CLI",
        Some("goose run --text {prompt}"),
        None,
    ),
    (
        "cursor-agent",
        "Cursor Agent",
        "Cursor 的 Agent CLI",
        Some("cursor-agent -p {prompt}"),
        None,
    ),
    (
        "llm",
        "llm",
        "simonw 的 llm 命令行工具",
        Some("llm {prompt}"),
        None,
    ),
    (
        "aichat",
        "AIChat",
        "aichat 命令行工具",
        Some("aichat {prompt}"),
        None,
    ),
    // Ollama's command depends on which models are installed, so its `cli`
    // entry is filled in dynamically by `detect_installed_tools`.
    (
        "ollama",
        "Ollama",
        "本地模型运行时，检测到的模型会自动填入命令",
        Some(""),
        None,
    ),
];

/// Parse `ollama list` and return installed model names (first column).
fn ollama_models() -> Vec<String> {
    let mut cmd = build_command("ollama", &["list".to_string()]);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1) // header row: NAME ID SIZE MODIFIED
        .filter_map(|line| {
            let name = line.split_whitespace().next()?.to_string();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// Detect known AI tools by scanning PATH + PATHEXT. Only tools that PopDock
/// can actually drive (at least one usable command) are returned.
pub fn detect_installed_tools() -> Vec<DetectedTool> {
    let mut found = Vec::new();
    for (exe, name, note, cli, acp) in KNOWN_TOOLS {
        let Some(path) = locate_exe(exe) else {
            continue;
        };
        let mut tool = DetectedTool {
            id: (*exe).to_string(),
            name: (*name).to_string(),
            note: (*note).to_string(),
            path,
            cli: cli.filter(|c| !c.is_empty()).map(|c| c.to_string()),
            acp: acp.map(|c| c.to_string()),
        };
        if *exe == "ollama" {
            let models = ollama_models();
            if models.is_empty() {
                tool.cli = None;
                tool.note =
                    "本地模型运行时。还没有已下载的模型，先在终端运行 ollama pull <模型名> 再回来检测"
                        .to_string();
            } else {
                let first = &models[0];
                tool.cli = Some(format!("ollama run {first} {{prompt}}"));
                let shown: Vec<String> = models.iter().take(4).cloned().collect();
                let more = if models.len() > 4 { " 等" } else { "" };
                tool.note = format!(
                    "本地模型运行时，检测到 {} 个模型：{}{}；命令默认用第一个模型，可改",
                    models.len(),
                    shown.join("、"),
                    more
                );
            }
        }
        if tool.cli.is_none() && tool.acp.is_none() {
            continue;
        }
        found.push(tool);
    }
    found
}

// ---------------------------------------------------------------------------
// Model enumeration ("选择模型" chips for detected tools)
// ---------------------------------------------------------------------------

/// Hard deadline for fetching a tool's model list (`agy models` needs ~40s on
/// first run; anything beyond this is treated as a wedged process).
const MODEL_LIST_TIMEOUT_SECS: u64 = 90;

/// A selectable model offered by an installed CLI tool (from `agy models`,
/// `ollama list`, ...), rendered as a chip under the command input.
#[derive(Clone, serde::Serialize, Debug, PartialEq)]
pub struct DetectedModel {
    pub id: String,
    pub label: String,
}

/// Whether this executable exposes an enumerable model list, and which
/// known tool it is. Accepts bare names and full paths.
pub fn model_source_exe(exe: &str) -> Option<&'static str> {
    let base = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    let stem = std::path::Path::new(base)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| base.to_string())
        .to_ascii_lowercase();
    match stem.as_str() {
        "ollama" => Some("ollama"),
        "agy" => Some("agy"),
        _ => None,
    }
}

/// Parse the TSV output of `agy models` (`id\tdisplay name`); header-ish
/// progress lines without a tab are ignored.
fn parse_agy_models(out: &str) -> Vec<DetectedModel> {
    out.lines()
        .filter_map(|line| {
            let (id, label) = line.trim().split_once('\t')?;
            let id = id.trim();
            if id.is_empty() || id.contains(' ') {
                return None;
            }
            let label = label.trim();
            Some(DetectedModel {
                id: id.to_string(),
                label: if label.is_empty() {
                    id.to_string()
                } else {
                    label.to_string()
                },
            })
        })
        .collect()
}

/// Parse `ollama list` (header row + whitespace-separated columns).
fn parse_ollama_models(out: &str) -> Vec<DetectedModel> {
    out.lines()
        .skip(1) // header row: NAME ID SIZE MODIFIED
        .filter_map(|line| {
            let id = line.split_whitespace().next()?.to_string();
            (!id.is_empty()).then(|| DetectedModel {
                label: id.clone(),
                id,
            })
        })
        .collect()
}

/// Run a command capturing stdout with a hard deadline, so a wedged CLI can
/// never hang the settings page. Returns `None` on spawn failure or timeout.
fn capture_with_deadline(exe: &str, args: &[&str], timeout: u64) -> Option<String> {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let mut cmd = build_command(exe, &args);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let buf = Arc::new(Mutex::new(String::new()));
    let reader_buf = Arc::clone(&buf);
    std::thread::spawn(move || {
        let mut tmp = [0u8; 4096];
        let mut text = String::new();
        while let Ok(n) = out.read(&mut tmp) {
            if n == 0 {
                break;
            }
            text.push_str(&String::from_utf8_lossy(&tmp[..n]));
        }
        *reader_buf.lock().unwrap() = text;
    });
    let deadline = Instant::now() + Duration::from_secs(timeout);
    loop {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        if let Ok(Some(_)) = child.try_wait() {
            // Give the reader thread a moment to finish draining the pipe.
            std::thread::sleep(Duration::from_millis(150));
            return Some(buf.lock().unwrap().clone());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Enumerate the models a detected CLI offers. Blocking; call from a worker
/// thread. Unknown tools return an empty list.
pub fn list_models_for(exe: &str) -> Vec<DetectedModel> {
    match model_source_exe(exe) {
        Some("ollama") => ollama_models()
            .into_iter()
            .map(|id| DetectedModel {
                label: id.clone(),
                id,
            })
            .collect(),
        Some("agy") => capture_with_deadline("agy", &["models"], MODEL_LIST_TIMEOUT_SECS)
            .map(|out| parse_agy_models(&out))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Incremental UTF-8 decoder so multi-byte characters split across chunk
/// boundaries are never torn apart in the streamed text.
#[derive(Default)]
struct Utf8Stream {
    pending: Vec<u8>,
}

impl Utf8Stream {
    fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::new();
        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(s) => {
                    out.push_str(s);
                    self.pending.clear();
                    break;
                }
                Err(e) => {
                    let good = e.valid_up_to();
                    if good > 0 {
                        let s = std::str::from_utf8(&self.pending[..good])
                            .unwrap_or("")
                            .to_string();
                        out.push_str(&s);
                    }
                    match e.error_len() {
                        Some(bad) => {
                            out.push('\u{FFFD}');
                            self.pending.drain(..good + bad);
                        }
                        None => {
                            self.pending.drain(..good);
                            break;
                        }
                    }
                }
            }
        }
        out
    }

    fn finish(&mut self) -> String {
        let s = String::from_utf8_lossy(&self.pending).into_owned();
        self.pending.clear();
        s
    }
}

/// Remove ANSI CSI / OSC escape sequences (some CLIs colourise even piped).
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\u{07}' {
                            break;
                        }
                        if ch == '\u{1b}' {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn run_cli(
    cfg: &Config,
    prompt: &str,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let raw = cfg.ai_cli_command.trim();
    if raw.is_empty() {
        return Err(
            "尚未配置本地 CLI 命令：请到「设置 → 通用 → AI 动作」填写，例如 claude -p 或 ollama run qwen3"
                .into(),
        );
    }
    let tokens = split_command_line(raw).map_err(|e| format!("本地 CLI 命令格式有误：{e}"))?;
    let Some((exe, rest)) = tokens.split_first() else {
        return Err("本地 CLI 命令为空".into());
    };
    let mut args: Vec<String> = rest
        .iter()
        .map(|a| crate::expand_env_vars(a))
        .collect();
    let mut via_arg = false;
    for a in args.iter_mut() {
        if a.contains("{prompt}") {
            via_arg = true;
            *a = a.replace("{prompt}", prompt);
        }
    }
    let mut cmd = build_command(&crate::expand_env_vars(exe), &args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if via_arg {
        cmd.stdin(Stdio::null());
    } else {
        cmd.stdin(Stdio::piped());
    }
    let mut child = spawn_cmd(&mut cmd, exe)?;
    if !via_arg {
        if let Some(mut stdin) = child.stdin.take() {
            let data = prompt.as_bytes().to_vec();
            std::thread::spawn(move || {
                let _ = stdin.write_all(&data);
                let _ = stdin.flush();
            });
        }
    }
    let stdout = child.stdout.take().ok_or("无法读取本地 CLI 输出")?;
    let err_buf = Arc::new(Mutex::new(String::new()));
    if let Some(se) = child.stderr.take() {
        let eb = err_buf.clone();
        std::thread::spawn(move || drain_to_string(se, eb));
    }
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut rd = stdout;
        let mut buf = [0u8; 2048];
        loop {
            match rd.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let deadline = Instant::now() + Duration::from_secs(CLI_TIMEOUT_SECS);
    let mut dec = Utf8Stream::default();
    let mut full = String::new();
    let mut timed_out = false;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("已停止生成".into());
        }
        if Instant::now() >= deadline {
            timed_out = true;
            break;
        }
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(bytes) => {
                let s = dec.push(&bytes);
                if !s.is_empty() {
                    full.push_str(&s);
                    on_delta(&s);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if timed_out {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("本地 CLI 运行超时（{CLI_TIMEOUT_SECS} 秒）"));
    }
    let tail = dec.finish();
    if !tail.is_empty() {
        full.push_str(&tail);
        on_delta(&tail);
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if cancel.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("已停止生成".into());
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("本地 CLI 运行超时（{CLI_TIMEOUT_SECS} 秒）"));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => break None,
        }
    };
    let cleaned = strip_ansi(&full).trim().to_string();
    let stderr_text = err_buf.lock().unwrap().clone();
    if cleaned.is_empty() {
        let code = status
            .and_then(|s| s.code())
            .map(|c| c.to_string())
            .unwrap_or_else(|| "未知".into());
        let err = compact_ws(&strip_ansi(&stderr_text));
        if err.is_empty() {
            return Err(format!("本地 CLI 没有输出任何内容（退出码 {code}）"));
        }
        return Err(format!(
            "本地 CLI 没有输出内容（退出码 {code}）：{}",
            clip(&err, 200)
        ));
    }
    Ok(cleaned)
}

// ---------------------------------------------------------------------------
// ACP (Agent Client Protocol) agent over stdio
// ---------------------------------------------------------------------------

struct AcpProc {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    stderr: Arc<Mutex<String>>,
}

impl AcpProc {
    fn stderr_tail(&self) -> String {
        let s = self.stderr.lock().unwrap();
        let flat = compact_ws(&strip_ansi(&s));
        let n = flat.chars().count();
        flat.chars().skip(n.saturating_sub(240)).collect()
    }

    fn exit_detail(&self, code: Option<i32>) -> String {
        let tail = self.stderr_tail();
        let code = code
            .map(|c| format!("退出码 {c}"))
            .unwrap_or_else(|| "已退出".into());
        if tail.is_empty() {
            format!("ACP Agent 提前退出（{code}）")
        } else {
            format!("ACP Agent 提前退出（{code}）：{tail}")
        }
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err("ACP 连接已关闭".into());
        };
        let line = serde_json::to_string(v).map_err(|e| e.to_string())?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|e| format!("向 ACP Agent 发送消息失败：{e}"))
    }
}

impl Drop for AcpProc {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum AcpMsg {
    Response(Value),
    Request(Value),
    Notification(Value),
    Ignore,
}

fn classify_acp(v: &Value) -> AcpMsg {
    let has_method = v.get("method").and_then(Value::as_str).is_some();
    let has_id = v.get("id").is_some();
    if has_method && has_id {
        AcpMsg::Request(v.clone())
    } else if has_method {
        AcpMsg::Notification(v.clone())
    } else if has_id {
        AcpMsg::Response(v.clone())
    } else {
        AcpMsg::Ignore
    }
}

fn spawn_acp(cmdline: &str) -> Result<AcpProc, String> {
    let tokens = split_command_line(cmdline).map_err(|e| format!("ACP Agent 命令格式有误：{e}"))?;
    let Some((exe, rest)) = tokens.split_first() else {
        return Err("ACP Agent 命令为空".into());
    };
    let args: Vec<String> = rest.iter().map(|a| crate::expand_env_vars(a)).collect();
    let mut cmd = build_command(&crate::expand_env_vars(exe), &args);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn_cmd(&mut cmd, exe)?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().ok_or("无法读取 ACP Agent 输出")?;
    let err_buf = Arc::new(Mutex::new(String::new()));
    if let Some(se) = child.stderr.take() {
        let eb = err_buf.clone();
        std::thread::spawn(move || drain_to_string(se, eb));
    }
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    Ok(AcpProc {
        child,
        stdin,
        lines: rx,
        stderr: err_buf,
    })
}

/// Wait for the JSON-RPC response to `want_id`, handling notifications and
/// answering any agent -> client requests (permission requests are declined;
/// PopDock does not advertise fs / terminal capabilities).
fn acp_wait_for(
    proc: &mut AcpProc,
    want_id: u64,
    deadline: Instant,
    label: &str,
    cancel: &AtomicBool,
    on_notification: &mut dyn FnMut(&Value),
) -> Result<Value, String> {
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("已停止生成".into());
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(format!("ACP Agent {label}超时"));
        }
        let step = (deadline - now).min(Duration::from_millis(120));
        match proc.lines.recv_timeout(step) {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                match classify_acp(&v) {
                    AcpMsg::Response(r) => {
                        if r.get("id").and_then(Value::as_u64) == Some(want_id) {
                            if let Some(err) = r.get("error") {
                                let msg = err
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("未知错误");
                                let code = err.get("code").and_then(Value::as_i64).unwrap_or(0);
                                return Err(format!(
                                    "ACP Agent 返回错误（{code}）：{}",
                                    clip(msg, 200)
                                ));
                            }
                            return Ok(r.get("result").cloned().unwrap_or(Value::Null));
                        }
                    }
                    AcpMsg::Notification(n) => on_notification(&n),
                    AcpMsg::Request(req) => {
                        let method = req
                            .get("method")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let id = req.get("id").cloned().unwrap_or(Value::Null);
                        let reply = if method == "session/request_permission" {
                            json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "outcome": { "outcome": "cancelled" } }
                            })
                        } else {
                            json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "error": { "code": -32601, "message": "PopDock 不支持该客户端方法" }
                            })
                        };
                        proc.send(&reply)?;
                    }
                    AcpMsg::Ignore => {}
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let code = proc
                    .child
                    .try_wait()
                    .ok()
                    .flatten()
                    .and_then(|s| s.code());
                return Err(proc.exit_detail(code));
            }
        }
    }
}

/// Extract streamed agent text from a `session/update` notification's params.
pub fn acp_update_text(params: &Value) -> Option<String> {
    let update = params.get("update")?;
    if update.get("sessionUpdate").and_then(Value::as_str) != Some("agent_message_chunk") {
        return None;
    }
    let content = update.get("content")?;
    if content.get("type").and_then(Value::as_str) == Some("text") {
        content
            .get("text")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
    } else {
        None
    }
}

fn run_acp(
    cfg: &Config,
    prompt: &str,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let cmdline = cfg.ai_acp_command.trim();
    if cmdline.is_empty() {
        return Err(
            "尚未配置 ACP Agent 命令：请到「设置 → 通用 → AI 动作」填写，例如 claude-code-acp 或 gemini --experimental-acp"
                .into(),
        );
    }
    let mut proc = spawn_acp(cmdline)?;

    // 1. initialize
    proc.send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": 1,
            "clientCapabilities": {},
            "clientInfo": {
                "name": "popdock",
                "title": "PopDock",
                "version": env!("CARGO_PKG_VERSION"),
            }
        }
    }))?;
    let deadline = Instant::now() + Duration::from_secs(ACP_HANDSHAKE_TIMEOUT_SECS);
    let init_res = acp_wait_for(&mut proc, 1, deadline, "初始化", cancel, &mut |_| {})?;
    let ver = init_res
        .get("protocolVersion")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    if ver != 1 {
        return Err(format!(
            "ACP Agent 使用协议版本 {ver}，PopDock 目前只支持版本 1"
        ));
    }

    // 2. session/new
    proc.send(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "session/new",
        "params": { "cwd": home_dir(), "mcpServers": [] }
    }))?;
    let deadline = Instant::now() + Duration::from_secs(ACP_HANDSHAKE_TIMEOUT_SECS);
    let new_res = acp_wait_for(&mut proc, 2, deadline, "创建会话", cancel, &mut |_| {})?;
    let session_id = new_res
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("ACP Agent 的 session/new 没有返回 sessionId")?
        .to_string();

    // 3. session/prompt
    proc.send(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "session/prompt",
        "params": {
            "sessionId": session_id.clone(),
            "prompt": [{ "type": "text", "text": prompt }]
        }
    }))?;
    let mut full = String::new();
    let deadline = Instant::now() + Duration::from_secs(ACP_PROMPT_TIMEOUT_SECS);
    let result = {
        let mut cb = |n: &Value| {
            if n.get("method").and_then(Value::as_str) != Some("session/update") {
                return;
            }
            let Some(params) = n.get("params") else {
                return;
            };
            if let Some(sid) = params.get("sessionId").and_then(Value::as_str) {
                if sid != session_id {
                    return;
                }
            }
            if let Some(chunk) = acp_update_text(params) {
                full.push_str(&chunk);
                on_delta(&chunk);
            }
        };
        acp_wait_for(&mut proc, 3, deadline, "生成回复", cancel, &mut cb)?
    };
    let stop = result
        .get("stopReason")
        .and_then(Value::as_str)
        .unwrap_or("");
    let text = strip_ansi(&full).trim().to_string();
    match stop {
        "refusal" => Err("ACP Agent 拒绝处理该请求".into()),
        "cancelled" => Err("已停止生成".into()),
        "end_turn" | "max_tokens" | "max_turn_requests" | "" => {
            if text.is_empty() {
                Err("ACP Agent 没有返回文本内容".into())
            } else {
                Ok(text)
            }
        }
        other => {
            if text.is_empty() {
                Err(format!("ACP 回合意外结束（停止原因：{other}）"))
            } else {
                Ok(text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn fill_prompt_replaces_placeholder_or_appends() {
        assert_eq!(fill_prompt("润色：{text}", "你好"), "润色：你好");
        assert_eq!(fill_prompt("润色一下", "你好"), "润色一下\n\n你好");
        assert_eq!(fill_prompt("  {text} / {text} ", "a"), "a / a");
        assert_eq!(fill_prompt("", "原文"), "原文");
    }

    #[test]
    fn chat_endpoint_normalises_base_url() {
        assert_eq!(
            chat_endpoint(""),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            chat_endpoint("http://localhost:11434/v1/"),
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            chat_endpoint("https://proxy.example/v1/chat/completions"),
            "https://proxy.example/v1/chat/completions"
        );
    }

    #[test]
    fn openai_sse_chunks_are_parsed() {
        assert_eq!(
            parse_openai_stream_chunk(r#"{"choices":[{"delta":{"content":"你好"}}]}"#),
            Some("你好".into())
        );
        assert_eq!(
            parse_openai_stream_chunk(r#"{"choices":[{"delta":{"content":[{"type":"text","text":"Hi"}]}}]}"#),
            Some("Hi".into())
        );
        assert_eq!(
            parse_openai_stream_chunk(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#),
            None
        );
        assert_eq!(parse_openai_stream_chunk(r#"{"choices":[]}"#), None);
        assert_eq!(parse_openai_stream_chunk("not json"), None);
    }

    #[test]
    fn openai_json_body_is_parsed_and_errors_are_explained() {
        let ok = r#"{"choices":[{"message":{"role":"assistant","content":"润色结果"}}]}"#;
        assert_eq!(parse_openai_json(ok).unwrap(), "润色结果");
        let arr = r#"{"choices":[{"message":{"content":[{"type":"text","text":"A"},{"type":"text","text":"B"}]}}]}"#;
        assert_eq!(parse_openai_json(arr).unwrap(), "AB");
        let err = r#"{"error":{"message":"invalid api key","type":"auth"}}"#;
        let e = parse_openai_json(err).unwrap_err();
        assert!(e.contains("invalid api key"), "{e}");
        let empty = r#"{"choices":[]}"#;
        assert!(parse_openai_json(empty).is_err());
        assert!(parse_openai_json("<html>").is_err());
    }

    #[test]
    fn http_status_messages_are_specific() {
        let body = r#"{"error":{"message":"Incorrect API key provided"}}"#;
        let e = api_status_error(401, body);
        assert!(e.contains("API 密钥无效") && e.contains("Incorrect API key"), "{e}");
        let e = api_status_error(429, "{}");
        assert!(e.contains("HTTP 429") && e.contains("频繁或额度"), "{e}");
        let e = api_status_error(404, "{}");
        assert!(e.contains("接口地址或模型不存在"), "{e}");
        let e = api_status_error(500, "oops");
        assert!(e == "AI 接口返回 HTTP 500", "{e}");
    }

    #[test]
    fn command_line_splitting_handles_quotes() {
        assert_eq!(
            split_command_line("claude -p").unwrap(),
            vec!["claude", "-p"]
        );
        assert_eq!(
            split_command_line(r#"aichat -m "gpt 4" {prompt}"#).unwrap(),
            vec!["aichat", "-m", "gpt 4", "{prompt}"]
        );
        assert_eq!(
            split_command_line(r#""C:\Program Files\tool.exe" --flag 'x y'"#).unwrap(),
            vec![r"C:\Program Files\tool.exe", "--flag", "x y"]
        );
        assert_eq!(
            split_command_line(r#"say "he said \"hi\"""#).unwrap(),
            vec!["say", "he said \"hi\""]
        );
        assert!(split_command_line("say \"unclosed").is_err());
        assert!(split_command_line("   ").unwrap().is_empty());
    }

    #[test]
    fn ansi_escapes_are_stripped() {
        assert_eq!(strip_ansi("\u{1b}[31m红\u{1b}[0m色"), "红色");
        assert_eq!(strip_ansi("前\u{1b}]0;title\u{07}后"), "前后");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn utf8_stream_keeps_split_characters_intact() {
        let bytes = "你好ab".as_bytes();
        let mut s = Utf8Stream::default();
        let mut out = String::new();
        // Split in the middle of the second Chinese character.
        out.push_str(&s.push(&bytes[..4]));
        assert_eq!(out, "你");
        out.push_str(&s.push(&bytes[4..]));
        out.push_str(&s.finish());
        assert_eq!(out, "你好ab");
    }

    #[test]
    fn acp_updates_extract_only_agent_text_chunks() {
        let txt = json!({
            "sessionId": "s1",
            "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "片段" } }
        });
        assert_eq!(acp_update_text(&txt), Some("片段".into()));
        let thought = json!({
            "sessionId": "s1",
            "update": { "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "想" } }
        });
        assert_eq!(acp_update_text(&thought), None);
        let tool = json!({
            "sessionId": "s1",
            "update": { "sessionUpdate": "tool_call", "toolCallId": "t1" }
        });
        assert_eq!(acp_update_text(&tool), None);
        let img = json!({
            "sessionId": "s1",
            "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "image" } }
        });
        assert_eq!(acp_update_text(&img), None);
    }

    #[test]
    fn generic_cli_provider_runs_and_streams() {
        let mut cfg = Config::default();
        cfg.ai_provider = "cli".into();
        cfg.ai_cli_command = "cmd /c echo hello".into();
        let preset = AiPreset {
            id: "ai_test".into(),
            name: "测试".into(),
            prompt: "P {text}".into(),
            builtin: false,
        };
        let cancel = AtomicBool::new(false);
        let mut got = String::new();
        let mut sink = |d: &str| got.push_str(d);
        let res = run(RunCtx {
            cfg: &cfg,
            preset: &preset,
            text: "world",
            key: None,
            cancel: &cancel,
            on_delta: &mut sink,
        })
        .expect("cli run");
        assert_eq!(res.provider_id, "cli");
        assert!(res.provider.starts_with("CLI · "), "{}", res.provider);
        assert!(res.text.contains("hello"), "{}", res.text);
        assert!(got.contains("hello"), "{got}");
    }

    #[test]
    fn missing_configuration_is_reported_clearly() {
        let preset = AiPreset {
            id: "ai_test".into(),
            name: "测试".into(),
            prompt: "{text}".into(),
            builtin: false,
        };
        let cancel = AtomicBool::new(false);
        let mut sink = |_: &str| {};
        let mut cfg = Config::default();
        cfg.ai_provider = "cli".into();
        cfg.ai_cli_command.clear();
        let e = run(RunCtx {
            cfg: &cfg,
            preset: &preset,
            text: "hi",
            key: None,
            cancel: &cancel,
            on_delta: &mut sink,
        })
        .unwrap_err();
        assert!(e.contains("尚未配置本地 CLI 命令"), "{e}");

        cfg.ai_provider = "acp".into();
        cfg.ai_acp_command.clear();
        let e = run(RunCtx {
            cfg: &cfg,
            preset: &preset,
            text: "hi",
            key: None,
            cancel: &cancel,
            on_delta: &mut sink,
        })
        .unwrap_err();
        assert!(e.contains("尚未配置 ACP Agent 命令"), "{e}");

        cfg.ai_provider = "api".into();
        cfg.ai_model.clear();
        let e = run(RunCtx {
            cfg: &cfg,
            preset: &preset,
            text: "hi",
            key: None,
            cancel: &cancel,
            on_delta: &mut sink,
        })
        .unwrap_err();
        assert!(e.contains("尚未填写模型名称"), "{e}");
    }

    #[test]
    fn oversized_selection_is_rejected() {
        let preset = AiPreset {
            id: "ai_test".into(),
            name: "测试".into(),
            prompt: "{text}".into(),
            builtin: false,
        };
        let cancel = AtomicBool::new(false);
        let mut sink = |_: &str| {};
        let cfg = Config::default();
        let big = "字".repeat(MAX_AI_CHARS + 1);
        let e = run(RunCtx {
            cfg: &cfg,
            preset: &preset,
            text: &big,
            key: None,
            cancel: &cancel,
            on_delta: &mut sink,
        })
        .unwrap_err();
        assert!(e.contains("最多处理"), "{e}");
    }

    #[test]
    fn locate_exe_finds_path_tools_and_rejects_unknown() {
        // cmd.exe always exists on Windows and is on PATH.
        assert!(locate_exe("cmd").is_some());
        assert!(locate_exe("definitely-not-a-real-tool-xyz").is_none());
        assert!(locate_exe(r"C:\definitely\missing\tool.exe").is_none());
    }

    #[test]
    fn known_tools_table_is_well_formed() {
        for (exe, name, note, cli, acp) in KNOWN_TOOLS {
            assert!(!exe.is_empty() && !exe.contains(' '), "{exe}");
            assert!(!name.is_empty() && !note.is_empty(), "{exe}");
            if *exe != "ollama" {
                // Every non-ollama entry must offer at least one usable mode,
                // otherwise detection would produce a dead chip.
                assert!(cli.is_some() || acp.is_some(), "{exe}");
            }
            // Ollama's table entry has an empty command (filled in dynamically).
            for c in [cli, acp].into_iter().flatten().filter(|c| !c.is_empty()) {
                assert!(c.starts_with(exe), "{exe}: {c}");
            }
        }
        // Ollama's command is filled in dynamically; the table entry is empty.
        let (exe, _, _, cli, _) = KNOWN_TOOLS.iter().find(|t| t.0 == "ollama").unwrap();
        assert_eq!(cli.unwrap(), "", "ollama cli command must be dynamic");
        let _ = exe;
    }

    #[test]
    fn model_lists_are_parsed_from_tool_output() {
        let agy = parse_agy_models("Fetching available models...\ngemini-helium-high\tGemini Helium (High)\ngemini-4-hydrogen-low\tGemini Hydrogen (Low)\n\n");
        assert_eq!(agy.len(), 2);
        assert_eq!(agy[0].id, "gemini-helium-high");
        assert_eq!(agy[0].label, "Gemini Helium (High)");
        assert_eq!(agy[1].id, "gemini-4-hydrogen-low");

        let ollama = parse_ollama_models("NAME\tID\tSIZE\tMODIFIED\nqwen3:8b\tabc123\t5.2 GB\t3 hours ago\nllama3\tdef\t4.7 GB\t2 days ago\n");
        assert_eq!(ollama.len(), 2);
        assert_eq!(ollama[0].id, "qwen3:8b");
        assert_eq!(ollama[0].label, "qwen3:8b");

        // Lines without a tab are progress chatter, not models.
        assert!(parse_agy_models("Fetching...").is_empty());
        assert!(parse_agy_models("").is_empty());
    }

    #[test]
    fn model_source_exe_matches_paths_and_variants() {
        assert_eq!(model_source_exe("agy"), Some("agy"));
        assert_eq!(model_source_exe(r"C:\Users\x\AppData\Local\agy\bin\agy.exe"), Some("agy"));
        assert_eq!(model_source_exe("OLLAMA"), Some("ollama"));
        assert_eq!(model_source_exe("ollama.cmd"), Some("ollama"));
        assert_eq!(model_source_exe("claude"), None);
        assert_eq!(model_source_exe("opencode"), None);
    }
}
