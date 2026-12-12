use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{Error, Result};
use crate::store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    #[default]
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Dossier où sont copiés les bundles `.vst3`.
    pub vst3_path: PathBuf,
    pub theme: Theme,
    /// Vérifier les mises à jour du launcher au démarrage.
    pub check_launcher_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vst3_path: default_vst3_path(),
            theme: Theme::Light,
            check_launcher_updates: true,
        }
    }
}

/// Windows : `C:\Program Files\Common Files\VST3` (via `%CommonProgramFiles%` si défini).
/// macOS : `~/Library/Audio/Plug-Ins/VST3` (dossier utilisateur, sans droits admin).
pub fn default_vst3_path() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("CommonProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Common Files"))
            .join("VST3")
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Library/Audio/Plug-Ins/VST3")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // Uniquement pour le développement hors Windows/macOS.
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".vst3")
    }
}

fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(store::data_dir(app)?.join("config.json"))
}

pub fn load(app: &AppHandle) -> Result<Settings> {
    let mut settings: Settings = store::read_json(&path(app)?)?;
    if settings.vst3_path.as_os_str().is_empty() {
        settings.vst3_path = default_vst3_path();
    }
    Ok(settings)
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<()> {
    if !settings.vst3_path.is_absolute() {
        return Err(Error::Invalid(format!(
            "le dossier VST3 doit être un chemin absolu (« {} »)",
            settings.vst3_path.display()
        )));
    }
    store::write_json_atomic(&path(app)?, settings)
}
