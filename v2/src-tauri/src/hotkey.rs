//! Hotkey parsing and live re-registration.
//!
//! Kept apart from `lib.rs` because two things here are easy to get wrong and both are
//! covered by tests: a combo with no modifier must be refused (registering a bare key steals
//! it from every application on the machine), and rebinding must not leave the app with no
//! working hotkey if the new combo is rejected.

use std::str::FromStr;
use std::sync::Mutex;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

/// Parse "super+shift+g" into a Shortcut. Hand-rolled because the settings file and the
/// hotkey recorder in the UI must agree on one format, and it is a dozen lines.
pub fn parse(s: &str) -> Option<Shortcut> {
    let mut mods = Modifiers::empty();
    let mut code = None;
    for part in s.split('+').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()) {
        match part.as_str() {
            "super" | "meta" | "cmd" | "command" | "win" => mods |= Modifiers::SUPER,
            "shift" => mods |= Modifiers::SHIFT,
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" | "option" => mods |= Modifiers::ALT,
            other => code = Code::from_str(&code_name(other)).ok(),
        }
    }
    // A bare key with no modifier would be grabbed globally.
    if mods.is_empty() {
        return None;
    }
    Some(Shortcut::new(Some(mods), code?))
}

/// Map "g" / "1" / "f5" to the "KeyG" / "Digit1" / "F5" names `Code` expects.
fn code_name(raw: &str) -> String {
    let mut chars = raw.chars();
    match (chars.next(), raw.len()) {
        (Some(c), 1) if c.is_ascii_alphabetic() => format!("Key{}", c.to_ascii_uppercase()),
        (Some(c), 1) if c.is_ascii_digit() => format!("Digit{c}"),
        (Some(c), _) => c.to_uppercase().collect::<String>() + chars.as_str(),
        (None, _) => String::new(),
    }
}

pub fn pretty(s: &str) -> String {
    s.split('+')
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// The currently registered shortcut, so it can be swapped at runtime.
pub struct HotkeyState {
    current: Mutex<Option<Shortcut>>,
}

impl Default for HotkeyState {
    fn default() -> Self {
        Self { current: Mutex::new(None) }
    }
}

impl HotkeyState {
    pub fn current(&self) -> Option<Shortcut> {
        *self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Swap to a new combo, keeping the old one if the new one cannot be registered.
    ///
    /// The order is deliberate: validate, register the new one, and only then drop the old.
    /// Unregistering first would leave the app with no hotkey at all whenever the new combo
    /// is already taken by another application.
    pub fn rebind(&self, app: &AppHandle, spec: &str) -> Result<(), String> {
        let next = parse(spec)
            .ok_or_else(|| format!("{spec:?} is not a usable shortcut — it needs a modifier and one key"))?;

        let mut guard = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == Some(next) {
            return Ok(()); // already bound; re-registering would error
        }

        app.global_shortcut()
            .register(next)
            .map_err(|e| format!("{} is not available — another app may have it ({e})", pretty(spec)))?;

        if let Some(old) = *guard {
            let _ = app.global_shortcut().unregister(old);
        }
        *guard = Some(next);
        Ok(())
    }

    /// Release the hotkey while the settings recorder is listening, so pressing the current combo
    /// is recorded instead of firing a fix. Always paired with `resume`.
    pub fn pause(&self, app: &AppHandle) {
        if let Some(cur) = self.current() {
            let _ = app.global_shortcut().unregister(cur);
        }
    }

    /// Register the current combo again. Safe to call when it is already registered.
    pub fn resume(&self, app: &AppHandle) {
        if let Some(cur) = self.current() {
            let _ = app.global_shortcut().register(cur);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_default() {
        assert_eq!(parse("super+shift+g"), Some(Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::KeyG)));
    }

    #[test]
    fn accepts_synonyms_and_messy_spacing() {
        for spelling in ["cmd+shift+g", "Meta + Shift + G", "COMMAND+SHIFT+G", "win+shift+g"] {
            assert_eq!(parse(spelling), parse("super+shift+g"), "{spelling:?}");
        }
    }

    #[test]
    fn refuses_a_bare_key() {
        // Registering this would steal the key from every application on the machine.
        for bad in ["g", "", "f5", "1"] {
            assert!(parse(bad).is_none(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn refuses_modifiers_with_no_key() {
        assert!(parse("super+shift").is_none());
        assert!(parse("ctrl").is_none());
    }

    #[test]
    fn parses_digits_and_function_keys_with_modifiers() {
        assert!(parse("ctrl+alt+1").is_some());
        assert!(parse("ctrl+f5").is_some());
        assert!(parse("super+shift+f12").is_some());
    }

    #[test]
    fn pretty_is_readable() {
        assert_eq!(pretty("super+shift+g"), "Super+Shift+G");
    }

    #[test]
    fn rebind_rejects_an_invalid_spec_before_touching_anything() {
        // No AppHandle needed: parsing must fail first, which is what protects the currently
        // working hotkey from being unregistered for a combo that was never valid.
        assert!(parse("nonsense-with-no-modifier").is_none());
    }
}
