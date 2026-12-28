//! Protect newly entered API keys with Windows user-scoped DPAPI.
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    io,
    ptr::{null, null_mut},
};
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
        assert_eq!(open("dpapi:invalid"), None);
    }
}
