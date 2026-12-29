// SPDX-License-Identifier: GPL-3.0-only

use super::auth::AuthError;
use std::ptr;

#[cfg(windows)]
use windows_sys::Win32::Security::Credentials::{
    CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
    CredDeleteW, CredFree, CredReadW, CredWriteW,
};

const TARGET: &str = crate::local_values::VALUE_APP_MARKETDATA_USERCREDENTIAL;

fn wipe(bytes: &mut [u8]) {
    for byte in bytes {
        // Volatile writes keep the clearing operation from being optimized away.
        unsafe { ptr::write_volatile(byte, 0) };
    }
}

fn validate(account: &str, password: &str) -> Result<(), AuthError> {
    if account.trim().is_empty()
        || password.is_empty()
        || account.contains('\0')
        || password.len() > 2560
        || account.encode_utf16().count() > 513
    {
        return Err(AuthError::InvalidCredentials);
    }
    Ok(())
}

#[cfg(windows)]
fn target_wide(target: &str) -> Vec<u16> {
    target.encode_utf16().chain(Some(0)).collect()
}

pub fn save(account: &str, password: &str) -> Result<(), AuthError> {
    save_at(TARGET, account, password)
}

fn save_at(target: &str, account: &str, password: &str) -> Result<(), AuthError> {
    validate(account, password)?;
    #[cfg(windows)]
    {
        let mut target = target_wide(target);
        let mut username: Vec<u16> = account.trim().encode_utf16().chain(Some(0)).collect();
        let mut blob = password.as_bytes().to_vec();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            wipe(&mut blob);
            return Err(AuthError::InvalidCredentials);
        }
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: username.as_mut_ptr(),
            ..Default::default()
        };
        let result = unsafe { CredWriteW(&credential, 0) };
        wipe(&mut blob);
        if result == 0 {
            return Err(AuthError::CredentialStorage);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err(AuthError::CredentialStorage)
    }
}

/// Reads only this application's credential, for internal authentication use.
/// The returned password must never be included in a DTO, error or log.
pub fn load() -> Result<Option<(String, String)>, AuthError> {
    load_at(TARGET)
}

fn load_at(target: &str) -> Result<Option<(String, String)>, AuthError> {
    #[cfg(windows)]
    {
        let target = target_wide(target);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        let result = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) };
        if result == 0 {
            let code = std::io::Error::last_os_error().raw_os_error();
            if code == Some(1168) {
                return Ok(None);
            }
            return Err(AuthError::CredentialStorage);
        }
        if credential.is_null() {
            return Err(AuthError::CredentialStorage);
        }
        let decoded = unsafe {
            let value = &*credential;
            let account = if value.UserName.is_null() {
                String::new()
            } else {
                let mut len = 0;
                while len < 514 && *value.UserName.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(value.UserName, len))
            };
            if value.CredentialBlobSize > 0
                && (value.CredentialBlob.is_null()
                    || value.CredentialBlobSize > CRED_MAX_CREDENTIAL_BLOB_SIZE)
            {
                CredFree(credential.cast());
                return Err(AuthError::CredentialStorage);
            }
            let password = if value.CredentialBlobSize == 0 {
                Ok(String::new())
            } else if value.CredentialBlob.is_null()
                || value.CredentialBlobSize > CRED_MAX_CREDENTIAL_BLOB_SIZE
            {
                Err(AuthError::CredentialStorage)
            } else {
                let bytes = std::slice::from_raw_parts_mut(
                    value.CredentialBlob,
                    value.CredentialBlobSize as usize,
                );
                let result = std::str::from_utf8(bytes)
                    .map(str::to_owned)
                    .map_err(|_| AuthError::CredentialStorage);
                wipe(bytes);
                result
            };
            CredFree(credential.cast());
            password.map(|password| Some((account, password)))
        };
        decoded
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err(AuthError::CredentialStorage)
    }
}

pub fn saved_account() -> Result<Option<String>, AuthError> {
    let mut credential = load()?;
    let account = credential.as_ref().map(|(account, _)| account.clone());
    if let Some((_, password)) = &mut credential {
        unsafe { wipe(password.as_mut_vec()) };
    }
    Ok(account)
}

pub fn delete() -> Result<(), AuthError> {
    delete_at(TARGET)
}

fn delete_at(target: &str) -> Result<(), AuthError> {
    #[cfg(windows)]
    {
        let target = target_wide(target);
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
            && std::io::Error::last_os_error().raw_os_error() != Some(1168)
        {
            return Err(AuthError::CredentialStorage);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err(AuthError::CredentialStorage)
    }
}

pub fn wipe_password(password: &mut String) {
    unsafe { wipe(password.as_mut_vec()) };
    password.clear();
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn credential_manager_round_trip_uses_isolated_test_target() {
        let target = format!(
            "QuantFalcon/Test/Credential/{}/{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        assert_eq!(load_at(&target).unwrap(), None);
        save_at(&target, "mock-user", "mock-secret-测试").unwrap();
        let loaded = load_at(&target);
        let deleted = delete_at(&target);
        assert_eq!(
            loaded.unwrap(),
            Some(("mock-user".into(), "mock-secret-测试".into()))
        );
        deleted.unwrap();
        assert_eq!(load_at(&target).unwrap(), None);
    }

    #[test]
    fn invalid_credentials_are_rejected_without_storage() {
        assert_eq!(
            save_at("unused", "", "secret"),
            Err(AuthError::InvalidCredentials)
        );
        assert_eq!(
            save_at("unused", "user", ""),
            Err(AuthError::InvalidCredentials)
        );
    }
}
