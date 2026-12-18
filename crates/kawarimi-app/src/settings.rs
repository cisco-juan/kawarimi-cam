//! Persisted app preferences: substitution object, UI language, mirror, hand skeleton and
//! seal sensitivity. Stored as JSON in the user's config directory
//! (`$XDG_CONFIG_HOME/kawarimi-cam/settings.json` or `~/.config/kawarimi-cam/settings.json`).
//!
//! Loading is forgiving: a missing, unreadable or corrupt file (or unknown field values) falls
//! back to defaults instead of crashing the app.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kawarimi_core::engine::Sensitivity;
use kawarimi_core::sprites::SubstitutionKind;
use serde::{Deserialize, Serialize};

pub const APP_DIR: &str = "kawarimi-cam";
pub const FILE_NAME: &str = "settings.json";

/// Interface language preference. Spanish is the default; UI strings live in `crate::i18n`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Es,
    En,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Es, Language::En];

    pub fn label(self) -> &'static str {
        match self {
            Language::Es => "Español",
            Language::En => "English",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::Es => "es",
            Language::En => "en",
        }
    }

    pub fn from_code(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Language::En,
            "es" | "español" | "espanol" | "spanish" => Language::Es,
            _ => Language::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub substitution_kind: SubstitutionKind,
    pub language: Language,
    pub mirror: bool,
    pub show_skeleton: bool,
    pub sensitivity: Sensitivity,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            substitution_kind: SubstitutionKind::Log,
            language: Language::Es,
            mirror: true,
            show_skeleton: true,
            sensitivity: Sensitivity::Normal,
        }
    }
}

pub fn kind_slug(kind: SubstitutionKind) -> &'static str {
    match kind {
        SubstitutionKind::Log => "log",
        SubstitutionKind::Barrel => "barrel",
        SubstitutionKind::Crate => "crate",
        SubstitutionKind::Rock => "rock",
        SubstitutionKind::TrainingDummy => "training_dummy",
    }
}

pub fn kind_from_slug(raw: &str) -> SubstitutionKind {
    match raw.trim().to_ascii_lowercase().as_str() {
        "barrel" | "1" => SubstitutionKind::Barrel,
        "crate" | "2" => SubstitutionKind::Crate,
        "rock" | "3" => SubstitutionKind::Rock,
        "training_dummy" | "training dummy" | "training-dummy" | "dummy" | "4" => SubstitutionKind::TrainingDummy,
        _ => SubstitutionKind::Log,
    }
}

pub fn sensitivity_slug(sensitivity: Sensitivity) -> &'static str {
    match sensitivity {
        Sensitivity::Easy => "easy",
        Sensitivity::Normal => "normal",
        Sensitivity::Strict => "strict",
    }
}

pub fn sensitivity_from_slug(raw: &str) -> Sensitivity {
    let s = raw.trim().to_ascii_lowercase();
    match s.as_str() {
        "easy" | "0" => Sensitivity::Easy,
        "strict" | "2" => Sensitivity::Strict,
        "normal" | "1" | "" => Sensitivity::Normal,
        other => match other.parse::<u8>() {
            Ok(v) => Sensitivity::from_u8(v),
            Err(_) => Sensitivity::Normal,
        },
    }
}

/// On-disk JSON shape. Kept as strings/booleans so unknown values degrade to defaults instead
/// of rejecting the whole file.
#[derive(Serialize, Deserialize)]
struct SettingsFile {
    #[serde(default = "default_kind")]
    substitution_kind: String,
    #[serde(default = "default_language")]
    language: String,
    #[serde(default = "default_true")]
    mirror: bool,
    #[serde(default = "default_true")]
    show_skeleton: bool,
    #[serde(default = "default_sensitivity")]
    sensitivity: String,
}

fn default_kind() -> String {
    kind_slug(SubstitutionKind::Log).to_string()
}

fn default_language() -> String {
    Language::default().code().to_string()
}

fn default_sensitivity() -> String {
    sensitivity_slug(Sensitivity::Normal).to_string()
}

fn default_true() -> bool {
    true
}

impl Settings {
    /// `$XDG_CONFIG_HOME/kawarimi-cam`, falling back to `$HOME/.config/kawarimi-cam`.
    pub fn config_dir() -> PathBuf {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            let xdg = PathBuf::from(xdg);
            if !xdg.as_os_str().is_empty() {
                return xdg.join(APP_DIR);
            }
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        home.join(".config").join(APP_DIR)
    }

    /// Full path of the settings JSON file.
    pub fn path() -> PathBuf {
        Self::config_dir().join(FILE_NAME)
    }

    /// Load preferences from the default location; missing/corrupt files yield defaults.
    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<SettingsFile>(&text) {
            Ok(file) => Self::from_file(file),
            Err(_) => Self::default(),
        }
    }

    /// Persist to the default location, creating the config directory if needed.
    pub fn save(&self) -> io::Result<()> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut json = self.to_json();
        json.push('\n');
        fs::write(path, json)
    }

    pub fn to_json(&self) -> String {
        let file = SettingsFile {
            substitution_kind: kind_slug(self.substitution_kind).to_string(),
            language: self.language.code().to_string(),
            mirror: self.mirror,
            show_skeleton: self.show_skeleton,
            sensitivity: sensitivity_slug(self.sensitivity).to_string(),
        };
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    fn from_file(file: SettingsFile) -> Self {
        Self {
            substitution_kind: kind_from_slug(&file.substitution_kind),
            language: Language::from_code(&file.language),
            mirror: file.mirror,
            show_skeleton: file.show_skeleton,
            sensitivity: sensitivity_from_slug(&file.sensitivity),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT_ID: AtomicU32 = AtomicU32::new(0);

    fn temp_path(tag: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("kawarimi-cam-settings-{}-{}-{}", std::process::id(), tag, id))
            .join(FILE_NAME)
    }

    fn cleanup(path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn defaults_are_expected() {
        let s = Settings::default();
        assert_eq!(s.substitution_kind, SubstitutionKind::Log);
        assert_eq!(s.language, Language::Es);
        assert!(s.mirror);
        assert!(s.show_skeleton);
        assert_eq!(s.sensitivity, Sensitivity::Normal);
    }

    #[test]
    fn save_load_roundtrip() {
        let path = temp_path("roundtrip");
        cleanup(&path);
        let saved = Settings {
            substitution_kind: SubstitutionKind::TrainingDummy,
            language: Language::En,
            mirror: false,
            show_skeleton: false,
            sensitivity: Sensitivity::Strict,
        };
        saved.save_to(&path).expect("save settings");
        assert!(path.exists(), "settings file should be created");
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded, saved);

        // JSON shape stays stable and human-readable.
        let json = saved.to_json();
        for needle in [
            "\"substitution_kind\": \"training_dummy\"",
            "\"language\": \"en\"",
            "\"mirror\": false",
            "\"show_skeleton\": false",
            "\"sensitivity\": \"strict\"",
        ] {
            assert!(json.contains(needle), "missing {needle} in {json}");
        }
        cleanup(&path);
    }

    #[test]
    fn missing_file_falls_back_to_defaults() {
        let path = temp_path("missing");
        cleanup(&path);
        assert_eq!(Settings::load_from(&path), Settings::default());
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let path = temp_path("corrupt");
        cleanup(&path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for garbage in ["{not json", "", "[1,2,3]", "\"just a string\"此事"] {
            fs::write(&path, garbage).unwrap();
            assert_eq!(Settings::load_from(&path), Settings::default(), "input: {garbage:?}");
        }
        cleanup(&path);
    }

    #[test]
    fn partial_and_unknown_fields_degrade_gracefully() {
        let path = temp_path("partial");
        cleanup(&path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"mirror": false, "substitution_kind": "dragon", "sensitivity": "nope", "language": "fr"}"#,
        )
        .unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.substitution_kind, SubstitutionKind::Log);
        assert_eq!(loaded.language, Language::Es);
        assert!(!loaded.mirror);
        assert!(loaded.show_skeleton);
        assert_eq!(loaded.sensitivity, Sensitivity::Normal);

        fs::write(&path, r#"{"substitution_kind": "rock", "sensitivity": "easy"}"#).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.substitution_kind, SubstitutionKind::Rock);
        assert_eq!(loaded.sensitivity, Sensitivity::Easy);
        assert!(loaded.mirror);
        cleanup(&path);
    }

    #[test]
    fn slug_helpers_cover_all_values() {
        for kind in SubstitutionKind::ALL {
            assert_eq!(kind_from_slug(kind_slug(kind)), kind);
            assert_eq!(kind.index(), kind_from_slug(kind_slug(kind)).index());
        }
        for sensitivity in [Sensitivity::Easy, Sensitivity::Normal, Sensitivity::Strict] {
            assert_eq!(sensitivity_from_slug(sensitivity_slug(sensitivity)), sensitivity);
        }
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), language);
        }
    }
}
