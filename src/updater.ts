// Mise à jour du launcher lui-même (tauri-plugin-updater + latest.json signé).
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { isMock } from "./api";

export interface LauncherUpdate {
  version: string;
  notes: string;
  /** Télécharge, installe puis relance. `percent` vaut null si la taille est inconnue. */
  install(onProgress: (percent: number | null) => void): Promise<void>;
}

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

export async function checkLauncherUpdate(): Promise<LauncherUpdate | null> {
  if (isMock) {
    await sleep(1200);
    return {
      version: "0.2.0",
      notes: "Version de démonstration.",
      async install(onProgress) {
        for (let p = 0; p <= 100; p += 4) {
          onProgress(p);
          await sleep(60);
        }
      },
    };
  }

  const update = await check();
  if (!update) return null;
  return {
    version: update.version,
    notes: update.body ?? "",
    async install(onProgress) {
      let total = 0;
      let received = 0;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          onProgress(total ? 0 : null);
        } else if (event.event === "Progress") {
          received += event.data.chunkLength;
          onProgress(total ? Math.min(100, (received / total) * 100) : null);
        } else {
          onProgress(100);
        }
      });
      await relaunch();
    },
  };
}
