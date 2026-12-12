// Backend simulé : prévisualisation de l'UI dans un navigateur ou avec VITE_MOCK=1.
// Couvre tous les états d'une carte (installer, mettre à jour, installé, indisponible).
import type { Backend, InstalledPlugin, PluginInfo, Progress, Settings, Stage } from "./types";

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const listeners = new Set<(p: Progress) => void>();
const DEFAULT_PATH = "C:\\Program Files\\Common Files\\VST3";

function emit(repo: string, stage: Stage, downloaded = 0, total: number | null = null) {
  const percent = total ? Math.min(100, (downloaded / total) * 100) : null;
  listeners.forEach((l) => l({ repo, stage, downloaded, total, percent }));
}

const KOE_NOTES = `## Nouveautés
- Nouveau mode **Breath** pour retravailler les respirations.
- Le de-esser réagit plus vite sur les sibilantes aiguës.
- Interface redimensionnable de 75 % à 200 %.

## Corrections
- Plus de clic à l'activation du bypass dans Ableton Live.
- Le preset par défaut se recharge correctement à l'ouverture d'un projet.

Détails complets : [comparatif v0.9.0…v1.0.0](https://github.com/kotoba-audio/Koe/releases)`;

const installed = (tag: string, bundle: string, daysAgo: number): InstalledPlugin => ({
  tag,
  version: tag.replace(/^v/, ""),
  installDir: DEFAULT_PATH,
  bundles: [bundle],
  assetName: `${bundle.replace(".vst3", "")}-Windows.zip`,
  installedAt: Math.floor(Date.now() / 1000) - daysAgo * 86400,
});

const plugins: PluginInfo[] = [
  {
    id: "Koe",
    name: "Koe",
    description: "Traitement vocal : formants, de-esser et saturation douce.",
    repoUrl: "https://github.com/kotoba-audio/Koe",
    topics: ["vst3", "vocal", "effect", "plugin"],
    latest: {
      tag: "v1.0.0",
      version: "1.0.0",
      name: "Koe 1.0",
      notes: KOE_NOTES,
      publishedAt: "2026-11-28T10:00:00Z",
      url: "https://github.com/kotoba-audio/Koe/releases/tag/v1.0.0",
      asset: { name: "Koe-Windows.zip", size: 4_696_942, downloadUrl: "" },
    },
    installed: installed("v0.9.0", "Koe.vst3", 40),
    status: { kind: "updateAvailable", installed: "0.9.0", latest: "1.0.0" },
  },
  {
    id: "Nami",
    name: "Nami",
    description: "Délai modulé et chorus à bandes, pensé pour les nappes.",
    repoUrl: "https://github.com/kotoba-audio/Nami",
    topics: ["vst3", "modulation", "delay", "plugin"],
    latest: {
      tag: "v0.4.2",
      version: "0.4.2",
      name: null,
      notes: "- Première version publique.\n- Presets de démarrage inclus.",
      publishedAt: "2026-12-02T09:30:00Z",
      url: "https://github.com/kotoba-audio/Nami/releases",
      asset: { name: "Nami-Windows.zip", size: 6_210_004, downloadUrl: "" },
    },
    installed: null,
    status: { kind: "notInstalled" },
  },
  {
    id: "Hibiki",
    name: "Hibiki",
    description: "Réverbération à convolution (plugin de démonstration).",
    repoUrl: "https://github.com/kotoba-audio",
    topics: ["vst3", "reverb", "plugin"],
    latest: {
      tag: "v2.0.1",
      version: "2.0.1",
      name: null,
      notes: "### Correctifs\n- Stabilité améliorée à 192 kHz.",
      publishedAt: "2026-10-14T12:00:00Z",
      url: "https://github.com/kotoba-audio",
      asset: { name: "Hibiki-Windows.zip", size: 12_480_000, downloadUrl: "" },
    },
    installed: installed("v2.0.1", "Hibiki.vst3", 12),
    status: { kind: "installed", version: "2.0.1" },
  },
  {
    id: "Yume",
    name: "Yume",
    description: "Granulateur expérimental (plugin de démonstration).",
    repoUrl: "https://github.com/kotoba-audio",
    topics: ["vst3", "granular", "synth"],
    latest: {
      tag: "v0.1.0",
      version: "0.1.0",
      name: null,
      notes: "Version macOS uniquement pour le moment.",
      publishedAt: "2026-09-01T08:00:00Z",
      url: "https://github.com/kotoba-audio",
      asset: null,
    },
    installed: null,
    status: { kind: "unavailable", reason: "Pas de binaire compatible dans v0.1.0" },
  },
];

let settings: Settings = {
  vst3Path: DEFAULT_PATH,
  theme: "light",
  checkLauncherUpdates: true,
  ...JSON.parse(localStorage.getItem("kotoba-mock-settings") ?? "{}"),
};

function find(repo: string): PluginInfo {
  const p = plugins.find((x) => x.id === repo);
  if (!p) throw { kind: "invalid", message: `Plugin « ${repo} » inconnu.` };
  return p;
}

export const mockBackend: Backend = {
  async fetchPlugins() {
    await sleep(650);
    return structuredClone(plugins);
  },

  async installOrUpdate(repo) {
    const p = find(repo);
    const asset = p.latest?.asset;
    if (!p.latest || !asset) throw { kind: "unavailable", message: "Aucun binaire compatible." };
    emit(repo, "resolving");
    await sleep(450);
    const total = asset.size;
    for (let d = 0; d < total; d += total / 45) {
      emit(repo, "downloading", Math.floor(d), total);
      await sleep(50);
    }
    emit(repo, "downloading", total, total);
    emit(repo, "extracting");
    await sleep(550);
    if (settings.vst3Path.toLowerCase().startsWith("c:\\program files")) {
      emit(repo, "awaitingElevation");
      await sleep(1600);
    }
    emit(repo, "installing");
    await sleep(500);
    const entry = installed(p.latest.tag, `${p.name}.vst3`, 0);
    entry.installDir = settings.vst3Path;
    p.installed = entry;
    p.status = { kind: "installed", version: entry.version };
    emit(repo, "done");
    return structuredClone(entry);
  },

  async uninstall(repo) {
    const p = find(repo);
    emit(repo, "removing");
    await sleep(800);
    p.installed = null;
    p.status = p.latest?.asset ? { kind: "notInstalled" } : { kind: "unavailable", reason: "Aucune release" };
    emit(repo, "done");
  },

  async getSettings() {
    return { ...settings };
  },

  async saveSettings(next) {
    settings = { ...next };
    localStorage.setItem("kotoba-mock-settings", JSON.stringify(settings));
    return { ...settings };
  },

  async defaultVst3Path() {
    return DEFAULT_PATH;
  },

  async onProgress(cb) {
    listeners.add(cb);
    return () => listeners.delete(cb);
  },
};
