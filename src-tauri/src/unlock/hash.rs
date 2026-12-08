//! Argon2id hashing for the app PIN. Never persist the raw PIN.

use anyhow::anyhow;
use argon2::password_hash::rand_core::OsRng;
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};

/// Hash `pin` with Argon2id and return the PHC string (includes salt + params).
pub fn hash_pin(pin: &str) -> anyhow::Result<String> {
    if pin.is_empty() {
        return Err(anyhow!("PIN must not be empty"));
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|e| anyhow!("argon2 hash failed: {e}"))?
        .to_string();
    Ok(hash)
}

/// Verify `pin` against a previously stored PHC hash string.
pub fn verify_pin_hash(pin: &str, encoded: &str) -> anyhow::Result<bool> {
    let parsed =
        PasswordHash::new(encoded).map_err(|e| anyhow!("stored PIN hash is corrupt: {e}"))?;
    Ok(Argon2::default()
        .verify_password(pin.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_hash_verify() {
        let encoded = hash_pin("4242").unwrap();
        assert!(encoded.contains("$argon2id$"));
        assert!(verify_pin_hash("4242", &encoded).unwrap());
        assert!(!verify_pin_hash("0000", &encoded).unwrap());
    }

    #[test]
    fn empty_pin_rejected() {
        assert!(hash_pin("").is_err());
    }
}
