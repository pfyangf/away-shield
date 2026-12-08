//! Argon2id hashing for the app PIN. Never persist the raw PIN.

use anyhow::anyhow;
use argon2::password_hash::rand_core::OsRng;
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};

/// Minimum accepted new-PIN length (counted in characters), matching the UI ("4+ digits").
pub const MIN_PIN_LEN: usize = 4;

/// Validate a **new** PIN before hashing. Only enforced on set; verification of
/// already-stored hashes is never rejected by this policy.
pub fn validate_new_pin(pin: &str) -> anyhow::Result<()> {
    let len = pin.chars().count();
    if len < MIN_PIN_LEN {
        return Err(anyhow!(
            "PIN must be at least {MIN_PIN_LEN} digits (got {len})"
        ));
    }
    Ok(())
}

/// Hash `pin` with Argon2id and return the PHC string (includes salt + params).
/// Rejects new PINs shorter than [`MIN_PIN_LEN`].
pub fn hash_pin(pin: &str) -> anyhow::Result<String> {
    validate_new_pin(pin)?;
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

    #[test]
    fn short_pin_rejected_min_length_4() {
        for short in ["1", "12", "123", "１２３"] {
            let err = hash_pin(short).unwrap_err().to_string();
            assert!(err.contains("at least 4"), "{err}");
        }
        assert!(hash_pin("1234").is_ok());
    }

    #[test]
    fn verify_does_not_apply_min_length() {
        // A legacy short hash (built without policy) must still verify.
        let salt = SaltString::generate(&mut OsRng);
        let legacy = Argon2::default()
            .hash_password(b"1", &salt)
            .unwrap()
            .to_string();
        assert!(verify_pin_hash("1", &legacy).unwrap());
    }
}
