// LabelForge designer. Free software under the GNU AGPL v3 or later.
// Talks to the Rust core through `call()`: Tauri commands in the desktop app,
// or the dev server's /api in a browser.

import { ROLLS, SHEETS } from './stock.js';
import { SYMBOLS } from './symbols.js';

const TAURI = window.__TAURI__;
const call = async (cmd, args = {}) => {
  if (TAURI) return TAURI.core.invoke(cmd, args);
  const body = ['render', 'render_run', 'render_pages'].includes(cmd) ? args.req : args;
  const r = await fetch('/api/' + cmd, { method: 'POST', body: JSON.stringify(body) });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
};

const $ = (s) => document.querySelector(s);
const MM_PX = 96 / 25.4; // CSS pixels per millimetre at 100%

// Filled from the core at start-up: [{key, name, group, example}].
let SYMBOLOGIES = [];
const SYM_GROUPS = { linear: 'Linear', retail: 'Retail (EAN/UPC)', gs1: 'GS1', two_d: '2D', stacked: 'Stacked', hibc: 'HIBC (health)', postal: 'Postal', other: 'Other' };
const symName = (key) => (SYMBOLOGIES.find((s) => s.key === key) || { name: key }).name;
const symInfo = (key) => SYMBOLOGIES.find((s) => s.key === key) || { key, name: key, group: 'other', example: '' };
// Common GS1 Application Identifiers for the data helper.
const GS1_AIS = [
  ['00', 'SSCC (18 digits)'], ['01', 'GTIN (14 digits)'], ['02', 'GTIN of contents'], ['10', 'Batch / lot'],
  ['11', 'Production date YYMMDD'], ['13', 'Packaging date YYMMDD'], ['15', 'Best before YYMMDD'],
  ['17', 'Expiry date YYMMDD'], ['20', 'Variant'], ['21', 'Serial number'], ['22', 'Consumer product variant'],
  ['30', 'Count of items'], ['37', 'Count of trade items'], ['240', 'Additional product ID'],
  ['241', 'Customer part number'], ['250', 'Secondary serial'], ['3100', 'Net weight kg (0 dp)'],
  ['3102', 'Net weight kg (2 dp)'], ['3300', 'Gross weight kg'], ['400', 'Customer order number'],
  ['410', 'Ship to GLN'], ['420', 'Ship to postcode'], ['7003', 'Expiry date and time'], ['8004', 'GIAI asset ID'],
];


const blankLabel = () => ({
  schema: 1, name: 'Untitled', width_mm: 100, height_mm: 50, corner_radius_mm: 2, dpi: 600, objects: [], variables: [],
});

const state = {
  label: blankLabel(),
  path: null,
  sel: null, // primary selected object id (its properties are shown)
  multi: new Set(), // every selected object id (includes sel)
  dirty: false,
  undo: [], redo: [],
  zoom: 4,
  fit: true,
  errors: [],
  boxes: {}, // id -> placed box from the last render
  values: {}, // variable values in the designer preview
  counters: {}, // next value of each global counter (preview)
};

// ---------- history ----------
const snapshot = () => JSON.stringify(state.label);
function commit(before) {
  if (before !== snapshot()) {
    state.undo.push(before);
    if (state.undo.length > 200) state.undo.shift();
    state.redo = [];
    state.dirty = true;
  }
}
function mutate(fn) {
  const before = snapshot();
  fn(state.label);
  commit(before);
  refresh();
}
function undo() {
  if (!state.undo.length) return;
  state.redo.push(snapshot());
  state.label = JSON.parse(state.undo.pop());
  fixSelection();
  refresh();
}
function redo() {
  if (!state.redo.length) return;
  state.undo.push(snapshot());
  state.label = JSON.parse(state.redo.pop());
  fixSelection();
  refresh();
}
function fixSelection() {
  state.multi = new Set([...state.multi].filter((id) => obj(id)));
  if (!obj(state.sel)) state.sel = [...state.multi][0] || null;
}

// ---------- helpers ----------
const obj = (id) => state.label.objects.find((o) => o.id === id);
const snap = (v) => ($('#snap').checked ? Math.round(v * 2) / 2 : Math.round(v * 100) / 100);
function newId(prefix) {
  let i = 1;
  while (obj(prefix + i)) i++;
  return prefix + i;
}
function status(msg, isErr = false) {
  const s = $('#status');
  s.textContent = msg;
  s.className = 'status' + (isErr ? ' err' : '');
}
function esc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}
function describe(o) {
  const k = o.kind;
  switch (k.type) {
    case 'text': return 'Text: ' + k.text.split('\n')[0];
    case 'barcode': return symName(k.symbology) + ': ' + k.data;
    case 'image': return 'Image';
    default: return k.type[0].toUpperCase() + k.type.slice(1);
  }
}

// ---------- rendering ----------
let renderSeq = 0;
async function renderCanvas() {
  const seq = ++renderSeq;
  try {
    if (state.label.variables.some((v) => v.source === 'global')) {
      try { state.counters = await call('peek_counters', { label: state.label }); } catch (e) { /* shown by render */ }
    }
    const res = await call('render', { req: { label: state.label, inputs: {}, index: 0, outline: true, counters: state.counters, record: currentRecord() } });
    if (seq !== renderSeq) return; // a newer render is on its way
    state.boxes = Object.fromEntries(res.boxes.map((b) => [b.id, b]));
    const changedValues = JSON.stringify(res.values) !== JSON.stringify(state.values);
    state.values = res.values;
    renderOverlay();
    if (changedValues) renderVars();
    const host = $('#svghost');
    host.innerHTML = res.svg;
    const svg = host.querySelector('svg');
    const w = state.label.width_mm * MM_PX * state.zoom;
    const h = state.label.height_mm * MM_PX * state.zoom;
    svg.setAttribute('width', w);
    svg.setAttribute('height', h);
    $('#paper').style.width = w + 'px';
    $('#paper').style.height = h + 'px';
    renderRulers();
    state.errors = res.errors;
    if (res.errors.length) status(res.errors.join('  |  '), true);
    else status(`${state.label.name}  ·  ${state.label.width_mm} × ${state.label.height_mm} mm  ·  ${state.label.objects.length} objects${state.dirty ? '  ·  unsaved' : ''}${state.path ? '  ·  ' + state.path : ''}`);
  } catch (e) {
    status('Render failed: ' + e, true);
  }
}

// mm rulers along the top and left of the label.
function renderRulers() {
  const on = $('#rulers').checked;
  for (const id of ['#rulerx', '#rulery']) $(id).style.display = on ? '' : 'none';
  if (!on) return;
  const z = MM_PX * state.zoom;
  const step = z >= 6 ? 1 : z >= 2 ? 2 : 5; // smallest tick in mm
  const ruler = (len, horizontal) => {
    const px = len * z;
    let ticks = '';
    for (let mm = 0; mm <= len + 1e-9; mm += step) {
      const p = Math.round(mm * z) + 0.5;
      const big = mm % 10 === 0, mid = mm % 5 === 0;
      const t = big ? 10 : mid ? 6 : 3;
      ticks += horizontal ? `<line x1="${p}" y1="18" x2="${p}" y2="${18 - t}"/>` : `<line x1="18" y1="${p}" x2="${18 - t}" y2="${p}"/>`;
      if (big && (z >= 1.5 || mm % 20 === 0)) ticks += horizontal ? `<text x="${p + 2}" y="8">${mm}</text>` : `<text x="2" y="${p - 2}">${mm}</text>`;
    }
    return horizontal
      ? `<svg width="${px + 1}" height="18">${ticks}</svg>`
      : `<svg width="18" height="${px + 1}">${ticks}</svg>`;
  };
  $('#rulerx').innerHTML = ruler(state.label.width_mm, true);
  $('#rulery').innerHTML = ruler(state.label.height_mm, false);
}
$('#rulers').addEventListener('change', renderRulers);

function renderOverlay() {
  const ov = $('#overlay');
  const z = MM_PX * state.zoom;
  ov.innerHTML = '';
  for (const o of state.label.objects) {
    const d = document.createElement('div');
    d.className = 'hit' + (state.multi.has(o.id) ? ' on' : '') + (o.locked ? ' locked' : '');
    d.dataset.id = o.id;
    // Lines can have zero width or height; keep a clickable band.
    const b = state.boxes[o.id];
    const bx = o.anchor && b ? b.x_mm : o.x_mm, by = o.anchor && b ? b.y_mm : o.y_mm;
    const w = Math.max(o.w_mm * z, 6), h = Math.max(o.h_mm * z, 6);
    d.style.left = bx * z - (w - o.w_mm * z) / 2 + 'px';
    d.style.top = by * z - (h - o.h_mm * z) / 2 + 'px';
    if (b && !b.visible) d.title = 'Hidden by its condition';
    d.style.width = w + 'px';
    d.style.height = h + 'px';
    if (o.rotation) d.style.transform = `rotate(${o.rotation}deg)`;
    if (o.id === state.sel && state.multi.size === 1 && !o.locked) {
      const g = document.createElement('div');
      g.className = 'grip';
      d.appendChild(g);
    }
    ov.appendChild(d);
  }
}

function renderObjList() {
  const ol = $('#objlist');
  ol.innerHTML = '';
  // Top-most object first.
  [...state.label.objects].reverse().forEach((o) => {
    const li = document.createElement('li');
    li.textContent = (o.locked ? '🔒 ' : '') + describe(o);
    li.title = o.id;
    if (state.multi.has(o.id)) li.className = 'on';
    li.onclick = (e) => select(o.id, e.shiftKey || e.ctrlKey || e.metaKey);
    ol.appendChild(li);
  });
}

function renderLabelForm() {
  for (const el of document.querySelectorAll('[data-l]')) {
    if (document.activeElement !== el) el.value = state.label[el.dataset.l] ?? '';
  }
  $('#stockname').value = state.label.sheet ? state.label.sheet.name || 'Custom sheet' : '';
}

// ---------- stock and symbol libraries ----------
const SHEET_FIELDS = [['page_width_mm', 'Page width mm'], ['page_height_mm', 'Page height mm'], ['columns', 'Across'], ['rows', 'Down'],
  ['left_mm', 'Left margin mm'], ['top_mm', 'Top margin mm'], ['pitch_x_mm', 'Across pitch mm'], ['pitch_y_mm', 'Down pitch mm']];
function renderStockForm() {
  const L = state.label;
  const cur = L.sheet ? 'sheet:' + (SHEETS.findIndex((x) => x.name === L.sheet.name)) : 'roll';
  $('#stocklist').innerHTML = `<optgroup label="Rolls (one label per page)"><option value="roll">Roll, keep current size (${L.width_mm} x ${L.height_mm} mm)</option>
    ${ROLLS.map(([n], i) => `<option value="roll:${i}">${esc(n)}</option>`).join('')}</optgroup>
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

function openSymbols() {
  const groups = [...new Set(SYMBOLS.map((x) => x.group))];
  $('#symgrid').innerHTML = groups.map((g) => `<h4>${esc(g)}</h4>` + SYMBOLS.map((x, i) => x.group === g
    ? `<button type="button" data-sym="${i}" title="${esc(x.name)}"><img alt="" src="data:image/svg+xml;base64,${btoa(x.svg)}">${esc(x.name)}</button>` : '').join('')).join('');
  $('#symdlg').showModal();
}
$('#symgrid').addEventListener('click', (e) => {
  const b = e.target.closest('[data-sym]');
  if (!b) return;
  const sym = SYMBOLS[+b.dataset.sym];
  const o = { id: newId('symbol'), x_mm: 5, y_mm: 5, w_mm: 12, h_mm: 12, rotation: 0, locked: false, kind: { type: 'image', data_uri: 'data:image/svg+xml;base64,' + btoa(sym.svg), path: '' } };
  $('#symdlg').close();
  mutate((l) => l.objects.push(o));
  select(o.id);
});

function field(label, key, value, type = 'text', extra = '') {
  if (type === 'checkbox') return `<label class="check">${label} <input type="checkbox" data-k="${key}" ${value ? 'checked' : ''}></label>`;
  if (type === 'textarea') return `<label>${label} <textarea data-k="${key}" ${extra}>${esc(value)}</textarea></label>`;
  if (type === 'color') return `<label>${label} <input type="color" data-k="${key}" value="${esc(value || '#000000')}"></label>`;
  return `<label>${label} <input type="${type}" data-k="${key}" value="${esc(value)}" ${extra}></label>`;
}
function select_(label, key, value, opts) {
  return `<label>${label} <select data-k="${key}">${opts.map(([v, t]) => `<option value="${v}" ${v === value ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
}

function renderProps() {
  const p = $('#props');
  const o = obj(state.sel);
  if (!o) {
    p.innerHTML = '<p class="hint">Select an object, or add one from the left. Shift-click or drag a box on the label to select several.</p>';
    return;
  }
  if (state.multi.size > 1) {
    if (p.dataset.id === 'multi:' + [...state.multi].join(',')) return;
    p.dataset.id = 'multi:' + [...state.multi].join(',');
    const sel = selected();
    const grouped = sel.length > 1 && sel.every((x) => x.group && x.group === sel[0].group);
    p.innerHTML = `<p class="hint">${sel.length} objects selected. Align to ${sel.length > 1 ? 'the selection' : 'the label'}:</p>
      <div class="btngrid">${ALIGNS.map(([k, t]) => `<button class="small" data-align="${k}">${t}</button>`).join('')}</div>
      <div class="btngrid">${sel.length > 2 ? '<button class="small" data-align="dist-h">Space across</button><button class="small" data-align="dist-v">Space down</button>' : ''}
      <button class="small" data-align="center-label-h">Centre on label ↔</button><button class="small" data-align="center-label-v">Centre on label ↕</button></div>
      <div class="btngrid">${grouped ? '<button class="small" id="ungroup">Ungroup</button>' : '<button class="small" id="group">Group</button>'}</div>`;
    p.querySelectorAll('[data-align]').forEach((b) => (b.onclick = () => alignSelection(b.dataset.align)));
    if ($('#group')) $('#group').onclick = groupSelection;
    if ($('#ungroup')) $('#ungroup').onclick = ungroupSelection;
    return;
  }
  if (p.contains(document.activeElement) && p.dataset.id === o.id) {
    // Do not rebuild while the user is typing; just update geometry fields.
    for (const k of ['x_mm', 'y_mm', 'w_mm', 'h_mm']) {
      const el = p.querySelector(`[data-k="${k}"]`);
      if (el && el !== document.activeElement) el.value = o[k];
    }
    return;
  }
  p.dataset.id = o.id;
  const k = o.kind;
  const num = 'step="0.1"';
  let h = '';
  h += field('X mm', 'x_mm', o.x_mm, 'number', num) + field('Y mm', 'y_mm', o.y_mm, 'number', num);
  h += field('Width mm', 'w_mm', o.w_mm, 'number', num) + field('Height mm', 'h_mm', o.h_mm, 'number', num);
  h += field('Rotation °', 'rotation', o.rotation || 0, 'number', 'step="1" list="rotations"') + '<datalist id="rotations"><option>0</option><option>90</option><option>180</option><option>270</option></datalist>';
  h += field('Locked', 'locked', o.locked, 'checkbox');
  h += field('Show if', 'condition', o.condition || '', 'text', 'placeholder="always (e.g. NOT EMPTY(lot))"');
  const others = state.label.objects.filter((x) => x.id !== o.id);
  h += `<label>Anchor to <select data-k="anchor.to"><option value="">(none, fixed position)</option>${others.map((x) => `<option value="${esc(x.id)}" ${o.anchor?.to === x.id ? 'selected' : ''}>${esc(describe(x))}</option>`).join('')}</select></label>`;
  if (o.anchor?.to) {
    h += select_('Horizontal', 'anchor.horizontal', o.anchor.horizontal || 'none', [['none', 'Own X'], ['left', 'Align left (X = offset)'], ['right', 'Right of it (X = gap)']]);
    h += select_('Vertical', 'anchor.vertical', o.anchor.vertical || 'below', [['none', 'Own Y'], ['top', 'Align top (Y = offset)'], ['below', 'Below it (Y = gap)']]);
  }
  if (k.type === 'text') {
    h += field('Text', 'kind.text', k.text, 'textarea');
    h += field('Font', 'kind.font', k.font, 'text', 'list="fonts"');
    h += field('Size pt', 'kind.size_pt', k.size_pt, 'number', 'step="0.5" min="2"');
    h += field('Bold', 'kind.bold', k.bold, 'checkbox') + field('Italic', 'kind.italic', k.italic, 'checkbox');
    h += select_('Align', 'kind.align', k.align || 'left', [['left', 'Left'], ['center', 'Centre'], ['right', 'Right']]);
    h += field('Colour', 'kind.color', k.color, 'color');
    h += field('Inverse', 'kind.inverse', k.inverse, 'checkbox');
    h += field('Word wrap', 'kind.wrap', !!k.wrap, 'checkbox') + field('Shrink to fit', 'kind.shrink', !!k.shrink, 'checkbox');
    h += field('Rich text', 'kind.rich', !!k.rich, 'checkbox');
    if (k.rich) h += '<p class="hint">Use <code>&lt;b&gt;bold&lt;/b&gt;</code>, <code>&lt;i&gt;italic&lt;/i&gt;</code>, <code>&lt;u&gt;underline&lt;/u&gt;</code>.</p>';
    h += select_('Vertical', 'kind.valign', k.valign || 'top', [['top', 'Top'], ['middle', 'Middle'], ['bottom', 'Bottom']]);
    h += field('Line spacing', 'kind.line_spacing', k.line_spacing || 1.2, 'number', 'step="0.05" min="0.5" max="4"');
    h += '<datalist id="fonts"><option>Helvetica</option><option>Arial</option><option>Arial Narrow</option><option>DIN Alternate</option><option>Courier New</option><option>Times New Roman</option><option>Verdana</option></datalist>';
  } else if (k.type === 'barcode') {
    const info = symInfo(k.symbology);
    h += `<label>Type <select data-k="kind.symbology">${Object.entries(SYM_GROUPS).map(([g, gname]) => {
      const list = SYMBOLOGIES.filter((x) => x.group === g);
      return list.length ? `<optgroup label="${gname}">${list.map((x) => `<option value="${x.key}" ${x.key === k.symbology ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}</optgroup>` : '';
    }).join('')}</select></label>`;
    h += field('Data', 'kind.data', k.data, 'textarea', 'rows="2"');
    h += `<p class="hint">Example: <code>${esc(info.example)}</code> <button class="small" id="useexample">Use</button></p>`;
    if (info.key.startsWith('gs1_') || info.key.startsWith('databar_expanded')) {
      h += `<label>Add AI <select id="gs1ai"><option value="">Pick an Application Identifier…</option>${GS1_AIS.map(([a, t]) => `<option value="${a}">(${a}) ${t}</option>`).join('')}</select></label>`;
    }
    const ecc = {
      qr: [['', 'Auto'], ['L', 'L (7%)'], ['M', 'M (15%)'], ['Q', 'Q (25%)'], ['H', 'H (30%)']],
      aztec: [['', 'Auto'], ['1', '1 (10%)'], ['2', '2 (23%)'], ['3', '3 (36%)'], ['4', '4 (50%)']],
      pdf: [['', 'Auto'], ...[0, 1, 2, 3, 4, 5, 6, 7, 8].map((v) => [String(v), 'Level ' + v])],
    };
    const eccKind = /qr|rmqr/.test(k.symbology) ? 'qr' : /aztec/.test(k.symbology) ? 'aztec' : /^(pdf417|pdf417_compact|hibc_pdf417)$/.test(k.symbology) ? 'pdf' : null;
    if (eccKind) h += select_('Error corr.', 'kind.qr_ecc', k.qr_ecc || '', ecc[eccKind]);
    if (/pdf417/.test(k.symbology)) h += field('Columns', 'kind.columns', k.columns || 0, 'number', 'min="0" max="30" step="1"');
    if (k.symbology === 'maxicode') {
      h += select_('Mode', 'kind.maxi_mode', String(k.maxi_mode || 0), [['0', 'Auto (4)'], ['2', '2 (US postcode)'], ['3', '3 (intl postcode)'], ['4', '4 (standard)'], ['5', '5 (full ECC)'], ['6', '6 (reader prog.)']]);
      if (k.maxi_mode === 2 || k.maxi_mode === 3) h += field('Primary', 'kind.maxi_primary', k.maxi_primary || '');
    }
    if (!['two_d'].includes(info.group) && !/datamatrix|_qr|aztec|maxicode/.test(k.symbology)) h += field('Show text', 'kind.show_text', k.show_text, 'checkbox');
    h += field('Quiet zone', 'kind.quiet_zone', !!k.quiet_zone, 'checkbox');
    h += field('Colour', 'kind.color', k.color, 'color');
  } else if (k.type === 'rect' || k.type === 'ellipse' || k.type === 'line') {
    h += field('Line mm', 'kind.stroke_mm', k.stroke_mm, 'number', 'step="0.05" min="0"');
    h += field('Line colour', 'kind.stroke', k.stroke, 'color');
    if (k.type !== 'line') {
      h += field('Filled', 'fillon', !!k.fill, 'checkbox');
      if (k.fill) h += field('Fill colour', 'kind.fill', k.fill, 'color');
    }
    if (k.type === 'rect') h += field('Corner mm', 'kind.radius_mm', k.radius_mm, 'number', 'step="0.1" min="0"');
  } else if (k.type === 'image') {
    h += '<button id="replaceimg">Replace image…</button>';
    h += field('Picture file', 'kind.path', k.path || '', 'text', 'placeholder="optional, e.g. P:\\photos\\{part}.png"');
    h += '<p class="hint">A picture file path (it can use variables) is read for every label when printing. The embedded image is then only a placeholder.</p>';
  }
  p.innerHTML = h;
  const ue = $('#useexample');
  if (ue) ue.onclick = () => { mutate(() => { o.kind.data = symInfo(o.kind.symbology).example; }); p.dataset.id = ''; renderProps(); };
  const ai = $('#gs1ai');
  if (ai) ai.onchange = () => { if (ai.value) { mutate(() => { o.kind.data += `(${ai.value})`; }); p.dataset.id = ''; renderProps(); } };
  const ri = $('#replaceimg');
  if (ri) ri.onclick = () => { imageTarget = o.id; $('#imagefile').click(); };
}

function onPropInput(e) {
  const el = e.target;
  const key = el.dataset.k;
  if (!key) return;
  const o = obj(state.sel);
  if (!o) return;
  let v = el.type === 'checkbox' ? el.checked : el.value;
  if (el.type === 'number' || key === 'kind.maxi_mode') {
    v = parseFloat(v);
    if (!isFinite(v)) return;
  }
  mutate(() => {
    if (key === 'fillon') o.kind.fill = v ? '#000000' : '';
    else if (key === 'anchor.to') o.anchor = v ? { to: v, horizontal: o.anchor?.horizontal || 'none', vertical: o.anchor?.vertical || 'below' } : null;
    else if (key.startsWith('anchor.')) o.anchor[key.slice(7)] = v;
    else if (key.startsWith('kind.')) o.kind[key.slice(5)] = v;
    else o[key] = v;
  });
  // Structure-changing fields rebuild the panel.
  if (['kind.symbology', 'kind.maxi_mode', 'fillon', 'locked', 'anchor.to', 'kind.rich'].includes(key)) { $('#props').dataset.id = ''; document.activeElement.blur(); renderProps(); }
}

// ---------- variables ----------
const VAR_SOURCES = [
  ['fixed', 'Fixed value'], ['prompt', 'Ask when printing'], ['serial', 'Serial / pattern'], ['global', 'Global counter (shared)'],
  ['date', 'Date / time'], ['formula', 'Formula'], ['field', 'Data source column'],
];
function renderVars() {
  const box = $('#vars');
  if (box.contains(document.activeElement)) return;
  box.innerHTML = '';
  state.label.variables.forEach((v, i) => {
    const d = document.createElement('div');
    d.className = 'var form';
    const inp = (label, key, val, type = 'text', extra = '') => `<label>${label} <input type="${type}" data-v="${key}" value="${esc(val ?? '')}" ${extra}></label>`;
    let h = `<div class="row"><input data-v="name" value="${esc(v.name)}" title="Variable name"><select data-v="source">
      ${VAR_SOURCES.map(([s, t]) => `<option value="${s}" ${s === v.source ? 'selected' : ''}>${t}</option>`).join('')}
      </select><button class="small" data-vdel title="Delete variable">✕</button></div>`;
    if (v.source === 'fixed') h += inp('Value', 'value', v.value);
    if (v.source === 'prompt') {
      const r = v.rules || {};
      h += inp('Question', 'prompt', v.prompt) + inp('Default', 'default', v.default);
      h += `<details class="rules"><summary>Input rules${r.required || r.allowed || r.max_len || (r.options || []).length ? ' (set)' : ''}</summary>
        <label class="check">Required <input type="checkbox" data-r="required" ${r.required ? 'checked' : ''}></label>
        <label class="check">Upper case <input type="checkbox" data-r="uppercase" ${r.uppercase ? 'checked' : ''}></label>
        <label>Min length <input type="number" min="0" data-r="min_len" value="${r.min_len || 0}"></label>
        <label>Max length <input type="number" min="0" data-r="max_len" value="${r.max_len || 0}"></label>
        <label>Allowed <select data-r="allowed">${[['', 'Anything'], ['digits', 'Digits'], ['letters', 'Letters'], ['alnum', 'Letters + digits'], ['custom', 'Custom…']]
          .map(([k, t]) => `<option value="${k}" ${k === (r.allowed || '') ? 'selected' : ''}>${t}</option>`).join('')}</select></label>
        ${r.allowed === 'custom' ? `<label>Characters <input data-r="allowed_chars" value="${esc(r.allowed_chars || '')}"></label>` : ''}
        <label>Min value <input data-r="min" value="${esc(r.min || '')}"></label>
        <label>Max value <input data-r="max" value="${esc(r.max || '')}"></label>
        <label>Pick list <input data-r="options" value="${esc((r.options || []).join(', '))}" placeholder="303, 304, 316"></label>
      </details>`;
    }
    if (v.source === 'serial') h += inp('Pattern', 'pattern', v.pattern) + inp('Start', 'start', v.start ?? 1, 'number') + inp('Step', 'step', v.step ?? 1, 'number');
    if (v.source === 'global') {
      const next = state.counters[v.counter];
      h += inp('Counter', 'counter', v.counter, 'text', 'placeholder="e.g. shop-serial"') + inp('Pattern', 'pattern', v.pattern) + inp('Step', 'step', v.step ?? 1, 'number');
      h += `<p class="hint">Next number: <b>${next ?? '?'}</b>. Shared by every label using this counter name.</p>`;
    }
    if (v.source === 'date') h += inp('Pattern', 'pattern', v.pattern) + inp('+ days', 'offset_days', v.offset_days || 0, 'number') + inp('+ months', 'offset_months', v.offset_months || 0, 'number');
    if (v.source === 'formula') h += `<label>Formula <textarea data-v="expr" rows="2">${esc(v.expr || '')}</textarea></label>`;
    if (v.source === 'field') {
      const cols = state.data?.columns || [];
      h += cols.length
        ? `<label>Column <select data-v="column">${[...new Set([...cols, v.column].filter(Boolean))].map((c) => `<option ${c === v.column ? 'selected' : ''}>${esc(c)}</option>`).join('')}${v.column ? '' : '<option value="" selected>Choose…</option>'}</select></label>`
        : inp('Column', 'column', v.column, 'text', 'placeholder="load the data source to pick"');
      h += inp('Default', 'default', v.default);
    }
    const val = state.values[v.name];
    if (val !== undefined) h += `<p class="hint">Now: <code>${esc(val)}</code></p>`;
    d.innerHTML = h;
    d.addEventListener('change', (e) => {
      const k = e.target.dataset.v, r = e.target.dataset.r;
      if (!k && !r) return;
      mutate((l) => {
        const vv = l.variables[i];
        if (r) {
          vv.rules = vv.rules || {};
          let val = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
          if (r === 'min_len' || r === 'max_len') val = Math.max(0, parseInt(val, 10) || 0);
          if (r === 'options') val = val.split(',').map((x) => x.trim()).filter(Boolean);
          vv.rules[r] = val;
          return;
        }
        let val = e.target.value;
        if (['start', 'step', 'offset_days', 'offset_months'].includes(k)) val = parseInt(val, 10) || 0;
        if (k === 'source') l.variables[i] = { name: vv.name, source: val, ...defaultsFor(val) };
        else vv[k] = val;
      });
      if (k === 'source' || r === 'allowed') { document.activeElement.blur(); renderVars(); }
    });
    d.querySelector('[data-vdel]').onclick = () => { mutate((l) => l.variables.splice(i, 1)); renderVars(); };
    box.appendChild(d);
  });
}
function defaultsFor(src) {
  return {
    fixed: { value: '' },
    prompt: { prompt: '', default: '', rules: {} },
    serial: { pattern: '{SEQ:0000}', start: 1, step: 1 },
    global: { counter: 'serial', pattern: '{SEQ:000000}', step: 1 },
    date: { pattern: '{DD}/{MM}/{YYYY}', offset_days: 0, offset_months: 0 },
    formula: { expr: '' },
    field: { column: '', default: '' },
  }[src];
}

// ---------- refresh ----------
function fitZoom() {
  if (!state.fit) return;
  const st = $('#stage');
  const z = Math.min((st.clientWidth - 80) / (state.label.width_mm * MM_PX), (st.clientHeight - 80) / (state.label.height_mm * MM_PX));
  state.zoom = Math.max(0.5, Math.min(12, z));
}
window.addEventListener('resize', () => { if (state.fit) refresh(); });

function refresh() {
  fitZoom();
  renderOverlay();
  renderObjList();
  renderProps();
  renderLabelForm();
  renderVars();
  renderCanvas();
}

// Select an object (and the rest of its group). With `add`, toggle it in
// the current selection instead.
function groupOf(id) {
  const o = obj(id);
  return o && o.group ? state.label.objects.filter((x) => x.group === o.group).map((x) => x.id) : id ? [id] : [];
}
function select(id, add = false) {
  const ids = groupOf(id);
  if (add && id) {
    const on = state.multi.has(id);
    for (const i of ids) on ? state.multi.delete(i) : state.multi.add(i);
    state.sel = on ? [...state.multi][0] || null : id;
  } else {
    state.multi = new Set(ids);
    state.sel = id;
  }
  $('#props').dataset.id = '';
  refresh();
}
const selected = () => state.label.objects.filter((o) => state.multi.has(o.id));

// ---------- adding objects ----------
const barcodeKind = (symbology, data) => ({ type: 'barcode', symbology, data, show_text: true, text_size_pt: 8, qr_ecc: '', columns: 0, maxi_mode: 0, maxi_primary: '', quiet_zone: false, color: '#000000' });
let imageTarget = null;
function add(type) {
  const L = state.label;
  const o = { id: '', x_mm: 5, y_mm: 5, w_mm: 30, h_mm: 10, rotation: 0, locked: false };
  const sh = { stroke_mm: 0.3, stroke: '#000000', fill: '', radius_mm: 0 };
  switch (type) {
    case 'text': o.id = newId('text'); o.kind = { type: 'text', text: 'Text', font: 'Helvetica', size_pt: 12, bold: false, italic: false, align: 'left', color: '#000000', inverse: false }; o.w_mm = 40; o.h_mm = 6; break;
    case 'barcode': o.id = newId('barcode'); o.kind = barcodeKind('code128', '12345678'); o.w_mm = 45; o.h_mm = 15; break;
    case 'qr': o.id = newId('qr'); o.kind = barcodeKind('qr', 'https://example.com'); o.w_mm = o.h_mm = 20; break;
    case 'datamatrix': o.id = newId('dm'); o.kind = barcodeKind('datamatrix', 'LF-0001'); o.w_mm = o.h_mm = 12; break;
    case 'rect': o.id = newId('rect'); o.kind = { type: 'rect', ...sh }; o.h_mm = 15; break;
    case 'ellipse': o.id = newId('ellipse'); o.kind = { type: 'ellipse', ...sh }; o.w_mm = o.h_mm = 15; break;
    case 'line': o.id = newId('line'); o.kind = { type: 'line', ...sh }; o.h_mm = 0; break;
    case 'image': imageTarget = null; $('#imagefile').click(); return;
    case 'symbol': openSymbols(); return;
  }
  o.x_mm = Math.max(0, Math.min(o.x_mm, L.width_mm - o.w_mm));
  mutate((l) => l.objects.push(o));
  select(o.id);
}

$('#imagefile').addEventListener('change', (e) => {
  const f = e.target.files[0];
  e.target.value = '';
  if (!f) return;
  const rd = new FileReader();
  rd.onload = () => {
    const uri = rd.result;
    const img = new Image();
    img.onload = () => {
      if (imageTarget && obj(imageTarget)) {
        mutate(() => { obj(imageTarget).kind.data_uri = uri; });
        return;
      }
      const w = 25, h = Math.round((25 * img.naturalHeight) / (img.naturalWidth || 1) * 10) / 10 || 25;
      const o = { id: newId('image'), x_mm: 5, y_mm: 5, w_mm: w, h_mm: h, rotation: 0, locked: false, kind: { type: 'image', data_uri: uri } };
      mutate((l) => l.objects.push(o));
      select(o.id);
    };
    img.src = uri;
  };
  rd.readAsDataURL(f);
});

// ---------- mouse: select, move, resize, box-select ----------
let drag = null;
$('#overlay').addEventListener('pointerdown', (e) => {
  const hit = e.target.closest('.hit');
  const add = e.shiftKey || e.ctrlKey || e.metaKey;
  if (!hit) {
    // Drag a box on empty space to select every object inside it.
    const r = $('#overlay').getBoundingClientRect();
    drag = { box: true, x0: e.clientX - r.left, y0: e.clientY - r.top, add };
    const band = document.createElement('div');
    band.className = 'band';
    $('#overlay').appendChild(band);
    drag.band = band;
    e.target.setPointerCapture(e.pointerId);
    e.preventDefault();
    return;
  }
  const o = obj(hit.dataset.id);
  if (add) { select(o.id, true); return; }
  if (!state.multi.has(o.id)) select(o.id);
  else if (state.sel !== o.id) { state.sel = o.id; $('#props').dataset.id = ''; renderProps(); }
  const resize = e.target.classList.contains('grip');
  const movers = resize ? [o] : selected().filter((x) => !x.locked);
  if (!movers.length) return;
  drag = {
    before: snapshot(), resize, id: o.id, sx: e.clientX, sy: e.clientY,
    start: movers.map((m) => ({ m, x: m.x_mm, y: m.y_mm, w: m.w_mm, h: m.h_mm })),
  };
  e.target.setPointerCapture(e.pointerId);
  e.preventDefault();
});
window.addEventListener('pointermove', (e) => {
  if (!drag) return;
  const z = MM_PX * state.zoom;
  if (drag.box) {
    const r = $('#overlay').getBoundingClientRect();
    const x = e.clientX - r.left, y = e.clientY - r.top;
    Object.assign(drag.band.style, { left: Math.min(x, drag.x0) + 'px', top: Math.min(y, drag.y0) + 'px', width: Math.abs(x - drag.x0) + 'px', height: Math.abs(y - drag.y0) + 'px' });
    drag.x1 = x; drag.y1 = y;
    return;
  }
  const dx = (e.clientX - drag.sx) / z, dy = (e.clientY - drag.sy) / z;
  if (drag.resize) {
    const { m, w, h } = drag.start[0];
    m.w_mm = Math.max(m.kind.type === 'line' ? 0 : 1, snap(w + dx));
    m.h_mm = Math.max(m.kind.type === 'line' ? 0 : 1, snap(h + dy));
  } else {
    for (const st of drag.start) { st.m.x_mm = snap(st.x + dx); st.m.y_mm = snap(st.y + dy); }
  }
  renderOverlay();
  renderProps();
  renderCanvas();
});
window.addEventListener('pointerup', () => {
  if (!drag) return;
  if (drag.box) {
    const z = MM_PX * state.zoom;
    const d = drag;
    drag = null;
    d.band.remove();
    if (d.x1 === undefined || Math.abs(d.x1 - d.x0) < 3) { if (!d.add) select(null); return; }
    const [x0, x1] = [Math.min(d.x0, d.x1) / z, Math.max(d.x0, d.x1) / z], [y0, y1] = [Math.min(d.y0, d.y1) / z, Math.max(d.y0, d.y1) / z];
    const inside = state.label.objects.filter((o) => o.x_mm >= x0 && o.y_mm >= y0 && o.x_mm + o.w_mm <= x1 && o.y_mm + o.h_mm <= y1).map((o) => o.id);
    const ids = new Set(d.add ? state.multi : []);
    for (const id of inside) for (const g of groupOf(id)) ids.add(g);
    state.multi = ids;
    state.sel = inside[0] || [...ids][0] || null;
    $('#props').dataset.id = '';
    refresh();
    return;
  }
  commit(drag.before);
  drag = null;
  refresh();
});

// ---------- align, distribute, group ----------
const ALIGNS = [['left', 'Left'], ['hcenter', 'Centre ↔'], ['right', 'Right'], ['top', 'Top'], ['vcenter', 'Middle ↕'], ['bottom', 'Bottom']];
function alignSelection(how) {
  const sel = selected().filter((o) => !o.locked);
  if (!sel.length) return;
  const L = state.label;
  const all = selected();
  const minX = Math.min(...all.map((o) => o.x_mm)), maxX = Math.max(...all.map((o) => o.x_mm + o.w_mm));
  const minY = Math.min(...all.map((o) => o.y_mm)), maxY = Math.max(...all.map((o) => o.y_mm + o.h_mm));
  const r2 = (v) => Math.round(v * 100) / 100;
  mutate(() => {
    if (how === 'dist-h' || how === 'dist-v') {
      const hz = how === 'dist-h';
      const list = [...sel].sort((a, b) => (hz ? a.x_mm - b.x_mm : a.y_mm - b.y_mm));
      const total = list.reduce((n, o) => n + (hz ? o.w_mm : o.h_mm), 0);
      const gap = ((hz ? maxX - minX : maxY - minY) - total) / (list.length - 1);
      let pos = hz ? minX : minY;
      for (const o of list) { if (hz) o.x_mm = r2(pos); else o.y_mm = r2(pos); pos += (hz ? o.w_mm : o.h_mm) + gap; }
      return;
    }
    for (const o of sel) {
      switch (how) {
        case 'left': o.x_mm = r2(minX); break;
        case 'right': o.x_mm = r2(maxX - o.w_mm); break;
        case 'hcenter': o.x_mm = r2((minX + maxX) / 2 - o.w_mm / 2); break;
        case 'top': o.y_mm = r2(minY); break;
        case 'bottom': o.y_mm = r2(maxY - o.h_mm); break;
        case 'vcenter': o.y_mm = r2((minY + maxY) / 2 - o.h_mm / 2); break;
        case 'center-label-h': o.x_mm = r2(o.x_mm + (L.width_mm - (maxX + minX)) / 2); break;
        case 'center-label-v': o.y_mm = r2(o.y_mm + (L.height_mm - (maxY + minY)) / 2); break;
      }
    }
  });
}
function groupSelection() {
  let i = 1;
  while (state.label.objects.some((o) => o.group === 'group' + i)) i++;
  mutate(() => { for (const o of selected()) o.group = 'group' + i; });
  $('#props').dataset.id = '';
  renderProps();
}
function ungroupSelection() {
  mutate(() => { for (const o of selected()) o.group = ''; });
  $('#props').dataset.id = '';
  renderProps();
}

// ---------- file actions ----------
async function confirmDiscard() {
  if (!state.dirty) return true;
  const msg = 'Discard unsaved changes?';
  if (TAURI?.dialog?.ask) return TAURI.dialog.ask(msg, { title: 'LabelForge', kind: 'warning' });
  return window.confirm(msg);
}
function load(label, path) {
  state.label = label;
  state.path = path;
  state.sel = null;
  state.multi = new Set();
  state.undo = []; state.redo = [];
  state.dirty = false;
  state.data = null;
  refresh();
  renderDataPanel();
  if (label.data_source?.kind) loadData(true);
}
async function openFile() {
  if (!(await confirmDiscard())) return;
  if (TAURI) {
    try {
      const r = await call('open_label');
      if (r) load(r[1], r[0]);
    } catch (e) { status(String(e), true); }
  } else $('#openfile').click();
}
$('#openfile').addEventListener('change', async (e) => {
  const f = e.target.files[0];
  e.target.value = '';
  if (!f) return;
  try {
    const l = JSON.parse(await f.text());
    if (!l.schema || l.schema > 1) throw new Error('Not a LabelForge file, or made by a newer version');
    load(l, f.name);
  } catch (err) { status('Open failed: ' + err.message, true); }
});
async function saveFile(as) {
  if (TAURI) {
    try {
      const p = await call('save_label', { label: state.label, path: as ? null : state.path });
      if (p) { state.path = p; state.dirty = false; refresh(); status('Saved ' + p); }
    } catch (e) { status('Save failed: ' + e, true); }
  } else {
    download(state.label.name + '.lfl', JSON.stringify(state.label, null, 2), 'application/json');
    state.dirty = false;
  }
}
function download(name, text, type) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([text], { type }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}
async function exportAs(fmt) {
  if (fmt === 'svg') return exportSvg();
  const L = state.label;
  const req = fmt === 'png'
    ? { label: L, inputs: {}, index: 0, outline: false, dpi: L.dpi || 300, record: currentRecord() }
    : { label: L, inputs: {}, index: 0, quantity: 1, records: state.data ? runRecords(1) : [] };
  try {
    if (TAURI) {
      const p = await call('export_binary', { format: fmt, name: `${L.name}.${fmt}`, req });
      if (p) status('Exported ' + p);
    } else {
      const b64 = await call(fmt, req);
      const bin = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([bin], { type: fmt === 'png' ? 'image/png' : 'application/pdf' }));
      a.download = `${L.name}.${fmt}`;
      a.click();
    }
  } catch (e) { status('Export failed: ' + e, true); }
}
async function exportSvg() {
  const res = await call('render', { req: { label: state.label, inputs: {}, index: 0, outline: false } });
  if (TAURI) {
    try { const p = await call('export_file', { name: state.label.name + '.svg', ext: 'svg', contents: res.svg }); if (p) status('Exported ' + p); }
    catch (e) { status(String(e), true); }
  } else download(state.label.name + '.svg', res.svg, 'image/svg+xml');
}

// ---------- printing ----------
function printInputs() {
  const inputs = {};
  for (const el of document.querySelectorAll('#promptfields [data-p]')) inputs[el.dataset.p] = el.value;
  return inputs;
}
// The print job: plain quantity, or data records (each with its copies).
// The record that label number `i` of a run prints from.
function recordAt(records, i) {
  for (const r of records) { if (i < r.copies) return r.values; i -= r.copies; }
  return {};
}
function printJob() {
  const qty = Math.max(1, parseInt($('#pqty').value, 10) || 1);
  const start = Math.max(0, parseInt($('#pstart').value, 10) || 0);
  const skip = state.label.sheet ? Math.max(0, parseInt($('#pskip').value, 10) || 0) : 0;
  const base = { label: state.label, inputs: printInputs(), index: start, counters: state.counters, skip };
  if (!state.data) return { ...base, quantity: qty, records: [], total: qty };
  const records = runRecords(qty);
  return { ...base, quantity: qty, records, total: records.reduce((n, r) => n + r.copies, 0) };
}
async function updatePrintPreview() {
  $('#perr').textContent = '';
  try {
    const job = printJob();
    if (state.data) $('#pdata').textContent = `${job.records.length} record${job.records.length === 1 ? '' : 's'} from the data source, ${job.total} label${job.total === 1 ? '' : 's'} in all.`;
    if (!job.total) throw new Error('Nothing to print: no records selected, or every quantity is 0');
    if (job.total > 100000) throw new Error(`${job.total} labels is more than the 100000 per run limit`);
    const one = (rec, index) => call('render', { req: { label: job.label, inputs: job.inputs, index, outline: false, counters: job.counters, record: rec ? rec.values : {} } });
    // outline: false applies the input rules, so problems show before printing.
    const recs = job.records;
    const first = await one(recs[0], job.index);
    const last = await one(recs[recs.length - 1], job.index + job.total - 1);
    $('#pfirst').innerHTML = first.svg;
    $('#plast').innerHTML = last.svg;
    const errs = [...new Set([...first.errors, ...last.errors])];
    $('#perr').textContent = errs.join('; ');
    $('#pgo').disabled = errs.length > 0;
  } catch (e) { $('#perr').textContent = e.message || String(e); $('#pgo').disabled = true; }
}
function openPrint() {
  const prompts = state.label.variables.filter((v) => v.source === 'prompt');
  $('#promptfields').innerHTML = prompts.map((v) => {
    const opts = v.rules?.options || [];
    const label = esc(v.prompt || v.name) + (v.rules?.required ? ' *' : '');
    if (opts.length) return `<label>${label} <select data-p="${esc(v.name)}">${opts.map((o) => `<option ${o === v.default ? 'selected' : ''}>${esc(o)}</option>`).join('')}</select></label>`;
    const mx = v.rules?.max_len ? `maxlength="${v.rules.max_len}"` : '';
    return `<label>${label} <input data-p="${esc(v.name)}" value="${esc(v.default || '')}" ${mx}></label>`;
  }).join('');
  const lastPrinter = (() => { try { return localStorage.getItem('lf.printer') || ''; } catch (e) { return ''; } })();
  $('#pprinter').innerHTML = `<option value="">System print dialog (any printer, sheets)</option>` +
    state.printers.map((p) => `<option ${p.name === lastPrinter ? 'selected' : ''}>${esc(p.name)}</option>`).join('');
  $('#pqtylabel').textContent = state.data ? 'Copies of each record' : 'Quantity';
  $('#pskiprow').style.display = state.label.sheet ? '' : 'none';
  if (state.label.sheet) $('#pprinter').value = '';
  $('#pdata').textContent = '';
  $('#printdlg').showModal();
  updatePrintPreview();
}
$('#printdlg').addEventListener('input', updatePrintPreview);
$('#printdlg').addEventListener('change', updatePrintPreview);
$('#printdlg').addEventListener('close', async () => {
  if ($('#printdlg').returnValue !== 'default') return;
  try {
    const job = printJob();
    const qty = job.total;
    // Global counters: reserve the numbers now so no other print can use them.
    const counters = state.label.variables.some((v) => v.source === 'global')
      ? await call('reserve_counters', { label: state.label, quantity: qty }) : {};
    const { total, ...req } = job;
    const pname = $('#pprinter').value;
    try { localStorage.setItem('lf.printer', pname); } catch (e) { /* ignore */ }
    if (pname) {
      const printer = state.printers.find((p) => p.name === pname);
      status(`Sending ${qty} label${qty > 1 ? 's' : ''} to ${pname}…`);
      const rec = await call('print_direct', { req: { run: { ...req, counters }, printer }, file: state.path || '' });
      await renderCanvas();
      status(`Printed ${rec.count} label${rec.count > 1 ? 's' : ''} on ${pname}`);
      return;
    }
    const pages = await call('render_pages', { req: { ...req, counters } });
    const L = state.label;
    const [pw, ph] = L.sheet ? [L.sheet.page_width_mm, L.sheet.page_height_mm] : [L.width_mm, L.height_mm];
    let style = document.getElementById('pagestyle');
    if (!style) { style = document.createElement('style'); style.id = 'pagestyle'; document.head.appendChild(style); }
    style.textContent = `@page { size: ${pw}mm ${ph}mm; margin: 0; } #printroot .page { width: ${pw}mm; height: ${ph}mm; }`;
    $('#printroot').innerHTML = pages.map((svg) => `<div class="page">${svg}</div>`).join('');
    status(`Sending ${qty} label${qty > 1 ? 's' : ''} to the print dialog…`);
    if (TAURI) await call('print_page'); else window.print();
    // The dialog does not say whether the user printed; log it as sent.
    const firstLast = await Promise.all([0, qty - 1].map((i) => call('render', { req: { label: L, inputs: req.inputs, index: req.index + i, outline: false, counters, record: req.records.length ? recordAt(req.records, i) : {} } })));
    call('log_print', { record: { time: new Date().toLocaleString('sv-SE'), label: L.name, file: state.path || '', printer: 'System print dialog', count: qty, first: firstLast[0].values, last: firstLast[1].values } }).catch(() => {});
    renderCanvas();
  } catch (e) { status('Print failed: ' + e, true); }
});

// ---------- data sources ----------
// state.data: { columns, rows, total, cur, off: Set of excluded row numbers }
const DB_KINDS = ['postgres', 'mysql', 'sqlserver', 'odbc'];
const FILE_KINDS = ['csv', 'excel', 'sqlite'];
const ODOO_MODELS = ['product.product', 'product.template', 'stock.lot', 'stock.location', 'mrp.production', 'stock.picking', 'res.partner'];
const DEFAULT_PORTS = { postgres: 5432, mysql: 3306, sqlserver: 1433 };
state.data = null;
state.connections = [];
const ds = () => state.label.data_source;
const blankSource = (kind) => ({ kind, path: '', sheet: '', delimiter: '', connection: '', table: '', query: '', model: kind === 'odoo' ? 'product.product' : '', fields: [], domain: '', filter: '', quantity_column: '', limit: 0 });

function currentRecord() {
  const d = state.data;
  if (!d || !d.rows.length) return {};
  const row = d.rows[Math.min(d.cur, d.rows.length - 1)];
  return Object.fromEntries(d.columns.map((c, i) => [c, row[i] ?? '']));
}
function recordCopies(row, mult) {
  const qc = ds()?.quantity_column;
  if (!qc) return mult;
  const i = state.data.columns.indexOf(qc);
  if (i < 0) throw new Error(`Quantity column '${qc}' not found`);
  const v = String(row[i] ?? '').trim();
  if (!v) return 0;
  const n = Number(v.replace(',', '.'));
  if (!isFinite(n) || n < 0 || n > 100000) throw new Error(`Quantity '${v}' is not a valid number`);
  return Math.round(n) * mult;
}
// Records to print, each with its number of labels.
function runRecords(mult) {
  const d = state.data;
  return d.rows.map((row, i) => ({ i, row })).filter((r) => !d.off.has(r.i))
    .map((r) => ({ values: Object.fromEntries(d.columns.map((c, j) => [c, r.row[j] ?? ''])), copies: recordCopies(r.row, mult) }))
    .filter((r) => r.copies > 0);
}

function renderDataPanel() {
  const p = $('#datapanel');
  const src = ds();
  if (!src || !src.kind) { p.innerHTML = 'No data source. Labels print from prompts and counters.'; return; }
  const name = FILE_KINDS.includes(src.kind) ? (src.path.split(/[\\/]/).pop() || 'no file') : `${src.connection || 'no connection'}${src.kind === 'odoo' ? ' · ' + src.model : ''}`;
  const d = state.data;
  if (!d) { p.innerHTML = `${esc(name)}<br>Not loaded. <button class="small" id="dpload">Load</button>`; $('#dpload').onclick = () => loadData(); return; }
  const on = d.rows.length - d.off.size;
  p.innerHTML = `${esc(name)}: <b>${on}</b> of ${d.rows.length} records${d.total !== d.rows.length ? ` (${d.total} before filter)` : ''}
    <div class="nav"><button class="small" id="dpprev">◀</button><span>Preview record ${d.rows.length ? d.cur + 1 : 0}</span><button class="small" id="dpnext">▶</button><button class="small" id="dpload" title="Read the data again">↻</button></div>`;
  $('#dpprev').onclick = () => { d.cur = Math.max(0, d.cur - 1); renderDataPanel(); renderCanvas(); };
  $('#dpnext').onclick = () => { d.cur = Math.min(d.rows.length - 1, d.cur + 1); renderDataPanel(); renderCanvas(); };
  $('#dpload').onclick = () => loadData();
}

async function loadData(quiet = false) {
  const src = ds();
  $('#dataerr').textContent = '';
  if (!src || !src.kind) { state.data = null; renderDataPanel(); return; }
  try {
    status('Reading data…');
    const r = await call('load_data', { source: src });
    state.data = { ...r, cur: 0, off: new Set() };
    status(`Read ${r.rows.length} record${r.rows.length === 1 ? '' : 's'}`);
  } catch (e) {
    state.data = null;
    $('#dataerr').textContent = String(e);
    if (!quiet) status(String(e), true);
  }
  renderDataPanel();
  renderDataPreview();
  renderDataForm(false);
  renderVars();
  renderCanvas();
}

function renderDataPreview() {
  const box = $('#datapreview');
  const d = state.data;
  if (!d) { box.innerHTML = ''; return; }
  const max = 200;
  const all = d.off.size === 0;
  box.innerHTML = `<table><thead><tr><th><input type="checkbox" data-all ${all ? 'checked' : ''} title="Print all"></th><th>#</th>${d.columns.map((c) => `<th>${esc(c)}</th>`).join('')}</tr></thead><tbody>
    ${d.rows.slice(0, max).map((r, i) => `<tr data-i="${i}" class="${i === d.cur ? 'cur' : ''}"><td><input type="checkbox" data-on="${i}" ${d.off.has(i) ? '' : 'checked'}></td><td>${i + 1}</td>${r.map((c) => `<td title="${esc(c)}">${esc(c)}</td>`).join('')}</tr>`).join('')}
    </tbody></table>${d.rows.length > max ? `<p class="hint">Showing the first ${max} of ${d.rows.length} records. All are printed unless unticked.</p>` : ''}`;
}
$('#datapreview').addEventListener('click', (e) => {
  const d = state.data;
  if (!d) return;
  if (e.target.dataset.all !== undefined) {
    d.off = e.target.checked ? new Set() : new Set(d.rows.map((_, i) => i));
  } else if (e.target.dataset.on !== undefined) {
    const i = +e.target.dataset.on;
    if (e.target.checked) d.off.delete(i); else d.off.add(i);
  } else {
    const tr = e.target.closest('tr[data-i]');
    if (!tr) return;
    d.cur = +tr.dataset.i;
    renderCanvas();
  }
  renderDataPreview();
  renderDataPanel();
});

function renderDataForm(full = true) {
  const src = ds() || blankSource('');
  const f = $('#dataform');
  f.querySelector('[data-d=kind]').value = src.kind;
  f.querySelector('[data-d=filter]').value = src.filter || '';
  f.querySelector('[data-d=limit]').value = src.limit || '';
  const qc = f.querySelector('[data-d=quantity_column]');
  const cols = state.data?.columns || [];
  qc.innerHTML = `<option value="">(1 label per record)</option>` + [...new Set([...cols, src.quantity_column].filter(Boolean))].map((c) => `<option ${c === src.quantity_column ? 'selected' : ''}>${esc(c)}</option>`).join('');
  if (!full) return;
  const inp = (label, key, extra = '') => `<label>${label} <input data-d="${key}" value="${esc(Array.isArray(src[key]) ? src[key].join(', ') : src[key] ?? '')}" ${extra}></label>`;
  let h = '';
  if (FILE_KINDS.includes(src.kind)) {
    h += `<label>File <span class="row" style="display:flex;gap:4px"><input data-d="path" value="${esc(src.path)}" placeholder="Full path to the file">${TAURI ? '<button type="button" class="small" id="dbrowse">Browse…</button>' : ''}</span></label>`;
  }
  if (src.kind === 'csv') {
    h += `<label>Delimiter <select data-d="delimiter">${[['', 'Detect'], [',', 'Comma ,'], [';', 'Semicolon ;'], ['tab', 'Tab'], ['|', 'Bar |']].map(([k, t]) => `<option value="${k}" ${k === src.delimiter ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
  }
  if (src.kind === 'excel') h += `<label>Sheet <select data-d="sheet"><option value="">First sheet</option>${src.sheet ? `<option selected>${esc(src.sheet)}</option>` : ''}</select></label>`;
  if (DB_KINDS.includes(src.kind) || src.kind === 'odoo') {
    const mine = state.connections.filter((c) => c.kind === src.kind);
    h += `<label>Connection <span style="display:flex;gap:4px"><select data-d="connection"><option value="">Choose…</option>${mine.map((c) => `<option ${c.name === src.connection ? 'selected' : ''}>${esc(c.name)}</option>`).join('')}
      ${src.connection && !mine.some((c) => c.name === src.connection) ? `<option selected>${esc(src.connection)} (missing)</option>` : ''}</select><button type="button" class="small" id="dconns">Connections…</button></span></label>`;
  }
  if (DB_KINDS.includes(src.kind) || src.kind === 'sqlite') {
    h += inp('Table or view', 'table', 'placeholder="e.g. parts"');
    h += `<label>Or a query <textarea data-d="query" rows="3" placeholder="SELECT part, qty FROM parts WHERE qty > 0">${esc(src.query)}</textarea></label>`;
    h += '<p class="hint">Only a single SELECT (or WITH … SELECT) is allowed. LabelForge never changes the database.</p>';
  }
  if (src.kind === 'odoo') {
    h += `<label>Model <input data-d="model" list="odoomodels" value="${esc(src.model)}"></label><datalist id="odoomodels">${ODOO_MODELS.map((m) => `<option>${m}</option>`).join('')}</datalist>`;
    h += inp('Fields', 'fields', 'placeholder="empty = usual fields for the model"');
    h += `<label>Domain <textarea data-d="domain" rows="2" placeholder='[["default_code", "ilike", "100"]]'>${esc(src.domain)}</textarea></label>`;
  }
  $('#datafields').innerHTML = h;
  if ($('#dbrowse')) $('#dbrowse').onclick = async () => {
    const p = await call('pick_data_file', { kind: src.kind });
    if (p) { setSource('path', p); if (src.kind === 'excel') loadSheets(); }
  };
  if ($('#dconns')) $('#dconns').onclick = () => openConnections(src.connection, src.kind);
  if (src.kind === 'excel' && src.path) loadSheets();
}
async function loadSheets() {
  const sel = $('#datafields [data-d=sheet]');
  if (!sel || !ds()?.path) return;
  try {
    const names = await call('data_sheets', { path: ds().path });
    sel.innerHTML = `<option value="">First sheet</option>` + names.map((n) => `<option ${n === ds().sheet ? 'selected' : ''}>${esc(n)}</option>`).join('');
  } catch (e) { $('#dataerr').textContent = String(e); }
}
function setSource(key, val) {
  mutate((l) => {
    if (key === 'kind') {
      const old = l.data_source || blankSource('');
      l.data_source = val ? { ...blankSource(val), filter: old.filter, quantity_column: old.quantity_column, limit: old.limit } : null;
      return;
    }
    l.data_source = l.data_source || blankSource('');
    if (key === 'fields') val = val.split(',').map((x) => x.trim()).filter(Boolean);
    if (key === 'limit') val = Math.max(0, parseInt(val, 10) || 0);
    l.data_source[key] = val;
  });
  if (key === 'kind') { state.data = null; renderDataPreview(); }
  renderDataForm(key === 'kind');
  renderDataPanel();
}
$('#dataform').addEventListener('change', (e) => {
  const k = e.target.dataset.d;
  if (!k) return;
  setSource(k, e.target.value);
  if (k === 'path' && ds()?.kind === 'excel') loadSheets();
});
$('#datasetup').onclick = () => { renderDataForm(); renderDataPreview(); $('#dataerr').textContent = ''; $('#datadlg').showModal(); };
$('#dataload').onclick = () => loadData();
$('#datadlg').addEventListener('close', () => { renderDataPanel(); renderVars(); renderCanvas(); });

// ---------- saved connections ----------
let connEditing = null;
async function loadConnections() {
  try { state.connections = (await call('get_settings')).connections || []; } catch (e) { state.connections = []; }
}
function connFields(c) {
  const inp = (label, key, type = 'text', extra = '') => `<label>${label} <input type="${type}" data-c="${key}" value="${esc(c[key] ?? '')}" ${extra}></label>`;
  let h = '';
  if (c.kind === 'odoo') {
    h += inp('Odoo URL', 'url', 'text', 'placeholder="https://mycompany.odoo.com"') + inp('Database', 'database', 'text', 'placeholder="needed for Odoo before 19 or several databases"');
    h += inp('Login', 'user', 'text', 'placeholder="your Odoo login (e-mail)"');
    h += inp('API key', 'secret', 'password', 'placeholder="' + (c.name ? 'leave empty to keep the saved key' : 'Odoo: Preferences > Account Security > New API key') + '"');
    $('#connhint').textContent = 'LabelForge only reads from Odoo. It uses the JSON-2 API (Odoo 19+) and falls back to JSON-RPC for older versions.';
  } else if (c.kind === 'odbc') {
    h += `<label>Connection string <textarea data-c="odbc" rows="2" placeholder="Driver={Microsoft Access Driver (*.mdb, *.accdb)};Dbq=C:\\parts.accdb;">${esc(c.odbc || '')}</textarea></label>`;
    h += inp('User', 'user') + inp('Password', 'secret', 'password', 'placeholder="leave empty to keep the saved one"');
    $('#connhint').textContent = 'ODBC works on Windows with the matching driver installed (Access, Excel, other databases).';
  } else {
    h += inp('Server', 'host', 'text', 'placeholder="e.g. 192.168.1.20 or db.local"') + inp('Port', 'port', 'number') + inp('Database', 'database') + inp('User', 'user');
    h += inp('Password', 'secret', 'password', 'placeholder="leave empty to keep the saved one"');
    if (c.kind !== 'postgres') h += `<label class="check">Use TLS <input type="checkbox" data-c="tls" ${c.tls ? 'checked' : ''}></label>`;
    $('#connhint').textContent = 'Use a database user that may only read. Passwords are kept in the system keychain, not in label files.';
  }
  $('#connfields').innerHTML = h;
}
function openConnections(name, kind) {
  const pick = $('#connpick');
  pick.innerHTML = `<option value="">New connection…</option>` + state.connections.map((c) => `<option ${c.name === name ? 'selected' : ''}>${esc(c.name)}</option>`).join('');
  editConnection(state.connections.find((c) => c.name === name) || { name: '', kind: kind && kind !== 'sqlite' ? kind : 'postgres', host: '', port: DEFAULT_PORTS[kind] || 0, database: '', user: '', odbc: '', url: '', tls: false });
  $('#conndlg').showModal();
}
function editConnection(c) {
  connEditing = { ...c, secret: '' };
  $('#connform [data-c=name]').value = c.name;
  $('#connform [data-c=kind]').value = c.kind;
  $('#connerr').textContent = '';
  connFields(connEditing);
}
$('#connpick').onchange = (e) => editConnection(state.connections.find((c) => c.name === e.target.value) || { name: '', kind: 'postgres', port: 5432 });
$('#connform').addEventListener('change', (e) => {
  const k = e.target.dataset.c;
  if (!k) return;
  let v = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
  if (k === 'port') v = parseInt(v, 10) || 0;
  connEditing[k] = v;
  if (k === 'kind') { connEditing.port = DEFAULT_PORTS[v] || 0; connFields(connEditing); }
});
const connArgs = () => { const { secret, ...c } = connEditing; return { connection: { ...c, secret: '' }, secret: secret || '' }; };
$('#conntest').onclick = async () => {
  const out = $('#connerr');
  out.className = ''; out.textContent = 'Connecting…';
  try { out.textContent = await call('test_connection', connArgs()); out.className = 'ok'; } catch (e) { out.textContent = String(e); out.className = 'err'; }
};
$('#connsave').onclick = async () => {
  try {
    await call('save_connection', connArgs());
    await loadConnections();
    $('#connerr').className = 'ok'; $('#connerr').textContent = 'Saved.';
    if (ds() && ds().kind === connEditing.kind) setSource('connection', connEditing.name);
    openConnections(connEditing.name, connEditing.kind);
  } catch (e) { $('#connerr').className = 'err'; $('#connerr').textContent = String(e); }
};
$('#conndel').onclick = async () => {
  if (!connEditing.name) return;
  if (!window.confirm(`Delete connection '${connEditing.name}'?`)) return;
  try { await call('delete_connection', { name: connEditing.name }); await loadConnections(); openConnections('', connEditing.kind); } catch (e) { $('#connerr').textContent = String(e); }
};
$('#conndlg').addEventListener('close', () => renderDataForm());
loadConnections();

// ---------- label printers (direct printing) ----------
state.printers = [];
const PRN_DEFAULT = { name: '', language: 'zpl', connection: 'tcp', host: '', port: 9100, queue: '', dpi: 203, darkness: -1, speed: 0, offset_x_mm: 0, offset_y_mm: 0, media: 'gap', gap_mm: 3, mode: 'tear', threshold: 160, upside_down: false };
let prnEditing = null, prnOld = '', queues = [];
async function loadPrinters() {
  try { state.printers = (await call('get_settings')).printers || []; } catch (e) { state.printers = []; }
}
function prnFields() {
  const p = prnEditing;
  const inp = (label, key, type = 'text', extra = '') => `<label>${label} <input type="${type}" data-p2="${key}" value="${esc(p[key] ?? '')}" ${extra}></label>`;
  const sel = (label, key, opts) => `<label>${label} <select data-p2="${key}">${opts.map(([v, t]) => `<option value="${v}" ${String(p[key]) === String(v) ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
  let h = inp('Name', 'name', 'text', 'placeholder="e.g. Godex shop floor"');
  h += sel('Language', 'language', [['zpl', 'ZPL (Zebra, and Godex/others with ZPL emulation)'], ['tspl', 'TSPL (TSC and compatibles)']]);
  h += sel('Connection', 'connection', [['tcp', 'Network (raw TCP)'], ['queue', 'Print queue on this computer (USB)']]);
  if (p.connection === 'tcp') h += inp('IP address / name', 'host', 'text', 'placeholder="192.168.1.50"') + inp('Port', 'port', 'number', 'min="1" max="65535"');
  else h += `<label>Queue <select data-p2="queue"><option value="">Choose…</option>${[...new Set([...queues, p.queue].filter(Boolean))].map((q) => `<option ${q === p.queue ? 'selected' : ''}>${esc(q)}</option>`).join('')}</select></label>`;
  h += sel('Resolution', 'dpi', [[203, '203 dpi (8 dots/mm)'], [300, '300 dpi (12 dots/mm)'], [600, '600 dpi (24 dots/mm)']]);
  h += inp('Darkness', 'darkness', 'number', `min="-1" max="${p.language === 'tspl' ? 15 : 30}" title="-1 = keep the printer's setting"`);
  h += inp('Speed in/s', 'speed', 'number', 'min="0" max="14" title="0 = keep the printer\'s setting"');
  h += sel('Media', 'media', [['gap', 'Labels with gaps'], ['mark', 'Black mark'], ['continuous', 'Continuous']]);
  if (p.language === 'tspl') h += inp('Gap mm', 'gap_mm', 'number', 'step="0.1" min="0"');
  h += sel('After printing', 'mode', [['tear', 'Tear off'], ['peel', 'Peel off'], ['cut', 'Cut every label'], ['cut_end', 'Cut at the end of the job']]);
  h += inp('Shift right mm', 'offset_x_mm', 'number', 'step="0.1"') + inp('Shift down mm', 'offset_y_mm', 'number', 'step="0.1"');
  h += inp('Black below', 'threshold', 'number', 'min="1" max="254" title="Grey level 0-255 that prints black"');
  h += `<label class="check">Upside down <input type="checkbox" data-p2="upside_down" ${p.upside_down ? 'checked' : ''}></label>`;
  h += '<p class="hint">Not yet proven on a real printer: TSPL, cutter/peel modes, RFID and Godex ZPL emulation. Print a test label first.</p>';
  $('#prnfields').innerHTML = h;
}
function openPrinters(name = '') {
  const pick = $('#prnpick');
  pick.innerHTML = `<option value="">New printer…</option>` + state.printers.map((p) => `<option ${p.name === name ? 'selected' : ''}>${esc(p.name)}</option>`).join('');
  const p = state.printers.find((x) => x.name === name);
  prnEditing = { ...PRN_DEFAULT, ...(p || {}) };
  prnOld = p ? p.name : '';
  $('#prnerr').textContent = '';
  prnFields();
  if (!$('#prndlg').open) $('#prndlg').showModal();
  call('list_queues').then((q) => { queues = q; if (prnEditing.connection === 'queue') prnFields(); }).catch(() => {});
}
$('#prnpick').onchange = (e) => openPrinters(e.target.value);
$('#prnfields').addEventListener('change', (e) => {
  const k = e.target.dataset.p2;
  if (!k) return;
  let v = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
  if (e.target.type === 'number' || k === 'dpi') v = parseFloat(v) || 0;
  prnEditing[k] = v;
  if (['connection', 'language'].includes(k)) prnFields();
});
const prnMsg = (t, ok) => { $('#prnerr').textContent = t; $('#prnerr').className = ok ? 'ok' : 'err'; };
$('#prnsave').onclick = async () => {
  try { await call('save_printer', { printer: prnEditing, oldName: prnOld, old_name: prnOld }); await loadPrinters(); openPrinters(prnEditing.name); prnMsg('Saved.', true); } catch (e) { prnMsg(String(e)); }
};
$('#prntest').onclick = async () => {
  prnMsg('Sending…', true);
  try { prnMsg(await call('test_printer', { printer: prnEditing }), true); } catch (e) { prnMsg(String(e)); }
};
$('#prndel').onclick = async () => {
  if (!prnOld || !window.confirm(`Delete printer '${prnOld}'?`)) return;
  try { await call('delete_printer', { name: prnOld }); await loadPrinters(); openPrinters(''); } catch (e) { prnMsg(String(e)); }
};
loadPrinters();

// ---------- print history ----------
let history = [];
const keyValues = (v) => Object.entries(v || {}).slice(0, 4).map(([k, x]) => `${k}=${x}`).join(', ');
async function openHistory() {
  try { history = await call('print_history'); } catch (e) { history = []; status(String(e), true); }
  $('#histlist').innerHTML = history.length
    ? `<table><thead><tr><th>Time</th><th>Label</th><th>Printer</th><th>Labels</th><th>First</th><th>Last</th></tr></thead><tbody>${history.map((h) => `<tr><td>${esc(h.time)}</td><td title="${esc(h.file)}">${esc(h.label)}</td><td>${esc(h.printer)}</td><td>${h.count}</td><td title="${esc(keyValues(h.first))}">${esc(keyValues(h.first))}</td><td title="${esc(keyValues(h.last))}">${esc(keyValues(h.last))}</td></tr>`).join('')}</tbody></table>`
    : '<p class="hint" style="padding:6px">Nothing printed yet.</p>';
  $('#histdlg').showModal();
}
$('#histcsv').onclick = async () => {
  const q = (s) => `"${String(s ?? '').replace(/"/g, '""')}"`;
  const vars = [...new Set(history.flatMap((h) => Object.keys(h.first || {})))];
  const csv = [['time', 'label', 'file', 'printer', 'count', ...vars.map((v) => 'first ' + v), ...vars.map((v) => 'last ' + v)].map(q).join(',')]
    .concat(history.map((h) => [h.time, h.label, h.file, h.printer, h.count, ...vars.map((v) => h.first?.[v]), ...vars.map((v) => h.last?.[v])].map(q).join(','))).join('\r\n');
  if (TAURI) { try { const p = await call('export_file', { name: 'print-history.csv', ext: 'csv', contents: csv }); if (p) status('Saved ' + p); } catch (e) { status(String(e), true); } }
  else download('print-history.csv', csv, 'text/csv');
};

// ---------- wiring ----------
const actions = {
  new: async () => { if (await confirmDiscard()) load(blankLabel(), null); },
  open: openFile,
  save: () => saveFile(false),
  saveas: () => saveFile(true),
  example: async () => { if (await confirmDiscard()) load(JSON.parse(await call('example_label')), null); },
  undo, redo,
  dup: () => {
    const src = selected();
    if (!src.length) return;
    const map = {};
    const copies = src.map((o) => {
      const c = JSON.parse(JSON.stringify(o));
      c.id = newId(o.id.replace(/\d+$/, ''));
      map[o.id] = c.id;
      c.x_mm += 2; c.y_mm += 2; c.locked = false;
      state.label.objects.push(c); // reserve the id for the next newId()
      return c;
    });
    state.label.objects.splice(-copies.length);
    let g = 1;
    while (state.label.objects.some((o) => o.group === 'group' + g)) g++;
    const groups = {};
    for (const c of copies) {
      if (c.group) c.group = groups[c.group] ||= 'group' + g++;
      if (c.anchor && map[c.anchor.to]) c.anchor.to = map[c.anchor.to];
    }
    mutate((l) => l.objects.push(...copies));
    state.multi = new Set(copies.map((c) => c.id));
    state.sel = copies[0].id;
    $('#props').dataset.id = '';
    refresh();
  },
  del: () => {
    const ids = new Set(selected().filter((o) => !o.locked).map((o) => o.id));
    if (!ids.size) return;
    mutate((l) => { l.objects = l.objects.filter((o) => !ids.has(o.id)); });
    select(null);
  },
  selectall: () => { state.multi = new Set(state.label.objects.map((o) => o.id)); state.sel = state.label.objects[0]?.id || null; $('#props').dataset.id = ''; refresh(); },
  front: () => reorder(1), back: () => reorder(-1),
  export: exportSvg,
  print: openPrint,
  printers: () => openPrinters(state.printers[0]?.name || ''),
  history: openHistory,
};
function reorder(dir) {
  const sel = selected();
  if (!sel.length) return;
  mutate((l) => {
    l.objects = l.objects.filter((x) => !sel.includes(x));
    if (dir > 0) l.objects.push(...sel); else l.objects.unshift(...sel);
  });
}

document.querySelectorAll('[data-act]').forEach((b) => (b.onclick = () => actions[b.dataset.act]()));
document.querySelectorAll('[data-add]').forEach((b) => (b.onclick = () => add(b.dataset.add)));
$('#props').addEventListener('change', onPropInput);
$('#props').addEventListener('input', (e) => { if (e.target.type !== 'checkbox' && e.target.tagName !== 'SELECT') onPropInput(e); });
$('#labelform').addEventListener('change', (e) => {
  const k = e.target.dataset.l;
  let v = e.target.value;
  if (k !== 'name' && k !== 'rfid_epc') { v = parseFloat(v); if (!isFinite(v) || v < 0) return; }
  mutate((l) => { l[k] = v; });
});
$('#exportfmt').addEventListener('change', (e) => { const f = e.target.value; e.target.value = ''; if (f) exportAs(f); });
$('#zoom').addEventListener('change', (e) => { state.fit = e.target.value === 'fit'; if (!state.fit) state.zoom = parseFloat(e.target.value); refresh(); });
$('#addvar').onclick = () => {
  let i = 1;
  while (state.label.variables.some((v) => v.name === 'var' + i)) i++;
  mutate((l) => l.variables.push({ name: 'var' + i, source: 'serial', ...defaultsFor('serial') }));
};

window.addEventListener('keydown', (e) => {
  const typing = ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement.tagName);
  const mod = e.ctrlKey || e.metaKey;
  if (mod && e.key.toLowerCase() === 's') { e.preventDefault(); saveFile(e.shiftKey); return; }
  if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); openFile(); return; }
  if (mod && e.key.toLowerCase() === 'p') { e.preventDefault(); openPrint(); return; }
  if (typing) return;
  if (mod && e.key.toLowerCase() === 'z') { e.preventDefault(); e.shiftKey ? redo() : undo(); return; }
  if (mod && e.key.toLowerCase() === 'y') { e.preventDefault(); redo(); return; }
  if (mod && e.key.toLowerCase() === 'd') { e.preventDefault(); actions.dup(); return; }
  if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); actions.del(); return; }
  if (mod && e.key.toLowerCase() === 'a') { e.preventDefault(); actions.selectall(); return; }
  if (mod && e.key.toLowerCase() === 'g') { e.preventDefault(); e.shiftKey ? ungroupSelection() : groupSelection(); return; }
  if (mod && e.key.toLowerCase() === 'r') {
    e.preventDefault();
    const sel = selected().filter((o) => !o.locked);
    if (sel.length) mutate(() => { for (const o of sel) o.rotation = ((o.rotation || 0) + (e.shiftKey ? 270 : 90)) % 360; });
    $('#props').dataset.id = '';
    return;
  }
  const step = e.shiftKey ? 5 : 0.5;
  const moves = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
  const movers = selected().filter((o) => !o.locked);
  if (movers.length && moves[e.key]) {
    e.preventDefault();
    mutate(() => { for (const o of movers) { o.x_mm = Math.round((o.x_mm + moves[e.key][0]) * 100) / 100; o.y_mm = Math.round((o.y_mm + moves[e.key][1]) * 100) / 100; } });
  }
});
window.addEventListener('beforeunload', (e) => { if (state.dirty) { e.preventDefault(); e.returnValue = ''; } });

call('symbologies').then((list) => { SYMBOLOGIES = list; refresh(); }).catch((e) => { status('Could not load barcode types: ' + e, true); refresh(); });
