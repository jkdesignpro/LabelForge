// LabelForge stock, symbols, templates and settings dialogs.
// Free software under the GNU AGPL v3 or later.

import { $, $$, TAURI, ask, blankLabel, call, catalog, esc, state, status, why } from './core.js';
import { forgetRecent, mutate, openPath, recentFiles, startFrom } from './app.js';
import { openConnections } from './data.js';
import { renderMakerButtons } from './makers.js';
import { renderRules, renderRuleState } from './rules.js';
import { renderUsers } from './users.js';
import { mailFor, saveMail } from './queue.js';
import { renderScales } from './scales.js';
import { ROLLS, SHEETS, SMS_R1 } from './stock.js';
import { SYMBOLS } from './symbols.js';
import { TEMPLATES } from './templates.js';

// ---------- stock and symbol libraries ----------
const SHEET_FIELDS = [['page_width_mm', 'Page width mm'], ['page_height_mm', 'Page height mm'], ['columns', 'Across'], ['rows', 'Down'],
  ['left_mm', 'Left margin mm'], ['top_mm', 'Top margin mm'], ['pitch_x_mm', 'Across pitch mm'], ['pitch_y_mm', 'Down pitch mm']];
function renderStockForm() {
  const L = state.label;
  const cur = L.sheet ? 'sheet:' + (SHEETS.findIndex((x) => x.name === L.sheet.name)) : 'roll';
  $('#stocklist').innerHTML = `<optgroup label="Rolls (one label per page)"><option value="roll">Roll, keep current size (${L.width_mm} x ${L.height_mm} mm)</option>
    ${ROLLS.map(([n], i) => `<option value="roll:${i}">${esc(n)}</option>`).join('')}</optgroup>
    <optgroup label="Rebo SMS-R1 tape (103 mm wide)">${SMS_R1.map(([n], i) => `<option value="sms:${i}">${esc(n)}</option>`).join('')}</optgroup>
    <optgroup label="Sheets">${SHEETS.map((x, i) => `<option value="sheet:${i}" ${cur === 'sheet:' + i ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}
    <option value="custom" ${L.sheet && cur === 'sheet:-1' ? 'selected' : ''}>Custom sheet…</option></optgroup>`;
  if (!L.sheet) $('#stocklist').value = 'roll';
  $('#sheetfields').innerHTML = L.sheet
    ? `<label>Name <input data-sh="name" value="${esc(L.sheet.name)}"></label>` + SHEET_FIELDS.map(([k, t]) => `<label>${t} <input type="number" step="0.01" min="0" data-sh="${k}" value="${L.sheet[k]}"></label>`).join('') +
      `<label class="check">Fill down first <input type="checkbox" data-sh="down_first" ${L.sheet.down_first ? 'checked' : ''}></label>
       <p class="hint">${L.sheet.columns * L.sheet.rows} labels of ${L.width_mm} x ${L.height_mm} mm per page.</p>`
    : '';
}
$('#stockpick').onclick = () => { renderStockForm(); $('#stockdlg').showModal(); };
$('#stocklist').onchange = (e) => {
  const v = e.target.value;
  mutate((l) => {
    if (v === 'roll') l.sheet = null;
    else if (v.startsWith('roll:')) { const [, w, h] = ROLLS[+v.slice(5)]; l.sheet = null; l.width_mm = w; l.height_mm = h; }
    else if (v.startsWith('sms:')) { const [, w, h] = SMS_R1[+v.slice(4)]; Object.assign(l, { sheet: null, width_mm: w, height_mm: h, model: 'sms-r1', dpi: 300, tape: l.tape || catalog.tapes[0]?.name || '' }); }
    else if (v === 'custom') l.sheet = { name: 'Custom sheet', page_width_mm: 210, page_height_mm: 297, columns: 2, rows: 5, left_mm: 5, top_mm: 10, pitch_x_mm: l.width_mm + 2, pitch_y_mm: l.height_mm + 2, down_first: false, ...(l.sheet || {}), name: 'Custom sheet' };
    else { const st = SHEETS[+v.slice(6)]; l.sheet = { ...st.sheet }; l.width_mm = st.w; l.height_mm = st.h; }
  });
  renderStockForm();
};
$('#sheetfields').addEventListener('change', (e) => {
  const k = e.target.dataset.sh;
  if (!k) return;
  let v = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
  if (e.target.type === 'number') { v = parseFloat(v); if (!isFinite(v) || v < 0) return; if (k === 'columns' || k === 'rows') v = Math.max(1, Math.round(v)); }
  mutate((l) => { l.sheet[k] = v; });
  renderStockForm();
});

export function renderStockName() {
  const L = state.label;
  const same = (list) => list.find(([, w, h]) => w === L.width_mm && h === L.height_mm)?.[0];
  $('#stockname').value = L.sheet ? L.sheet.name : (L.model === 'sms-r1' ? same(SMS_R1) : same(ROLLS)) || '';
}

// ---------- recolouring drawings ----------
export const svgUri = (svg) => {
  // In pieces: a big drawing is too many arguments for one call.
  const bytes = new TextEncoder().encode(svg);
  let s = '';
  for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return 'data:image/svg+xml;base64,' + btoa(s);
};
function svgText(uri) {
  const [head, body] = [uri.slice(0, uri.indexOf(',')), uri.slice(uri.indexOf(',') + 1)];
  return head.includes(';base64') ? new TextDecoder().decode(Uint8Array.from(atob(body), (c) => c.charCodeAt(0))) : decodeURIComponent(body);
}
const WHITE = /^(white|#fff|#ffffff|rgb\(\s*255\s*,\s*255\s*,\s*255\s*\))$/i;
const SKIP = /^(none|transparent|inherit|url\(.*)$/i;
/** Give a drawing one colour. White parts stay white, as in a pictogram. */
export function recolour(uri, color) {
  if (!uri.startsWith('data:image/svg')) return uri;
  const doc = new DOMParser().parseFromString(svgText(uri), 'image/svg+xml');
  const root = doc.documentElement;
  if (root.nodeName !== 'svg' || doc.querySelector('parsererror')) return uri;
  // Marks what was coloured here before, so white ink can change again.
  const MARK = 'data-lf';
  const paint = (el, prop, value) => {
    const mine = (el.getAttribute(MARK) || '').split(' ');
    if (SKIP.test(value) || (WHITE.test(value) && !mine.includes(prop))) return value;
    if (!mine.includes(prop)) el.setAttribute(MARK, [...mine, prop].join(' ').trim());
    return color;
  };
  if (!root.hasAttribute('fill') && !/(^|;)\s*fill\s*:/.test(root.getAttribute('style') || '')) root.setAttribute('fill', '#000000');
  for (const el of [root, ...root.querySelectorAll('*')]) {
    for (const p of ['fill', 'stroke', 'stop-color']) if (el.hasAttribute(p)) el.setAttribute(p, paint(el, p, el.getAttribute(p).trim()));
    const st = el.getAttribute('style');
    if (st) el.setAttribute('style', st.replace(/(^|;)\s*(fill|stroke|stop-color)\s*:\s*([^;]+)/g, (m, a, p, v) => `${a}${p}:${paint(el, p, v.trim())}`));
    if (el.localName === 'style') {
      el.textContent = el.textContent.replace(/(^|[;{\s])(fill|stroke|stop-color)\s*:\s*([^;}]+)/g, (m, a, p, v) => (SKIP.test(v.trim()) || WHITE.test(v.trim()) ? m : `${a}${p}:${color}`));
    }
  }
  return svgUri(new XMLSerializer().serializeToString(doc));
}

// ---------- symbols ----------
let icons = null; // [name, category, search words, outline] rows, loaded when needed
let mine = null; // files in the user's symbol folders
let symDone = null, symMax = 0;
const iconSvg = (d) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="${d}"/></svg>`;
export async function openSymbols(done) {
  symDone = done;
  $('#symerr').textContent = '';
  const sms = state.label.model === 'sms-r1';
  const hex = (c) => '#' + c.map((v) => v.toString(16).padStart(2, '0')).join('');
  $('#symcolour').innerHTML = `<option value="">As drawn</option>${sms
    ? catalog.ribbons.map((r) => `<option value="${hex(r.rgb)}">${esc(r.name)} ribbon</option>`).join('')
    : [['#000000', 'Black'], ['#ffffff', 'White'], ['#c8102e', 'Red'], ['#1f5fa8', 'Blue'], ['#00843d', 'Green'], ['#ffb81c', 'Yellow']].map(([v, n]) => `<option value="${v}">${n}</option>`).join('')}`;
  $('#symadd').style.display = TAURI ? '' : 'none';
  mine = null;
  $('#symfind').value = '';
  if (!$('#symdlg').open) $('#symdlg').showModal();
  $('#symfind').focus();
  fillGroups();
  renderSymbols();
  try { mine = await call('list_symbols'); } catch (e) { mine = []; $('#symerr').textContent = why(e); }
  fillGroups();
  renderSymbols();
}
async function loadIcons() {
  if (icons) return;
  const r = await fetch('icons.json');
  if (!r.ok) throw new Error('The icon library is missing from this installation');
  icons = await r.json();
}
/** Everything that can be picked: { name, group, words, svg | path }. */
function symbolList() {
  const from = $('#symfrom').value;
  const out = [];
  if (from !== 'icons' && from !== 'mine') for (const s of SYMBOLS) out.push({ name: s.name, group: s.group, words: s.words || '', svg: s.svg });
  if (from !== 'icons' && from !== 'built') for (const f of mine || []) out.push({ name: f.name, group: f.group, words: '', path: f.path });
  if (icons && (from === 'icons' || from === '')) for (const [name, group, words, d] of icons) out.push({ name, group: 'Icons: ' + group, words, d });
  return out;
}
function fillGroups() {
  const sel = $('#symgroup'), was = sel.value;
  const count = new Map();
  for (const s of symbolList()) count.set(s.group, (count.get(s.group) || 0) + 1);
  sel.innerHTML = `<option value="">All groups</option>${[...count].map(([g, n]) => `<option value="${esc(g)}">${esc(g)} (${n})</option>`).join('')}`;
  sel.value = count.has(was) ? was : '';
}
let shown = [];
const PAGE = 240;
function renderSymbols(more = false) {
  symMax = more ? symMax + PAGE : PAGE;
  const words = $('#symfind').value.toLowerCase().split(/\s+/).filter(Boolean);
  const group = $('#symgroup').value;
  const rank = (s) => (words.length && s.name.toLowerCase().startsWith(words[0]) ? 0 : 1);
  let hits = symbolList().filter((s) => (!group || s.group === group) && words.every((w) => `${s.name} ${s.group} ${s.words}`.toLowerCase().includes(w)));
  // Whole-name matches first, keeping LabelForge's own ahead of the icons.
  if (words.length) hits = hits.map((s, i) => [rank(s), i, s]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map((x) => x[2]);
  shown = hits.slice(0, symMax);
  let g = null, h = '';
  shown.forEach((s, i) => {
    if (!words.length && s.group !== g) { g = s.group; h += `<h4>${esc(g)}</h4>`; }
    h += `<button type="button" data-sym="${i}" title="${esc(s.name)} (${esc(s.group)})"><img alt="" ${s.path ? `data-path="${esc(s.path)}"` : `src="${svgUri(s.svg || iconSvg(s.d))}"`}>${esc(s.name)}</button>`;
  });
  if (hits.length > shown.length) h += `<button type="button" class="more" id="symmore">Show more (${hits.length - shown.length} left)</button>`;
  $('#symgrid').innerHTML = h || `<p class="hint">${$('#symfrom').value === 'mine' ? 'No symbols of your own yet. Add a picture, or choose symbol folders in Settings.' : 'Nothing found.'}</p>`;
  if ($('#symmore')) $('#symmore').onclick = () => { const y = $('#symgrid').scrollTop; renderSymbols(true); $('#symgrid').scrollTop = y; };
  for (const img of $$('#symgrid img[data-path]')) watch.observe(img);
}
// Read the user's pictures only when they scroll into view.
const watch = new IntersectionObserver((list) => {
  for (const { isIntersecting, target } of list) {
    if (!isIntersecting) continue;
    watch.unobserve(target);
    call('read_symbol', { path: target.dataset.path }).then((uri) => { target.src = uri; }).catch((e) => { target.parentElement.title = why(e); });
  }
});
$('#symfrom').onchange = async (e) => {
  if (e.target.value === 'icons' || e.target.value === '') try { await loadIcons(); } catch (err) { $('#symerr').textContent = why(err); }
  $('#symgroup').value = '';
  fillGroups();
  renderSymbols();
};
$('#symgroup').onchange = () => renderSymbols();
let findTimer = 0;
$('#symfind').addEventListener('input', () => {
  clearTimeout(findTimer);
  findTimer = setTimeout(async () => {
    // Searching everything includes the icon library.
    if (!icons && $('#symfrom').value === '' && $('#symfind').value.trim()) { try { await loadIcons(); fillGroups(); } catch (e) { $('#symerr').textContent = why(e); } }
    renderSymbols();
  }, 150);
});
$('#symfind').addEventListener('keydown', (e) => { if (e.key === 'Enter') e.preventDefault(); });
$('#symgrid').addEventListener('click', async (e) => {
  const b = e.target.closest('[data-sym]');
  if (!b) return;
  const s = shown[+b.dataset.sym];
  try {
    let uri = s.path ? await call('read_symbol', { path: s.path }) : svgUri(s.svg || iconSvg(s.d));
    if ($('#symcolour').value) uri = recolour(uri, $('#symcolour').value);
    $('#symdlg').close();
    symDone(uri, s.name);
  } catch (err) { $('#symerr').textContent = why(err); }
});
$('#symadd').onclick = async () => {
  try {
    const p = await call('pick_file', { kind: 'picture' });
    if (!p) return;
    await call('add_symbol', { path: p });
    mine = await call('list_symbols');
    $('#symfrom').value = 'mine';
    fillGroups();
    renderSymbols();
  } catch (e) { $('#symerr').textContent = why(e); }
};
$('#symfolders').onclick = () => openSettings(() => openSymbols(symDone));

// ---------- start: templates and recent labels ----------
let starts = [];
let shop = [];
/** The labels of the labels folder, to open from the start dialog. */
function renderShop() {
  const q = $('#shopfind').value.trim().toLowerCase();
  const list = shop.filter((l) => !q || `${l.group} ${l.name}`.toLowerCase().includes(q));
  let group = '', h = '';
  for (const [i, l] of shop.entries()) {
    if (!list.includes(l)) continue;
    if (l.group !== group) { group = l.group; h += `<li class="group">${esc(group)}</li>`; }
    h += `<li data-shop="${i}" title="${esc(l.path)}">${esc(l.name)}${l.approved === false ? ' <small class="hint">not approved</small>' : ''}</li>`;
  }
  $('#shoplabels').innerHTML = h || `<li class="group">${shop.length ? 'Nothing found.' : 'No labels yet, or no labels folder is set in Settings.'}</li>`;
  $('#shopfind').hidden = shop.length < 8;
}
$('#shopfind').addEventListener('input', renderShop);
$('#shoplabels').addEventListener('click', async (e) => {
  const i = e.target.closest('[data-shop]')?.dataset.shop;
  if (i !== undefined && (await openPath(shop[+i].path))) $('#startdlg').close();
});
export async function openStart() {
  let own = [];
  try { own = await call('list_templates'); } catch (e) { status(why(e), true); }
  starts = [
    { name: 'Blank label', note: `${state.label.width_mm} x ${state.label.height_mm} mm`, label: () => ({ ...blankLabel(), width_mm: state.label.width_mm, height_mm: state.label.height_mm, corner_radius_mm: state.label.corner_radius_mm, dpi: state.label.dpi, model: state.label.model || '', tape: state.label.tape || '' }) },
    ...own.map((t) => ({ name: t.name, note: 'My template', label: () => call('read_label', { path: t.path }) })),
    { name: 'Machine shop part tag', note: '100 x 50 mm', label: async () => JSON.parse(await call('example_label')) },
    ...TEMPLATES.map((t) => ({ name: t.name, note: `${t.label.width_mm} x ${t.label.height_mm} mm`, label: () => structuredClone(t.label) })),
  ];
  renderMakerButtons();
  const recent = recentFiles();
  $('#recent').innerHTML = recent.length ? recent.map((r, i) => `<li data-recent="${i}" title="${esc(r.path)}">${esc(r.name)}</li>`).join('') : `<li class="hint">${TAURI ? 'Labels you open or save show here.' : ''}</li>`;
  $('#tplgrid').innerHTML = starts.map((t, i) => `<button type="button" data-tpl="${i}"><span class="thumb"></span><b>${esc(t.name)}</b><small>${esc(t.note)}</small></button>`).join('');
  $('#startdlg').showModal();
  $('#shopfind').value = '';
  call('get_settings').then((s) => (s.labels_dir ? call('list_labels') : [])).then((l) => { shop = l; renderShop(); }).catch(() => { shop = []; renderShop(); });
  starts.forEach(async (t, i) => {
    try {
      const label = await t.label();
      const counters = Object.fromEntries(label.variables.filter((v) => v.source === 'global').map((v) => [v.counter, 1]));
      const r = await call('render', { req: { label, inputs: {}, index: 0, outline: true, counters } });
      $(`[data-tpl="${i}"] .thumb`).innerHTML = r.svg;
    } catch (e) { /* no picture */ }
  });
}
$('#tplgrid').addEventListener('click', async (e) => {
  const b = e.target.closest('[data-tpl]');
  if (!b) return;
  try {
    const t = starts[+b.dataset.tpl];
    const label = await t.label();
    if (t.name !== 'Blank label') label.name = t.name;
    if (await startFrom(label)) $('#startdlg').close();
  } catch (err) { status(why(err), true); }
});
$('#recent').addEventListener('click', async (e) => {
  const i = e.target.dataset.recent;
  if (i === undefined) return;
  const r = recentFiles()[+i];
  $('#startdlg').close();
  if (!(await openPath(r.path)) && $('#status').classList.contains('err')) forgetRecent(r.path);
});
$('#savetpl').onclick = async () => {
  try {
    await call('save_template', { name: state.label.name, label: state.label });
    $('#startdlg').close();
    status(`Saved "${state.label.name}" as a template`);
  } catch (e) { status(why(e), true); $('#startdlg').close(); }
};

// ---------- settings ----------
let set = null, setDone = null, setTimer = 0;
const FOLDERS = [
  ['labels_dir', 'Labels folder', 'For the print station and for printing by name. Sub-folders become groups.'],
  ['library_dir', 'My library', 'Your own symbols and templates. A shared folder gives everyone the same ones.'],
  ['counter_dir', 'Counters', 'Point several computers at one shared folder and they never use a number twice.'],
  ['history_dir', 'Print history', ''],
];
function renderSettings() {
  const row = (k, name, hint) => `<label>${name} <span class="row"><input data-s="${k}" value="${esc(set[k] || '')}" placeholder="${esc(set.defaults[k] || 'not set')}">${TAURI ? `<button type="button" class="small" data-browse="${k}">Browse…</button>` : ''}</span></label>${hint ? `<p class="hint">${hint}</p>` : ''}`;
  $('#setfolders').innerHTML = FOLDERS.map((f) => row(...f)).join('') +
    `<label>Symbol folders <textarea data-s="symbol_dirs" rows="3" placeholder="One folder per line">${esc(set.symbol_dirs.join('\n'))}</textarea></label>
     <p class="hint">Folders with your own SVG, PNG or JPEG files, on this computer or the network. Sub-folders become groups. ${TAURI ? '<button type="button" class="small" id="addsymdir">Add a folder…</button>' : ''}</p>`;
  $('#setshare').innerHTML = `<label class="check">Share printers <input type="checkbox" data-s="share" ${set.share ? 'checked' : ''}></label>
    <p class="hint">Lets LabelForge on other computers, and your own programs, print on the printers set up here. The traffic is not encrypted: use it only on a network you trust.</p>
    <label>Port <input type="number" min="1" max="65535" data-s="share_port" value="${set.share_port || set.defaults.share_port}"></label><div id="sharestate"></div>
    <label class="check">Watch a folder <input type="checkbox" data-s="watch" ${set.watch ? 'checked' : ''}></label>
    ${row('watch_dir', 'Watched folder', 'Other software drops a CSV or JSON file here and LabelForge prints it. The labels come from the labels folder.')}`;
  const odoos = set.connections.filter((c) => c.kind === 'odoo').map((c) => c.name);
  $('#setodoo').innerHTML = `<label>Connection <span class="row"><select data-s="odoo_connection"><option value="">${odoos.length ? 'Choose…' : 'No Odoo connection yet'}</option>${odoos.map((n) => `<option ${n === set.odoo_connection ? 'selected' : ''}>${esc(n)}</option>`).join('')}</select><button type="button" class="small" id="odooconn">Connections…</button></span></label>
    <label>This computer is called <input data-s="station" value="${esc(set.station || '')}" placeholder="${esc(set.defaults.station)}"></label>
    <label class="check">Print jobs from Odoo <input type="checkbox" data-s="odoo_jobs" ${set.odoo_jobs ? 'checked' : ''}></label>
    <p class="hint">A Print label button in Odoo on products, lots, transfers and orders, for the printers of this computer. Needs the LabelForge app in Odoo (Odoo.sh or your own server, see docs/ODOO.md) and the labels folder.</p><div id="odoostate"></div>`;
  $('#odooconn').onclick = () => openConnections(set.odoo_connection, 'odoo');
  renderRules(set);
  renderUsers(set);
  mailFor(set);
  renderScales(set);
  $('#setversions').innerHTML = `<p class="hint">Each save of a label in the labels folder is kept as a version: see who changed what, and go back. Open them with Versions… in the designer.</p>
    <label class="check">Print only approved labels <input type="checkbox" data-s="require_approval" ${set.require_approval ? 'checked' : ''}></label>
    <p class="hint">The print station, Odoo, the watched folder and other programs then print the newest approved version of a label, also when someone has changed the label since. A label without an approved version does not print there.</p>
    <label class="check">Approved by someone else <input type="checkbox" data-s="approve_other" ${set.approve_other ? 'checked' : ''}></label>
    <p class="hint">A version cannot be approved by the person who saved it. Needs users.</p>`;
  if ($('#addsymdir')) $('#addsymdir').onclick = async () => { const d = await call('pick_folder'); if (d) { set.symbol_dirs.push(d); renderSettings(); renderShare(); } };
}
async function renderShare() {
  const s = await call('share_status');
  $('#sharestate').innerHTML = s.error ? `<p class="err">${esc(s.error)}</p>`
    : s.running ? `<label>Address <input readonly value="${esc(s.address || 'this computer')}  port ${s.port}"></label><label>Access key <span class="row"><input readonly value="${esc(s.key)}"><button type="button" class="small" id="newkey">New key</button></span></label>
      <label>Phone or browser <span class="row"><input readonly id="phoneurl" value="http://${esc(s.address || 'address-of-this-computer')}:${s.port}/">${s.key && s.address ? '<button type="button" class="small" id="phoneqr">QR code</button>' : ''}</span></label>
      <p class="hint">Open this address on a phone, a tablet or another computer on the same network. The page prints the labels and forms of the labels folder on the printers of this computer, and asks for the access key once.</p><div id="phoneqrbox"></div>` : '';
  if ($('#phoneqr')) $('#phoneqr').onclick = async () => {
    const box = $('#phoneqrbox');
    if (box.innerHTML) { box.innerHTML = ''; return; }
    // The key goes after the #: browsers keep that part to themselves.
    const data = `${$('#phoneurl').value}#key=${encodeURIComponent(s.key)}`;
    const qr = { id: 'qr', name: '', x_mm: 3, y_mm: 3, w_mm: 44, h_mm: 44, rotation: 0, locked: false, kind: { type: 'barcode', symbology: 'qr', data, show_text: false, text_size_pt: 8, qr_ecc: '', columns: 0, maxi_mode: 0, maxi_primary: '', quiet_zone: false, color: '#000000' } };
    try {
      const r = await call('render', { req: { label: { ...blankLabel(), width_mm: 50, height_mm: 50, corner_radius_mm: 0, objects: [qr] }, inputs: {}, index: 0, outline: false, counters: {}, record: {} } });
      box.innerHTML = `${r.svg}<p class="hint">Scan it with the camera of the phone: the page opens ready to print. The code holds the access key, so do not leave it on the screen or print it for everyone.</p>`;
    } catch (e) { box.innerHTML = `<p class="err">${esc(why(e))}</p>`; }
  };
  if ($('#newkey')) $('#newkey').onclick = async () => { if (await ask('Make a new key? Every computer that uses the old key must get the new one.')) { await call('new_share_key'); renderShare(); } };
  renderLog(s);
}
function renderLog(s) {
  $('#odoostate').innerHTML = s.odoo_error ? `<p class="err">${esc(s.odoo_error)}</p>` : !s.odoo ? ''
    : s.odoo.error ? `<p class="err">Odoo: ${esc(s.odoo.error)}</p>` : `<p class="ok">${s.odoo.connected ? 'Connected to Odoo, waiting for print jobs.' : 'Connecting to Odoo…'}</p>`;
  renderRuleState(s);
  $('#watchlog').innerHTML = s.log.length ? `<table>${s.log.map((l) => `<tr><td>${esc(l.time)}</td><td class="${l.ok ? '' : 'err'}">${esc(l.text)}</td></tr>`).join('')}</table>` : '';
}
async function renderCounters() {
  const list = await call('list_counters');
  $('#setcounters').innerHTML = list.length ? list.map(([n, next]) => `<label>${esc(n)} <span class="row"><input type="number" value="${next}" data-was="${next}"><button type="button" class="small" data-counter="${esc(n)}">Set</button></span></label>`).join('') : '<p class="hint">No shared counters yet. They appear here once a label uses one.</p>';
}
export async function openSettings(done) {
  setDone = typeof done === 'function' ? done : null;
  $('#seterr').textContent = '';
  try {
    set = await call('get_settings');
    renderSettings();
    $('#setdlg').showModal();
    $('#setabout').textContent = `LabelForge ${await call('version')}. Free software under the GNU AGPL v3 or later. Icon library: Material Design Icons (Apache 2.0).`;
    await Promise.all([renderShare(), renderCounters()]);
    clearInterval(setTimer);
    setTimer = setInterval(() => call('share_status').then(renderLog).catch(() => {}), 2000);
  } catch (e) { $('#seterr').textContent = why(e); if (!$('#setdlg').open) status(why(e), true); }
}
$('#setdlg').addEventListener('change', (e) => {
  const k = e.target.dataset.s;
  if (!k) return;
  const v = e.target.type === 'checkbox' ? e.target.checked : e.target.value.trim();
  set[k] = k === 'symbol_dirs' ? v.split('\n').map((x) => x.trim()).filter(Boolean) : k === 'share_port' || k === 'lock_minutes' ? parseInt(v, 10) || 0 : v;
});
$('#setdlg').addEventListener('click', async (e) => {
  const { browse, counter } = e.target.dataset;
  try {
    if (browse) { const d = await call('pick_folder'); if (d) { set[browse] = d; e.target.previousElementSibling.value = d; } }
    if (counter) {
      const el = e.target.previousElementSibling;
      const next = parseInt(el.value, 10);
      if (!isFinite(next)) return;
      const back = next < +el.dataset.was ? ' Numbers that were already printed can then come out again.' : '';
      if (await ask(`Set the next number of '${counter}' to ${next}?${back}`)) await call('set_counter', { name: counter, next });
      await renderCounters();
    }
  } catch (err) { $('#seterr').textContent = why(err); }
});
$('#setsave').onclick = async () => {
  const m = $('#seterr');
  try {
    if (set.watch && !set.labels_dir) throw new Error('Choose the labels folder too: watched files name the label to print');
    if (set.odoo_jobs && !set.labels_dir) throw new Error('Choose the labels folder too: Odoo prints the labels that are in it');
    if (set.require_approval && !set.labels_dir) throw new Error('Choose the labels folder too: approval is for the labels that are in it');
    if (set.odoo_jobs && !set.odoo_connection) throw new Error('Choose the Odoo connection to print jobs from');
    if (set.odoo_rules.some((r) => r.on) && !set.odoo_connection) throw new Error('Choose the Odoo connection for the rules');
    if (set.odoo_rules.some((r) => r.on) && !set.labels_dir) throw new Error('Choose the labels folder too: the rules print the labels that are in it');
    await saveMail(set);
    const { defaults, printers, connections, scales, ...settings } = set;
    await call('save_settings', { settings });
    set = await call('get_settings');
    renderSettings();
    await Promise.all([renderShare(), renderCounters()]);
    document.dispatchEvent(new Event('lf-users'));
    m.className = 'ok'; m.textContent = 'Saved.';
  } catch (e) { m.className = 'err'; m.textContent = why(e); }
};
// A user was added, changed or removed while the settings were open.
document.addEventListener('lf-users', () => { if ($('#setdlg').open) renderUsers(set); });
// A connection was added while the settings were open.
$('#conndlg').addEventListener('close', () => {
  if (!$('#setdlg').open) return;
  set.connections = state.connections;
  const odoos = set.connections.filter((c) => c.kind === 'odoo');
  if (!set.odoo_connection && odoos.length === 1) set.odoo_connection = odoos[0].name;
  renderSettings();
  renderShare();
});
$('#setdlg').addEventListener('close', () => { clearInterval(setTimer); const f = setDone; setDone = null; if (f) f(); });
