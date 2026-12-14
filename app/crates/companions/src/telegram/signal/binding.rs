//! Keep the paired recipient separate from editable project preferences.
use super::Result;
use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
use std::path::Path;
use std::sync::atomic::Ordering;
const SERVICE: &str = "com.waifu.ade.signal";
const LOCKED: &str = "Cannot access the Signal pairing in Keychain. Check Keychain access.";

pub(super) fn save(root: &Path, device: &str, id: i64, owner: &str) -> Result<()> {
    let bytes = serde_json::to_vec(&(device, id, owner)).map_err(|_| LOCKED)?;
    if crate::SELFTEST.load(Ordering::Relaxed) {
        return std::fs::write(root.join("test-owner"), bytes).map_err(|_| LOCKED.into());
    }
    set_generic_password(SERVICE, &root.to_string_lossy(), &bytes).map_err(|_| LOCKED.into())
}

pub(super) fn read(root: &Path, device: &str, id: i64) -> Result<String> {
    let bytes = if crate::SELFTEST.load(Ordering::Relaxed) {
        std::fs::read(root.join("test-owner")).map_err(|_| LOCKED)?
    } else {
        get_generic_password(SERVICE, &root.to_string_lossy()).map_err(|_| LOCKED)?
    };
    let (linked, pairing, owner): (String, i64, String) = serde_json::from_slice(&bytes).map_err(|_| LOCKED)?;
    if linked != device || pairing != id {
        return Err("Signal pairing changed. Disconnect and link again.".into());
    }
    Ok(owner)
}

pub(super) fn forget(root: &Path) -> Result<()> {
    if crate::SELFTEST.load(Ordering::Relaxed) {
        return Ok(());
    }
    match delete_generic_password(SERVICE, &root.to_string_lossy()) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == -25300 => Ok(()),
        Err(_) => Err(LOCKED.into()),
    }
}
