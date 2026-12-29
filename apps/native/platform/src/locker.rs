//! Encrypting a small secret so that only this member of this computer can read it.
//!
//! A system without such a service here has no locker at all, never one that hands the
//! secret back as it came: whoever wants to keep a secret must then go without.

use anyhow::Result;

pub trait Locker: Send + Sync {
    /// `place` is what the secret belongs to. Only the same place opens it again.
    fn lock(&self, secret: &[u8], place: &str) -> Result<Vec<u8>>;
    fn open(&self, locked: &[u8], place: &str) -> Result<Vec<u8>>;
}

/// `None` where nothing can encrypt for the member.
pub fn locker() -> Option<Box<dyn Locker>> {
    #[cfg(windows)]
    return Some(Box::new(data_protection::DataProtection));
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
mod data_protection {
    use anyhow::{Context, Result};
    use windows::Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    use windows_core::PCWSTR;

    /// Windows keeps the key with the member's Windows password. Without
    /// `CRYPTPROTECT_LOCAL_MACHINE`, which would let every user of the computer read it.
    pub struct DataProtection;

    impl super::Locker for DataProtection {
        fn lock(&self, secret: &[u8], place: &str) -> Result<Vec<u8>> {
            let (secret, place) = (blob(secret)?, blob(place.as_bytes())?);
            let mut locked = CRYPT_INTEGER_BLOB::default();
            unsafe {
                CryptProtectData(
                    &secret,
                    PCWSTR::null(),
                    Some(&place),
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut locked,
                )
                .context("Windows did not encrypt the session")?;
                Ok(take(locked))
            }
        }

        fn open(&self, locked: &[u8], place: &str) -> Result<Vec<u8>> {
            let (locked, place) = (blob(locked)?, blob(place.as_bytes())?);
            let mut secret = CRYPT_INTEGER_BLOB::default();
            unsafe {
                CryptUnprotectData(
                    &locked,
                    None,
                    Some(&place),
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut secret,
                )
                .context("Windows did not decrypt the session")?;
                Ok(take(secret))
            }
        }
    }

    /// Windows only reads it, although the type says otherwise.
    fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into()?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }

    /// Copies what Windows allocated, then wipes and frees it.
    ///
    /// # Safety
    /// `blob` must come from one of the two calls above and must not be used again.
    unsafe fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        unsafe {
            let theirs = std::slice::from_raw_parts_mut(blob.pbData, blob.cbData as usize);
            let ours = theirs.to_vec();
            theirs.fill(0);
            std::hint::black_box(&theirs);
            LocalFree(Some(HLOCAL(blob.pbData.cast())));
            ours
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(windows))]
    #[test]
    fn nothing_pretends_to_encrypt_where_nothing_can() {
        assert!(super::locker().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_secret_opens_only_where_it_belongs() {
        let locker = super::locker().unwrap();
        let secret = b"voxly_session_ab=a-very-secret-token";
        let locked = locker.lock(secret, "https://one.example.test").unwrap();
        let readable = locked
            .windows(12)
            .any(|part| secret.windows(12).any(|own| own == part));
        assert!(!readable);
        let opened = locker.open(&locked, "https://one.example.test").unwrap();
        assert!(opened == secret);

        assert!(locker.open(&locked, "https://two.example.test").is_err());
        let mut damaged = locked.clone();
        let last = damaged.len() - 1;
        damaged[last] ^= 1;
        assert!(locker.open(&damaged, "https://one.example.test").is_err());
        assert!(locker.open(b"", "https://one.example.test").is_err());
    }
}
