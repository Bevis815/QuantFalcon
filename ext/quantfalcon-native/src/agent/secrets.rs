// SPDX-License-Identifier: GPL-3.0-only
//! API Key storage. Windows Credential Manager on Windows; process memory elsewhere.
//! The secret is never returned through IPC or written to logs.

use super::error::AgentError;
use std::sync::Mutex;

const TARGET: &str = "QuantFalcon/Agent/LlmApiKey";
const ACCOUNT: &str = "quantfalcon-ai";

static MEMORY_KEY: Mutex<Option<String>> = Mutex::new(None);

pub fn save_api_key(api_key: &str) -> Result<(), AgentError> {
    let key = api_key.trim();
    if key.is_empty() {
        return delete_api_key();
    }
    *MEMORY_KEY.lock().unwrap_or_else(|e| e.into_inner()) = Some(key.to_string());
    #[cfg(windows)]
    {
        write_windows(key)?;
    }
    Ok(())
}

pub fn load_api_key() -> Result<Option<String>, AgentError> {
    if let Some(key) = MEMORY_KEY.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if !key.is_empty() {
            return Ok(Some(key));
        }
    }
    #[cfg(windows)]
    {
        if let Some(key) = read_windows()? {
            *MEMORY_KEY.lock().unwrap_or_else(|e| e.into_inner()) = Some(key.clone());
            return Ok(Some(key));
        }
    }
    Ok(None)
}

pub fn delete_api_key() -> Result<(), AgentError> {
    *MEMORY_KEY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    #[cfg(windows)]
    {
        delete_windows()?;
    }
    Ok(())
}

#[cfg(windows)]
fn write_windows(api_key: &str) -> Result<(), AgentError> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
        CredWriteW,
    };
    let mut blob = api_key.as_bytes().to_vec();
    if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        wipe(&mut blob);
        return Err(AgentError::invalid("API Key 过长"));
    }
    let mut target = wide(TARGET);
    let mut username = wide(ACCOUNT);
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: username.as_mut_ptr(),
        ..Default::default()
    };
    let ok = unsafe { CredWriteW(&credential, 0) };
    wipe(&mut blob);
    if ok == 0 {
        return Err(AgentError::Storage("无法写入 Windows 凭据管理器".into()));
    }
    Ok(())
}

#[cfg(windows)]
fn read_windows() -> Result<Option<String>, AgentError> {
    use std::ptr;
    use windows_sys::Win32::Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };
    let target = wide(TARGET);
    let mut credential: *mut CREDENTIALW = ptr::null_mut();
    let result = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) };
    if result == 0 {
        let code = std::io::Error::last_os_error().raw_os_error();
        if code == Some(1168) {
            return Ok(None);
        }
        return Err(AgentError::Storage("无法读取 Windows 凭据管理器".into()));
    }
    if credential.is_null() {
        return Err(AgentError::Storage("Windows 凭据为空".into()));
    }
    let decoded = unsafe {
        let value = &*credential;
        if value.CredentialBlobSize == 0 {
            CredFree(credential.cast());
            return Ok(None);
        }
        if value.CredentialBlob.is_null() || value.CredentialBlobSize > CRED_MAX_CREDENTIAL_BLOB_SIZE
        {
            CredFree(credential.cast());
            return Err(AgentError::Storage("Windows 凭据格式无效".into()));
        }
        let bytes = std::slice::from_raw_parts_mut(
            value.CredentialBlob,
            value.CredentialBlobSize as usize,
        );
        let text = std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| AgentError::Storage("Windows 凭据不是有效文本".into()));
        wipe(bytes);
        CredFree(credential.cast());
        text
    }?;
    if decoded.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(decoded))
    }
}

#[cfg(windows)]
fn delete_windows() -> Result<(), AgentError> {
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    let target = wide(TARGET);
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        && std::io::Error::last_os_error().raw_os_error() != Some(1168)
    {
        return Err(AgentError::Storage("无法删除 Windows 凭据".into()));
    }
    Ok(())
}

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
}
