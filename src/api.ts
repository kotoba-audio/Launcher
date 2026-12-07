import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { mockBackend } from "./mock";
import type { Backend, BackendError, InstalledPlugin, PluginInfo, Progress, Settings } from "./types";

export * from "./types";

/** Vrai dans la fenêtre Tauri, faux dans un navigateur classique. */
export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
/** Données de démonstration : hors Tauri, ou forcé avec `VITE_MOCK=1`. */
export const isMock = !isTauri || import.meta.env.VITE_MOCK === "1";

const tauriBackend: Backend = {
  fetchPlugins: () => invoke<PluginInfo[]>("fetch_plugins"),
  installOrUpdate: (repo) => invoke<InstalledPlugin>("install_or_update_plugin", { repo }),
  uninstall: (repo) => invoke<void>("uninstall_plugin", { repo }),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings) => invoke<Settings>("save_settings", { settings }),
  defaultVst3Path: () => invoke<string>("default_vst3_path"),
  onProgress: (cb) => listen<Progress>("plugin-progress", (e) => cb(e.payload)),
};

export const api: Backend = isMock ? mockBackend : tauriBackend;

export function asError(e: unknown): BackendError {
  if (typeof e === "object" && e !== null && "message" in e) {
    const err = e as Partial<BackendError>;
    return { kind: err.kind ?? "other", message: String(err.message) };
  }
  return { kind: "other", message: String(e) };
}
