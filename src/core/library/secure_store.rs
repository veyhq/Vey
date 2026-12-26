//! OS credential storage for YouTube Music session material.
//!
//! Only values the browser actually exposed are ever stored. Windows uses
//! Credential Manager, macOS the Keychain and Linux the Secret Service;
//! Unsupported platforms fall back to an in-memory store.

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod inner {
    const SERVICE: &str = "dev.vey.music";

    pub fn save(owner: &str, secret: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, owner)
            .map_err(|error| error.to_string())?
            .set_password(secret)
            .map_err(|error| error.to_string())
    }

    #[allow(dead_code)]
    pub fn load(owner: &str) -> Result<Option<String>, String> {
        match keyring::Entry::new(SERVICE, owner)
            .map_err(|error| error.to_string())?
            .get_password()
        {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn delete(owner: &str) -> Result<(), String> {
        match keyring::Entry::new(SERVICE, owner)
            .map_err(|error| error.to_string())?
            .delete_credential()
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod inner {
    pub fn save(_owner: &str, _secret: &str) -> Result<(), String> {
        Err("Системне сховище облікових даних недоступне на цій платформі".into())
    }

    pub fn load(_owner: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn delete(_owner: &str) -> Result<(), String> {
        Ok(())
    }
}

#[allow(unused_imports)]
pub use inner::{delete, load, save};

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "reads the local OS credential store; run manually"]
    fn stored_session_cookie_names() {
        match super::load("ytm-account") {
            Ok(Some(secret)) => {
                let names: Vec<&str> = secret
                    .split("; ")
                    .filter_map(|pair| pair.split_once('=').map(|(name, _)| name))
                    .collect();
                eprintln!("[secure] stored cookie names: {names:?}");
                assert!(!names.is_empty());
            }
            Ok(None) => eprintln!("[secure] no stored credential"),
            Err(error) => eprintln!("[secure] credential store error: {error}"),
        }
    }
}
