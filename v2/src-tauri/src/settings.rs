//! Settings: what the user can change, and where it lives.
//!
//! API keys are NOT here. They go in the OS keychain (phase 2) — this file is plain JSON on
//! disk and a key in it would be a credential in cleartext.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::provider::ProviderKind;

/// One writer at a time: the hotkey thread (`mark_onboarded`) and the window (`save_settings`)
/// both read-modify-write the file.
static SETTINGS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A stuck key must not fan out into dozens of paid model calls.
pub const MAX_CONCURRENT: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    #[default]
    Keep,
    Casual,
    Formal,
    Friendly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Length {
    #[default]
    Keep,
    Concise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Spelling {
    #[default]
    Auto,
    Us,
    Uk,
}

/// Writing-style presets. The sentences they expand to live here, next to the prompt, so the
/// wording is versioned in one place and a change needs no settings migration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub tone: Tone,
    pub length: Length,
    pub spelling: Spelling,
}

/// A one-time message for the user after an upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The user's provider was removed and no API key is saved yet.
    ServiceRemovedNeedsKey,
    /// The user's provider was removed; a saved key for this one was picked up.
    ServiceRemovedUsingKey(ProviderKind),
}

impl Notice {
    pub fn text(self) -> String {
        match self {
            Self::ServiceRemovedNeedsKey => {
                "Sparkpen's own service and sign-in were removed. Add your own API key to keep fixing text.".into()
            }
            Self::ServiceRemovedUsingKey(k) => format!(
                "Sparkpen's own service and sign-in were removed. Sparkpen now uses your saved {} key.",
                k.display()
            ),
        }
    }
}

/// What `migrate_removed_service` did to an old settings file.
#[derive(Debug, PartialEq, Eq)]
pub struct Migrated {
    /// Set only if the user was using a removed provider.
    pub notice: Option<Notice>,
}

/// Longest custom note accepted, in characters.
pub const MAX_EXTRA_CHARS: usize = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider: ProviderKind,
    /// Model for OpenAI.
    pub openai_model: String,
    /// Model for Google Gemini.
    pub gemini_model: String,
    /// Model for OpenRouter, which needs a fully qualified id.
    pub openrouter_model: String,
    /// Model for the direct Anthropic API.
    pub anthropic_model: String,
    pub hotkey: String,
    pub pill_style: String,
    pub timeout_secs: u64,
    pub max_chars: usize,
    /// Extra instruction appended to the built-in prompt. Empty by default.
    pub prompt_extra: String,
    pub style: Style,
    /// Set after the first successful fix. Until then the settings window opens at launch so a
    /// new user lands on the welcome flow instead of a silent tray icon.
    pub onboarded: bool,
    /// Where the welcome flow stopped, so a quit or a restart resumes there. One of
    /// `ONBOARDING_STEPS`; empty before it starts.
    pub onboarding_step: String,
    /// The welcome flow was finished or skipped. Independent of `onboarded`, which only
    /// means a real fix has worked.
    pub onboarding_done: bool,
}

/// The steps of the welcome flow, in order. The frontend owns the screens; Rust only
/// validates what it stores.
pub const ONBOARDING_STEPS: [&str; 6] = ["welcome", "provider", "permission", "hotkey", "try", "finish"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: ProviderKind::default(),
            openai_model: "gpt-4.1-mini".into(),
            gemini_model: "gemini-3.5-flash-lite".into(),
            openrouter_model: "anthropic/claude-haiku-4.5".into(),
            anthropic_model: "claude-haiku-4-5-20251001".into(),
            // Three modifiers on purpose: Cmd+Shift+G is Finder's "Go to Folder" and find-previous
            // in browsers, and Super+G belongs to the v1 bash version (X11 grabs are exclusive).
            hotkey: "ctrl+alt+shift+g".into(),
            pill_style: "sparkle".into(),
            timeout_secs: 30,
            max_chars: 5000,
            prompt_extra: String::new(),
            style: Style::default(),
            onboarded: false,
            onboarding_step: String::new(),
            onboarding_done: false,
        }
    }
}

impl Settings {
    pub fn model_for_provider(&self) -> &str {
        self.model_for(self.provider)
    }

    pub fn model_for(&self, kind: ProviderKind) -> &str {
        match kind {
            ProviderKind::OpenAi => &self.openai_model,
            ProviderKind::Gemini => &self.gemini_model,
            ProviderKind::OpenRouter => &self.openrouter_model,
            ProviderKind::Anthropic => &self.anthropic_model,
        }
    }

    /// The exact instruction text appended to the built-in prompt. Empty = default behaviour.
    pub fn style_instruction(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        match self.style.tone {
            Tone::Keep => {}
            Tone::Casual => parts.push("Make the tone a little more casual and relaxed."),
            Tone::Formal => parts.push("Make the tone more formal and professional."),
            Tone::Friendly => parts.push("Make the tone warmer and friendlier."),
        }
        if self.style.length == Length::Concise {
            parts.push("Tighten wordy phrasing; remove filler without losing meaning.");
        }
        match self.style.spelling {
            Spelling::Auto => {}
            Spelling::Us => parts.push("Use American English spelling."),
            Spelling::Uk => parts.push("Use British English spelling."),
        }
        let mut out = parts.join(" ");
        let extra = self.prompt_extra.trim();
        if !extra.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(extra);
        }
        out
    }

    pub fn path() -> PathBuf {
        // Unix keeps XDG/HOME so existing installs find their file; Windows has neither, so
        // use %APPDATA%.
        let base = std::env::var("XDG_CONFIG_HOME")
            // Only on Windows: a stray APPDATA (Wine tooling) must not move a Linux user's settings.
            .or_else(|e| if cfg!(windows) { std::env::var("APPDATA") } else { Err(e) })
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config"));
        let dir = base.join("sparkpen");
        // The app was called fixgrammar before; carry the old folder over once.
        let old = base.join("fixgrammar");
        if !dir.exists() && old.exists() {
            if let Err(e) = std::fs::rename(&old, &dir) {
                flog!("could not move settings from {} to {}: {e}", old.display(), dir.display());
            }
        }
        dir.join("settings.json")
    }

    /// Load, falling back to defaults on anything unreadable.
    ///
    /// A corrupt settings file must never stop the app from working — the whole tool is one
    /// keypress, and refusing to start because a JSON brace is missing would be absurd.
    pub fn load() -> Self {
        match std::fs::read_to_string(Self::path()) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                flog!("settings unreadable ({e}); using defaults");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// One-time upgrade of a file written while the Sparkpen service existed (also covers the
    /// older `claude-cli`). Such a file names a removed provider or still has the crash-upload
    /// consent field; saving drops both, so this runs once. A user on a removed provider gets
    /// the first provider with a saved key, or is sent back to the welcome flow to add one.
    ///
    /// `has_key` answers `None` if the keychain cannot be read. Then nothing is written, the
    /// user still gets the notice, and the upgrade is tried again at the next launch.
    pub fn migrate_removed_service(has_key: &dyn Fn(ProviderKind) -> Option<bool>) -> Option<Migrated> {
        let raw = std::fs::read_to_string(Self::path()).ok()?;
        let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let removed = matches!(v.get("provider").and_then(|p| p.as_str()), Some("hosted" | "claude-cli"));
        if !removed && v.get("crash_reports").is_none() {
            return None;
        }
        // Ask the keychain before taking the lock: it can wait on a prompt.
        let mut saved_key = None;
        if removed {
            for k in ProviderKind::OWN_KEY {
                match has_key(k) {
                    Some(true) => {
                        saved_key = Some(k);
                        break;
                    }
                    Some(false) => {}
                    // Stop at once, so a denied prompt is not followed by three more.
                    None => return Some(Migrated { notice: Some(Notice::ServiceRemovedNeedsKey) }),
                }
            }
        }
        let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = Self::load().sanitized();
        let notice = removed.then(|| match saved_key {
            Some(k) => {
                s.provider = k;
                Notice::ServiceRemovedUsingKey(k)
            }
            None => {
                s.onboarding_done = false;
                s.onboarding_step = "provider".into();
                Notice::ServiceRemovedNeedsKey
            }
        });
        s.write_atomic().ok()?;
        Some(Migrated { notice })
    }

    /// Record that a fix has worked once, so the window stops opening itself at launch. Reads the
    /// current file first so no other setting is overwritten.
    pub fn mark_onboarded() {
        let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = Self::load().sanitized();
        if !s.onboarded {
            s.onboarded = true;
            let _ = s.write_atomic();
        }
    }

    /// Remember where the welcome flow is. An unknown step is stored as empty rather than
    /// refused: a hand-edited file must not trap the flow.
    pub fn set_onboarding(step: &str, done: bool) -> Result<(), String> {
        let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = Self::load().sanitized();
        s.onboarding_step = step.to_string();
        s.onboarding_done = done;
        s.sanitized().write_atomic()
    }

    /// Write the file atomically (temp file, then rename), so a reader never sees a half-written
    /// file and falls back to defaults.
    fn write_atomic(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &p).map_err(|e| format!("could not write {}: {e}", p.display()))
    }

    /// Save what the settings window sent, keeping `onboarded` true if a fix already set it (the
    /// window holds the value it loaded, which may be stale). The onboarding fields are never
    /// edited through this path, so the file's values win. One lock around read-modify-write.
    pub fn save_from_ui(mut self) -> Result<Self, String> {
        let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let disk = Self::load();
        self.onboarded = self.onboarded || disk.onboarded;
        self.onboarding_step = disk.onboarding_step;
        self.onboarding_done = disk.onboarding_done;
        self.write_atomic()?;
        Ok(self)
    }

    /// Clamp anything a hand-edited file could set to a harmful value.
    pub fn sanitized(mut self) -> Self {
        self.timeout_secs = self.timeout_secs.clamp(5, 120);
        self.max_chars = self.max_chars.clamp(100, 20_000);
        // Strip control characters (keep spaces), trim, and cap on a char boundary.
        self.prompt_extra = self
            .prompt_extra
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect::<String>()
            .trim()
            .chars()
            .take(MAX_EXTRA_CHARS)
            .collect();
        let d = Self::default();
        for (field, default) in [
            (&mut self.anthropic_model, d.anthropic_model),
            (&mut self.openai_model, d.openai_model),
            (&mut self.gemini_model, d.gemini_model),
            (&mut self.openrouter_model, d.openrouter_model),
        ] {
            if field.trim().is_empty() {
                *field = default;
            }
        }
        if self.hotkey.trim().is_empty() {
            self.hotkey = Self::default().hotkey;
        }
        if !ONBOARDING_STEPS.contains(&self.onboarding_step.as_str()) {
            self.onboarding_step = String::new();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn defaults_use_your_own_anthropic_key() {
        assert_eq!(Settings::default().provider, ProviderKind::Anthropic);
    }

    #[test]
    fn default_hotkey_does_not_collide_with_v1() {
        // v1's GNOME binding owns Super+G and X11 grabs are exclusive.
        assert_ne!(Settings::default().hotkey, "super+g");
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        // serde(default) means an old settings file from a previous version still loads.
        let s: Settings = serde_json::from_str(r#"{"anthropic_model":"sonnet"}"#).unwrap();
        assert_eq!(s.anthropic_model, "sonnet");
        assert_eq!(s.timeout_secs, Settings::default().timeout_secs);
        assert_eq!(s.provider, ProviderKind::default());
    }

    #[test]
    fn round_trips_through_json() {
        let a = Settings {
            provider: ProviderKind::OpenRouter,
            prompt_extra: "Prefer British spelling.".into(),
            ..Settings::default()
        };
        let b: Settings = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(b.provider, ProviderKind::OpenRouter);
        assert_eq!(b.prompt_extra, "Prefer British spelling.");
    }

    #[test]
    fn sanitize_clamps_hostile_values() {
        let s = Settings {
            timeout_secs: 0,
            max_chars: 0,
            anthropic_model: "  ".into(),
            hotkey: String::new(),
            ..Settings::default()
        };
        let s = s.sanitized();
        assert!(s.timeout_secs >= 5, "a zero timeout would fail instantly every time");
        assert!(s.max_chars >= 100);
        assert!(!s.anthropic_model.trim().is_empty());
        assert!(!s.hotkey.trim().is_empty());

        let big = Settings { timeout_secs: 9999, max_chars: 10_000_000, ..Settings::default() };
        let big = big.sanitized();
        assert!(big.timeout_secs <= 120, "an unbounded timeout hangs the pill forever");
        assert!(big.max_chars <= 20_000);
    }

    #[test]
    fn model_follows_the_selected_provider() {
        let mut s = Settings::default();
        assert_eq!(s.model_for_provider(), s.anthropic_model);
        s.provider = ProviderKind::OpenAi;
        assert_eq!(s.model_for_provider(), s.openai_model);
        s.provider = ProviderKind::Gemini;
        assert_eq!(s.model_for_provider(), s.gemini_model);
        s.provider = ProviderKind::OpenRouter;
        assert_eq!(s.model_for_provider(), s.openrouter_model);
        s.provider = ProviderKind::Anthropic;
        assert_eq!(s.model_for_provider(), s.anthropic_model);
    }

    #[test]
    fn settings_never_hold_an_api_key_field() {
        // Keys belong in the OS keychain. If someone adds a key field here, this fails.
        let json = serde_json::to_string(&Settings::default()).unwrap().to_lowercase();
        for banned in ["api_key", "apikey", "secret", "token"] {
            assert!(!json.contains(banned), "settings must not contain '{banned}'");
        }
    }

    #[test]
    fn default_style_sends_nothing() {
        assert_eq!(Settings::default().style_instruction(), "");
    }

    #[test]
    fn style_sentences_are_joined_in_order_with_the_note_last() {
        let s = Settings {
            style: Style { tone: Tone::Formal, length: Length::Concise, spelling: Spelling::Uk },
            prompt_extra: "Never change code identifiers.".into(),
            ..Settings::default()
        };
        assert_eq!(
            s.style_instruction(),
            "Make the tone more formal and professional. Tighten wordy phrasing; remove filler without losing meaning. Use British English spelling. Never change code identifiers."
        );
    }

    #[test]
    fn old_settings_files_load_with_default_style() {
        let s: Settings = serde_json::from_str(r#"{"prompt_extra":"x"}"#).unwrap();
        assert_eq!(s.style.tone, Tone::Keep);
        assert_eq!(s.style_instruction(), "x");
    }

    #[test]
    fn unknown_style_values_fall_back_rather_than_break() {
        // A hand-edited bad value must not stop the app loading; the whole file falls back.
        assert!(serde_json::from_str::<Settings>(r#"{"style":{"tone":"pirate"}}"#).is_err());
    }

    #[test]
    fn extra_is_trimmed_stripped_and_capped_on_a_char_boundary() {
        let s = Settings { prompt_extra: format!("  a\u{0007}b {}", "é".repeat(400)), ..Settings::default() };
        let s = s.sanitized();
        assert_eq!(s.prompt_extra.chars().count(), MAX_EXTRA_CHARS);
        assert!(s.prompt_extra.starts_with("a b "));
    }

    #[test]
    fn files_naming_a_removed_provider_still_load() {
        // The removed names and fields must not make the file unreadable, or every setting
        // would silently reset to defaults.
        for old in ["hosted", "claude-cli"] {
            let s: Settings = serde_json::from_str(&format!(
                r#"{{"provider":"{old}","claude_model":"haiku","crash_reports":true,"install_id":"x","hotkey":"ctrl+alt+k","timeout_secs":45}}"#
            ))
            .unwrap();
            assert_eq!(s.provider, ProviderKind::Anthropic);
            assert_eq!(s.hotkey, "ctrl+alt+k");
            assert_eq!(s.timeout_secs, 45);
        }
    }

    #[test]
    fn fresh_install_has_not_onboarded() {
        let s = Settings::default();
        assert!(!s.onboarded);
        assert!(!s.onboarding_done);
        assert_eq!(s.onboarding_step, "");
    }

    #[test]
    fn unknown_onboarding_step_is_cleared_not_trusted() {
        let s = Settings { onboarding_step: "../etc".into(), ..Settings::default() };
        assert_eq!(s.sanitized().onboarding_step, "");
        let ok = Settings { onboarding_step: "hotkey".into(), ..Settings::default() };
        assert_eq!(ok.sanitized().onboarding_step, "hotkey");
    }

    #[test]
    fn default_hotkey_is_not_finders_go_to_folder() {
        let h = Settings::default().hotkey;
        assert_ne!(h, "super+shift+g");
        assert!(crate::hotkey::parse(&h).is_some(), "the default must be a usable shortcut");
    }

    #[test]
    fn onboarding_progress_survives_a_stale_window_save() {
        // The window holds the settings it loaded; saving them must not undo progress that was
        // written since. Uses a private config dir, like the migration test.
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("fg-onb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        let stale = Settings::default(); // what the window loaded: no progress yet
        Settings::set_onboarding("permission", false).unwrap();
        let saved = stale.save_from_ui().unwrap();
        assert_eq!(saved.onboarding_step, "permission");

        Settings::set_onboarding("finish", true).unwrap();
        let loaded = Settings::load();
        assert_eq!((loaded.onboarding_step.as_str(), loaded.onboarding_done), ("finish", true));
        // A real fix is a separate fact and is left alone.
        assert!(!loaded.onboarded);

        std::env::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_models_reset_to_defaults_for_every_provider() {
        let s = Settings {
            openai_model: " ".into(),
            gemini_model: String::new(),
            openrouter_model: String::new(),
            ..Settings::default()
        };
        let s = s.sanitized();
        assert_eq!(s.openai_model, "gpt-4.1-mini");
        assert!(!s.gemini_model.is_empty() && !s.openrouter_model.is_empty());
    }

    #[test]
    fn old_settings_folder_moves_once_and_a_new_one_wins() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("fg-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("fixgrammar")).unwrap();
        std::fs::write(dir.join("fixgrammar").join("settings.json"), r#"{"hotkey":"ctrl+alt+k"}"#).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        // Only the old folder exists: it is moved.
        assert_eq!(Settings::path(), dir.join("sparkpen").join("settings.json"));
        assert!(dir.join("sparkpen").join("settings.json").exists());
        assert!(!dir.join("fixgrammar").exists());

        // Both exist: the new one is left alone and the old one is not touched.
        std::fs::create_dir_all(dir.join("fixgrammar")).unwrap();
        std::fs::write(dir.join("fixgrammar").join("settings.json"), "{}").unwrap();
        Settings::path();
        assert!(std::fs::read_to_string(dir.join("sparkpen").join("settings.json")).unwrap().contains("ctrl+alt+k"));
        assert!(dir.join("fixgrammar").join("settings.json").exists());

        std::env::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Run the upgrade against `file` in a private config dir and return what it did and what
    /// is on disk afterwards. `XDG_CONFIG_HOME` is process-wide, hence ENV_LOCK.
    fn migrate(name: &str, file: &str, key: Option<ProviderKind>) -> (Option<Migrated>, serde_json::Value) {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("fg-mig-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sparkpen")).unwrap();
        std::fs::write(dir.join("sparkpen").join("settings.json"), file).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);

        let has_key = |k: ProviderKind| Some(Some(k) == key);
        let done = Settings::migrate_removed_service(&has_key);
        let saved = serde_json::from_str(&std::fs::read_to_string(Settings::path()).unwrap()).unwrap();
        assert_eq!(Settings::migrate_removed_service(&has_key), None, "it runs once");

        std::env::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&dir);
        (done, saved)
    }

    #[test]
    fn a_hosted_user_without_a_key_is_sent_to_add_one() {
        let file = r#"{"provider":"hosted","hotkey":"ctrl+alt+k","onboarding_done":true,"onboarded":true,"crash_reports":true}"#;
        let (done, saved) = migrate("nokey", file, None);
        assert_eq!(done, Some(Migrated { notice: Some(Notice::ServiceRemovedNeedsKey) }));
        assert_eq!(saved["provider"], "anthropic");
        assert_eq!(saved["hotkey"], "ctrl+alt+k"); // nothing else was reset
        assert_eq!(saved["onboarding_step"], "provider");
        assert_eq!(saved["onboarding_done"], false);
        assert!(saved.get("crash_reports").is_none());
    }

    #[test]
    fn a_hosted_user_with_a_saved_key_moves_to_it() {
        let file = r#"{"provider":"claude-cli","onboarding_done":true}"#;
        let (done, saved) = migrate("key", file, Some(ProviderKind::Gemini));
        assert_eq!(done, Some(Migrated { notice: Some(Notice::ServiceRemovedUsingKey(ProviderKind::Gemini)) }));
        assert_eq!(saved["provider"], "gemini");
        assert_eq!(saved["onboarding_done"], true);
    }

    #[test]
    fn an_own_key_user_is_upgraded_silently() {
        let file = r#"{"provider":"openai","crash_reports":false,"install_id":null}"#;
        let (done, saved) = migrate("own", file, None);
        assert_eq!(done, Some(Migrated { notice: None }));
        assert_eq!(saved["provider"], "openai");
    }

    #[test]
    fn an_unreadable_keychain_writes_nothing_and_tries_again() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("fg-mig-locked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sparkpen")).unwrap();
        std::env::set_var("XDG_CONFIG_HOME", &dir);
        let file = r#"{"provider":"hosted","onboarding_done":true}"#;
        std::fs::write(Settings::path(), file).unwrap();

        let done = Settings::migrate_removed_service(&|_| None);
        assert_eq!(done, Some(Migrated { notice: Some(Notice::ServiceRemovedNeedsKey) }));
        assert_eq!(std::fs::read_to_string(Settings::path()).unwrap(), file);

        // Unlocked at the next launch: the saved key is found.
        let done = Settings::migrate_removed_service(&|k| Some(k == ProviderKind::OpenAi));
        assert_eq!(done, Some(Migrated { notice: Some(Notice::ServiceRemovedUsingKey(ProviderKind::OpenAi)) }));

        std::env::remove_var("XDG_CONFIG_HOME");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
