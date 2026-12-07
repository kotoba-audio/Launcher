//! Registre local `installed.json` : ce que le launcher a installé, et où.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::Result;
use crate::store;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPlugin {
    /// Tag GitHub tel que publié (`v1.0.0`).
    pub tag: String,
    /// Version normalisée (`1.0.0`).
    pub version: String,
    /// Dossier VST3 utilisé lors de l'installation.
    pub install_dir: PathBuf,
    /// Noms des bundles copiés (`Koe.vst3`…), relatifs à `install_dir`.
    pub bundles: Vec<String>,
    pub asset_name: String,
    /// Horodatage Unix (secondes).
    pub installed_at: u64,
}

impl InstalledPlugin {
    /// Vrai si tous les bundles enregistrés existent encore sur le disque.
    pub fn is_present(&self) -> bool {
        !self.bundles.is_empty() && self.bundles.iter().all(|b| self.install_dir.join(b).exists())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Registry {
    #[serde(default)]
    pub plugins: BTreeMap<String, InstalledPlugin>,
}

fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(store::data_dir(app)?.join("installed.json"))
}

pub fn load(app: &AppHandle) -> Result<Registry> {
    store::read_json(&path(app)?)
}

pub fn save(app: &AppHandle, registry: &Registry) -> Result<()> {
    store::write_json_atomic(&path(app)?, registry)
}
