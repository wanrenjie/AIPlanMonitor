//! Protect newly entered API keys with the current user's OS credential store.
use std::io;

#[cfg(windows)]
mod platform {
    use super::io;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

    const PREFIX: &str = "dpapi:";

    fn transform(input: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
        let blob = CRYPT_INTEGER_BLOB {
            cbData: input
                .len()
                .try_into()
                .map_err(|_| io::ErrorKind::InvalidInput)?,
            pbData: input.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: DPAPI borrows the input only for this call and allocates the
        // result with LocalAlloc. Copy it before releasing the Windows buffer.
        unsafe {
            let ok = if encrypt {
                CryptProtectData(
                    &blob,
                    null(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &blob,
                    null_mut(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            };
            if ok == 0 || output.pbData.is_null() {
                return Err(io::Error::last_os_error());
            }
            let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            Ok(result)
        }
    }

    pub fn seal(key: &str) -> io::Result<String> {
        Ok(format!(
            "{PREFIX}{}",
            STANDARD.encode(transform(key.as_bytes(), true)?)
        ))
    }

    pub fn open(stored: &str) -> Option<String> {
        let Some(enc) = stored.strip_prefix(PREFIX) else {
            return Some(stored.to_owned()); // legacy secrets.json
        };
        String::from_utf8(transform(&STANDARD.decode(enc).ok()?, false).ok()?).ok()
    }

    pub fn forget(_stored: &str) {}
}

#[cfg(target_os = "macos")]
mod platform {
    use super::io;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    use std::io::Read;

    const PREFIX: &str = "keychain:";
    const SERVICE: &str = "AIPlanMonitor";

    fn account_id() -> io::Result<String> {
        let mut bytes = [0u8; 16];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub fn seal(key: &str) -> io::Result<String> {
        let account = account_id()?;
        set_generic_password(SERVICE, &account, key.as_bytes()).map_err(|error| {
            io::Error::new(io::ErrorKind::Other, error.to_string())
        })?;
        Ok(format!("{PREFIX}{account}"))
    }

    pub fn open(stored: &str) -> Option<String> {
        let Some(account) = stored.strip_prefix(PREFIX) else {
            return Some(stored.to_owned()); // legacy secrets.json
        };
        let bytes = get_generic_password(SERVICE, account).ok()?;
        String::from_utf8(bytes).ok()
    }

    pub fn forget(stored: &str) {
        if let Some(account) = stored.strip_prefix(PREFIX) {
            let _ = delete_generic_password(SERVICE, account);
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::io;

    pub fn seal(key: &str) -> io::Result<String> {
        Ok(key.to_owned())
    }

    pub fn open(stored: &str) -> Option<String> {
        Some(stored.to_owned())
    }

    pub fn forget(_stored: &str) {}
}

pub fn seal(key: &str) -> io::Result<String> {
    platform::seal(key)
}

pub fn open(stored: &str) -> Option<String> {
    platform::open(stored)
}

pub fn forget(stored: &str) {
    platform::forget(stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_key_roundtrip() {
        let example = "dummy-test-input";
        let protected = seal(example).unwrap();
        assert!(!protected.contains(example));
        assert_eq!(open(&protected).as_deref(), Some(example));
        assert_eq!(open(example).as_deref(), Some(example));
        #[cfg(windows)]
        assert_eq!(open("dpapi:invalid"), None);
        #[cfg(target_os = "macos")]
        assert_eq!(open("keychain:missing-test-account"), None);
        forget(&protected);
    }
}
