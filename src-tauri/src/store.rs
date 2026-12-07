//! Lecture / écriture atomique des fichiers JSON de `%APPDATA%\kotoba-launcher`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::error::{Error, Result};

/// `%APPDATA%\kotoba-launcher` sous Windows (Roaming).
pub fn data_dir(app: &AppHandle) -> Result<PathBuf> {
    let base = app
        .path()
        .config_dir()
        .map_err(|e| Error::Other(format!("dossier de configuration introuvable : {e}")))?;
    Ok(base.join("kotoba-launcher"))
}

/// Lit un JSON ; renvoie la valeur par défaut si le fichier est absent.
/// Un fichier corrompu est mis de côté (`.bak`) au lieu de bloquer l'application.
pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(value) => Ok(value),
            Err(_) => {
                let _ = fs::rename(path, path.with_extension("json.bak"));
                Ok(T::default())
            }
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}

/// Écrit dans un fichier temporaire puis renomme : pas de fichier à moitié écrit.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}
