//! Minimal Windows Credential Manager (advapi32) wrapper.
//!
//! API keys are stored as generic credentials under the current user's vault
//! instead of `config.json`, so they never end up in plain-text config files
//! (or in the repo / backups). Entries show up in Windows as target
//! `PopDock:<name>` and can be removed from "凭据管理器 → Windows 凭据".

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::ptr::null_mut;

#[repr(C)]
struct FILETIME {
    dwLowDateTime: u32,
    dwHighDateTime: u32,
}

#[repr(C)]
struct CredentialW {
    flags: u32,
    type_: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: FILETIME,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn CredWriteW(cred: *const CredentialW, flags: u32) -> i32;
    fn CredReadW(target: *const u16, type_: u32, flags: u32, cred: *mut *mut CredentialW) -> i32;
    fn CredDeleteW(target: *const u16, type_: u32, flags: u32) -> i32;
    fn CredFree(buf: *mut c_void);
}

const CRED_TYPE_GENERIC: u32 = 1;
/// Persist for the current user on this machine (survives reboots).
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const ERROR_NOT_FOUND: u32 = 1168;

fn wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Create or replace a stored secret. An empty value deletes the entry.
pub fn set(target: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return delete(target);
    }
    let mut target_w = wide(target);
    let mut user_w = wide("PopDock");
    let mut blob = value.as_bytes().to_vec();
    let cred = CredentialW {
        flags: 0,
        type_: CRED_TYPE_GENERIC,
        target_name: target_w.as_mut_ptr(),
        comment: null_mut(),
        last_written: FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        },
        credential_blob_size: blob.len() as u32,
        credential_blob: blob.as_mut_ptr(),
        persist: CRED_PERSIST_LOCAL_MACHINE,
        attribute_count: 0,
        attributes: null_mut(),
        target_alias: null_mut(),
        user_name: user_w.as_mut_ptr(),
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    if ok == 0 {
        let err = unsafe { crate::win::GetLastError() };
        return Err(format!("写入 Windows 凭据管理器失败（错误码 {err}）"));
    }
    Ok(())
}

/// Read a stored secret; `None` when it is not present.
pub fn get(target: &str) -> Option<String> {
    let target_w = wide(target);
    let mut ptr: *mut CredentialW = null_mut();
    let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
    if ok == 0 || ptr.is_null() {
        return None;
    }
    let out = unsafe {
        let c = &*ptr;
        let slice = if c.credential_blob.is_null() || c.credential_blob_size == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(c.credential_blob, c.credential_blob_size as usize)
        };
        let s = String::from_utf8_lossy(slice).into_owned();
        CredFree(ptr as *mut c_void);
        s
    };
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Remove a stored secret; missing entries are treated as success.
pub fn delete(target: &str) -> Result<(), String> {
    let target_w = wide(target);
    let ok = unsafe { CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if ok == 0 {
        let err = unsafe { crate::win::GetLastError() };
        if err == ERROR_NOT_FOUND {
            return Ok(());
        }
        return Err(format!("删除 Windows 凭据管理器条目失败（错误码 {err}）"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_round_trip_and_delete() {
        let target = "PopDock:test_round_trip";
        set(target, "demo-key-123").expect("write");
        assert_eq!(get(target).as_deref(), Some("demo-key-123"));
        // Overwrite then remove (empty value = delete).
        set(target, "demo-key-456").expect("overwrite");
        assert_eq!(get(target).as_deref(), Some("demo-key-456"));
        set(target, "").expect("delete");
        assert_eq!(get(target), None);
        // Deleting a missing entry is a no-op.
        delete(target).expect("delete missing");
    }
}
