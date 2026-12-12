import { api, asError, isMock, type PluginInfo, type Progress, type Settings, type Stage, type Theme } from "./api";
import wordmark from "./assets/kotoba-audio.svg?raw";
import mark from "./assets/kotoba-mark.svg?raw";
import { icons } from "./icons";
import { toKatakana } from "./kana";
import { esc, renderMarkdown } from "./markdown";
import { appVersion, openExternal, pickFolder, windowAction } from "./platform";
import { checkLauncherUpdate, type LauncherUpdate } from "./updater";

// ───────────── État ─────────────

interface Operation {
  kind: "install" | "uninstall";
  progress: Progress | null;
}

type UpdaterState =
  | { kind: "checking" }
  | { kind: "disabled" }
  | { kind: "upToDate" }
  | { kind: "available"; update: LauncherUpdate }
  | { kind: "installing"; percent: number | null }
  | { kind: "error"; message: string };

const state = {
  plugins: null as PluginInfo[] | null,
  loading: false,
  error: null as string | null,
  settings: { vst3Path: "", theme: "light", checkLauncherUpdates: true } as Settings,
  ops: new Map<string, Operation>(),
  updater: { kind: "checking" } as UpdaterState,
  version: "",
};

const STAGE_LABEL: Record<Stage, string> = {
  resolving: "Recherche de la release…",
  downloading: "Téléchargement",
  extracting: "Extraction de l'archive…",
  awaitingElevation: "Autorisation administrateur…",
  installing: "Copie dans le dossier VST3…",
  removing: "Suppression…",
  done: "Finalisation…",
};

// ───────────── Utilitaires ─────────────

const $ = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) =>
  root.querySelector<T>(sel)!;

const bytes = (n: number) =>
  n >= 1_048_576
    ? `${(n / 1_048_576).toLocaleString("fr-FR", { maximumFractionDigits: 1, minimumFractionDigits: 1 })} Mo`
    : `${Math.max(1, Math.round(n / 1024)).toLocaleString("fr-FR")} Ko`;

const date = (iso: string | null) =>
  iso ? new Date(iso).toLocaleDateString("fr-FR", { day: "numeric", month: "long", year: "numeric" }) : "";

const MONTHS = ["Jan.", "Feb.", "Mar.", "Apr.", "May", "June", "July", "Aug.", "Sept.", "Oct.", "Nov.", "Dec."];

/** Date courte des cartes, comme sur la maquette : « Dec. 11 2026 ». */
function shortDate(iso: string | null): string {
  if (!iso) return "";
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : `${MONTHS[d.getMonth()]} ${d.getDate()} ${d.getFullYear()}`;
}

/** Topics GitHub génériques, qui ne décrivent pas le plugin lui-même. */
const GENERIC_TOPICS = new Set(["vst3", "vst", "plugin", "audio-plugin", "audio", "kotoba", "kotoba-audio", "juce", "windows"]);

/** Ligne de catégorie (« HALF-SPEED EFFECT PLUGIN ») tirée des topics du dépôt. */
function category(p: PluginInfo): string {
  return p.topics
    .filter((t) => !GENERIC_TOPICS.has(t))
    .map((t) => t.replace(/-/g, " "))
    .join(" · ");
}

/** Raccourcit un chemin par le milieu : `C:\Program Files\…\VST3`. */
function shortPath(path: string, max = 64): string {
  if (path.length <= max) return path;
  const keep = Math.floor((max - 1) / 2);
  return `${path.slice(0, keep)}…${path.slice(-keep)}`;
}

const findPlugin = (id: string) => state.plugins?.find((p) => p.id === id);

function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
}

// ───────────── Structure ─────────────

function shell(): string {
  return `
  <header class="titlebar" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region role="img" aria-label="Kotoba Audio">${wordmark}</div>
    <div class="titlebar__side">
      <div class="win-controls">
        <button class="win-btn" data-action="win-minimize" title="Réduire" aria-label="Réduire">${icons.minimize}</button>
        <button class="win-btn" data-action="win-maximize" title="Agrandir" aria-label="Agrandir">${icons.maximize}</button>
        <button class="win-btn win-btn--close" data-action="win-close" title="Fermer" aria-label="Fermer">${icons.close}</button>
      </div>
      <button class="icon-btn" data-action="settings" title="Paramètres" aria-label="Paramètres">${icons.settings}</button>
    </div>
  </header>
  <div class="subhead">
    <h1 id="summary">Plugins</h1>
    <div id="head-actions" class="subhead__actions"></div>
  </div>
  <main class="main">
    <div id="grid" class="grid" aria-live="polite"></div>
  </main>
  <footer id="statusbar" class="statusbar"></footer>
  <div id="layer" class="layer"></div>
  <div id="menu-root"></div>
  <div id="toasts" class="toasts" aria-live="polite"></div>`;
}

// ───────────── Liste des plugins ─────────────

function renderHead() {
  const list = state.plugins;
  const summary = $("#summary");
  const actions = $("#head-actions");
  const demo = isMock ? '<span class="demo-tag" title="Aucun fichier n\'est modifié">Démo</span>' : "";
  if (!list) {
    summary.textContent = state.loading ? "Plugins - Loading…" : "Plugins";
    actions.innerHTML = demo;
    return;
  }
  const updates = list.filter((p) => p.status.kind === "updateAvailable" && !state.ops.has(p.id));
  const installed = list.filter((p) => p.installed).length;
  let text = `Plugins - ${installed} Installed`;
  if (updates.length) text += ` (${updates.length} Update${updates.length > 1 ? "s" : ""} Available)`;
  else if (installed) text += " (Up to Date)";
  summary.textContent = text;
  actions.innerHTML =
    demo +
    (updates.length > 1
      ? `<button class="btn btn--red btn--compact" data-action="update-all">Update all<span class="btn__aside">${updates.length}</span></button>`
      : "");
}

function renderGrid() {
  const grid = $("#grid");
  if (!state.plugins) {
    if (state.error) {
      grid.innerHTML = emptyState("Impossible de joindre GitHub", state.error, true);
    } else {
      grid.innerHTML = Array.from({ length: 3 }, skeletonCard).join("");
    }
  } else if (state.plugins.length === 0) {
    grid.innerHTML = emptyState(
      "Aucun plugin publié pour l'instant",
      "Les plugins apparaissent ici dès qu'une release est publiée sur GitHub par kotoba-audio.",
      false,
    );
  } else {
    grid.innerHTML = state.plugins.map(card).join("");
  }
  renderHead();
}

function renderCard(id: string) {
  const p = findPlugin(id);
  const el = document.querySelector(`[data-id="${CSS.escape(id)}"]`);
  if (!p || !el) return renderGrid();
  el.outerHTML = card(p);
  renderHead();
}

function emptyState(title: string, message: string, retry: boolean): string {
  return `<div class="empty">
    <h2>${esc(title)}</h2>
    <p>${esc(message)}</p>
    ${retry ? `<button class="btn btn--ink btn--compact" data-action="refresh">Retry</button>` : ""}
  </div>`;
}

function skeletonCard(): string {
  return `<div class="card skeleton" aria-hidden="true">
    <div class="card__head"><div class="bar" style="width:38%"></div><div class="bar" style="width:30%"></div></div>
    <div class="card__body"><div class="card__text"><div class="bar" style="width:45%"></div><div class="bar" style="width:85%"></div><div class="bar" style="width:70%"></div></div><div class="card__visual"></div></div>
    <div class="versions"><div class="bar" style="width:70%"></div><div class="bar" style="width:70%"></div></div>
    <div class="card__foot"><div class="bar bar--btn"></div><div class="bar bar--btn"></div></div>
  </div>`;
}

function card(p: PluginInfo): string {
  const op = state.ops.get(p.id);
  const r = p.latest;
  const kana = toKatakana(p.name);
  const cat = category(p);
  return `<article class="card" data-id="${esc(p.id)}">
    <header class="card__head">
      <h2 class="card__name"><span>${esc(p.name)}</span>${kana ? `<span class="card__kana" lang="ja">${kana}</span>` : ""}</h2>
      <p class="card__release">${
        r
          ? `<span class="mono">v${esc(r.version)}</span>${r.publishedAt ? `<span>${esc(shortDate(r.publishedAt))}</span>` : ""}`
          : "<span>No release</span>"
      }</p>
    </header>
    <div class="card__body">
      <div class="card__text">
        ${cat ? `<p class="card__category">${esc(cat)}</p>` : ""}
        <p class="card__desc">${esc(p.description ?? "Pas de description")}</p>
      </div>
      <div class="card__visual" aria-hidden="true">${mark}</div>
    </div>
    <dl class="versions">
      <div><dt>Install.</dt><dd class="mono">${p.installed ? `v${esc(p.installed.version)}` : "—"}</dd></div>
      <div><dt>Last.</dt><dd class="mono">${r ? `v${esc(r.version)}` : "—"}</dd></div>
    </dl>
    <footer class="card__foot">
      ${op ? progressBlock(op) : `${actionBlock(p)}<button class="btn" data-action="notes" title="Notes de version" ${r ? "" : "disabled"}>Patchnote</button>`}
    </footer>
  </article>`;
}

function actionBlock(p: PluginInfo): string {
  const s = p.status;
  switch (s.kind) {
    case "notInstalled":
      return `<button class="btn btn--red" data-action="install">Install</button>`;
    case "updateAvailable":
      return `<button class="btn btn--red" data-action="install" title="v${esc(s.installed)} → v${esc(s.latest)}">Update<span class="btn__aside">v${esc(s.latest)}</span></button>`;
    case "installed":
      return `<button class="btn btn--green" data-action="menu" aria-haspopup="menu" aria-expanded="false" title="Réinstaller ou désinstaller">Installed</button>`;
    case "unavailable":
      return `<button class="btn" disabled title="${esc(s.reason)}">Unavailable</button>`;
  }
}

const METER_SEGMENTS = 40;

/** Vumètre segmenté : signature visuelle de toute progression. */
function meter(percent: number | null, segments = METER_SEGMENTS, extra = ""): string {
  const lit = percent == null ? 0 : Math.round((percent / 100) * segments);
  const leds = Array.from({ length: segments }, (_, i) => `<i style="--i:${i}"${i < lit ? ' class="on"' : ""}></i>`).join("");
  const aria = percent == null ? "" : `aria-valuenow="${Math.round(percent)}"`;
  return `<div class="meter ${percent == null ? "meter--busy" : ""} ${extra}" role="progressbar" aria-valuemin="0" aria-valuemax="100" ${aria}>${leds}</div>`;
}

/** Allume les LED d'un vumètre existant sans le reconstruire. */
function setMeter(el: HTMLElement, percent: number) {
  const leds = el.children;
  const lit = Math.round((percent / 100) * leds.length);
  for (let i = 0; i < leds.length; i++) leds[i].classList.toggle("on", i < lit);
  el.setAttribute("aria-valuenow", String(Math.round(percent)));
}

function progressBlock(op: Operation): string {
  const pr = op.progress;
  const stage: Stage = pr?.stage ?? (op.kind === "install" ? "resolving" : "removing");
  const determinate = stage === "downloading" && pr?.percent != null;
  return `<div class="op" data-stage="${stage}" data-determinate="${determinate}">
    <div class="op__row"><span class="op__label">${STAGE_LABEL[stage]}</span>${
      stage === "awaitingElevation"
        ? `<span class="op__hint" title="Windows demande l'autorisation d'écrire dans le dossier VST3">${icons.shield}Validez l'invite Windows</span>`
        : `<span class="op__value mono">${progressValue(pr)}</span>`
    }</div>
    ${meter(determinate ? pr!.percent! : null)}
  </div>`;
}

function progressValue(pr: Progress | null): string {
  if (!pr || pr.stage !== "downloading") return "";
  if (pr.total) return `${Math.round(pr.percent ?? 0)} % · ${bytes(pr.downloaded)} / ${bytes(pr.total)}`;
  return bytes(pr.downloaded);
}

/** Mise à jour en place pendant le téléchargement : le vumètre ne clignote pas. */
function onProgress(pr: Progress) {
  const op = state.ops.get(pr.repo);
  if (!op) return;
  op.progress = pr;
  const block = document.querySelector<HTMLElement>(`[data-id="${CSS.escape(pr.repo)}"] .op`);
  if (!block) return;
  const determinate = pr.stage === "downloading" && pr.percent != null;
  if (block.dataset.stage !== pr.stage || block.dataset.determinate !== String(determinate)) {
    block.outerHTML = progressBlock(op);
    return;
  }
  const value = block.querySelector(".op__value");
  if (value) value.textContent = progressValue(pr);
  if (determinate) setMeter($(".meter", block), pr.percent!);
}

// ───────────── Actions sur les plugins ─────────────

async function refresh() {
  if (state.loading) return;
  state.loading = true;
  state.error = null;
  renderStatus();
  if (!state.plugins) renderGrid();
  try {
    state.plugins = await api.fetchPlugins();
  } catch (e) {
    const err = asError(e);
    if (state.plugins) toast({ kind: "error", title: "Actualisation impossible", message: err.message });
    else state.error = err.message;
  } finally {
    state.loading = false;
    renderGrid();
    renderStatus();
  }
}

async function install(id: string) {
  const p = findPlugin(id);
  if (!p || state.ops.has(id)) return;
  const wasUpdate = p.status.kind === "updateAvailable";
  state.ops.set(id, { kind: "install", progress: null });
  renderCard(id);
  try {
    const entry = await api.installOrUpdate(id);
    p.installed = entry;
    p.status = { kind: "installed", version: entry.version };
    toast({
      kind: "success",
      title: wasUpdate ? `${p.name} mis à jour` : `${p.name} installé`,
      message: `v${entry.version} · ${entry.bundles.join(", ")}`,
    });
  } catch (e) {
    const err = asError(e);
    if (err.kind === "elevationCancelled") {
      toast({ kind: "info", title: "Installation annulée", message: err.message });
    } else {
      toast({ kind: "error", title: `Échec : ${p.name}`, message: err.message, action: { label: "Réessayer", run: () => install(id) } });
    }
  } finally {
    state.ops.delete(id);
    renderCard(id);
  }
}

async function uninstall(id: string) {
  const p = findPlugin(id);
  if (!p?.installed || state.ops.has(id)) return;
  const ok = await confirmDialog({
    title: `Désinstaller ${p.name} ?`,
    message: `${p.installed.bundles.join(", ")} sera supprimé de ${p.installed.installDir}. Fermez votre DAW s'il utilise le plugin.`,
    confirm: "Désinstaller",
  });
  if (!ok) return;
  state.ops.set(id, { kind: "uninstall", progress: null });
  renderCard(id);
  try {
    await api.uninstall(id);
    p.installed = null;
    p.status = p.latest?.asset
      ? { kind: "notInstalled" }
      : { kind: "unavailable", reason: p.latest ? `Pas de binaire compatible dans ${p.latest.tag}` : "Aucune release publiée" };
    toast({ kind: "success", title: `${p.name} désinstallé` });
    if (!p.latest) state.plugins = state.plugins!.filter((x) => x.id !== id);
  } catch (e) {
    const err = asError(e);
    toast({ kind: err.kind === "elevationCancelled" ? "info" : "error", title: `Désinstallation de ${p.name}`, message: err.message });
  } finally {
    state.ops.delete(id);
    renderGrid();
  }
}

async function updateAll() {
  const ids = (state.plugins ?? []).filter((p) => p.status.kind === "updateAvailable").map((p) => p.id);
  // Une par une : une seule invite UAC à la fois.
  for (const id of ids) await install(id);
}

// ───────────── Menu contextuel ─────────────

function openMenu(anchor: HTMLElement, p: PluginInfo, at?: { x: number; y: number }) {
  closeMenu();
  const items: string[] = [];
  if (p.installed && p.latest?.asset && p.status.kind === "installed") {
    items.push(`<button role="menuitem" data-menu="reinstall">${icons.reinstall}Réinstaller v${esc(p.latest.version)}</button>`);
  }
  if (p.latest) items.push(`<button role="menuitem" data-menu="notes">${icons.notes}Notes de version</button>`);
  items.push(`<button role="menuitem" data-menu="github">${icons.github}Voir le dépôt GitHub</button>`);
  if (p.installed) items.push(`<hr><button role="menuitem" data-menu="uninstall">${icons.trash}Désinstaller</button>`);

  const root = $("#menu-root");
  root.innerHTML = `<div class="menu" role="menu" data-for="${esc(p.id)}">${items.join("")}</div>`;
  const menu = $(".menu", root);
  const m = menu.getBoundingClientRect();
  if (at) {
    menu.style.top = `${Math.min(at.y, window.innerHeight - m.height - 12)}px`;
    menu.style.left = `${Math.min(at.x, window.innerWidth - m.width - 12)}px`;
  } else {
    const a = anchor.getBoundingClientRect();
    const top = a.bottom + 4 + m.height > window.innerHeight - 48 ? a.top - m.height - 4 : a.bottom + 4;
    menu.style.top = `${Math.max(96, top)}px`;
    menu.style.left = `${Math.max(12, a.left)}px`;
    menu.style.minWidth = `${a.width}px`;
    anchor.setAttribute("aria-expanded", "true");
  }
  menu.querySelector<HTMLElement>("button")?.focus();

  menu.addEventListener("click", (e) => {
    const action = (e.target as HTMLElement).closest<HTMLElement>("[data-menu]")?.dataset.menu;
    closeMenu();
    if (action === "reinstall") void install(p.id);
    if (action === "notes") openNotes(p);
    if (action === "github") void openExternal(p.repoUrl);
    if (action === "uninstall") void uninstall(p.id);
  });
}

function closeMenu() {
  $("#menu-root").innerHTML = "";
  document.querySelectorAll('[data-action="menu"][aria-expanded="true"]').forEach((b) => b.setAttribute("aria-expanded", "false"));
}

// ───────────── Couches (tiroir / modales) ─────────────

let onLayerClose: (() => void) | null = null;
let lastFocus: HTMLElement | null = null;

function openLayer(html: string, onClose?: () => void) {
  const layer = $("#layer");
  lastFocus = document.activeElement as HTMLElement | null;
  onLayerClose = onClose ?? null;
  layer.innerHTML = `<div class="scrim" data-action="close-layer"></div>${html}`;
  requestAnimationFrame(() => layer.classList.add("is-open"));
  layer.querySelector<HTMLElement>("[data-autofocus]")?.focus();
}

function closeLayer() {
  const layer = $("#layer");
  if (!layer.innerHTML) return;
  const cb = onLayerClose;
  onLayerClose = null;
  layer.onclick = null;
  layer.classList.remove("is-open");
  setTimeout(() => {
    if (!layer.classList.contains("is-open")) layer.innerHTML = "";
  }, 230);
  cb?.();
  lastFocus?.focus();
}

function openNotes(p: PluginInfo) {
  const r = p.latest;
  if (!r) return;
  const action =
    p.status.kind === "updateAvailable" || p.status.kind === "notInstalled"
      ? `<button class="btn btn--ink" data-action="install" data-plugin="${esc(p.id)}">${p.status.kind === "updateAvailable" ? `${icons.update}<span>Mettre à jour vers v${esc(r.version)}</span>` : `${icons.download}<span>Installer v${esc(r.version)}</span>`}</button>`
      : "";
  openLayer(`<aside class="drawer" role="dialog" aria-modal="true" aria-labelledby="drawer-title">
    <header class="drawer__head">
      <div>
        <p class="muted small">Notes de version</p>
        <h2 id="drawer-title">${esc(p.name)} v${esc(r.version)}</h2>
        <div class="release-meta">
          ${r.publishedAt ? `<span>Publiée le ${esc(date(r.publishedAt))}</span>` : ""}
          ${r.name && r.name !== r.tag ? `<span>${esc(r.name)}</span>` : ""}
          ${r.asset ? `<span>${esc(r.asset.name)} · ${bytes(r.asset.size)}</span>` : ""}
        </div>
      </div>
      <button class="icon-btn" data-action="close-layer" aria-label="Fermer" data-autofocus>${icons.close}</button>
    </header>
    <div class="drawer__body notes">${renderMarkdown(r.notes)}</div>
    <footer class="drawer__foot">
      <button class="btn btn--ghost" data-action="open-url" data-href="${esc(r.url)}">${icons.external}<span>Voir sur GitHub</span></button>
      ${action}
    </footer>
  </aside>`);
}

function confirmDialog(opts: { title: string; message: string; confirm: string }): Promise<boolean> {
  return new Promise((resolve) => {
    let settled = false;
    const done = (v: boolean) => {
      if (!settled) {
        settled = true;
        resolve(v);
      }
    };
    openLayer(
      `<div class="modal modal--small" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title">
        <header class="modal__head"><h2 id="confirm-title">${esc(opts.title)}</h2></header>
        <div class="modal__body"><p class="modal__text">${esc(opts.message)}</p></div>
        <footer class="modal__foot"><span></span><div>
          <button class="btn btn--ghost" data-action="close-layer" data-autofocus>Annuler</button>
          <button class="btn btn--ink" data-action="confirm-ok">${esc(opts.confirm)}</button>
        </div></footer>
      </div>`,
      () => done(false),
    );
    $("#layer").querySelector('[data-action="confirm-ok"]')!.addEventListener("click", () => {
      done(true);
      closeLayer();
    });
  });
}

// ───────────── Paramètres ─────────────

function openSettings() {
  const draft: Settings = { ...state.settings };
  const original = state.settings.theme;
  const html = () => `<div class="modal" role="dialog" aria-modal="true" aria-labelledby="settings-title">
    <header class="modal__head">
      <h2 id="settings-title">Paramètres</h2>
      <button class="icon-btn" data-action="close-layer" aria-label="Fermer">${icons.close}</button>
    </header>
    <div class="modal__body">
      <div class="field">
        <label class="label" for="vst3-path">Dossier VST3</label>
        <div class="path-row">
          <input id="vst3-path" class="input" value="${esc(draft.vst3Path)}" spellcheck="false" autocomplete="off" data-autofocus>
          <button class="btn" data-action="browse">${icons.folder}<span>Parcourir…</span></button>
        </div>
        <p class="help">Les bundles .vst3 sont copiés ici.${/Mac/.test(navigator.userAgent) ? "" : " Écrire dans Program Files demande une autorisation administrateur à chaque installation."}
          <button class="link" data-action="reset-path">Rétablir le dossier par défaut</button></p>
      </div>
      <div class="field">
        <span class="label" id="theme-label">Thème</span>
        <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
          <button role="radio" data-action="theme" data-value="dark" aria-checked="${draft.theme === "dark"}">Sombre</button>
          <button role="radio" data-action="theme" data-value="light" aria-checked="${draft.theme === "light"}">Clair</button>
        </div>
      </div>
      <div class="field field--row">
        <div>
          <span class="label" id="upd-label">Mises à jour du launcher</span>
          <p class="help">Vérifier au démarrage si une nouvelle version de Kotoba Launcher est publiée.</p>
        </div>
        <button class="switch" role="switch" aria-labelledby="upd-label" aria-checked="${draft.checkLauncherUpdates}" data-action="toggle-updates"><span></span></button>
      </div>
    </div>
    <footer class="modal__foot">
      <span class="muted small">Kotoba Launcher v${esc(state.version)}</span>
      <div>
        <button class="btn btn--ghost" data-action="close-layer">Annuler</button>
        <button class="btn btn--ink" data-action="save-settings">Enregistrer</button>
      </div>
    </footer>
  </div>`;

  let saved = false;
  openLayer(html(), () => {
    if (!saved) applyTheme(original); // annulation : on retire l'aperçu du thème
  });
  const layer = $("#layer");
  const input = $<HTMLInputElement>("#vst3-path", layer);

  layer.onclick = async (e) => {
    const target = (e.target as HTMLElement).closest<HTMLElement>("[data-action]");
    switch (target?.dataset.action) {
      case "browse": {
        const picked = await pickFolder(input.value).catch(() => null);
        if (picked) input.value = picked;
        break;
      }
      case "reset-path":
        input.value = await api.defaultVst3Path();
        break;
      case "theme":
        draft.theme = target.dataset.value as Theme;
        applyTheme(draft.theme);
        layer.querySelectorAll('[data-action="theme"]').forEach((b) =>
          b.setAttribute("aria-checked", String((b as HTMLElement).dataset.value === draft.theme)),
        );
        break;
      case "toggle-updates":
        draft.checkLauncherUpdates = !draft.checkLauncherUpdates;
        target.setAttribute("aria-checked", String(draft.checkLauncherUpdates));
        break;
      case "save-settings": {
        draft.vst3Path = input.value.trim();
        if (!draft.vst3Path) {
          input.focus();
          return;
        }
        try {
          const enableUpdates = draft.checkLauncherUpdates && !state.settings.checkLauncherUpdates;
          state.settings = await api.saveSettings(draft);
          saved = true;
          closeLayer();
          renderStatus();
          toast({ kind: "success", title: "Paramètres enregistrés" });
          if (enableUpdates) void checkLauncher();
          else if (!state.settings.checkLauncherUpdates && state.updater.kind !== "available") {
            state.updater = { kind: "disabled" };
            renderStatus();
          }
        } catch (err) {
          toast({ kind: "error", title: "Enregistrement impossible", message: asError(err).message });
        }
        break;
      }
    }
  };
}

// ───────────── Barre de statut & updater ─────────────

function renderStatus() {
  const bar = $("#statusbar");
  bar.innerHTML = `
    <button class="status__path" data-action="settings" title="Dossier VST3 : ${esc(state.settings.vst3Path)}">
      <span class="status__label">Installation path :</span>
      <span class="mono">${esc(shortPath(state.settings.vst3Path))}</span>
      ${icons.folderFilled}
    </button>
    <span class="status__spacer"></span>
    <span class="status__updater">${updaterHtml()}</span>
    <button class="btn btn--ink btn--status ${state.loading ? "is-loading" : ""}" data-action="refresh" ${state.loading ? "disabled" : ""}>
      ${state.loading ? "Refreshing…" : "Refresh"}
    </button>`;
}

function updaterHtml(): string {
  const u = state.updater;
  const v = `v${esc(state.version)}`;
  switch (u.kind) {
    case "checking":
      return `<span>Checking… - ${v}</span>`;
    case "disabled":
      return `<span>${v}</span><button class="status__link" data-action="launcher-check">Check</button>`;
    case "upToDate":
      return `<span class="status__ok">${icons.check}Up to date - ${v}</span>`;
    case "available":
      return `<button class="status__link status__link--red" data-action="launcher-update">Update launcher - v${esc(u.update.version)}</button>`;
    case "installing":
      return `<span>Updating</span>${meter(u.percent, 16, "meter--compact")}${
        u.percent != null ? `<span class="mono">${Math.round(u.percent)} %</span>` : ""
      }`;
    case "error":
      return `<span title="${esc(u.message)}">Check failed - ${v}</span><button class="status__link" data-action="launcher-check">Retry</button>`;
  }
}

async function checkLauncher() {
  state.updater = { kind: "checking" };
  renderStatus();
  try {
    const update = await checkLauncherUpdate();
    state.updater = update ? { kind: "available", update } : { kind: "upToDate" };
    if (update) {
      toast({
        kind: "info",
        title: `Kotoba Launcher v${update.version} est disponible`,
        message: "L'installation prend quelques secondes, puis le launcher redémarre.",
        action: { label: "Installer maintenant", run: installLauncher },
        duration: 12000,
      });
    }
  } catch (e) {
    state.updater = { kind: "error", message: asError(e).message };
  }
  renderStatus();
}

async function installLauncher() {
  if (state.updater.kind !== "available") return;
  if (state.ops.size) {
    toast({ kind: "info", title: "Patientez", message: "Une installation de plugin est en cours." });
    return;
  }
  const { update } = state.updater;
  state.updater = { kind: "installing", percent: null };
  renderStatus();
  try {
    await update.install((percent) => {
      state.updater = { kind: "installing", percent };
      renderStatus();
    });
    if (isMock) {
      state.updater = { kind: "upToDate" };
      toast({ kind: "info", title: "Démonstration", message: "Le launcher redémarrerait ici sur la nouvelle version." });
    }
  } catch (e) {
    state.updater = { kind: "available", update };
    toast({ kind: "error", title: "Mise à jour du launcher impossible", message: asError(e).message });
  }
  renderStatus();
}

// ───────────── Notifications ─────────────

interface ToastOptions {
  kind: "success" | "error" | "info";
  title: string;
  message?: string;
  action?: { label: string; run: () => void };
  /** Durée d'affichage en ms (par défaut 4,5 s, 9 s pour une erreur). */
  duration?: number;
}

function toast(opts: ToastOptions) {
  const el = document.createElement("div");
  el.className = `toast toast--${opts.kind}`;
  el.setAttribute("role", opts.kind === "error" ? "alert" : "status");
  const icon = opts.kind === "success" ? icons.check : opts.kind === "error" ? icons.alert : icons.info;
  el.innerHTML = `<span class="toast__icon">${icon}</span>
    <div class="toast__body">
      <p class="toast__title">${esc(opts.title)}</p>
      ${opts.message ? `<p class="toast__msg">${esc(opts.message)}</p>` : ""}
      ${opts.action ? `<div class="toast__actions"><button class="btn btn--ink">${esc(opts.action.label)}</button></div>` : ""}
    </div>
    <button class="icon-btn" aria-label="Fermer la notification">${icons.close}</button>`;

  const dismiss = () => {
    el.classList.add("is-leaving");
    setTimeout(() => el.remove(), 170);
  };
  el.querySelector(".toast__actions .btn")?.addEventListener("click", () => {
    dismiss();
    opts.action!.run();
  });
  el.querySelector(":scope > .icon-btn")!.addEventListener("click", dismiss);

  const stack = $("#toasts");
  stack.append(el);
  while (stack.children.length > 4) stack.firstElementChild!.remove();
  setTimeout(dismiss, opts.duration ?? (opts.kind === "error" ? 9000 : 4500));
}

// ───────────── Événements ─────────────

function bindEvents() {
  document.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    if (!target.closest(".menu") && !target.closest('[data-action="menu"]')) closeMenu();

    const link = target.closest<HTMLElement>("a[data-href]");
    if (link) {
      e.preventDefault();
      void openExternal(link.dataset.href!);
      return;
    }

    const el = target.closest<HTMLElement>("[data-action]");
    if (!el || (el as HTMLButtonElement).disabled) return;
    const id = el.dataset.plugin ?? el.closest<HTMLElement>("[data-id]")?.dataset.id;
    const plugin = id ? findPlugin(id) : undefined;

    switch (el.dataset.action) {
      case "win-minimize":
        return void windowAction("minimize");
      case "win-maximize":
        return void windowAction("maximize");
      case "win-close":
        return void windowAction("close");
      case "settings":
        return openSettings();
      case "refresh":
        return void refresh();
      case "update-all":
        return void updateAll();
      case "install":
        if (el.dataset.plugin) closeLayer();
        return void (id && install(id));
      case "notes":
        return plugin && openNotes(plugin);
      case "menu":
        if (el.getAttribute("aria-expanded") === "true") return closeMenu();
        return plugin && openMenu(el, plugin);
      case "close-layer":
        return closeLayer();
      case "open-url":
        return void openExternal(el.dataset.href!);
      case "launcher-check":
        return void checkLauncher();
      case "launcher-update":
        return void installLauncher();
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if ($("#menu-root").innerHTML) closeMenu();
      else closeLayer();
    }
    if ((e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) && !e.repeat) {
      e.preventDefault(); // F5 rechargerait la webview : on rafraîchit la liste à la place
      void refresh();
    }
  });

  // Clic droit sur une carte : menu du plugin (réinstaller, GitHub, désinstaller).
  // Ailleurs, pas de menu contextuel « navigateur » dans une application desktop.
  document.addEventListener("contextmenu", (e) => {
    const target = e.target as HTMLElement;
    if (target.closest("input, .notes, .toast__msg, .modal__text")) return;
    e.preventDefault();
    const cardEl = target.closest<HTMLElement>(".card[data-id]");
    const plugin = cardEl && !state.ops.has(cardEl.dataset.id!) ? findPlugin(cardEl.dataset.id!) : undefined;
    if (plugin) openMenu(cardEl!, plugin, { x: e.clientX, y: e.clientY });
  });
}

// ───────────── Démarrage ─────────────

export async function start() {
  document.body.innerHTML = shell();
  bindEvents();
  renderGrid();
  renderStatus();

  const [version, settings] = await Promise.all([
    appVersion().catch(() => "?"),
    api.getSettings().catch((e) => {
      toast({ kind: "error", title: "Paramètres illisibles", message: asError(e).message });
      return null;
    }),
  ]);
  state.version = version;
  if (settings) state.settings = settings;
  applyTheme(state.settings.theme);
  await api.onProgress(onProgress);

  void refresh();
  if (state.settings.checkLauncherUpdates) void checkLauncher();
  else {
    state.updater = { kind: "disabled" };
    renderStatus();
  }
}
