// Contrat partagé avec le backend Rust (src-tauri/src/commands.rs).

export type Theme = "dark" | "light";

export interface Settings {
  vst3Path: string;
  theme: Theme;
  checkLauncherUpdates: boolean;
}

export interface Asset {
  name: string;
  size: number;
  downloadUrl: string;
}

export interface ReleaseInfo {
  tag: string;
  version: string;
  name: string | null;
  notes: string;
  publishedAt: string | null;
  url: string;
  asset: Asset | null;
}

export interface InstalledPlugin {
  tag: string;
  version: string;
  installDir: string;
  bundles: string[];
  assetName: string;
  installedAt: number;
}

export type PluginStatus =
  | { kind: "notInstalled" }
  | { kind: "updateAvailable"; installed: string; latest: string }
  | { kind: "installed"; version: string }
  | { kind: "unavailable"; reason: string };

export interface PluginInfo {
  id: string;
  name: string;
  description: string | null;
  repoUrl: string;
  topics: string[];
  latest: ReleaseInfo | null;
  installed: InstalledPlugin | null;
  status: PluginStatus;
}

export type Stage =
  | "resolving"
  | "downloading"
  | "extracting"
  | "awaitingElevation"
  | "installing"
  | "removing"
  | "done";

export interface Progress {
  repo: string;
  stage: Stage;
  downloaded: number;
  total: number | null;
  percent: number | null;
}

export interface BackendError {
  kind: string;
  message: string;
}

export interface Backend {
  fetchPlugins(): Promise<PluginInfo[]>;
  installOrUpdate(repo: string): Promise<InstalledPlugin>;
  uninstall(repo: string): Promise<void>;
  getSettings(): Promise<Settings>;
  saveSettings(settings: Settings): Promise<Settings>;
  defaultVst3Path(): Promise<string>;
  onProgress(cb: (p: Progress) => void): Promise<() => void>;
}
