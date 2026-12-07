// Pas de console en release sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Mode « assistant élevé » : le launcher se relance lui-même via UAC pour
    // écrire dans `C:\Program Files\Common Files\VST3`, exécute le job puis quitte
    // sans jamais démarrer Tauri.
    if let Some(code) = kotoba_launcher_lib::elevation::handle_cli() {
        std::process::exit(code);
    }
    kotoba_launcher_lib::run()
}
