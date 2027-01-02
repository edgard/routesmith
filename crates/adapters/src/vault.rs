//! Foreground credential operations. No environment or plaintext fallback.
//! Keep the OS entry name independent of the endpoint's potentially private URL.

use crate::komoot::{Session, valid_id};
use keyring::{Entry, Error};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use url::Url;

const SERVICE: &str = "Routesmith Desktop";
const LOCKED: &str = "Secure storage is unavailable. Unlock your system keychain and try again.";
const UNVERIFIED: &str = "Secure storage could not verify the change. Reconnect this service.";
const INVALID: &str = "Check the service, account and HTTPS address.";
static UNATTENDED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
mod macos {
    use super::LOCKED;
    use std::sync::Mutex;

    // The file-based Keychain interaction flag can affect other threads.
    pub(super) static ACCESS: Mutex<()> = Mutex::new(());

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainGetUserInteractionAllowed(allow: *mut u8) -> i32;
        fn SecKeychainSetUserInteractionAllowed(allow: u8) -> i32;
    }

    pub(super) fn set(allow: u8) -> Result<(), String> {
        // SAFETY: Security.framework takes a Boolean by value.
        match unsafe { SecKeychainSetUserInteractionAllowed(allow) } {
            0 => Ok(()),
            _ => Err(LOCKED.into()),
        }
    }

    pub(super) fn quiet<T>(read: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let _guard = ACCESS.lock().map_err(|_| LOCKED)?;
        let mut allowed = 0;
        // SAFETY: allowed is valid writable storage for a Boolean.
        if unsafe { SecKeychainGetUserInteractionAllowed(&mut allowed) } != 0 {
            return Err(LOCKED.into());
        }
        if allowed == 0 {
            return read();
        }
        set(0)?;
        let result = read();
        set(allowed)?;
        result
    }
}

/// One-way mode for the private worker process. Any provider reads from helper
/// threads must also be non-interactive. The desktop never enables this mode.
pub fn unattended() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    macos::set(0)?;
    UNATTENDED.store(true, Ordering::SeqCst);
    Ok(())
}

// v3 wrote both markers. v4 uses only service and username.
#[cfg(any(target_os = "linux", test))]
fn desktop_item(target: Option<&str>, application: Option<&str>) -> bool {
    matches!(
        (target, application),
        (Some("default"), Some("rust-keyring")) | (None, None)
    )
}

fn read_slot(slot: &str, _quiet: bool) -> Result<Option<String>, String> {
    #[cfg(target_os = "linux")]
    if _quiet || UNATTENDED.load(Ordering::SeqCst) {
        // The interactive path can request Unlock. Match keyring v4's
        // service and username, then reject ambiguous or foreign items.
        use dbus_secret_service::{EncryptionType, SecretService};
        let service = SecretService::connect(EncryptionType::Dh).map_err(|_| LOCKED)?;
        let search = service
            .search_items(
                [("service", SERVICE), ("username", slot)]
                    .into_iter()
                    .collect(),
            )
            .map_err(|_| LOCKED)?;
        if !search.locked.is_empty() || search.unlocked.len() > 1 {
            return Err(LOCKED.into());
        }
        let Some(item) = search.unlocked.first() else {
            return Ok(None);
        };
        let attributes = item.get_attributes().map_err(|_| LOCKED)?;
        if !desktop_item(
            attributes.get("target").map(String::as_str),
            attributes.get("application").map(String::as_str),
        ) {
            return Err(LOCKED.into());
        }
        let secret =
            String::from_utf8(item.get_secret().map_err(|_| LOCKED)?).map_err(|_| UNVERIFIED)?;
        return validate_secret(secret).map(Some);
    }
    let entry = Entry::new(SERVICE, slot).map_err(|_| LOCKED)?;
    #[cfg(target_os = "macos")]
    return macos::quiet(|| entry.read()).map_err(|message| {
        if message != LOCKED || UNATTENDED.load(Ordering::SeqCst) {
            return message;
        }
        let service = match slot.split('/').next() {
            Some("ai") => "AI",
            Some("nextgis") => "NextGIS",
            _ => "Komoot",
        };
        format!("Keychain access required for {service}. Open Settings → Connections and choose Check for {service}.")
    });
    #[cfg(not(target_os = "macos"))]
    entry.read()
}

fn validate_secret(secret: String) -> Result<String, String> {
    if secret.trim().is_empty() || secret.chars().any(char::is_control) {
        Err(UNVERIFIED.into())
    } else {
        Ok(secret)
    }
}

// Keep OS errors and secret values out of renderer messages, including failures
// that contain the credential label or malformed secret bytes.
trait Credential {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, value: &str) -> Result<(), String>;
    fn remove(&self) -> Result<(), String>;
}

impl Credential for Entry {
    fn read(&self) -> Result<Option<String>, String> {
        match self.get_password() {
            Ok(secret) => validate_secret(secret).map(Some),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(LOCKED.into()),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        if UNATTENDED.load(Ordering::SeqCst) {
            return Err(LOCKED.into());
        }
        self.set_password(value).map_err(|_| LOCKED.into())
    }

    fn remove(&self) -> Result<(), String> {
        if UNATTENDED.load(Ordering::SeqCst) {
            return Err(LOCKED.into());
        }
        match self.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(LOCKED.into()),
        }
    }
}

fn replace(entry: &impl Credential, value: &str) -> Result<(), String> {
    // Empty fields in a settings form never authorize deleting a key.
    if value.trim().is_empty() {
        return Ok(());
    }
    if value.chars().any(char::is_control) {
        return Err("The key contains control characters.".into());
    }
    #[cfg(target_os = "macos")]
    let _guard = macos::ACCESS.lock().map_err(|_| LOCKED)?;
    if entry.read()?.as_deref() != Some(value) {
        entry.write(value)?;
        if entry.read()?.as_deref() != Some(value) {
            return Err(UNVERIFIED.into());
        }
    }
    Ok(())
}

fn erase(entry: &impl Credential) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let _guard = macos::ACCESS.lock().map_err(|_| LOCKED)?;
    entry.remove()?;
    if entry.read()?.is_some() {
        return Err(UNVERIFIED.into());
    }
    Ok(())
}

fn komoot(account: &str) -> Result<Entry, String> {
    if !valid_id(account) {
        return Err(INVALID.into());
    }
    Entry::new(SERVICE, &format!("komoot/{account}")).map_err(|_| LOCKED.into())
}

pub fn save_session(session: &Session) -> Result<(), String> {
    replace(&komoot(&session.account)?, &session.token)
}

pub fn load_session(account: &str) -> Result<Session, String> {
    if !valid_id(account) {
        return Err(INVALID.into());
    }
    let token =
        read_slot(&format!("komoot/{account}"), false)?.ok_or("Sign in to Komoot again.")?;
    Session::from_token(account, token)
}

pub fn remove_session(account: &str) -> Result<(), String> {
    erase(&komoot(account)?)
}

fn provider_slot(account: &str, provider: &str, endpoint: &str) -> Result<String, String> {
    if !valid_id(account)
        || !matches!(provider, "ai" | "nextgis")
        || endpoint
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(INVALID.into());
    }
    let url = Url::parse(endpoint).map_err(|_| INVALID)?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_some()
    {
        return Err(INVALID.into());
    }
    let digest = Sha256::digest(url.as_str().as_bytes());
    Ok(format!("{provider}/{account}/{}", hex::encode(digest)))
}

fn provider_entry(account: &str, provider: &str, endpoint: &str) -> Result<Entry, String> {
    let slot = provider_slot(account, provider, endpoint)?;
    Entry::new(SERVICE, &slot).map_err(|_| LOCKED.into())
}

pub fn save_provider_key(
    account: &str,
    provider: &str,
    endpoint: &str,
    key: &str,
) -> Result<(), String> {
    replace(&provider_entry(account, provider, endpoint)?, key)
}

/// Non-interactive profile check. Return only availability, never a secret.
pub fn credential_access(account: &str, service: &str, endpoint: &str) -> Result<bool, String> {
    let slot = match service {
        "komoot" if valid_id(account) => format!("komoot/{account}"),
        _ => provider_slot(account, service, endpoint)?,
    };
    Ok(read_slot(&slot, true)?.is_some())
}

/// Only an explicit Settings check may prompt for access to an existing item.
pub fn check_credential(account: &str, service: &str, endpoint: &str) -> Result<bool, String> {
    if UNATTENDED.load(Ordering::SeqCst) {
        return Err(LOCKED.into());
    }
    let entry = match service {
        "komoot" => komoot(account)?,
        _ => provider_entry(account, service, endpoint)?,
    };
    #[cfg(target_os = "macos")]
    return check_access(&entry);
    #[cfg(not(target_os = "macos"))]
    Ok(entry.read()?.is_some())
}

#[cfg(target_os = "macos")]
fn check_access(entry: &impl Credential) -> Result<bool, String> {
    {
        let _guard = macos::ACCESS.lock().map_err(|_| LOCKED)?;
        if entry.read()?.is_none() {
            return Ok(false);
        }
    }
    // Allow Once covers only the check. Verify the same access Update will use.
    macos::quiet(|| entry.read()).map(|value| value.is_some()).map_err(|_| {
        "Keychain allowed this check only. Update needs access without a prompt. Your saved credential is unchanged.".into()
    })
}

pub fn load_provider_key(
    account: &str,
    provider: &str,
    endpoint: &str,
) -> Result<Option<String>, String> {
    read_slot(&provider_slot(account, provider, endpoint)?, false)
}

pub fn remove_provider_key(account: &str, provider: &str, endpoint: &str) -> Result<(), String> {
    erase(&provider_entry(account, provider, endpoint)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Memory {
        value: RefCell<Option<String>>,
        locked: bool,
        ignore_writes: bool,
    }
    impl Credential for Memory {
        fn read(&self) -> Result<Option<String>, String> {
            if self.locked {
                Err(LOCKED.into())
            } else {
                Ok(self.value.borrow().clone())
            }
        }
        fn write(&self, value: &str) -> Result<(), String> {
            if !self.ignore_writes {
                self.value.replace(Some(value.into()));
            }
            Ok(())
        }
        fn remove(&self) -> Result<(), String> {
            if !self.ignore_writes {
                self.value.take();
            }
            Ok(())
        }
    }

    #[test]
    fn verified_save_blank_preserves_and_explicit_remove() {
        let entry = Memory::default();
        replace(&entry, "synthetic").unwrap();
        replace(&entry, "  ").unwrap();
        assert_eq!(entry.read().unwrap().as_deref(), Some("synthetic"));
        erase(&entry).unwrap();
        assert_eq!(entry.read().unwrap(), None);
        erase(&entry).unwrap();
    }

    #[test]
    fn individual_provider_removal_never_erases_other_destinations_or_sessions() {
        let ai = provider_slot("84", "ai", "https://sample.invalid/v1").unwrap();
        let other = provider_slot("84", "ai", "https://sample.invalid/v2").unwrap();
        let map = provider_slot("84", "nextgis", "https://api.nextgis.com").unwrap();
        let mut slots = std::collections::BTreeMap::new();
        for id in [&ai[..], &other, &map, "komoot/84", "komoot/85"] {
            let entry = Memory::default();
            replace(&entry, "synthetic").unwrap();
            assert!(slots.insert(id, entry).is_none());
        }
        replace(&slots[&ai[..]], "").unwrap();
        assert_eq!(slots[&ai[..]].read().unwrap().as_deref(), Some("synthetic"));
        erase(&slots[&ai[..]]).unwrap();
        assert!(slots[&ai[..]].read().unwrap().is_none());
        assert!(slots[&map[..]].read().unwrap().is_some());
        erase(&slots[&map[..]]).unwrap();
        assert!(slots[&map[..]].read().unwrap().is_none());
        erase(&slots["komoot/84"]).unwrap();
        assert!(slots["komoot/85"].read().unwrap().is_some());
        assert!(slots[&other[..]].read().unwrap().is_some());
    }

    #[test]
    fn locked_vault_and_silent_failures_never_look_connected_or_removed() {
        let mut entry = Memory {
            locked: true,
            ..Memory::default()
        };
        assert_eq!(replace(&entry, "private-key").unwrap_err(), LOCKED);
        assert!(entry.value.borrow().is_none());
        entry.locked = false;
        replace(&entry, "old-secret").unwrap();
        entry.ignore_writes = true;
        assert_eq!(replace(&entry, "private-key").unwrap_err(), UNVERIFIED);
        assert_eq!(erase(&entry).unwrap_err(), UNVERIFIED);
    }

    #[test]
    fn background_lookup_accepts_only_current_and_legacy_desktop_items() {
        assert!(desktop_item(Some("default"), Some("rust-keyring")));
        assert!(desktop_item(None, None));
        assert!(!desktop_item(Some("other"), Some("rust-keyring")));
        assert!(!desktop_item(Some("default"), Some("other")));
        assert!(!desktop_item(Some("default"), None));
        assert!(!desktop_item(None, Some("rust-keyring")));
    }

    #[test]
    fn keyring_errors_and_corrupt_entries_are_redacted_and_fail_closed() {
        use keyring_core::{CredentialStore, mock};
        use std::sync::Arc;
        // Keep the mock local. Never install it as the process-wide store.
        let store: Arc<CredentialStore> = mock::Store::new().unwrap();
        let entry = Entry {
            inner: keyring_core::Entry::new_in_store(&store, SERVICE, "test").unwrap(),
        };
        let mock = entry.inner.as_any().downcast_ref::<mock::Cred>().unwrap();
        let locked = || Error::NoStorageAccess("synthetic credential at private endpoint".into());
        assert!(entry.read().unwrap().is_none());
        replace(&entry, "synthetic").unwrap();
        mock.set_error(locked());
        assert_eq!(replace(&entry, "new key").unwrap_err(), LOCKED);
        mock.set_error(locked());
        assert_eq!(erase(&entry).unwrap_err(), LOCKED);
        mock.set_error(locked());
        assert_eq!(entry.write("new key").unwrap_err(), LOCKED);
        assert_eq!(entry.read().unwrap().as_deref(), Some("synthetic"));
        entry.set_secret(&[0xff, 0x00]).unwrap();
        assert_eq!(entry.read().unwrap_err(), LOCKED);
        for malformed in ["  ", "key\r\nheader"] {
            entry.set_password(malformed).unwrap();
            assert_eq!(entry.read().unwrap_err(), UNVERIFIED);
        }
        erase(&entry).unwrap();
        assert!(entry.read().unwrap().is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn one_time_access_is_not_reported_as_ready_for_update() {
        struct Once(std::cell::Cell<bool>);
        impl Credential for Once {
            fn read(&self) -> Result<Option<String>, String> {
                if self.0.replace(false) {
                    Ok(Some("fixture".into()))
                } else {
                    Err(LOCKED.into())
                }
            }
            fn write(&self, _: &str) -> Result<(), String> {
                panic!("read only")
            }
            fn remove(&self) -> Result<(), String> {
                panic!("read only")
            }
        }
        let entry = Once(std::cell::Cell::new(true));
        assert!(
            check_access(&entry)
                .unwrap_err()
                .contains("without a prompt")
        );
        assert_eq!(check_access(&entry).unwrap_err(), LOCKED);
    }

    #[test]
    fn key_slots_bind_account_service_port_and_path() {
        let url = "https://provider.test/v1";
        let slot = provider_slot("4", "ai", url).unwrap();
        for (account, provider, endpoint) in [
            ("5", "ai", url),
            ("4", "nextgis", url),
            ("4", "ai", "https://provider.test:8443/v1"),
            ("4", "ai", "https://provider.test/v2"),
            ("4", "ai", "https://provider.invalid/v1"),
        ] {
            assert_ne!(slot, provider_slot(account, provider, endpoint).unwrap());
        }
        assert!(!slot.contains("provider.test"));
        for url in [
            "http://provider.test/v1",
            "https://user@provider.test/v1",
            "https://provider.test/v1?token=secret",
            "https://provider.test/#foo",
            "https://provider.test/v1\0",
        ] {
            assert_eq!(provider_slot("4", "ai", url).unwrap_err(), INVALID);
        }
        assert!(provider_slot("../", "ai", url).is_err());
        assert!(provider_slot("4", "komoot", url).is_err());
    }
}
