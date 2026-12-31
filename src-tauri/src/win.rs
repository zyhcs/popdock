//! Minimal Win32 bindings (x86_64) and helpers used by PopDock.
//!
//! Hand-written instead of pulling in the full `windows` crate: we only need a
//! few user32/kernel32 calls, which keeps compile time and binary size tiny.

#![allow(non_snake_case, clippy::missing_safety_doc, dead_code)]

use std::ffi::c_void;
use std::time::{Duration, Instant};

pub type HWND = isize;
pub type HHOOK = isize;
pub type HINSTANCE = isize;
pub type HMODULE = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type HANDLE = isize;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}

#[repr(C)]
pub struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouseData: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

pub type HOOKPROC = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowsHookExW(
        idhook: i32,
        lpfn: Option<HOOKPROC>,
        hmod: HINSTANCE,
        dwthreadid: u32,
    ) -> HHOOK;
    pub fn UnhookWindowsHookEx(hhk: HHOOK) -> i32;
    pub fn CallNextHookEx(hhk: HHOOK, ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostThreadMessageW(thread_id: u32, msg: u32, wparam: WPARAM, lparam: LPARAM) -> i32;
    pub fn GetDoubleClickTime() -> u32;
    pub fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: HWND, index: i32, new: isize) -> isize;
    pub fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn RegisterHotKey(hwnd: HWND, id: i32, modifiers: u32, vk: u32) -> i32;
    pub fn UnregisterHotKey(hwnd: HWND, id: i32) -> i32;
    pub fn MonitorFromPoint(pt: POINT, flags: u32) -> isize;
    pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> isize;
    pub fn GetMonitorInfoW(hmon: isize, lpmi: *mut MONITORINFO) -> i32;
    pub fn GetCursorPos(pt: *mut POINT) -> i32;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub fn IsIconic(hwnd: HWND) -> i32;
    pub fn GetClassNameW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn GetClipboardSequenceNumber() -> u32;
    pub fn OpenClipboard(hwnd: HWND) -> i32;
    pub fn CloseClipboard() -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn EnumClipboardFormats(format: u32) -> u32;
    pub fn GetClipboardData(format: u32) -> HANDLE;
    pub fn SetClipboardData(format: u32, mem: HANDLE) -> HANDLE;
    pub fn IsClipboardFormatAvailable(format: u32) -> i32;
    pub fn WindowFromPoint(pt: POINT) -> HWND;
    pub fn GetAncestor(hwnd: HWND, flags: u32) -> HWND;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub fn GetForegroundWindow() -> HWND;
    pub fn SetForegroundWindow(hwnd: HWND) -> i32;
    pub fn AttachThreadInput(id_attach: u32, id_attach_to: u32, attach: i32) -> i32;
    pub fn BringWindowToTop(hwnd: HWND) -> i32;
    pub fn SetFocus(hwnd: HWND) -> HWND;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HMODULE;
    pub fn Sleep(ms: u32);
    pub fn GetLastError() -> u32;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn GlobalAlloc(uflags: u32, dwbytes: usize) -> HANDLE;
    pub fn GlobalFree(hmem: HANDLE) -> HANDLE;
    pub fn GlobalLock(hmem: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(hmem: HANDLE) -> i32;
    pub fn GlobalSize(hmem: HANDLE) -> usize;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> HANDLE;
    pub fn CloseHandle(h: HANDLE) -> i32;
    pub fn QueryFullProcessImageNameW(
        h: HANDLE,
        flags: u32,
        buf: *mut u16,
        size: *mut u32,
    ) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegOpenKeyExW(
        hkey: isize,
        subkey: *const u16,
        options: u32,
        sam: u32,
        result: *mut isize,
    ) -> i32;
    pub fn RegSetValueExW(
        hkey: isize,
        value: *const u16,
        reserved: u32,
        ty: u32,
        data: *const u8,
        cb: u32,
    ) -> i32;
    pub fn RegDeleteValueW(hkey: isize, value: *const u16) -> i32;
    pub fn RegQueryValueExW(
        hkey: isize,
        value: *const u16,
        reserved: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        cb: *mut u32,
    ) -> i32;
    pub fn RegCloseKey(hkey: isize) -> i32;
}

pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;

pub const GWL_EXSTYLE: i32 = -20;
pub const WS_EX_NOACTIVATE: isize = 0x0800_0000;
pub const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
pub const WS_EX_TOPMOST: isize = 0x0000_0008;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const HWND_TOPMOST: HWND = -1;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_NOOWNERZORDER: u32 = 0x0200;

pub const KEYEVENTF_KEYUP: u32 = 0x0002;
pub const VK_CONTROL: u8 = 0x11;
pub const VK_MENU: u8 = 0x12;
pub const VK_SHIFT: u8 = 0x10;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;

pub const VK_A: u8 = 0x41;
pub const VK_C: u8 = 0x43;
pub const VK_Q: u8 = 0x51;
pub const VK_V: u8 = 0x56;
pub const VK_X: u8 = 0x58;
pub const VK_SPACE: u8 = 0x20;

pub const GMEM_MOVEABLE: u32 = 0x0002;

pub const HKEY_CURRENT_USER: isize = -2147483647;
pub const KEY_QUERY_VALUE: u32 = 0x0001;
pub const KEY_SET_VALUE: u32 = 0x0002;
pub const REG_SZ: u32 = 1;

/// Make the bar window non-activating, out of the taskbar/Alt-Tab and topmost.
pub fn make_bar_window(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        );
    }
}

/// Current extended window style of a window.
pub fn ex_style(hwnd: HWND) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) }
}

/// Show the bar at a physical-pixel rectangle without stealing focus.
pub fn show_bar(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) -> i32 {
    unsafe {
        let ok = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
        );
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        ok
    }
}

pub fn hide_window(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

/// Best-effort foreground activation for a window we just created or want to
/// re-show. Windows' foreground lock otherwise leaves the previously active
/// window in front (e.g. reopening the onboarding from the settings page).
pub fn force_foreground(hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        let fg_tid = if fg != 0 {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
        ShowWindow(hwnd, 5); // SW_SHOW
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

/// True if the top-level window at a screen point belongs to this process
/// (e.g. the PopDock settings window or the bar itself). WebView2 hosts its
/// content in child windows owned by msedgewebview2.exe, so walk up to the
/// root window before comparing process ids.
pub fn is_own_window_at(x: i32, y: i32) -> bool {
    const GA_ROOT: u32 = 2;
    unsafe {
        let child = WindowFromPoint(POINT { x, y });
        if child == 0 {
            return false;
        }
        let root = GetAncestor(child, GA_ROOT);
        let hwnd = if root != 0 { root } else { child };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid != 0 && pid == GetCurrentProcessId()
    }
}

/// Current cursor position in physical screen pixels.
pub fn cursor_pos() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

/// Work area (excluding taskbar) of the monitor nearest to a screen point.
pub fn work_area_for_point(x: i32, y: i32) -> RECT {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

/// Current clipboard sequence number; changes whenever clipboard content is
/// replaced (including PopDock's own selection capture + restore).
pub fn clipboard_seq() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Normalise a user-supplied process name for exclusion matching:
/// strip any path, quotes, `.exe` suffix and lowercase it.
pub fn normalize_app_name(name: &str) -> String {
    let trimmed = name.trim().trim_matches('"').trim();
    let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    let lower = base.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

/// File name of the process owning the current foreground window.
pub fn foreground_process_name() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        // PROCESS_QUERY_LIMITED_INFORMATION
        let h = OpenProcess(0x1000, 0, pid);
        if h == 0 {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        }
    }
}

/// True when the foreground window covers a whole monitor (games, videos,
/// F11 browser fullscreen, borderless fullscreen apps).
pub fn foreground_is_fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 || IsIconic(hwnd) != 0 {
            return false;
        }
        // Ignore the desktop / shell surfaces.
        let mut cls = [0u16; 64];
        let n = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if n > 0 {
            let class = String::from_utf16_lossy(&cls[..n as usize]);
            if matches!(
                class.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }
        let mut wr = RECT::default();
        if GetWindowRect(hwnd, &mut wr) == 0 {
            return false;
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        wr.left <= m.left && wr.top <= m.top && wr.right >= m.right && wr.bottom >= m.bottom
    }
}

/// Simulate Ctrl + <vk> in the current foreground window.
pub fn send_ctrl(vk: u8) {
    unsafe {
        keybd_event(VK_CONTROL, 0, 0, 0);
        keybd_event(vk, 0, 0, 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_CONTROL, 0, KEYEVENTF_KEYUP, 0);
    }
}

/// Raw copy of every HGLOBAL-based clipboard format, taken before PopDock
/// presses Ctrl+C so images, files, rich text and so on are not lost.
pub struct ClipboardBackup {
    formats: Vec<(u32, Vec<u8>)>,
}

impl ClipboardBackup {
    pub fn is_empty(&self) -> bool {
        self.formats.is_empty()
    }

    #[cfg(test)]
    pub fn format_ids(&self) -> Vec<u32> {
        self.formats.iter().map(|(f, _)| *f).collect()
    }
}

/// Formats that are GDI handles or app-private pointers rather than HGLOBAL
/// blocks can't be safely cloned via GlobalSize/GlobalLock, so skip them.
fn should_backup_format(fmt: u32) -> bool {
    match fmt {
        2 | 3 | 9 | 14 => false,  // CF_BITMAP, CF_METAFILEPICT, CF_PALETTE, CF_ENHMETAFILE
        0x0080..=0x008E => false, // CF_OWNERDISPLAY / CF_DSP*
        0x0200..=0x03FF => false, // CF_PRIVATEFIRST.., CF_GDIOBJLAST
        _ => true,
    }
}

fn open_clipboard_retry() -> bool {
    unsafe {
        for _ in 0..20 {
            if OpenClipboard(0) != 0 {
                return true;
            }
            Sleep(5);
        }
    }
    false
}

/// Snapshot all supported clipboard formats. Returns `None` if the clipboard
/// could not be opened; `Some` with an empty list means it was empty.
pub fn clipboard_backup() -> Option<ClipboardBackup> {
    if !open_clipboard_retry() {
        return None;
    }
    let mut formats: Vec<(u32, Vec<u8>)> = Vec::new();
    unsafe {
        let mut fmt = 0u32;
        loop {
            fmt = EnumClipboardFormats(fmt);
            if fmt == 0 {
                break;
            }
            if !should_backup_format(fmt) {
                continue;
            }
            let handle = GetClipboardData(fmt);
            if handle == 0 {
                continue;
            }
            let size = GlobalSize(handle);
            if size == 0 || size > 64 * 1024 * 1024 {
                continue;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                continue;
            }
            let data = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
            GlobalUnlock(handle);
            formats.push((fmt, data));
        }
        CloseClipboard();
    }
    Some(ClipboardBackup { formats })
}

/// Put a previously taken snapshot back on the clipboard.
pub fn clipboard_restore(backup: &ClipboardBackup) {
    if !open_clipboard_retry() {
        return;
    }
    unsafe {
        EmptyClipboard();
        for (fmt, data) in &backup.formats {
            if data.is_empty() {
                continue;
            }
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len());
            if h == 0 {
                continue;
            }
            let ptr = GlobalLock(h);
            if ptr.is_null() {
                GlobalFree(h);
                continue;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
            GlobalUnlock(h);
            if SetClipboardData(*fmt, h) == 0 {
                GlobalFree(h);
            }
        }
        CloseClipboard();
    }
}

/// Copy the current selection by sending Ctrl+C, reading the clipboard and
/// restoring the previous clipboard contents (all formats, not just text).
pub fn capture_selection() -> Option<String> {
    let backup = clipboard_backup();
    // Only fall back to the text-only backup if the full snapshot failed.
    let legacy_text = if backup.is_none() {
        arboard::Clipboard::new()
            .ok()
            .and_then(|mut cb| cb.get_text().ok())
    } else {
        None
    };

    let seq_before = unsafe { GetClipboardSequenceNumber() };
    send_ctrl(VK_C);

    // Wait until the target app updates the clipboard (or time out).
    let start = Instant::now();
    let mut changed = false;
    while start.elapsed() < Duration::from_millis(220) {
        if unsafe { GetClipboardSequenceNumber() } != seq_before {
            changed = true;
            break;
        }
        unsafe { Sleep(4) };
    }
    if !changed {
        return None;
    }

    // Give the clipboard owner a moment to finish writing, then read the text.
    let mut text: Option<String> = None;
    if let Ok(mut cb) = arboard::Clipboard::new() {
        for _ in 0..10 {
            unsafe { Sleep(8) };
            if let Ok(t) = cb.get_text() {
                if !t.trim().is_empty() {
                    text = Some(t);
                }
                break;
            }
        }
    }

    // Restore the user's previous clipboard contents.
    match &backup {
        Some(b) => clipboard_restore(b),
        None => {
            if let Some(prev) = legacy_text {
                if text.as_deref() != Some(prev.as_str()) {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(prev);
                    }
                }
            }
        }
    }

    text
}

// ---------------------------------------------------------------------------
// Autostart registry helpers
// ---------------------------------------------------------------------------

pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn reg_set_run_value(value_name: &str, command: &str) -> Result<(), String> {
    let subkey = wide(RUN_KEY);
    let name = wide(value_name);
    let data = wide(command);
    unsafe {
        let mut hkey: isize = 0;
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != 0 {
            return Err(format!("RegOpenKeyExW failed: {rc}"));
        }
        let bytes = std::slice::from_raw_parts(
            data.as_ptr() as *const u8,
            data.len() * std::mem::size_of::<u16>(),
        );
        let rc = RegSetValueExW(
            hkey,
            name.as_ptr(),
            0,
            REG_SZ,
            bytes.as_ptr(),
            bytes.len() as u32,
        );
        RegCloseKey(hkey);
        if rc != 0 {
            return Err(format!("RegSetValueExW failed: {rc}"));
        }
    }
    Ok(())
}

pub fn reg_delete_run_value(value_name: &str) -> Result<(), String> {
    let subkey = wide(RUN_KEY);
    let name = wide(value_name);
    unsafe {
        let mut hkey: isize = 0;
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != 0 {
            return Err(format!("RegOpenKeyExW failed: {rc}"));
        }
        let rc = RegDeleteValueW(hkey, name.as_ptr());
        RegCloseKey(hkey);
        // 2 = ERROR_FILE_NOT_FOUND: already absent, treat as success.
        if rc != 0 && rc != 2 {
            return Err(format!("RegDeleteValueW failed: {rc}"));
        }
    }
    Ok(())
}

pub fn reg_get_run_value(value_name: &str) -> Option<String> {
    let subkey = wide(RUN_KEY);
    let name = wide(value_name);
    unsafe {
        let mut hkey: isize = 0;
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        );
        if rc != 0 {
            return None;
        }
        let mut ty: u32 = 0;
        let mut cb: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut ty,
            std::ptr::null_mut(),
            &mut cb,
        );
        if rc != 0 || cb == 0 || cb > 8192 {
            RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; cb as usize];
        let rc = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut ty,
            buf.as_mut_ptr(),
            &mut cb,
        );
        RegCloseKey(hkey);
        if rc != 0 {
            return None;
        }
        let u16s: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&u16s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_process_names() {
        assert_eq!(normalize_app_name("  IDEA64.EXE "), "idea64");
        assert_eq!(
            normalize_app_name("\"C:\\\\Windows\\\\notepad.exe\""),
            "notepad"
        );
        assert_eq!(normalize_app_name("mstsc"), "mstsc");
    }

    #[test]
    fn skips_gdi_and_private_formats() {
        assert!(!should_backup_format(2));
        assert!(!should_backup_format(0x0082));
        assert!(!should_backup_format(0x0300));
        assert!(should_backup_format(1));
        assert!(should_backup_format(8));
        assert!(should_backup_format(13));
        assert!(should_backup_format(0xC000));
    }
}
