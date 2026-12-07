// Icônes linéaires monochromes (currentColor).
const svg = (paths: string, size = 16) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;

export const icons = {
  minimize: svg('<path d="M6 12h12"/>'),
  maximize: svg('<rect x="6" y="6" width="12" height="12" rx="2"/>'),
  close: svg('<path d="M7 7l10 10M17 7L7 17"/>'),
  settings: svg(
    '<path d="M4 7h10M18 7h2M4 17h4M12 17h8"/><circle cx="16" cy="7" r="2"/><circle cx="10" cy="17" r="2"/>',
  ),
  refresh: svg('<path d="M19.5 9A8 8 0 0 0 5.2 7.2L4 8.5"/><path d="M4 4v4.5h4.5"/><path d="M4.5 15a8 8 0 0 0 14.3 1.8l1.2-1.3"/><path d="M20 20v-4.5h-4.5"/>'),
  folder: svg('<path d="M3.5 7.5a2 2 0 0 1 2-2h3.8l2 2h7.2a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>'),
  more: svg('<circle cx="6" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="18" cy="12" r="1"/>'),
  notes: svg('<path d="M7 3.5h7l4 4v13H7z"/><path d="M14 3.5v4h4M10 12.5h5M10 16h5"/>'),
  check: svg('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
  download: svg('<path d="M12 4.5v10M7.5 10.5l4.5 4.5 4.5-4.5M5.5 19.5h13"/>'),
  update: svg('<path d="M12 19.5v-10M7.5 13.5L12 9l4.5 4.5M5.5 4.5h13"/>'),
  external: svg('<path d="M14 5h5v5M19 5l-8 8M18 14v5H5V6h5"/>'),
  trash: svg('<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>'),
  reinstall: svg('<path d="M4.5 12a7.5 7.5 0 0 1 13-5.1L19 8.5M19 4v4.5h-4.5M19.5 12a7.5 7.5 0 0 1-13 5.1L5 15.5M5 20v-4.5h4.5"/>'),
  github: svg('<path d="M9 19c-4.3 1.4-4.3-2.5-6-3m12 5v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1.1-.3-3.5 1.3a12.3 12.3 0 0 0-6.2 0C6.5 2.8 5.4 3.1 5.4 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21"/>'),
  alert: svg('<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v5.5M12 16.4v.1"/>'),
  info: svg('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.6v.1"/>'),
  shield: svg('<path d="M12 3.5l7 2.5v5.5c0 4.5-3 7.8-7 9-4-1.2-7-4.5-7-9V6z"/>'),
};
