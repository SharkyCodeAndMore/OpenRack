//! The password that hidden games ask for. Only a salted Argon2 hash is saved.
//!
//! It keeps games out of sight inside OpenRack. It does not encrypt anything.

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use std::path::Path;

pub fn is_set(file: &Path) -> bool {
    file.is_file()
}

/// True when there is no password, or when it is this one.
pub fn matches(file: &Path, password: &str) -> bool {
    if !is_set(file) {
        return true;
    }
    let saved = std::fs::read_to_string(file).unwrap_or_default();
    PasswordHash::new(saved.trim()).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

/// Changes the password, or removes it when the new one is empty. False when the current one is wrong.
pub fn change(file: &Path, current: &str, new: &str) -> Result<bool, String> {
    if !matches(file, current) {
        return Ok(false);
    }
    if new.is_empty() {
        if is_set(file) {
            std::fs::remove_file(file).map_err(|e| e.to_string())?;
        }
        return Ok(true);
    }
    set(file, new).map(|_| true)
}

/// Saves a new password without asking for the old one: whoever calls this has already checked who it is.
pub fn set(file: &Path, new: &str) -> Result<(), String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default().hash_password(new.as_bytes(), &salt).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(file, hash.to_string()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_change_and_remove() {
        let f = std::env::temp_dir().join(format!("openrack-lock-{}", std::process::id())).join("lock.txt");
        assert!(matches(&f, "anything"));
        assert!(change(&f, "", "uno dos").unwrap());
        assert!(!std::fs::read_to_string(&f).unwrap().contains("uno"));
        assert!(matches(&f, "uno dos") && !matches(&f, "uno") && !matches(&f, ""));
        assert!(!change(&f, "mal", "x").unwrap() && matches(&f, "uno dos"));
        assert!(change(&f, "uno dos", "tres").unwrap() && matches(&f, "tres"));
        // A damaged file keeps the games hidden.
        std::fs::write(&f, "broken").unwrap();
        assert!(!matches(&f, "tres"));
        set(&f, "cuatro").unwrap();
        assert!(matches(&f, "cuatro") && !matches(&f, "tres"));
        std::fs::remove_file(&f).unwrap();
    }
}
