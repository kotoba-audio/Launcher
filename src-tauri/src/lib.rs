pub mod commands;
pub mod elevation;
pub mod error;
pub mod github;
pub mod installer;
pub mod registry;
pub mod settings;
mod store;

use std::collections::HashSet;
use std::sync::Mutex;

use error::{Error, Result};
use github::GitHub;

/// État partagé entre les commandes.
pub struct AppState {
    pub github: GitHub,
    /// Plugins ayant une opération (installation / désinstallation) en cours.
    busy: Mutex<HashSet<String>>,
    /// Sérialise les lecture-modification-écriture de `installed.json`.
    pub registry_lock: tokio::sync::Mutex<()>,
}

impl AppState {
    pub fn new() -> Result<Self> {
        Ok(Self {
            github: GitHub::new()?,
            busy: Mutex::new(HashSet::new()),
            registry_lock: tokio::sync::Mutex::new(()),
        })
    }

    /// Réserve un plugin pour une opération ; libéré quand le guard est détruit.
    pub fn begin(&self, repo: &str) -> Result<BusyGuard<'_>> {
        let mut set = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        if !set.insert(repo.to_owned()) {
            return Err(Error::Busy(repo.to_owned()));
        }
        Ok(BusyGuard { set: &self.busy, key: repo.to_owned() })
    }
}

pub struct BusyGuard<'a> {
    set: &'a Mutex<HashSet<String>>,
    key: String,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.set.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.key);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new().expect("impossible d'initialiser le client HTTP");

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init());

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());

    builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::fetch_plugins,
            commands::install_or_update_plugin,
            commands::uninstall_plugin,
            commands::get_settings,
            commands::save_settings,
            commands::default_vst3_path,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Kotoba Launcher");
}
