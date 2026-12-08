use away_shield_lib::unlock::{MemoryPinStore, PinStore, UnlockService};

#[test]
fn set_and_verify_pin_succeeds() {
    let mut store = MemoryPinStore::default();
    store.set_pin("2468").unwrap();
    assert!(store.has_pin().unwrap());
    assert!(store.verify_pin("2468").unwrap());
}

#[test]
fn wrong_pin_is_rejected() {
    let mut store = MemoryPinStore::default();
    store.set_pin("2468").unwrap();
    assert!(!store.verify_pin("0000").unwrap());
}

#[test]
fn has_pin_is_false_until_set() {
    let store = MemoryPinStore::default();
    assert!(!store.has_pin().unwrap());
}

#[test]
fn unlock_with_pin_uses_store() {
    let mut store = MemoryPinStore::default();
    store.set_pin("1357").unwrap();
    let service = UnlockService::new(store);
    assert!(service.unlock_with_pin("1357").unwrap());
    assert!(!service.unlock_with_pin("9999").unwrap());
}

#[test]
fn try_hello_returns_false_on_non_windows() {
    let service = UnlockService::new(MemoryPinStore::default());
    // On this Linux CI host Hello is unavailable; Windows path is cfg-gated.
    let result = service.try_hello().unwrap();
    #[cfg(not(windows))]
    assert!(!result);
    #[cfg(windows)]
    {
        // May be true only if Hello is available and the user consents; we only
        // assert the call is fallible-safe (does not panic).
        let _ = result;
    }
}

#[test]
fn empty_pin_is_rejected_on_set() {
    let mut store = MemoryPinStore::default();
    assert!(store.set_pin("").is_err());
    assert!(!store.has_pin().unwrap());
}

#[test]
fn changing_pin_replaces_previous() {
    let mut store = MemoryPinStore::default();
    store.set_pin("1111").unwrap();
    store.set_pin("2222").unwrap();
    assert!(!store.verify_pin("1111").unwrap());
    assert!(store.verify_pin("2222").unwrap());
}

#[cfg(not(windows))]
#[test]
fn try_hello_for_window_returns_false_on_non_windows() {
    let service = UnlockService::new(MemoryPinStore::default());
    assert!(!service.try_hello_for_window(Some(0x1234)).unwrap());
}

#[cfg(not(windows))]
#[test]
fn spawn_hello_verification_yields_false_on_non_windows() {
    let rx = away_shield_lib::unlock::spawn_hello_verification(None).unwrap();
    let result = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("hello worker should report")
        .unwrap();
    assert!(!result);
}

#[test]
fn short_pin_is_rejected_on_set_and_keeps_previous() {
    let mut store = MemoryPinStore::default();
    store.set_pin("2468").unwrap();
    assert!(store.set_pin("123").is_err());
    assert!(store.set_pin("").is_err());
    assert!(store.verify_pin("2468").unwrap());
    store.set_pin("13579").unwrap();
    assert!(store.verify_pin("13579").unwrap());
}
