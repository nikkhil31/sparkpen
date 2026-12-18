//! API keys, in the OS keychain — never in the settings file.
//!
//! libsecret / GNOME Keyring on Linux, Keychain on macOS. `settings.json` is plain text on
//! disk and a key in it would be a credential in cleartext; a test in `settings.rs` asserts
//! the struct can never grow a key field.
//!
//! Every function degrades rather than panics: on a machine with no keyring daemon, saving and
//! reading keys fails with an error that says why.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::provider::ProviderKind;

/// Deliberately still the old name: renaming it would lose every saved API key. Never change it.
const SERVICE: &str = "fixgrammar";

fn account(kind: ProviderKind) -> &'static str {
    // Existing account strings are unchanged, so keys saved by older versions still resolve.
    match kind {
        ProviderKind::OpenRouter => "openrouter",
        ProviderKind::Anthropic => "anthropic",
        ProviderKind::OpenAi => "openai",
        ProviderKind::Gemini => "gemini",
    }
}

/// What to tell the user when the system keyring cannot store anything.
pub const NO_KEYRING_HELP: &str = "No system keyring is available. Install and unlock gnome-keyring or KWallet \
(or any Secret Service provider), then try again.";

/// Whether an error means "the keyring itself is missing or unusable", as opposed to a problem with
/// one entry. Only these errors get the install-a-keyring advice.
pub fn keyring_unavailable(e: &keyring::Error) -> bool {
    matches!(
        e,
        keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_) | keyring::Error::NoDefaultStore
    )
}

fn save_error(err: &keyring::Error) -> String {
    if keyring_unavailable(err) {
        NO_KEYRING_HELP.to_string()
    } else {
        format!("could not save the key: {err}")
    }
}

fn entry(kind: ProviderKind) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, account(kind)).map_err(|e| save_error(&e))
}

/// Whether a key exists, per provider. Filled lazily and updated on `set`, so drawing the AI
/// tab's four "Key saved" dots does not cause four Keychain reads (and four prompts on an
/// unsigned build) on every render.
/// After a failed keychain read (locked, prompt denied) do not ask again for a while: on macOS the
/// prompt takes focus, and refocusing the window refreshes status, which would prompt again.
static UNKNOWN_UNTIL: Mutex<Option<HashMap<ProviderKind, std::time::Instant>>> = Mutex::new(None);
const BACKOFF: std::time::Duration = std::time::Duration::from_secs(60);

static PRESENT: Mutex<Option<HashMap<ProviderKind, bool>>> = Mutex::new(None);

fn remember_presence(kind: ProviderKind, present: bool) {
    PRESENT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(kind, present);
}

pub fn get(kind: ProviderKind) -> Option<String> {
    match entry(kind).ok()?.get_password() {
        Ok(k) if !k.trim().is_empty() => {
            remember_presence(kind, true);
            Some(k)
        }
        // Definitely no key (or an empty one): safe to remember.
        Ok(_) | Err(keyring::Error::NoEntry) => {
            remember_presence(kind, false);
            None
        }
        // A locked keychain or a denied prompt says nothing about whether a key exists, so do not
        // cache "no key" — but back off, so we don't re-prompt on every refresh.
        Err(_) => {
            UNKNOWN_UNTIL
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(HashMap::new)
                .insert(kind, std::time::Instant::now() + BACKOFF);
            None
        }
    }
}

pub fn set(kind: ProviderKind, key: &str) -> Result<(), String> {
    let e = entry(kind)?;
    if key.trim().is_empty() {
        // Empty means "forget it" rather than "store an empty secret".
        let r = match e.delete_credential() {
            Ok(_) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(format!("could not clear the key: {err}")),
        };
        if r.is_ok() {
            remember_presence(kind, false);
        }
        return r;
    }
    e.set_password(key.trim()).map_err(|err| save_error(&err))?;
    remember_presence(kind, true);
    Ok(())
}

/// Delete the sign-in token older versions stored for the removed Sparkpen service. Best
/// effort: there is usually nothing there.
pub fn forget_old_session() {
    if let Ok(e) = keyring::Entry::new(SERVICE, "session-refresh") {
        let _ = e.delete_credential();
    }
}

fn backed_off(kind: ProviderKind) -> bool {
    UNKNOWN_UNTIL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&kind))
        .is_some_and(|t| std::time::Instant::now() < *t)
}

/// Like `has`, but `None` when the keychain could not be read (locked, prompt denied, no
/// service), so a caller about to write something permanent does not take that for "no key".
pub fn lookup(kind: ProviderKind) -> Option<bool> {
    if get(kind).is_some() {
        Some(true)
    } else if backed_off(kind) {
        None
    } else {
        Some(false)
    }
}

pub fn has(kind: ProviderKind) -> bool {
    if backed_off(kind) {
        return false;
    }
    if let Some(p) = PRESENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&kind)) {
        return *p;
    }
    get(kind).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_or_unusable_keyring_gets_the_install_advice() {
        assert!(keyring_unavailable(&keyring::Error::NoDefaultStore));
        assert!(!keyring_unavailable(&keyring::Error::NoEntry));
        assert_eq!(save_error(&keyring::Error::NoDefaultStore), NO_KEYRING_HELP);
        assert!(save_error(&keyring::Error::NoEntry).starts_with("could not save the key"));
    }

    #[test]
    fn accounts_are_distinct_per_provider() {
        // A shared account name would make one provider's key overwrite another's.
        let all = ProviderKind::OWN_KEY;
        let names: std::collections::HashSet<_> = all.iter().map(|k| account(*k)).collect();
        assert_eq!(names.len(), all.len());
    }

    #[test]
    fn existing_account_names_are_unchanged() {
        // Renaming these would orphan keys users already saved.
        assert_eq!(account(ProviderKind::OpenRouter), "openrouter");
        assert_eq!(account(ProviderKind::Anthropic), "anthropic");
    }
}
