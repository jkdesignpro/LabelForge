// LabelForge: state and helpers shared by every part of the user interface.
// Free software under the GNU AGPL v3 or later.

export const TAURI = window.__TAURI__;

// Commands that open windows or file dialogs belong to the desktop app; all
// others go to the shared Rust core (`labelforge_data::app`), which the dev
// server offers too.
const NATIVE = ['open_label', 'pick_save', 'export_file', 'export_binary', 'pick_file', 'pick_folder', 'print_page', 'files_to_open'];
export async function call(cmd, args = {}) {
  if (TAURI) return NATIVE.includes(cmd) ? TAURI.core.invoke(cmd, args) : TAURI.core.invoke('api', { cmd, args });
  const r = await fetch('/api/' + cmd, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
}

/** Error text without the "Error:" a browser adds. */
export const why = (e) => (e && e.message) || String(e);

export const $ = (s, el = document) => el.querySelector(s);
export const $$ = (s, el = document) => [...el.querySelectorAll(s)];
export const MM_PX = 96 / 25.4; // CSS pixels per millimetre at 100%

export function esc(s) {
  return String(s ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}

let said = 0;
/** Show a line in the status bar. A drawing passes the time it began: it
 *  does not wipe out a message that came while it was still on its way. */
export function status(msg, isErr = false, drawingSince) {
  if (drawingSince === undefined) said = performance.now();
  else if (said > drawingSince) return;
  const s = $('#status');
  s.textContent = msg;
  s.className = 'status' + (isErr ? ' err' : '');
}

/** Yes/no question. (In the desktop app window.confirm does not wait.) */
export async function ask(msg) {
  if (TAURI?.dialog?.ask) return TAURI.dialog.ask(msg, { title: 'LabelForge', kind: 'warning' });
  return window.confirm(msg);
}

export function download(name, data, type) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([data], { type }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

/** Save text where the user chooses. */
export async function exportText(name, ext, contents, type) {
  if (!TAURI) { download(name, contents, type); return; }
  try {
    const p = await call('export_file', { name, ext, contents });
    if (p) status('Saved ' + p);
  } catch (e) { status(why(e), true); }
}

/** Small per-computer memory (last printer, recent files...). */
export const remember = {
  get(key, fallback) {
    try { return JSON.parse(localStorage.getItem('lf.' + key)) ?? fallback; } catch (e) { return fallback; }
  },
  set(key, v) {
    try { localStorage.setItem('lf.' + key, JSON.stringify(v)); } catch (e) { /* private window or full */ }
  },
};

export const blankLabel = () => ({
  schema: 1, name: 'Untitled', width_mm: 100, height_mm: 50, corner_radius_mm: 2, dpi: 600, objects: [], variables: [], layers: [],
});

export const state = {
  label: blankLabel(),
  path: null,
  part: '', // the part of the label being designed: '' front, 'back', 'header' or 'tail'
  sel: null, // primary selected object id (its properties are shown)
  multi: new Set(), // every selected object id (includes sel)
  dirty: false,
  undo: [], redo: [],
  zoom: 4,
  fit: true,
  errors: [], warnings: [],
  sms: null, // SMS-R1 check of the last render
  boxes: {}, // id -> placed box from the last render
  values: {}, // variable values in the designer preview
  counters: {}, // next value of each global counter (preview)
  data: null, // loaded records: { columns, rows, total, cur, off }
  connections: [],
  printers: [],
  // Names of the scales set up on this computer.
  scales: [],
};

// Filled at start-up from the core.
export const catalog = { symbologies: [], ribbons: [], tapes: [] };

export const obj = (id) => state.label.objects.find((o) => o.id === id);
/** On the part of the label that is being designed. */
export const onPart = (o) => (o.part || '') === state.part;
export const here = () => state.label.objects.filter(onPart);
export const selected = () => state.label.objects.filter((o) => state.multi.has(o.id));
export const layerOf = (o) => (o.layer ? (state.label.layers || []).find((l) => l.name === o.layer) : null);
/** Locked itself or by its layer: cannot be moved or deleted. */
export const isLocked = (o) => o.locked || !!layerOf(o)?.locked;

let used = new Set();
export function newId(prefix) {
  let i = 1;
  while (obj(prefix + i) || used.has(prefix + i)) i++;
  return prefix + i;
}
/** Several new ids at once, before the objects are in the label. */
export function newIds(prefixes) {
  used = new Set();
  const out = prefixes.map((p) => { const id = newId(p); used.add(id); return id; });
  used = new Set();
  return out;
}

export const round2 = (v) => Math.round(v * 100) / 100;
