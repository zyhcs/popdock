//! Translation back ends for the in-place translation bubble.
//!
//! Free providers need no key and are tried automatically (Google first, Bing
//! as fallback; the last working one is remembered so a blocked network does
//! not pay the connection timeout on every request). Users who prefer a
//! dedicated service can switch to DeepL API or a LibreTranslate endpoint in
//! settings; the key lives in Windows Credential Manager (see `secret.rs`).

use crate::config::Config;
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Languages offered in settings. `auto` picks the opposite language:
/// Chinese → English, anything else → Simplified Chinese.
pub const TARGET_LANGS: [&str; 10] = [
    "auto", "zh-CN", "zh-TW", "en", "ja", "ko", "fr", "de", "es", "ru",
];

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Clone, Serialize, Debug)]
pub struct TranslateResult {
    /// Translated text.
    pub text: String,
    /// Display name of the detected source language ("" when unknown).
    pub source: String,
    /// Display name of the target language.
    pub target: String,
    /// Target language code as configured (`zh-CN`, `en`, …).
    pub target_lang: String,
    /// Display name of the provider ("Google 翻译", "DeepL", …).
    pub provider: String,
    /// Machine id of the provider ("google" | "bing" | "deepl" | "libre").
    pub provider_id: String,
}

impl TranslateResult {
    fn new(
        text: String,
        detected: &str,
        target: &str,
        provider: &str,
        provider_id: &str,
    ) -> Self {
        TranslateResult {
            text,
            source: if detected.trim().is_empty() {
                String::new()
            } else {
                display_lang(detected)
            },
            target: display_lang(target),
            target_lang: target.to_string(),
            provider: provider.to_string(),
            provider_id: provider_id.to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Language helpers
// ---------------------------------------------------------------------------

fn has_range(text: &str, lo: u32, hi: u32) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        u >= lo && u <= hi
    })
}

/// Resolve `auto` (or anything unknown) to a concrete target language.
pub fn detect_target(text: &str, configured: &str) -> String {
    let c = configured.trim();
    if !c.is_empty() && c != "auto" && TARGET_LANGS.contains(&c) {
        return c.to_string();
    }
    let kana = has_range(text, 0x3040, 0x30ff);
    let hangul = has_range(text, 0xac00, 0xd7af);
    let han = has_range(text, 0x3400, 0x9fff) || has_range(text, 0xf900, 0xfaff);
    if kana || hangul {
        // Japanese / Korean selected: a Chinese user wants Chinese.
        "zh-CN".into()
    } else if han {
        "en".into()
    } else {
        "zh-CN".into()
    }
}

/// Fold provider / detector specific codes into our canonical set.
pub fn normalize_lang(raw: &str) -> String {
    let l = raw.trim().to_ascii_lowercase();
    if l.is_empty() {
        return String::new();
    }
    if l.starts_with("zh-hant")
        || l == "zh-tw"
        || l == "zh-cht"
        || l == "zh_tw"
        || l == "zt"
        || l == "zh-hk"
    {
        return "zh-TW".into();
    }
    if l.starts_with("zh") {
        return "zh-CN".into();
    }
    if l.starts_with("en") {
        return "en".into();
    }
    for code in ["ja", "ko", "fr", "de", "es", "ru"] {
        if l.starts_with(code) {
            return code.into();
        }
    }
    l
}

pub fn display_lang(raw: &str) -> String {
    match normalize_lang(raw).as_str() {
        "zh-CN" => "简体中文".into(),
        "zh-TW" => "繁體中文".into(),
        "en" => "English".into(),
        "ja" => "日本語".into(),
        "ko" => "한국어".into(),
        "fr" => "Français".into(),
        "de" => "Deutsch".into(),
        "es" => "Español".into(),
        "ru" => "Русский".into(),
        "" => "自动检测".into(),
        other => other.to_ascii_uppercase(),
    }
}

fn google_to(lang: &str) -> &str {
    match lang {
        "zh-CN" | "zh-TW" | "en" | "ja" | "ko" | "fr" | "de" | "es" | "ru" => lang,
        _ => "zh-CN",
    }
}

fn bing_to(lang: &str) -> &'static str {
    match lang {
        "zh-CN" => "zh-Hans",
        "zh-TW" => "zh-Hant",
        "en" => "en",
        "ja" => "ja",
        "ko" => "ko",
        "fr" => "fr",
        "de" => "de",
        "es" => "es",
        "ru" => "ru",
        _ => "zh-Hans",
    }
}

fn deepl_to(lang: &str) -> &'static str {
    match lang {
        "zh-CN" => "ZH",
        "zh-TW" => "ZH-HANT",
        "en" => "EN-US",
        "ja" => "JA",
        "ko" => "KO",
        "fr" => "FR",
        "de" => "DE",
        "es" => "ES",
        "ru" => "RU",
        _ => "ZH",
    }
}

fn libre_to(lang: &str) -> &str {
    match lang {
        "zh-CN" => "zh",
        "zh-TW" => "zt",
        other => other,
    }
}

/// Percent-encode a query value (RFC 3986 unreserved characters stay as-is).
pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn extract_between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = haystack.find(start)? + start.len();
    let rest = &haystack[i..];
    let j = rest.find(end)?;
    Some(&rest[..j])
}

// ---------------------------------------------------------------------------
// Response parsers (pure, unit-tested)
// ---------------------------------------------------------------------------

/// Google `translate_a/single` response:
/// `[[["你好世界","Hello world",null,null,10]],null,"en",...]`
pub fn parse_google(body: &str) -> Result<(String, String), String> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "Google 返回格式异常".to_string())?;
    let segs = v
        .get(0)
        .and_then(|x| x.as_array())
        .ok_or_else(|| "Google 返回格式异常".to_string())?;
    let mut out = String::new();
    for seg in segs {
        if let Some(s) = seg.get(0).and_then(|x| x.as_str()) {
            out.push_str(s);
        }
    }
    if out.trim().is_empty() {
        return Err("Google 没有返回译文".into());
    }
    let src = v
        .get(2)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    Ok((out, src))
}

/// Bing `ttranslatev3` response:
/// `[{"translations":[{"text":"你好，世界","to":"zh-Hans"}],"detectedLanguage":{"language":"en"}}]`
/// or an error object `{"statusCode":205,...}`.
pub fn parse_bing(body: &str) -> Result<(String, String), String> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "必应返回格式异常".to_string())?;
    if let Some(code) = v.get("statusCode").and_then(|x| x.as_i64()) {
        return Err(format!("必应返回状态码 {code}"));
    }
    let first = v
        .get(0)
        .ok_or_else(|| "必应返回格式异常".to_string())?;
    let text = first
        .pointer("/translations/0/text")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return Err("必应没有返回译文".into());
    }
    let src = first
        .pointer("/detectedLanguage/language")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    Ok((text, src))
}

/// DeepL response:
/// `{"translations":[{"detected_source_language":"EN","text":"你好"}]}`
pub fn parse_deepl(body: &str) -> Result<(String, String), String> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "DeepL 返回格式异常".to_string())?;
    if let Some(msg) = v.get("message").and_then(|x| x.as_str()) {
        return Err(format!("DeepL：{msg}"));
    }
    let tr = v
        .pointer("/translations/0")
        .ok_or_else(|| "DeepL 返回格式异常".to_string())?;
    let text = tr
        .get("text")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return Err("DeepL 没有返回译文".into());
    }
    let src = tr
        .get("detected_source_language")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    Ok((text, src))
}

/// LibreTranslate response: `{"translatedText":"你好"}` or `{"error":"..."}`.
pub fn parse_libre(body: &str) -> Result<(String, String), String> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "LibreTranslate 返回格式异常".to_string())?;
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        return Err(format!("LibreTranslate：{err}"));
    }
    let text = v
        .get("translatedText")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return Err("LibreTranslate 没有返回译文".into());
    }
    let src = v
        .get("detectedLanguage")
        .and_then(|x| x.get("language"))
        .and_then(|x| x.as_str())
        .or_else(|| v.get("detectedLanguage").and_then(|x| x.as_str()))
        .unwrap_or("")
        .to_string();
    Ok((text, src))
}

pub fn deepl_endpoint(api_url: &str, key: &str) -> String {
    let u = api_url.trim();
    if !u.is_empty() {
        return u.to_string();
    }
    if key.trim_end().ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate".into()
    } else {
        "https://api.deepl.com/v2/translate".into()
    }
}

pub fn libre_endpoint(api_url: &str) -> String {
    let u = api_url.trim();
    if u.is_empty() {
        "https://libretranslate.com/translate".into()
    } else {
        u.to_string()
    }
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

/// Short, user-facing description of a transport failure (no URLs / English
/// internals: the bubble shows this text directly).
fn net_error(provider: &str, e: ureq::Transport) -> String {
    let what = match e.kind() {
        ureq::ErrorKind::ConnectionFailed => "无法连接",
        ureq::ErrorKind::Dns => "域名解析失败",
        ureq::ErrorKind::Io => "网络连接中断或超时",
        _ => "网络错误",
    };
    format!("{provider} {what}")
}

fn agent() -> Result<ureq::Agent, String> {
    // ureq's `native-tls` backend must be wired in explicitly; it uses the
    // Windows certificate store via schannel (same as the updater).
    let tls = ureq::native_tls::TlsConnector::new()
        .map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout_connect(Duration::from_secs(4))
        .timeout(Duration::from_secs(9))
        .user_agent(UA)
        .build())
}

fn google(agent: &ureq::Agent, text: &str, target: &str) -> Result<TranslateResult, String> {
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        google_to(target),
        urlencode(text)
    );
    let resp = agent
        .get(&url)
        .set("Accept", "*/*")
        .set("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("Google 返回 HTTP {code}"),
            ureq::Error::Transport(t) => net_error("Google", t),
        })?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Google 响应读取失败（{e}）"))?;
    let (out, src) = parse_google(&body)?;
    Ok(TranslateResult::new(
        out,
        &src,
        target,
        "Google 翻译",
        "google",
    ))
}

#[derive(Clone)]
struct BingAuth {
    ig: String,
    iid: String,
    key: String,
    token: String,
    at: Instant,
}

static BING_AUTH: Mutex<Option<BingAuth>> = Mutex::new(None);
/// How long a scraped Bing page token is reused before fetching a new one.
const BING_TOKEN_TTL: Duration = Duration::from_secs(1500);

fn bing_auth(agent: &ureq::Agent, force: bool) -> Result<BingAuth, String> {
    let mut guard = BING_AUTH.lock().unwrap();
    if !force {
        if let Some(a) = guard.as_ref() {
            if a.at.elapsed() < BING_TOKEN_TTL {
                return Ok(a.clone());
            }
        }
    }
    let html = agent
        .get("https://www.bing.com/translator")
        .set("Accept-Language", "zh-CN,zh;q=0.9")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("必应页面返回 HTTP {code}"),
            ureq::Error::Transport(t) => net_error("必应", t),
        })?
        .into_string()
        .map_err(|_| "必应页面读取失败".to_string())?;
    let ig = extract_between(&html, "IG:\"", "\"").ok_or("必应页面缺少 IG")?;
    let iid = extract_between(&html, "data-iid=\"", "\"").ok_or("必应页面缺少 IID")?;
    let (key, token) = parse_bing_helper(&html).ok_or("必应页面缺少签名参数")?;
    let auth = BingAuth {
        ig: ig.to_string(),
        iid: iid.to_string(),
        key,
        token,
        at: Instant::now(),
    };
    *guard = Some(auth.clone());
    Ok(auth)
}

/// Extract the `key` / `token` pair from
/// `params_AbusePreventionHelper = [<key>,"<token>",<ttl>]`.
pub fn parse_bing_helper(html: &str) -> Option<(String, String)> {
    let marker = html.find("params_AbusePreventionHelper")?;
    let tail = &html[marker..];
    let open = tail.find('[')?;
    let rest = &tail[open + 1..];
    let comma = rest.find(',')?;
    let key = rest[..comma].trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let after = &rest[comma + 1..];
    let q1 = after.find('"')?;
    let q2 = after[q1 + 1..].find('"')?;
    let token = &after[q1 + 1..q1 + 1 + q2];
    if token.is_empty() {
        return None;
    }
    Some((key.to_string(), token.to_string()))
}

fn bing(agent: &ureq::Agent, text: &str, target: &str) -> Result<TranslateResult, String> {
    let mut last_err = String::new();
    for attempt in 0..2 {
        let auth = match bing_auth(agent, attempt > 0) {
            Ok(a) => a,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        let url = format!(
            "https://www.bing.com/ttranslatev3?isVertical=1&&IG={}&IID={}",
            auth.ig, auth.iid
        );
        let resp = agent
            .post(&url)
            .set("Referer", "https://www.bing.com/translator")
            .set("Origin", "https://www.bing.com")
            .send_form(&[
                ("fromLang", "auto-detect"),
                ("text", text),
                ("to", bing_to(target)),
                ("tryFetchingGenderDebiasedTranslations", "true"),
                ("key", auth.key.as_str()),
                ("token", auth.token.as_str()),
            ]);
        match resp {
            Ok(r) => {
                let body = r
                    .into_string()
                    .map_err(|e| format!("必应响应读取失败（{e}）"))?;
                match parse_bing(&body) {
                    Ok((out, src)) => {
                        return Ok(TranslateResult::new(
                            out,
                            &src,
                            target,
                            "必应翻译",
                            "bing",
                        ))
                    }
                    Err(e) => last_err = e,
                }
            }
            Err(ureq::Error::Status(code, _)) => last_err = format!("必应返回 HTTP {code}"),
            Err(ureq::Error::Transport(t)) => last_err = net_error("必应", t),
        }
    }
    Err(last_err)
}

fn deepl(
    agent: &ureq::Agent,
    text: &str,
    target: &str,
    api_url: &str,
    key: &str,
) -> Result<TranslateResult, String> {
    let url = deepl_endpoint(api_url, key);
    let resp = agent
        .post(&url)
        .set("Authorization", &format!("DeepL-Auth-Key {key}"))
        .send_form(&[("text", text), ("target_lang", deepl_to(target))]);
    match resp {
        Ok(r) => {
            let body = r
                .into_string()
                .map_err(|e| format!("DeepL 响应读取失败（{e}）"))?;
            let (out, src) = parse_deepl(&body)?;
            Ok(TranslateResult::new(out, &src, target, "DeepL", "deepl"))
        }
        Err(ureq::Error::Status(code, r)) => {
            let body = r.into_string().unwrap_or_default();
            let msg = parse_deepl(&body)
                .err()
                .unwrap_or_else(|| format!("DeepL 返回 HTTP {code}"));
            Err(if code == 401 || code == 403 {
                format!("DeepL 密钥无效或已过期（HTTP {code}）")
            } else if code == 456 {
                "DeepL 本月额度已用完（HTTP 456）".into()
            } else {
                msg
            })
        }
        Err(ureq::Error::Transport(t)) => Err(net_error("DeepL", t)),
    }
}

fn libre(
    agent: &ureq::Agent,
    text: &str,
    target: &str,
    api_url: &str,
    key: &str,
) -> Result<TranslateResult, String> {
    let url = libre_endpoint(api_url);
    let mut body = serde_json::json!({
        "q": text,
        "source": "auto",
        "target": libre_to(target),
        "format": "text",
    });
    if !key.is_empty() {
        body["api_key"] = serde_json::Value::String(key.to_string());
    }
    let resp = agent
        .post(&url)
        .set("Accept", "application/json")
        .send_json(body);
    match resp {
        Ok(r) => {
            let text_body = r
                .into_string()
                .map_err(|e| format!("LibreTranslate 响应读取失败（{e}）"))?;
            let (out, src) = parse_libre(&text_body)?;
            Ok(TranslateResult::new(
                out,
                &src,
                target,
                "LibreTranslate",
                "libre",
            ))
        }
        Err(ureq::Error::Status(code, r)) => {
            let text_body = r.into_string().unwrap_or_default();
            let msg = parse_libre(&text_body)
                .err()
                .unwrap_or_else(|| format!("LibreTranslate 返回 HTTP {code}"));
            Err(msg)
        }
        Err(ureq::Error::Transport(t)) => Err(net_error("LibreTranslate", t)),
    }
}

/// Remember which free provider worked last so the next call goes straight to
/// it instead of waiting on a blocked one first.
static PREFERRED_FREE: Mutex<Option<String>> = Mutex::new(None);

fn free_chain(agent: &ureq::Agent, text: &str, target: &str) -> Result<TranslateResult, String> {
    let mut order: Vec<&str> = vec!["google", "bing"];
    if let Some(p) = PREFERRED_FREE.lock().unwrap().as_deref() {
        if p == "bing" {
            order = vec!["bing", "google"];
        }
    }
    let mut errs: Vec<String> = Vec::new();
    for id in order {
        let r = if id == "google" {
            google(agent, text, target)
        } else {
            bing(agent, text, target)
        };
        match r {
            Ok(res) => {
                *PREFERRED_FREE.lock().unwrap() = Some(id.to_string());
                return Ok(res);
            }
            Err(e) => {
                crate::log::log(format!("translate: {id} failed: {e}"));
                errs.push(format!("{}：{e}", if id == "google" { "Google" } else { "必应" }));
            }
        }
    }
    Err(format!(
        "免费翻译接口暂时不可用（{}）。可在「设置 → 通用 → 划词即译」改用 DeepL 或 LibreTranslate。",
        errs.join("；")
    ))
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Translate `raw_text` using the provider configured in `cfg`.
/// `key` is the custom-provider API key (from Windows Credential Manager).
pub fn translate(
    cfg: &Config,
    raw_text: &str,
    key: Option<&str>,
) -> Result<TranslateResult, String> {
    let text = raw_text.trim();
    if text.is_empty() {
        return Err("没有可翻译的文字".into());
    }
    // Hard cap so an accidental full-document selection never leaves the device.
    let limit = cfg.max_text_length.clamp(100, 10_000).min(5_000);
    let text: String = text.chars().take(limit).collect();
    let target = detect_target(&text, &cfg.translate_target);
    let agent = agent()?;
    match cfg.translate_provider.as_str() {
        "deepl" => {
            let k = key
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .ok_or("尚未填写 DeepL API 密钥：请到「设置 → 通用 → 划词即译」填写")?;
            deepl(&agent, &text, &target, &cfg.translate_api_url, k)
        }
        "libre" => {
            let k = key.map(str::trim).unwrap_or("");
            libre(&agent, &text, &target, &cfg.translate_api_url, k)
        }
        _ => free_chain(&agent, &text, &target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_target_flips_between_chinese_and_english() {
        assert_eq!(detect_target("Hello world", ""), "zh-CN");
        assert_eq!(detect_target("Hello world", "auto"), "zh-CN");
        assert_eq!(detect_target("你好，世界", "auto"), "en");
        assert_eq!(detect_target("こんにちは世界", "auto"), "zh-CN");
        assert_eq!(detect_target("안녕하세요", "auto"), "zh-CN");
        assert_eq!(detect_target("Hello", "ja"), "ja");
        assert_eq!(detect_target("Hello", "bogus"), "zh-CN");
    }

    #[test]
    fn provider_language_codes_are_mapped() {
        assert_eq!(bing_to("zh-CN"), "zh-Hans");
        assert_eq!(bing_to("zh-TW"), "zh-Hant");
        assert_eq!(bing_to("en"), "en");
        assert_eq!(deepl_to("zh-CN"), "ZH");
        assert_eq!(deepl_to("en"), "EN-US");
        assert_eq!(libre_to("zh-CN"), "zh");
        assert_eq!(libre_to("zh-TW"), "zt");
        assert_eq!(libre_to("ja"), "ja");
    }

    #[test]
    fn language_names_are_normalized_for_display() {
        assert_eq!(display_lang("en"), "English");
        assert_eq!(display_lang("en-US"), "English");
        assert_eq!(display_lang("zh-Hans"), "简体中文");
        assert_eq!(display_lang("ZH-HANT"), "繁體中文");
        assert_eq!(display_lang("zh-TW"), "繁體中文");
        assert_eq!(display_lang("JA"), "日本語");
        assert_eq!(display_lang(""), "自动检测");
        assert_eq!(display_lang("xx"), "XX");
    }

    #[test]
    fn urlencode_escapes_spaces_and_cjk() {
        assert_eq!(urlencode("hello world"), "hello%20world");
        assert_eq!(urlencode("a+b&c=d"), "a%2Bb%26c%3Dd");
        assert_eq!(urlencode("你好"), "%E4%BD%A0%E5%A5%BD");
        assert_eq!(urlencode("A-z_0.9~"), "A-z_0.9~");
    }

    #[test]
    fn google_response_is_joined_from_segments() {
        let body = r#"[[["你好","Hello",null,null,10],["世界"," world",null,null,10]],null,"en",null,null,null,0.76]"#;
        let (text, src) = parse_google(body).unwrap();
        assert_eq!(text, "你好世界");
        assert_eq!(src, "en");
        assert!(parse_google("{\"err\":1}").is_err());
        assert!(parse_google("[[[\"\",\"x\"]],null,\"en\"]").is_err());
    }

    #[test]
    fn bing_response_and_error_objects_are_parsed() {
        let body = r#"[{"translations":[{"text":"你好，世界","to":"zh-Hans"}],"detectedLanguage":{"language":"en"}}]"#;
        let (text, src) = parse_bing(body).unwrap();
        assert_eq!(text, "你好，世界");
        assert_eq!(src, "en");
        let err = parse_bing(r#"{"statusCode":205,"errorMessage":""}"#).unwrap_err();
        assert!(err.contains("205"));
        assert!(parse_bing("[]").is_err());
    }

    #[test]
    fn bing_helper_signature_is_extracted() {
        let html = r#"var x=1; var params_AbusePreventionHelper = [1798735489345,"iWv2go7zR4ZtrQhu",3600000]; var y=2;"#;
        let (key, token) = parse_bing_helper(html).unwrap();
        assert_eq!(key, "1798735489345");
        assert_eq!(token, "iWv2go7zR4ZtrQhu");
        assert!(parse_bing_helper("var params_AbusePreventionHelper = [];").is_none());
        assert!(parse_bing_helper("nothing here").is_none());
    }

    #[test]
    fn deepl_and_libre_responses_are_parsed() {
        let (text, src) =
            parse_deepl(r#"{"translations":[{"detected_source_language":"EN","text":"你好"}]}"#)
                .unwrap();
        assert_eq!(text, "你好");
        assert_eq!(src, "EN");
        assert!(parse_deepl(r#"{"message":"Wrong key"}"#)
            .unwrap_err()
            .contains("Wrong key"));

        let (text, src) =
            parse_libre(r#"{"translatedText":"你好","detectedLanguage":{"language":"en"}}"#)
                .unwrap();
        assert_eq!(text, "你好");
        assert_eq!(src, "en");
        assert!(parse_libre(r#"{"error":"Invalid api key"}"#)
            .unwrap_err()
            .contains("Invalid api key"));
    }

    /// Live network smoke test (`cargo test --release -- --ignored --nocapture`).
    #[test]
    #[ignore = "hits live translation services"]
    fn live_translation_providers() {
        let a = agent().expect("tls");
        match google(&a, "Hello world", "zh-CN") {
            Ok(g) => {
                println!("google: {:?}", g);
                assert_eq!(g.provider_id, "google");
                assert!(!g.text.trim().is_empty());
            }
            // Google sometimes answers 429 to shared / non-browser clients;
            // the free chain must still succeed through Bing in that case.
            Err(e) => println!("google unavailable (fallback should cover): {e}"),
        }
        let b = bing(&a, "Hello world", "zh-CN").expect("bing");
        println!("bing: {:?}", b);
        assert_eq!(b.provider_id, "bing");
        assert!(!b.text.trim().is_empty());
        let b2 = bing(&a, "你好，世界", "en").expect("bing zh->en");
        println!("bing zh->en: {:?}", b2);
        assert_eq!(b2.target_lang, "en");

        let cfg = Config::default();
        let free = translate(&cfg, "Hello world", None).expect("free chain");
        println!("free chain en->zh: {:?}", free);
        assert_eq!(free.target_lang, "zh-CN");
        let free2 = translate(&cfg, "你好，世界", None).expect("free chain zh->en");
        println!("free chain zh->en: {:?}", free2);
        assert_eq!(free2.target_lang, "en");

        let mut c2 = Config::default();
        c2.translate_provider = "deepl".into();
        let e = translate(&c2, "Hello", None).unwrap_err();
        println!("deepl without key: {e}");
        assert!(e.contains("密钥"));

        let mut c3 = Config::default();
        c3.translate_provider = "libre".into();
        c3.translate_api_url = "http://127.0.0.1:9/translate".into();
        let e3 = translate(&c3, "Hello", None).unwrap_err();
        println!("libre unreachable: {e3}");
        assert!(e3.contains("LibreTranslate"), "unexpected: {e3}");
    }

    #[test]
    fn deepl_and_libre_endpoints_pick_sane_defaults() {
        assert_eq!(
            deepl_endpoint("", "abc:fx"),
            "https://api-free.deepl.com/v2/translate"
        );
        assert_eq!(
            deepl_endpoint("", "abc"),
            "https://api.deepl.com/v2/translate"
        );
        assert_eq!(
            deepl_endpoint("https://proxy.example/v2/translate", "abc"),
            "https://proxy.example/v2/translate"
        );
        assert_eq!(
            libre_endpoint(""),
            "https://libretranslate.com/translate"
        );
        assert_eq!(libre_endpoint("http://127.0.0.1:5000/translate"), "http://127.0.0.1:5000/translate");
    }
}
