// Fonctions natives Tauri, avec un repli navigateur pour la prévisualisation.
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { isTauri } from "./api";

export async function openExternal(url: string): Promise<void> {
  if (!/^https:\/\//i.test(url)) return; // jamais autre chose qu'un lien https
  if (isTauri) await openUrl(url);
  else window.open(url, "_blank", "noopener");
}

export async function pickFolder(current: string): Promise<string | null> {
  if (!isTauri) return window.prompt("Dossier VST3", current);
  const picked = await open({ directory: true, multiple: false, defaultPath: current, title: "Choisir le dossier VST3" });
  return typeof picked === "string" ? picked : null;
}

export async function appVersion(): Promise<string> {
  return isTauri ? getVersion() : "0.1.0";
}

export async function windowAction(action: "minimize" | "maximize" | "close"): Promise<void> {
  if (!isTauri) return;
  const w = getCurrentWindow();
  if (action === "minimize") await w.minimize();
  else if (action === "maximize") await w.toggleMaximize();
  else await w.close();
}
