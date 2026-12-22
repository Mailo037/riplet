//! API keys. Windows keeps them encrypted for the signed-in person, so they never reach
//! Riplet's database or its windows. A key belongs to one server and is sent nowhere else.

#[cfg(windows)]
mod store {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target(origin: &str) -> Vec<u16> {
        wide(&format!("Riplet:{origin}"))
    }

    pub fn save(origin: &str, key: &str) -> Result<(), String> {
        let mut target = target(origin);
        let mut user = wide("API key");
        let mut secret = key.as_bytes().to_vec();
        // SAFETY: every field may be zero, and the pointers outlive the call.
        let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
        credential.Type = CRED_TYPE_GENERIC;
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
        credential.TargetName = target.as_mut_ptr();
        credential.UserName = user.as_mut_ptr();
        credential.CredentialBlobSize = secret.len() as u32;
        credential.CredentialBlob = secret.as_mut_ptr();
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err("Windows could not save the API key.".into());
        }
        Ok(())
    }

    pub fn load(origin: &str) -> Option<String> {
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: Windows fills `found` on success. It is copied before it is freed.
        unsafe {
            if CredReadW(target(origin).as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
                return None;
            }
            let size = (*found).CredentialBlobSize as usize;
            let key = if size == 0 {
                None
            } else {
                let bytes = std::slice::from_raw_parts((*found).CredentialBlob, size);
                String::from_utf8(bytes.to_vec()).ok()
            };
            CredFree(found.cast());
            key
        }
    }

    pub fn forget(origin: &str) -> Result<(), String> {
        // SAFETY: the name is a valid string that ends with zero.
        let failed = unsafe {
            CredDeleteW(target(origin).as_ptr(), CRED_TYPE_GENERIC, 0) == 0
                && GetLastError() != ERROR_NOT_FOUND
        };
        if failed {
            return Err("Windows could not remove the API key.".into());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod store {
    pub fn save(_origin: &str, _key: &str) -> Result<(), String> {
        Err("API keys can only be saved on Windows.".into())
    }
    pub fn load(_origin: &str) -> Option<String> {
        None
    }
    pub fn forget(_origin: &str) -> Result<(), String> {
        Ok(())
    }
}

pub use store::{forget, load, save};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_for_its_own_server_only() {
        let origin = format!("https://{}.test", uuid::Uuid::new_v4());
        assert_eq!(load(&origin), None);
        save(&origin, "example-key").unwrap();
        assert_eq!(load(&origin).as_deref(), Some("example-key"));
        assert_eq!(load(&format!("{origin}:444")), None);
        forget(&origin).unwrap();
        assert_eq!(load(&origin), None);
        forget(&origin).unwrap();
    }
}
