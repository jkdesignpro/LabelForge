// LabelForge designer: selection, properties, variables, files.
// Free software under the GNU AGPL v3 or later.

import {
  $, $$, MM_PX, TAURI, ask, blankLabel, call, catalog, download, esc, exportText, isLocked, layerOf, newId, newIds, obj,
  remember, round2, selected, state, status, why, here, onPart,
} from './core.js';
import { renderCanvas, renderOverlay } from './canvas.js';
import { SHAPES } from './shapes.js';
import { openSettings, openStart, openSymbols, recolour, renderStockName } from './library.js';
import { currentRecord, loadConnections, loadData, renderDataPanel, runRecords } from './data.js';
import { loadPrinters, openHistory, openPrint, openPrinters } from './printing.js';
import { closeStation, openStation } from './station.js';
import { openForms } from './forms.js';
import { can, onLogin, signIn } from './users.js';
import { openVersions, setVersionHooks, versionsOpened, versionsSaved } from './versions.js';
import { renderParts, usesParts } from './parts.js';

const SYM_GROUPS = { linear: 'Linear', retail: 'Retail (EAN/UPC)', gs1: 'GS1', two_d: '2D', stacked: 'Stacked', hibc: 'HIBC (health)', postal: 'Postal', other: 'Other' };
const symName = (key) => (catalog.symbologies.find((s) => s.key === key) || { name: key }).name;
const symInfo = (key) => catalog.symbologies.find((s) => s.key === key) || { key, name: key, group: 'other', example: '' };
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

// ---------- history ----------
export const snapshot = () => JSON.stringify(state.label);
let saveTimer = 0;
function autosaveSoon() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => call('autosave', { state: { path: state.path, label: state.label } }).catch(() => {}), 1500);
}
function autosaveClear() {
  clearTimeout(saveTimer);
  call('autosave', {}).catch(() => {});
}
export function commit(before) {
  if (before !== snapshot()) {
    state.undo.push(before);
    if (state.undo.length > 200) state.undo.shift();
    state.redo = [];
    state.dirty = true;
    autosaveSoon();
  }
}
// What is being typed in, so that a word is one step back and not one for each letter.
let typing = null;
export function mutate(fn, tag = '') {
  const before = snapshot();
  fn(state.label);
  const now = Date.now();
  if (tag && typing?.tag === tag && now - typing.at < 1500 && state.undo.length) {
    if (before !== snapshot()) { state.redo = []; state.dirty = true; autosaveSoon(); }
  } else commit(before);
  typing = tag ? { tag, at: now } : null;
  refresh();
}
function step(from, to) {
  typing = null;
  if (!from.length) return;
  to.push(snapshot());
  state.label = JSON.parse(from.pop());
  state.dirty = true;
  autosaveSoon();
  state.multi = new Set([...state.multi].filter((id) => obj(id) && onPart(obj(id))));
  if (!state.multi.has(state.sel)) state.sel = [...state.multi][0] || null;
  rebuildProps();
  refresh();
}
const undo = () => step(state.undo, state.redo);
const redo = () => step(state.redo, state.undo);

// ---------- helpers ----------
function describe(o) {
  if (o.name) return o.name;
  const k = o.kind;
  switch (k.type) {
    case 'text': return 'Text: ' + k.text.split('\n')[0];
    case 'barcode': return symName(k.symbology) + ': ' + k.data;
    case 'image': return 'Picture';
    case 'table': return 'Table: ' + (k.rows[0] || []).filter(Boolean).join(', ');
    case 'path': return k.cut ? 'Cut line' : 'Shape';
    default: return k.cut ? 'Cut line' : { rect: 'Rectangle', ellipse: 'Ellipse', line: 'Line' }[k.type];
  }
}

// ---------- lists on the left ----------
let dragged = null;
function renderObjList() {
  const ol = $('#objlist');
  ol.innerHTML = '';
  // Top-most object first.
  here().reverse().forEach((o) => {
    const li = document.createElement('li');
    li.innerHTML = `<span>${esc(describe(o))}</span>${o.layer ? `<i>${esc(o.layer)}</i>` : ''}<button class="tiny${o.locked ? ' set' : ''}" data-lock title="${o.locked ? 'Unlock' : 'Lock'}">${o.locked ? 'locked' : 'lock'}</button>`;
    li.title = o.id;
    li.dataset.id = o.id;
    li.draggable = true;
    if (state.multi.has(o.id)) li.className = 'on';
    li.onclick = (e) => {
      if (e.target.dataset.lock !== undefined) { mutate(() => { o.locked = !o.locked; }); rebuildProps(); return; }
      select(o.id, e.shiftKey || e.ctrlKey || e.metaKey);
    };
    ol.appendChild(li);
  });
}
$('#objlist').addEventListener('dragstart', (e) => { dragged = e.target.closest('li')?.dataset.id; e.dataTransfer.setData('text/plain', dragged); e.dataTransfer.effectAllowed = 'move'; });
$('#objlist').addEventListener('dragover', (e) => {
  const li = e.target.closest('li');
  if (!dragged || !li) return;
  e.preventDefault();
  for (const x of $$('#objlist li')) x.classList.remove('above', 'below');
  li.classList.add(e.offsetY < li.offsetHeight / 2 ? 'above' : 'below');
});
$('#objlist').addEventListener('drop', (e) => {
  const li = e.target.closest('li');
  if (!dragged || !li || li.dataset.id === dragged) { renderObjList(); return; }
  e.preventDefault();
  const above = li.classList.contains('above');
  const [id, to] = [dragged, li.dataset.id];
  mutate((l) => {
    const o = l.objects.splice(l.objects.findIndex((x) => x.id === id), 1)[0];
    // The list shows the top object first; the label stores it last.
    l.objects.splice(l.objects.findIndex((x) => x.id === to) + (above ? 1 : 0), 0, o);
  });
});
$('#objlist').addEventListener('dragend', () => { dragged = null; renderObjList(); });

function renderLayers() {
  const box = $('#layers');
  if (box.contains(document.activeElement) && document.activeElement.tagName === 'INPUT') return;
  box.innerHTML = (state.label.layers || []).map((l, i) => `<div class="layer" data-i="${i}">
    <input data-y="name" value="${esc(l.name)}" title="Layer name">
    <button class="tiny${l.visible ? ' set' : ''}" data-y="visible" title="Show in the designer">show</button>
    <button class="tiny${l.print ? ' set' : ''}" data-y="print" title="Include when printing">print</button>
    <button class="tiny${l.locked ? ' set' : ''}" data-y="locked" title="Lock everything on the layer">lock</button>
    <button class="tiny" data-y="del" title="Remove the layer (its objects stay)">✕</button>
    <input data-y="condition" value="${esc(l.condition)}" placeholder='print if… e.g. country = "UK"' title="Formula: print the layer only when it is true">
  </div>`).join('') || '<p class="hint">Layers show, print or lock objects together.</p>';
}
$('#addlayer').onclick = () => mutate((l) => {
  l.layers = l.layers || [];
  let n = l.layers.length + 1;
  while (l.layers.some((x) => x.name === 'Layer ' + n)) n++;
  l.layers.push({ name: 'Layer ' + n, visible: true, print: true, locked: false, condition: '' });
  // Selected objects go on it straight away.
  for (const o of selected()) o.layer = 'Layer ' + n;
  rebuildProps();
});
$('#layers').addEventListener('click', (e) => {
  const k = e.target.dataset.y;
  if (!k || e.target.tagName !== 'BUTTON') return;
  const i = +e.target.closest('.layer').dataset.i;
  mutate((l) => {
    const y = l.layers[i];
    if (k !== 'del') { y[k] = !y[k]; return; }
    for (const o of l.objects) if (o.layer === y.name) o.layer = '';
    l.layers.splice(i, 1);
  });
  rebuildProps();
});
$('#layers').addEventListener('change', (e) => {
  const k = e.target.dataset.y;
  if (!k) return;
  const i = +e.target.closest('.layer').dataset.i;
  mutate((l) => {
    const y = l.layers[i];
    const v = e.target.value.trim();
    if (k === 'name') {
      if (!v || l.layers.some((x, j) => j !== i && x.name === v)) return;
      for (const o of l.objects) if (o.layer === y.name) o.layer = v;
    }
    y[k] = v;
  });
  rebuildProps();
});

export function renderChecks() {
  const box = $('#checks');
  // A check starts with the name of its object: a click selects it.
  const about = (t) => { const name = t.split(': ')[0]; return t.includes(': ') ? state.label.objects.find((o) => (o.name || o.id) === name) : null; };
  const line = (t, c) => { const o = about(t); return `<li class="${c}${o ? ' go' : ''}" ${o ? `data-go="${esc(o.id)}" title="Click to select it"` : ''}>${esc(o ? `${describe(o)}: ${t.slice(t.indexOf(': ') + 2)}` : t)}</li>`; };
  let h = state.errors.map((t) => line(t, 'bad')).join('') + state.warnings.map((t) => line(t, state.sms?.errors.includes(t) ? 'bad' : 'warn')).join('');
  if (state.sms) {
    const n = state.sms.ribbons.length;
    h += line(n ? `SMS-R1 ribbon${n > 1 ? 's' : ''}: ${state.sms.ribbons.join(', ')}` : 'SMS-R1: nothing to print yet', 'ok');
    h += line(state.sms.cut ? 'SMS-R1: cuts along your cut line' : "SMS-R1: no cut line, so Rebo's Manager adds a rounded rectangle", 'ok');
  }
  box.innerHTML = h || line('Nothing to fix', 'ok');
}

function renderLabelForm() {
  for (const el of $$('[data-l]')) {
    if (document.activeElement !== el) el.value = state.label[el.dataset.l] ?? '';
  }
  $('#taperow').style.display = state.label.model === 'sms-r1' ? '' : 'none';
  renderStockName();
}

// ---------- properties ----------
export function rebuildProps() {
  const p = $('#props');
  p.dataset.id = '';
  if (p.contains(document.activeElement)) document.activeElement.blur();
  renderProps();
}
function field(label, key, value, type = 'text', extra = '') {
  if (type === 'checkbox') return `<label class="check">${label} <input type="checkbox" data-k="${key}" ${value ? 'checked' : ''} ${extra}></label>`;
  if (type === 'textarea') return `<label>${label} <textarea data-k="${key}" ${extra}>${esc(value)}</textarea></label>`;
  if (type === 'color') return colour(label, key, value);
  return `<label>${label} <input type="${type}" data-k="${key}" value="${esc(value)}" ${extra}></label>`;
}
const hex = (rgb) => '#' + rgb.map((v) => v.toString(16).padStart(2, '0')).join('');
/** Free colour, or the SMS-R1's ribbons for labels made for it. */
function colour(label, key, value) {
  const v = (value || '#000000').toLowerCase();
  if (state.label.model !== 'sms-r1') return `<label>${label} <input type="color" data-k="${key}" value="${esc(v)}"></label>`;
  const known = catalog.ribbons.some((r) => hex(r.rgb) === v);
  return `<label>${label} <span class="ribbon"><i style="background:${esc(v)}"></i><select data-k="${key}">${known ? '' : `<option value="${esc(v)}">${esc(v)} (not a ribbon)</option>`}
    ${catalog.ribbons.map((r) => `<option value="${hex(r.rgb)}" ${hex(r.rgb) === v ? 'selected' : ''}>${esc(r.name)}</option>`).join('')}</select></span></label>`;
}
// ---------- several objects at once ----------
const same = (list, f) => (list.length && list.every((x) => f(x) === f(list[0])) ? f(list[0]) : '');
const inkOf = (o) => (['text', 'barcode', 'table'].includes(o.kind.type) ? o.kind.color : ['rect', 'ellipse', 'line', 'path'].includes(o.kind.type) && !o.kind.cut ? (o.kind.stroke_mm > 0 || !o.kind.fill ? o.kind.stroke : o.kind.fill) : undefined);
function multiFields(sel) {
  const texts = sel.filter((x) => x.kind.type === 'text'), inked = sel.filter((x) => inkOf(x) !== undefined);
  let h = '';
  if (texts.length) {
    h += `<p class="hint">Change the ${texts.length === 1 ? 'text' : texts.length + ' texts'}:</p>
      <div class="pair"><label>Size pt <input type="number" min="1" step="0.5" id="multisize" value="${same(texts, (x) => x.kind.size_pt)}" placeholder="mixed"></label>
      <label>Font <input id="multifont" list="fontlist" value="${esc(same(texts, (x) => x.kind.font))}" placeholder="mixed"></label></div>
      <div class="btngrid"><button class="small" data-multi="bold">Bold</button><button class="small" data-multi="italic">Italic</button></div>`;
  }
  if (inked.length) h += colour('Colour', 'multi', same(inked, inkOf) || '#000000').replace('data-k="multi"', 'id="multicolour"');
  return h + `<div class="btngrid"><button class="small" data-multi="locked">${sel.every((x) => x.locked) ? 'Unlock' : 'Lock'}</button></div>`;
}
function wireMulti(p) {
  const texts = () => selected().filter((x) => x.kind.type === 'text');
  const again = () => { p.dataset.id = ''; renderProps(); };
  if ($('#multisize')) $('#multisize').oninput = (e) => { const v = parseFloat(e.target.value); if (v >= 1) mutate(() => { for (const x of texts()) x.kind.size_pt = v; }, 'multisize'); };
  if ($('#multifont')) $('#multifont').onchange = (e) => { const v = e.target.value.trim(); if (v) mutate(() => { for (const x of texts()) x.kind.font = v; }); };
  if ($('#multicolour')) $('#multicolour').oninput = (e) => {
    const v = e.target.value;
    mutate(() => {
      for (const x of selected()) {
        if (['text', 'barcode', 'table'].includes(x.kind.type)) x.kind.color = v;
        else if (inkOf(x) !== undefined) { if (x.kind.stroke_mm > 0 || !x.kind.fill) x.kind.stroke = v; if (x.kind.fill) x.kind.fill = v; }
      }
    }, 'multicolour');
    if (e.target.parentElement.className === 'ribbon') e.target.previousElementSibling.style.background = v;
  };
  $$('[data-multi]', p).forEach((b) => (b.onclick = () => {
    const k = b.dataset.multi, list = k === 'locked' ? selected() : texts();
    const on = !list.every((x) => (k === 'locked' ? x.locked : x.kind[k]));
    mutate(() => { for (const x of list) { if (k === 'locked') x.locked = on; else x.kind[k] = on; } });
    again();
  }));
}

function choice(label, key, value, opts) {
  return `<label>${label} <select data-k="${key}">${opts.map(([v, t]) => `<option value="${esc(v)}" ${v === value ? 'selected' : ''}>${esc(t)}</option>`).join('')}</select></label>`;
}

export function renderProps() {
  const p = $('#props');
  const o = obj(state.sel);
  if (!o) {
    p.dataset.id = '';
    p.innerHTML = '<p class="hint">Select an object, or add one from the left. Shift-click or drag a box on the label to select several. Double-click text to edit it.</p>';
    return;
  }
  const layers = state.label.layers || [];
  if (state.multi.size > 1) {
    if (p.dataset.id === 'multi:' + [...state.multi].join(',')) return;
    p.dataset.id = 'multi:' + [...state.multi].join(',');
    const sel = selected();
    const grouped = sel.every((x) => x.group && x.group === sel[0].group);
    p.innerHTML = `<p class="hint">${sel.length} objects selected. Align to the selection:</p>
      <div class="btngrid">${ALIGNS.map(([k, t]) => `<button class="small" data-align="${k}">${t}</button>`).join('')}</div>
      <div class="btngrid">${sel.length > 2 ? '<button class="small" data-align="dist-h">Space across</button><button class="small" data-align="dist-v">Space down</button>' : ''}
      <button class="small" data-align="same-w">Same width</button><button class="small" data-align="same-h">Same height</button>
      <button class="small" data-align="center-label-h">Centre on label ↔</button><button class="small" data-align="center-label-v">Centre on label ↕</button></div>
      <div class="btngrid">${grouped ? '<button class="small" id="ungroup">Ungroup</button>' : '<button class="small" id="group">Group</button>'}</div>
      ${multiFields(sel)}
      ${layers.length ? `<label>Move to layer <select id="multilayer"><option value="?">Choose…</option><option value="">(none)</option>${layers.map((l) => `<option>${esc(l.name)}</option>`).join('')}</select></label>` : ''}`;
    $$('[data-align]', p).forEach((b) => (b.onclick = () => alignSelection(b.dataset.align)));
    if ($('#group')) $('#group').onclick = groupSelection;
    if ($('#ungroup')) $('#ungroup').onclick = ungroupSelection;
    wireMulti(p);
    if ($('#multilayer')) $('#multilayer').onchange = (e) => { if (e.target.value !== '?') mutate(() => { for (const x of selected()) x.layer = e.target.value; }); };
    return;
  }
  if (p.dataset.id === o.id) {
    // Do not rebuild while the user is typing; just update the geometry.
    for (const k of ['x_mm', 'y_mm', 'w_mm', 'h_mm', 'rotation']) {
      const el = $(`[data-k="${k}"]`, p);
      if (el && el !== document.activeElement) el.value = o[k] || 0;
    }
    if (p.contains(document.activeElement)) return;
  }
  p.dataset.id = o.id;
  const k = o.kind;
  const num = 'step="0.1"';
  let h = field('Name', 'name', o.name || '', 'text', `placeholder="${esc(describe({ ...o, name: '' }))}"`);
  if (layers.length) h += choice('Layer', 'layer', o.layer || '', [['', '(none)'], ...layers.map((l) => [l.name, l.name])]);
  h += '<div class="pair">' + field('X mm', 'x_mm', o.x_mm, 'number', num) + field('Y mm', 'y_mm', o.y_mm, 'number', num);
  h += field('Width', 'w_mm', o.w_mm, 'number', num) + field('Height', 'h_mm', o.h_mm, 'number', num) + '</div>';
  h += field('Rotation °', 'rotation', o.rotation || 0, 'number', 'step="1" list="rotations"') + '<datalist id="rotations"><option>0</option><option>90</option><option>180</option><option>270</option></datalist>';
  if (k.type === 'text') {
    h += field('Text', 'kind.text', k.text, 'textarea');
    h += field('Font', 'kind.font', k.font, 'text', 'list="fontlist"');
    h += field('Size pt', 'kind.size_pt', k.size_pt, 'number', 'step="0.5" min="2"');
    h += '<div class="checks">' + field('Bold', 'kind.bold', k.bold, 'checkbox') + field('Italic', 'kind.italic', k.italic, 'checkbox') + field('Inverse', 'kind.inverse', k.inverse, 'checkbox');
    h += field('Word wrap', 'kind.wrap', !!k.wrap, 'checkbox') + field('Shrink to fit', 'kind.shrink', !!k.shrink, 'checkbox') + field('Rich text', 'kind.rich', !!k.rich, 'checkbox') + '</div>';
    if (k.rich) h += '<p class="hint">Use <code>&lt;b&gt;bold&lt;/b&gt;</code>, <code>&lt;i&gt;italic&lt;/i&gt;</code>, <code>&lt;u&gt;underline&lt;/u&gt;</code>.</p>';
    h += field('Colour', 'kind.color', k.color, 'color');
    h += choice('Shape', 'kind.curve', k.curve || '', [['', 'Straight'], ['top', 'Round the top of a circle'], ['bottom', 'Round the bottom of a circle']]);
    if (!k.curve) {
      h += choice('List', 'kind.list', k.list || '', [['', 'No'], ['bullet', 'Bullets, one for each line'], ['dash', 'Dashes'], ['number', 'Numbers: 1. 2. 3.']]);
      if (!k.list) h += choice('Align', 'kind.align', k.align || 'left', [['left', 'Left'], ['center', 'Centre'], ['right', 'Right']]);
      h += choice('Vertical', 'kind.valign', k.valign || 'top', [['top', 'Top'], ['middle', 'Middle'], ['bottom', 'Bottom']]);
      h += field('Line spacing', 'kind.line_spacing', k.line_spacing || 1.2, 'number', 'step="0.05" min="0.5" max="4"');
    }

  } else if (k.type === 'barcode') {
    const info = symInfo(k.symbology);
    h += `<label>Type <select data-k="kind.symbology">${Object.entries(SYM_GROUPS).map(([g, gname]) => {
      const list = catalog.symbologies.filter((x) => x.group === g);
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
    if (eccKind) h += choice('Error corr.', 'kind.qr_ecc', k.qr_ecc || '', ecc[eccKind]);
    if (/pdf417/.test(k.symbology)) h += field('Columns', 'kind.columns', k.columns || 0, 'number', 'min="0" max="30" step="1"');
    if (k.symbology === 'maxicode') {
      h += choice('Mode', 'kind.maxi_mode', String(k.maxi_mode || 0), [['0', 'Auto (4)'], ['2', '2 (US postcode)'], ['3', '3 (intl postcode)'], ['4', '4 (standard)'], ['5', '5 (full ECC)'], ['6', '6 (reader prog.)']]);
      if (k.maxi_mode === 2 || k.maxi_mode === 3) h += field('Primary', 'kind.maxi_primary', k.maxi_primary || '');
    }
    if (!['two_d'].includes(info.group) && !/datamatrix|_qr|aztec|maxicode/.test(k.symbology)) h += field('Show text', 'kind.show_text', k.show_text, 'checkbox');
    h += field('Quiet zone', 'kind.quiet_zone', !!k.quiet_zone, 'checkbox');
    h += field('Colour', 'kind.color', k.color, 'color');
    h += '<p class="hint" id="module"></p>';
  } else if (['rect', 'ellipse', 'line', 'path'].includes(k.type)) {
    if (k.type === 'path') h += `<label>Outline <select id="outline"><option value="">Change…</option>${SHAPES.map(([key, n]) => `<option value="${key}">${esc(n)}</option>`).join('')}<option value="file">From an SVG file…</option></select></label>`;
    if (k.type !== 'line') h += field('Cut line', 'kind.cut', !!k.cut, 'checkbox', 'title="For print-and-cut machines such as the SMS-R1"');
    if (k.cut) h += '<p class="hint">Cut along this shape. It is never printed. Shown thicker here than it is.</p>';
    else {
      h += field('Line mm', 'kind.stroke_mm', k.stroke_mm, 'number', 'step="0.05" min="0"');
      h += field('Line colour', 'kind.stroke', k.stroke, 'color');
      if (k.type !== 'line') {
        h += field('Filled', 'fillon', !!k.fill, 'checkbox');
        if (k.fill) h += field('Fill colour', 'kind.fill', k.fill, 'color');
      }
    }
    if (k.type === 'rect') h += field('Corner mm', 'kind.radius_mm', k.radius_mm, 'number', 'step="0.1" min="0"');
  } else if (k.type === 'table') {
    h += field('Cells', 'tablecells', k.rows.map((r) => r.join(' | ')).join('\n'), 'textarea', 'rows="5" wrap="off"');
    h += '<p class="hint">One row on each line, with | between the cells. Rows pasted from a spreadsheet work too. <code>{name}</code> works as in a text.</p>';
    h += '<div class="pair">' + field('Column widths', 'tablewidths', (k.col_widths || []).join(' '), 'text', 'placeholder="equal, or e.g. 3 1 1"') + field('Column align', 'tablealigns', (k.aligns || []).map((a) => a[0].toUpperCase()).join(' '), 'text', 'placeholder="L C R"') + '</div>';
    h += field('Font', 'kind.font', k.font, 'text', 'list="fontlist"');
    h += '<div class="pair">' + field('Size pt', 'kind.size_pt', k.size_pt, 'number', 'step="0.5" min="2"') + field('Padding mm', 'kind.pad_mm', k.pad_mm, 'number', 'step="0.1" min="0"') + '</div>';
    h += '<div class="checks">' + field('Heading row', 'kind.header', k.header, 'checkbox') + field('Heading filled', 'headfill', !!k.header_fill, 'checkbox');
    h += field('Word wrap', 'kind.wrap', !!k.wrap, 'checkbox') + field('Shrink to fit', 'kind.shrink', !!k.shrink, 'checkbox') + '</div>';
    h += field('Colour', 'kind.color', k.color, 'color');
    h += choice('Lines', 'kind.grid', k.grid || 'all', [['all', 'All'], ['rows', 'Between rows'], ['outer', 'Frame only'], ['none', 'None']]);
    if (k.grid !== 'none') h += field('Line mm', 'kind.line_mm', k.line_mm, 'number', 'step="0.05" min="0"');
  } else if (k.type === 'image') {
    h += '<div class="btngrid"><button id="replaceimg" class="small">Replace…</button><button id="tosymbol" class="small">Pick a symbol…</button></div>';
    if (k.data_uri.startsWith('data:image/svg')) h += colour('Recolour', 'recolour', remember.get('recolour', '#000000')) + '<p class="hint">Gives the whole drawing one colour.</p>';
    h += field('Picture file', 'kind.path', k.path || '', 'text', 'placeholder="optional, e.g. P:\\photos\\{part}.png or .pdf"');
    h += '<p class="hint">A picture file path (it can use variables) is read for every label when printing. The embedded picture is then only a placeholder.</p>';
  }
  const others = here().filter((x) => x.id !== o.id);
  h += `<details class="rules" ${o.condition || o.anchor?.to || o.no_print ? 'open' : ''}><summary>Printing and position rules</summary>`;
  h += field('Print if', 'condition', o.condition || '', 'text', 'placeholder="always (e.g. NOT EMPTY(lot))"');
  h += `<label>Anchor to <select data-k="anchor.to"><option value="">(none, fixed position)</option>${others.map((x) => `<option value="${esc(x.id)}" ${o.anchor?.to === x.id ? 'selected' : ''}>${esc(describe(x))}</option>`).join('')}</select></label>`;
  if (o.anchor?.to) {
    h += choice('Horizontal', 'anchor.horizontal', o.anchor.horizontal || 'none', [['none', 'Own X'], ['left', 'Align left (X = offset)'], ['right', 'Right of it (X = gap)']]);
    h += choice('Vertical', 'anchor.vertical', o.anchor.vertical || 'below', [['none', 'Own Y'], ['top', 'Align top (Y = offset)'], ['below', 'Below it (Y = gap)']]);
  }
  h += field('Do not print', 'no_print', !!o.no_print, 'checkbox', 'title="Show in the designer only, e.g. a picture of pre-printed stock"') + field('Locked', 'locked', o.locked, 'checkbox') + '</details>';
  p.innerHTML = h;
  if ($('#useexample')) $('#useexample').onclick = () => { mutate(() => { o.kind.data = symInfo(o.kind.symbology).example; }); rebuildProps(); };
  const ai = $('#gs1ai');
  if (ai) ai.onchange = () => { if (ai.value) { mutate(() => { o.kind.data += `(${ai.value})`; }); rebuildProps(); } };
  if ($('#replaceimg')) $('#replaceimg').onclick = () => { imageTarget = o.id; $('#imagefile').click(); };
  if ($('#tosymbol')) $('#tosymbol').onclick = () => openSymbols((uri) => { mutate(() => { obj(o.id).kind.data_uri = uri; }); rebuildProps(); });
  const ol = $('#outline');
  if (ol) ol.onchange = () => {
    if (ol.value === 'file') { ol.value = ''; importOutline(o.id); return; }
    const s = SHAPES.find((x) => x[0] === ol.value);
    if (s) mutate(() => { o.kind.d = s[2]; });
  };
  renderModule();
}

function renderModule() {
  const el = $('#module');
  const m = state.boxes[state.sel]?.module_mm;
  if (el) el.textContent = m ? `Narrowest bar or cell: ${m.toFixed(3)} mm (${Math.round((m * state.label.dpi) / 25.4)} dots at ${state.label.dpi} dpi)` : '';
}

const REBUILD = ['kind.symbology', 'kind.maxi_mode', 'fillon', 'locked', 'anchor.to', 'kind.rich', 'kind.curve', 'kind.cut', 'recolour', 'kind.list', 'kind.grid'];
function onPropInput(e) {
  const el = e.target;
  const key = el.dataset.k;
  const o = obj(state.sel);
  if (!key || !o) return;
  let v = el.type === 'checkbox' ? el.checked : el.value;
  // Typing already did it. Doing it again when the field is left would build
  // the panel anew, and the click that left the field would land on nothing.
  const typed = e.type === 'change' && el.type !== 'checkbox' && el.tagName !== 'SELECT' && !REBUILD.includes(key);
  if (typed && el.type !== 'number') return;
  if (el.type === 'number' || key === 'kind.maxi_mode') {
    v = parseFloat(v);
    if (!isFinite(v)) return;
    // A box cannot be inside out, and letters and lines have a size.
    const least = { w_mm: o.kind.type === 'line' ? 0 : 0.1, h_mm: o.kind.type === 'line' ? 0 : 0.1, 'kind.size_pt': 1, 'kind.text_size_pt': 1, 'kind.stroke_mm': 0, 'kind.radius_mm': 0, 'kind.line_spacing': 0.5, 'kind.line_mm': 0, 'kind.pad_mm': 0 }[key];
    if (least !== undefined && v < least) { if (e.type !== 'change') return; v = least; el.value = v; }
    else if (typed) return;
  }
  mutate(() => {
    if (key === 'fillon') o.kind.fill = v ? '#000000' : '';
    else if (key === 'tablecells') o.kind.rows = v.split('\n').map((r) => r.split(/\t|\|/).map((c) => c.trim()));
    else if (key === 'tablewidths') o.kind.col_widths = v.split(/[\s,;]+/).map(parseFloat).filter((x) => x > 0);
    else if (key === 'tablealigns') o.kind.aligns = (v.toLowerCase().match(/[lcr]/g) || []).map((c) => ({ l: 'left', c: 'center', r: 'right' }[c]));
    else if (key === 'headfill') o.kind.header_fill = v ? o.kind.color : '';
    else if (key === 'recolour') { remember.set('recolour', v); o.kind.data_uri = recolour(o.kind.data_uri, v); }
    else if (key === 'anchor.to') o.anchor = v ? { to: v, horizontal: o.anchor?.horizontal || 'none', vertical: o.anchor?.vertical || 'below' } : null;
    else if (key.startsWith('anchor.')) o.anchor[key.slice(7)] = v;
    else if (key.startsWith('kind.')) o.kind[key.slice(5)] = v;
    else o[key] = v;
  }, `${o.id}:${key}`);
  if (el.parentElement.className === 'ribbon') el.previousElementSibling.style.background = v;
  // Structure-changing fields rebuild the panel.
  if (REBUILD.includes(key) && e.type === 'change') rebuildProps();
}

/** Edit text in place on the label. */
export function editText(o, hit) {
  const t = document.createElement('textarea');
  t.className = 'inplace';
  t.value = o.kind.text;
  Object.assign(t.style, {
    left: hit.style.left, top: hit.style.top, minWidth: hit.style.width, minHeight: hit.style.height,
    fontSize: Math.max(9, (o.kind.size_pt / 72) * 25.4 * MM_PX * state.zoom) + 'px', fontFamily: `${o.kind.font}, sans-serif`, fontWeight: o.kind.bold ? 'bold' : '',
    textAlign: o.kind.align,
  });
  const grow = () => { t.style.width = '0'; t.style.height = '0'; t.style.width = t.scrollWidth + 12 + 'px'; t.style.height = t.scrollHeight + 'px'; };
  t.addEventListener('input', grow);
  let done = false;
  const finish = (keep) => {
    if (done) return;
    done = true;
    t.remove();
    if (keep && t.value !== o.kind.text) mutate(() => { obj(o.id).kind.text = t.value; });
    rebuildProps();
  };
  t.addEventListener('blur', () => finish(true));
  t.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Escape') finish(false);
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) finish(true);
  });
  $('#paper').appendChild(t);
  grow();
  t.focus();
  t.select();
}

// ---------- align, distribute, group ----------
const ALIGNS = [['left', 'Left'], ['hcenter', 'Centre ↔'], ['right', 'Right'], ['top', 'Top'], ['vcenter', 'Middle ↕'], ['bottom', 'Bottom']];
function alignSelection(how) {
  const sel = selected().filter((o) => !isLocked(o));
  if (!sel.length) return;
  const L = state.label;
  const all = selected();
  const minX = Math.min(...all.map((o) => o.x_mm)), maxX = Math.max(...all.map((o) => o.x_mm + o.w_mm));
  const minY = Math.min(...all.map((o) => o.y_mm)), maxY = Math.max(...all.map((o) => o.y_mm + o.h_mm));
  mutate(() => {
    if (how === 'dist-h' || how === 'dist-v') {
      const hz = how === 'dist-h';
      const list = [...sel].sort((a, b) => (hz ? a.x_mm - b.x_mm : a.y_mm - b.y_mm));
      const total = list.reduce((n, o) => n + (hz ? o.w_mm : o.h_mm), 0);
      const gap = ((hz ? maxX - minX : maxY - minY) - total) / (list.length - 1);
      let pos = hz ? minX : minY;
      for (const o of list) { if (hz) o.x_mm = round2(pos); else o.y_mm = round2(pos); pos += (hz ? o.w_mm : o.h_mm) + gap; }
      return;
    }
    for (const o of sel) {
      switch (how) {
        case 'left': o.x_mm = round2(minX); break;
        case 'right': o.x_mm = round2(maxX - o.w_mm); break;
        case 'hcenter': o.x_mm = round2((minX + maxX) / 2 - o.w_mm / 2); break;
        case 'top': o.y_mm = round2(minY); break;
        case 'bottom': o.y_mm = round2(maxY - o.h_mm); break;
        case 'vcenter': o.y_mm = round2((minY + maxY) / 2 - o.h_mm / 2); break;
        case 'same-w': o.w_mm = obj(state.sel).w_mm; break;
        case 'same-h': o.h_mm = obj(state.sel).h_mm; break;
        case 'center-label-h': o.x_mm = round2(o.x_mm + (L.width_mm - (maxX + minX)) / 2); break;
        case 'center-label-v': o.y_mm = round2(o.y_mm + (L.height_mm - (maxY + minY)) / 2); break;
      }
    }
  });
}
function groupSelection() {
  let i = 1;
  while (state.label.objects.some((o) => o.group === 'group' + i)) i++;
  mutate(() => { for (const o of selected()) o.group = 'group' + i; });
  rebuildProps();
}
function ungroupSelection() {
  mutate(() => { for (const o of selected()) o.group = ''; });
  rebuildProps();
}

// ---------- variables ----------
const VAR_SOURCES = [
  ['fixed', 'Fixed value'], ['prompt', 'Ask when printing'], ['serial', 'Serial / pattern'], ['global', 'Global counter (shared)'],
  ['date', 'Date / time'], ['formula', 'Formula'], ['field', 'Data source column'],
];
/** Give a variable another name, also where it is used. */
function renameVariable(l, from, to) {
  const braces = (t) => (typeof t === 'string' ? t.replaceAll(`{${from}}`, `{${to}}`) : t);
  // In a formula or condition the name stands on its own, but not inside "quotes".
  const word = /[\p{L}\p{N}_]+/gu;
  const bare = (t) => (typeof t === 'string' ? t.split(/("(?:\\.|[^"\\])*")/).map((part, i) => (i % 2 ? part : part.replace(word, (w) => (w === from ? to : w)))).join('') : t);
  for (const o of l.objects) {
    for (const k of ['text', 'data', 'path', 'maxi_primary']) if (o.kind[k] !== undefined) o.kind[k] = braces(o.kind[k]);
    if (o.kind.rows) o.kind.rows = o.kind.rows.map((r) => r.map(braces));
    if (o.condition) o.condition = bare(o.condition);
  }
  if (l.rfid_epc) l.rfid_epc = braces(l.rfid_epc);
  for (const v of l.variables) {
    if (v.name === from) v.name = to;
    for (const k of ['pattern', 'default']) if (v[k] !== undefined) v[k] = braces(v[k]);
    if (v.expr !== undefined) v.expr = bare(v.expr);
  }
}

export function renderVars() {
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
      h += `<details class="rules" ${r.scale ? 'open' : ''}><summary>Input rules${r.scale ? ' (from a scale)' : r.required || r.allowed || r.max_len || (r.options || []).length ? ' (set)' : ''}</summary>
        <label class="check">Required <input type="checkbox" data-r="required" ${r.required ? 'checked' : ''}></label>
        <label class="check">Upper case <input type="checkbox" data-r="uppercase" ${r.uppercase ? 'checked' : ''}></label>
        <label>Min length <input type="number" min="0" data-r="min_len" value="${r.min_len || 0}"></label>
        <label>Max length <input type="number" min="0" data-r="max_len" value="${r.max_len || 0}"></label>
        <label>Allowed <select data-r="allowed">${[['', 'Anything'], ['digits', 'Digits'], ['letters', 'Letters'], ['alnum', 'Letters + digits'], ['custom', 'Custom…']]
          .map(([k, t]) => `<option value="${k}" ${k === (r.allowed || '') ? 'selected' : ''}>${t}</option>`).join('')}</select></label>
        ${r.allowed === 'custom' ? `<label>Characters <input data-r="allowed_chars" value="${esc(r.allowed_chars || '')}"></label>` : ''}
        <label>Min value <input data-r="min" value="${esc(r.min || '')}"></label>
        <label>Max value <input data-r="max" value="${esc(r.max || '')}"></label>
        <label class="check">Start with the last value <input type="checkbox" data-r="remember" ${r.remember ? 'checked' : ''}></label>
        <label>Pick list <input data-r="options" value="${esc((r.options || []).join(', '))}" placeholder="303, 304, 316"></label>
        <label>From a scale <select data-r="scale">${[['', 'No, typed'], ['*', 'The first scale'], ...[...new Set([...state.scales, r.scale].filter((n) => n && n !== '*'))].map((n) => [n, n])]
          .map(([k, t]) => `<option value="${esc(k)}" ${k === (r.scale || '') ? 'selected' : ''}>${esc(t)}</option>`).join('')}</select></label>
        ${r.scale ? `<label>Weight in <select data-r="scale_unit">${[['', 'As the scale says'], ['g', 'g'], ['kg', 'kg'], ['mg', 'mg'], ['t', 't'], ['lb', 'lb'], ['oz', 'oz']].map(([k, t]) => `<option value="${k}" ${k === (r.scale_unit || '') ? 'selected' : ''}>${t}</option>`).join('')}</select></label>
        <label>Decimals <select data-r="scale_decimals">${[['', 'As the scale says'], ...[0, 1, 2, 3, 4].map((n) => [n, n])].map(([k, t]) => `<option value="${k}" ${String(k) === String(r.scale_decimals ?? '') ? 'selected' : ''}>${t}</option>`).join('')}</select></label>
        <p class="hint">The weight is read when the label is printed. The default above is only a sample for the designer. Min and max value refuse a weight outside them. Scales are set up in Settings.</p>` : ''}
      </details>`;
    }
    if (v.source === 'serial') h += inp('Pattern', 'pattern', v.pattern) + inp('Start', 'start', v.start ?? 1, 'number') + inp('Step', 'step', v.step ?? 1, 'number');
    if (v.source === 'global') {
      const next = state.counters[v.counter];
      h += inp('Counter', 'counter', v.counter, 'text', 'placeholder="e.g. shop-serial"') + inp('Pattern', 'pattern', v.pattern) + inp('Step', 'step', v.step ?? 1, 'number');
      h += `<label>Restart <select data-v="reset">${[['', 'Never'], ['day', 'Every day'], ['week', 'Every week'], ['month', 'Every month'], ['year', 'Every year']]
        .map(([k, t]) => `<option value="${k}" ${k === (v.reset || '') ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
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
          if (r === 'scale_decimals') { if (val === '') delete vv.rules[r]; else vv.rules[r] = +val; }
          if (r === 'scale' && !val) { delete vv.rules.scale_unit; delete vv.rules.scale_decimals; }
          return;
        }
        let val = e.target.value;
        if (k === 'name') {
          const to = val.trim();
          if (!to || /[{}"]/.test(to) || l.variables.some((x, j) => j !== i && x.name === to)) {
            e.target.value = vv.name;
            status(to ? `There is already a variable called ${to}, or the name has { } or " in it` : 'A variable needs a name', true);
            return;
          }
          renameVariable(l, vv.name, to);
          return;
        }
        if (['start', 'step', 'offset_days', 'offset_months'].includes(k)) val = parseInt(val, 10) || 0;
        if (k === 'source') l.variables[i] = { name: vv.name, source: val, ...defaultsFor(val) };
        else vv[k] = val;
      });
      if (k === 'source' || r === 'allowed' || r === 'scale') { document.activeElement.blur(); renderVars(); }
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
    global: { counter: 'serial', pattern: '{SEQ:000000}', step: 1, reset: '' },
    date: { pattern: '{DD}/{MM}/{YYYY}', offset_days: 0, offset_months: 0 },
    formula: { expr: '' },
    field: { column: '', default: '' },
  }[src];
}

// ---------- refresh and selection ----------
function fitZoom() {
  if (!state.fit) return;
  const st = $('#stage');
  const z = Math.min((st.clientWidth - 90) / (state.label.width_mm * MM_PX), (st.clientHeight - 90) / (state.label.height_mm * MM_PX));
  state.zoom = Math.max(0.05, Math.min(12, z));
}
window.addEventListener('resize', () => { if (state.fit) refresh(); });

let title = '';
function renderTitle() {
  const t = `${state.dirty ? '* ' : ''}${state.label.name} - LabelForge`;
  if (t === title) return;
  title = t;
  document.title = t;
  TAURI?.window?.getCurrentWindow().setTitle(t).catch(() => {});
}
export function refresh() {
  renderParts();
  fitZoom();
  renderTitle();
  renderOverlay();
  renderObjList();
  renderLayers();
  renderProps();
  renderLabelForm();
  renderVars();
  renderCanvas().then(renderModule);
}
/** While dragging: only the numbers. */
export const refreshLight = () => renderProps();

/** An object and the rest of its group. */
export function groupOf(id) {
  const o = obj(id);
  return o && o.group ? state.label.objects.filter((x) => x.group === o.group).map((x) => x.id) : id ? [id] : [];
}
export function selectMany(ids, primary) {
  state.multi = new Set(ids);
  state.sel = primary && state.multi.has(primary) ? primary : ids[0] || null;
  rebuildProps();
  refresh();
}
// With `add`, toggle it in the current selection; with `keep`, only make it
// the main one of the current selection.
export function select(id, add = false, keep = false) {
  const ids = groupOf(id);
  if (keep) { selectMany([...state.multi], id); return; }
  if (!add || !id) { selectMany(ids, id); return; }
  const on = state.multi.has(id);
  const now = new Set(state.multi);
  for (const i of ids) on ? now.delete(i) : now.add(i);
  selectMany([...now], on ? null : id);
}

// ---------- adding objects ----------
const barcodeKind = (symbology, data) => ({ type: 'barcode', symbology, data, show_text: true, text_size_pt: 8, qr_ecc: '', columns: 0, maxi_mode: 0, maxi_primary: '', quiet_zone: false, color: '#000000' });
const blankObject = () => ({ id: '', name: '', x_mm: 5, y_mm: 5, w_mm: 30, h_mm: 10, rotation: 0, locked: false });
let imageTarget = null;

export function addObject(prefix, props) {
  const L = state.label;
  const o = { ...blankObject(), ...props, id: newId(prefix) };
  // Made for a bigger label: shrink it to fit.
  const k = Math.min(1, L.width_mm / (o.w_mm || 1), L.height_mm / (o.h_mm || 1));
  if (props.x_mm === undefined) {
    if (k < 1) {
      // Leave some room around it, and make the letters smaller too.
      const f = ['image', 'path', 'barcode'].includes(o.kind.type) ? k : k * 0.9;
      o.w_mm = round2(o.w_mm * f); o.h_mm = round2(o.h_mm * f);
      if (o.kind.type === 'text' || o.kind.type === 'table') o.kind = { ...o.kind, size_pt: Math.max(4, Math.floor(o.kind.size_pt * f)) };
    }
    o.x_mm = round2(Math.max(0, Math.min(o.x_mm, L.width_mm - o.w_mm)));
    o.y_mm = round2(Math.max(0, Math.min(o.y_mm, L.height_mm - o.h_mm)));
  }
  if (state.part) o.part = state.part;
  mutate((l) => l.objects.push(o));
  select(o.id);
}
export const tableKind = (rows, more = {}) => ({ type: 'table', rows, col_widths: [], aligns: [], font: 'Helvetica', size_pt: 8, color: '#000000', header: true, header_fill: '', grid: 'all', line_mm: 0.25, pad_mm: 0.8, wrap: true, shrink: false, ...more });
function add(type) {
  const L = state.label;
  const sh = { stroke_mm: 0.3, stroke: '#000000', fill: '', radius_mm: 0, cut: false };
  switch (type) {
    case 'text': addObject('text', { w_mm: 40, h_mm: 6, kind: { type: 'text', text: 'Text', font: 'Helvetica', size_pt: 12, bold: false, italic: false, align: 'left', color: '#000000', inverse: false } }); break;
    case 'barcode': addObject('barcode', { w_mm: 45, h_mm: 15, kind: barcodeKind('code128', '12345678') }); break;
    case 'qr': addObject('qr', { w_mm: 20, h_mm: 20, kind: barcodeKind('qr', 'https://example.com') }); break;
    case 'datamatrix': addObject('dm', { w_mm: 12, h_mm: 12, kind: barcodeKind('datamatrix', 'LF-0001') }); break;
    case 'rect': addObject('rect', { h_mm: 15, kind: { type: 'rect', ...sh } }); break;
    case 'ellipse': addObject('ellipse', { w_mm: 15, h_mm: 15, kind: { type: 'ellipse', ...sh } }); break;
    case 'line': addObject('line', { h_mm: 0, kind: { type: 'line', ...sh } }); break;
    case 'table': addObject('table', { w_mm: 50, h_mm: 16, kind: tableKind([['Item', 'Qty'], ['', ''], ['', '']]) }); break;
    case 'cut': {
      const m = 1.5;
      addObject('cut', { x_mm: m, y_mm: m, w_mm: round2(L.width_mm - 2 * m), h_mm: round2(L.height_mm - 2 * m), kind: { type: 'rect', ...sh, radius_mm: 2, cut: true } });
      break;
    }
    case 'image': imageTarget = null; $('#imagefile').click(); break;
    case 'symbol': openSymbols((uri, name) => addImage(uri, 12, name)); break;
  }
}
$('#addshape').innerHTML = `<option value="">Shape…</option>${SHAPES.map(([k, n]) => `<option value="${k}">${esc(n)}</option>`).join('')}<option value="file">From an SVG file…</option>`;
$('#addshape').onchange = (e) => {
  const v = e.target.value;
  e.target.value = '';
  if (v === 'file') { importOutline(null); return; }
  const s = SHAPES.find((x) => x[0] === v);
  if (s) addObject('shape', { w_mm: s[3], h_mm: s[4], kind: { type: 'path', d: s[2], stroke_mm: 0.5, stroke: '#000000', fill: '', radius_mm: 0, cut: false } });
};

/** Use the largest outline in an SVG file as a shape or cut line. */
let outlineTarget = null;
function importOutline(id) { outlineTarget = id; $('#svgfile').click(); }
$('#svgfile').addEventListener('change', async (e) => {
  const f = e.target.files[0];
  e.target.value = '';
  if (!f) return;
  try {
    const r = await call('outline', { svg: await f.text() });
    const o = obj(outlineTarget);
    if (o) mutate(() => { o.kind.d = r.d; o.h_mm = round2((o.w_mm * r.height_mm) / r.width_mm); });
    else addObject('shape', { w_mm: round2(r.width_mm), h_mm: round2(r.height_mm), kind: { type: 'path', d: r.d, stroke_mm: 0.5, stroke: '#000000', fill: '', radius_mm: 0, cut: state.label.model === 'sms-r1' } });
    rebuildProps();
  } catch (err) { status(why(err), true); }
});

export function addImage(uri, width = 25, name = '') {
  const img = new Image();
  img.onerror = () => status('That picture cannot be read', true);
  img.onload = () => {
    const h = round2((width * img.naturalHeight) / (img.naturalWidth || 1)) || width;
    addObject('image', { name, w_mm: width, h_mm: h, kind: { type: 'image', data_uri: uri, path: '' } });
  };
  img.src = uri;
}
function readImage(f, done) {
  const rd = new FileReader();
  rd.onload = () => done(rd.result);
  rd.readAsDataURL(f);
}
const isPdf = (f) => f.type === 'application/pdf' || /\.pdf$/i.test(f.name);
/** A picture file for the label: straight in, or a page of a PDF. */
function takePicture(f, target = null) {
  const put = (uri, width, name) => {
    if (target && obj(target)) { mutate(() => { obj(target).kind.data_uri = uri; }); rebuildProps(); } else addImage(uri, width, name);
  };
  if (!isPdf(f)) { readImage(f, (uri) => put(uri)); return; }
  const rd = new FileReader();
  rd.onload = async () => {
    try {
      const page = await pickPdfPage(rd.result);
      if (page) put(page.data_uri, round2(Math.min(page.width_mm, Math.max(5, state.label.width_mm - 4))), f.name.replace(/\.pdf$/i, ''));
    } catch (err) { status(why(err), true); }
  };
  rd.readAsDataURL(f);
}
/** Show a page of the PDF; with more pages than one, let the user choose. */
async function pickPdfPage(data) {
  let page = await call('pdf_page', { data, page: 1 });
  if (page.pages === 1) return page;
  const d = $('#pdfdlg'), no = $('#pdfpage');
  const show = () => { $('#pdfview').innerHTML = `<img src="${page.data_uri}" alt="">`; };
  no.value = 1; no.max = page.pages;
  $('#pdfof').textContent = `of ${page.pages}`;
  $('#pdferr').textContent = '';
  show();
  let seq = 0;
  no.oninput = async () => {
    const n = parseInt(no.value, 10), s = ++seq;
    if (!(n >= 1 && n <= page.pages)) return;
    try { const p = await call('pdf_page', { data, page: n }); if (s === seq) { page = p; show(); $('#pdferr').textContent = ''; } } catch (err) { $('#pdferr').textContent = why(err); }
  };
  d.returnValue = '';
  d.showModal();
  await new Promise((done) => d.addEventListener('close', done, { once: true }));
  $('#pdfview').innerHTML = '';
  return d.returnValue === 'default' ? page : null;
}
$('#imagefile').addEventListener('change', (e) => {
  const f = e.target.files[0];
  e.target.value = '';
  if (f) takePicture(f, imageTarget);
});
$('#stage').addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('Files')) e.preventDefault(); });
$('#stage').addEventListener('drop', (e) => {
  const f = e.dataTransfer.files[0];
  if (!f) return;
  e.preventDefault();
  if (/^image\/(png|jpeg|svg\+xml)$/.test(f.type) || isPdf(f)) takePicture(f);
  else if (/\.lfl$/i.test(f.name)) openText(f);
  else status('Drop a PNG, JPEG or SVG picture, a PDF, or a LabelForge label', true);
});

// ---------- copy, paste, duplicate ----------
// {name} in text, or the bare name in a formula or condition.
const uses = (t, name) => t.includes(`{${name}}`) || t.replace(/"(text|data|name|id)":"(\\.|[^"\\])*"/g, '').split(/[^\p{L}\p{N}_]+/u).includes(name);
/** The selection, with the variables it uses, as text for the clipboard. */
function clip() {
  const objects = selected();
  const text = JSON.stringify(objects);
  const variables = [];
  const take = (t) => {
    for (const v of state.label.variables) {
      if (!variables.includes(v) && uses(t, v.name)) { variables.push(v); take(JSON.stringify({ ...v, name: '' })); }
    }
  };
  take(text);
  return JSON.stringify({ labelforge_objects: 1, objects, variables });
}
function pasteObjects(json, shift) {
  const c = JSON.parse(json);
  const L = state.label;
  const ids = newIds(c.objects.map((o) => o.id.replace(/\d+$/, '') || 'object'));
  const map = Object.fromEntries(c.objects.map((o, i) => [o.id, ids[i]]));
  let g = 1;
  const groups = {};
  const nextGroup = () => { while (L.objects.some((o) => o.group === 'group' + g)) g++; return 'group' + g++; };
  const taken = (x, y) => here().some((o) => Math.abs(o.x_mm - x) < 0.01 && Math.abs(o.y_mm - y) < 0.01);
  let d = shift;
  while (c.objects.some((o) => taken(o.x_mm + d, o.y_mm + d))) d += 2;
  for (const [i, o] of c.objects.entries()) {
    o.id = ids[i];
    o.x_mm = round2(o.x_mm + d); o.y_mm = round2(o.y_mm + d);
    o.locked = false;
    // Pasted things land on the part that is open.
    if (state.part) o.part = state.part; else delete o.part;
    if (o.group) o.group = groups[o.group] ||= nextGroup();
    if (o.anchor && map[o.anchor.to]) o.anchor.to = map[o.anchor.to];
    else if (o.anchor && !obj(o.anchor.to)) o.anchor = null;
    if (o.layer && !(L.layers || []).some((l) => l.name === o.layer)) o.layer = '';
  }
  mutate((l) => {
    for (const v of c.variables || []) if (!l.variables.some((x) => x.name === v.name)) l.variables.push(v);
    l.objects.push(...c.objects);
  });
  selectMany(ids);
}
const isClip = (t) => !!t && t.startsWith('{"labelforge_objects"');
let pasted = false;
document.addEventListener('copy', (e) => { if (!busy() && state.multi.size) { e.clipboardData.setData('text/plain', clip()); e.preventDefault(); } });
document.addEventListener('paste', (e) => {
  if (busy()) return;
  pasted = true;
  e.preventDefault();
  const f = [...e.clipboardData.files].find((x) => /^image\/(png|jpeg|svg\+xml)$/.test(x.type));
  const t = e.clipboardData.getData('text/plain');
  if (f) readImage(f, (uri) => addImage(uri));
  else if (isClip(t)) pasteObjects(t, 0);
  else if (t.trim()) {
    const size = 12, lines = t.trim().split(/\r?\n/);
    addObject('text', { w_mm: Math.max(10, Math.round(Math.max(...lines.map((l) => l.length)) * size * 0.2)), h_mm: Math.ceil(lines.length * size * 0.43), kind: { type: 'text', text: lines.join('\n'), font: 'Helvetica', size_pt: size, bold: false, italic: false, align: 'left', color: '#000000', inverse: false } });
  } else pasteOwn();
});
function copy() {
  if (!state.multi.size) return false;
  const t = clip();
  remember.set('clip', t); // for web views that send no copy event
  navigator.clipboard?.writeText(t).catch(() => {});
  status(`Copied ${state.multi.size} object${state.multi.size > 1 ? 's' : ''}`);
  return true;
}
function pasteOwn() {
  const t = remember.get('clip', '');
  if (isClip(t)) pasteObjects(t, 0);
}

// ---------- files ----------
async function confirmDiscard() {
  return !state.dirty || ask(`Discard the changes to "${state.label.name}"?`);
}
export const recentFiles = () => remember.get('recent', []);
export function forgetRecent(path) { remember.set('recent', recentFiles().filter((r) => r.path !== path)); }
function addRecent(path) {
  if (!path || !TAURI) return;
  remember.set('recent', [{ path, name: path.split(/[\\/]/).pop().replace(/\.lfl$/i, '') }, ...recentFiles().filter((r) => r.path !== path)].slice(0, 12));
}
function load(label, path, dirty = false) {
  state.label = { ...blankLabel(), ...label };
  // A file made by hand or by other software: every object needs its own id.
  const ids = new Set();
  for (const o of state.label.objects) {
    if (!o.id || ids.has(o.id)) { let i = 1; while (ids.has(o.kind.type + i) || state.label.objects.some((x) => x.id === o.kind.type + i)) i++; o.id = o.kind.type + i; }
    ids.add(o.id);
  }
  state.path = path;
  state.part = '';
  state.sel = null;
  state.multi = new Set();
  state.undo = []; state.redo = [];
  state.dirty = dirty;
  state.data = null;
  if (!dirty) autosaveClear();
  addRecent(path);
  rebuildProps();
  refresh();
  renderDataPanel();
  if (label.data_source?.kind) loadData(true);
  versionsOpened().then(refresh);
}
/** Start from a copy (template, example or blank). */
export async function startFrom(label) {
  if (await confirmDiscard()) { load(label, null); return true; }
  return false;
}
export async function openPath(path) {
  if (!(await confirmDiscard())) return false;
  try { load(await call('read_label', { path }), path); return true; } catch (e) { status(why(e), true); return false; }
}
async function openFile() {
  if (!TAURI) { $('#openfile').click(); return; }
  if (!(await confirmDiscard())) return;
  try {
    const r = await call('open_label');
    if (r) load(r[1], r[0]);
  } catch (e) { status(why(e), true); }
}
async function openText(f) {
  if (!(await confirmDiscard())) return;
  try {
    const l = JSON.parse(await f.text());
    if (!l.schema || l.schema > 2) throw new Error('Not a LabelForge file, or made by a newer version');
    load(l, TAURI ? null : f.name);
  } catch (err) { status('Open failed: ' + why(err), true); }
}
$('#openfile').addEventListener('change', (e) => {
  const f = e.target.files[0];
  e.target.value = '';
  if (f) openText(f);
});
// A file that was opened from a folder, not handed over by the browser.
const onDisk = (p) => !!p && /^(\/|\\\\|[A-Za-z]:[\\/])/.test(p);
let saveNote = '';
async function saveFile(as) {
  // Format 2 says that the label has more than a front, which an older LabelForge would print wrongly.
  state.label.schema = usesParts(state.label) ? 2 : 1;
  if (!TAURI && (as || !onDisk(state.path))) {
    download(state.label.name + '.lfl', JSON.stringify(state.label, null, 2), 'application/json');
  } else {
    try {
      const p = (!as && state.path) || (await call('pick_save', { name: state.label.name }));
      if (!p) return;
      const v = await call('write_label', { path: p, label: state.label, note: saveNote });
      saveNote = '';
      state.path = p;
      addRecent(p);
      state.dirty = false;
      await versionsSaved(v);
      status(`Saved ${p}${v ? ` as version ${v.n}` : ''}`);
    } catch (e) { status('Save failed: ' + why(e), true); return; }
  }
  state.dirty = false;
  autosaveClear();
  renderTitle();
}
setVersionHooks({
  // An earlier version comes back as unsaved work on the same file.
  open: async (label, path, n) => {
    if (!(await confirmDiscard())) return false;
    load(label, path, true);
    saveNote = `Back to version ${n}`;
    autosaveSoon();
    return true;
  },
});
async function exportAs(fmt) {
  const L = state.label;
  // A picture is of the part that is open; a PDF has every side.
  const one = { label: L, inputs: {}, index: 0, outline: false, record: currentRecord(), counters: state.counters, part: state.part };
  try {
    if (fmt === 'svg' || fmt === 'svgcut') {
      const res = await call('render', { req: { ...one, cut_lines: fmt === 'svgcut' } });
      await exportText(L.name + '.svg', 'svg', res.svg, 'image/svg+xml');
      return;
    }
    const req = fmt === 'png' ? { ...one, dpi: L.dpi || 300 }
      : { label: L, inputs: {}, index: 0, quantity: 1, records: state.data ? runRecords(1) : [], counters: state.counters, cut_lines: L.model === 'sms-r1' };
    if (TAURI) {
      const p = await call('export_binary', { format: fmt, name: `${L.name}.${fmt}`, req });
      if (p) status('Exported ' + p);
    } else {
      const bin = Uint8Array.from(atob(await call(fmt, { req })), (c) => c.charCodeAt(0));
      download(`${L.name}.${fmt}`, bin, fmt === 'png' ? 'image/png' : 'application/pdf');
    }
  } catch (e) { status('Export failed: ' + why(e), true); }
}

// ---------- wiring ----------
const busy = () => ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement.tagName) || !!$('dialog[open]') || !$('#station').hidden;
const turn = (deg) => {
  const sel = selected().filter((o) => !isLocked(o));
  if (sel.length) mutate(() => { for (const o of sel) o.rotation = ((o.rotation || 0) + deg + 360) % 360; });
  rebuildProps();
};
const actions = {
  new: openStart,
  open: openFile,
  save: () => saveFile(false),
  saveas: () => saveFile(true),
  undo, redo,
  dup: () => { if (state.multi.size) pasteObjects(clip(), 2); },
  del: () => {
    const ids = new Set(selected().filter((o) => !isLocked(o)).map((o) => o.id));
    if (!ids.size) return;
    mutate((l) => {
      l.objects = l.objects.filter((o) => !ids.has(o.id));
      for (const o of l.objects) if (o.anchor && ids.has(o.anchor.to)) o.anchor = null;
    });
    select(null);
  },
  selectall: () => selectMany(here().map((o) => o.id)),
  front: () => reorder(1), back: () => reorder(-1),
  print: () => openPrint(),
  station: openStation,
  forms: openForms,
  versions: openVersions,
  printers: () => openPrinters(state.printers[0]?.name || ''),
  history: openHistory,
  settings: openSettings,
};
function reorder(dir) {
  const sel = selected();
  if (!sel.length) return;
  mutate((l) => {
    l.objects = l.objects.filter((x) => !sel.includes(x));
    if (dir > 0) l.objects.push(...sel); else l.objects.unshift(...sel);
  });
}

$$('[data-act]').forEach((b) => (b.onclick = () => actions[b.dataset.act]()));
$$('[data-add]').forEach((b) => (b.onclick = () => add(b.dataset.add)));
$('#props').addEventListener('change', onPropInput);
$('#props').addEventListener('input', (e) => { if (e.target.type !== 'checkbox' && e.target.tagName !== 'SELECT') onPropInput(e); });
$('#labelform').addEventListener('change', (e) => {
  const k = e.target.dataset.l;
  if (!k) return;
  let v = e.target.value;
  if (!['name', 'rfid_epc', 'model', 'tape'].includes(k)) {
    v = parseFloat(v);
    const size = k === 'width_mm' || k === 'height_mm';
    if (!isFinite(v) || v < 0 || (size && (v < 1 || v > 5000))) {
      e.target.value = state.label[k] ?? '';
      status(size ? 'A label is between 1 and 5000 mm' : 'That is not a number that can be used here', true);
      return;
    }
  }
  mutate((l) => {
    l[k] = v;
    if (k === 'model' && v === 'sms-r1') { l.dpi = 300; l.tape = l.tape || catalog.tapes[0]?.name || ''; l.sheet = null; }
  });
  if (k === 'model') rebuildProps();
});
$('#exportfmt').addEventListener('change', (e) => { const f = e.target.value; e.target.value = ''; if (f) exportAs(f); });
$('#zoom').addEventListener('change', (e) => { state.fit = e.target.value === 'fit'; if (!state.fit) state.zoom = parseFloat(e.target.value); refresh(); });
$('#stage').addEventListener('wheel', (e) => {
  if (!e.ctrlKey && !e.metaKey) return;
  e.preventDefault();
  state.fit = false;
  state.zoom = Math.max(0.05, Math.min(20, state.zoom * Math.exp(-e.deltaY * 0.002)));
  $('#zoom').value = '';
  refresh();
}, { passive: false });
$('#checks').addEventListener('click', (e) => { const id = e.target.closest('[data-go]')?.dataset.go; if (id && obj(id)) select(id); });

// ---------- right-click menu ----------
const menu = $('#ctxmenu');
$('#overlay').addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const hit = e.target.closest('.hit');
  if (hit && !state.multi.has(hit.dataset.id)) select(hit.dataset.id);
  if (!hit) select(null);
  const sel = selected(), any = sel.length > 0, grouped = any && sel.every((x) => x.group && x.group === sel[0].group);
  const items = [
    ['Cut', any, () => { if (copy()) actions.del(); }], ['Copy', any, copy], ['Paste', isClip(remember.get('clip', '')), pasteOwn], ['Duplicate', any, actions.dup], ['Delete', any, actions.del], null,
    ['To front', any, actions.front], ['To back', any, actions.back],
    [any && sel.every((x) => x.locked) ? 'Unlock' : 'Lock', any, () => { const on = !sel.every((x) => x.locked); mutate(() => { for (const x of sel) x.locked = on; }); rebuildProps(); }],
    [grouped ? 'Ungroup' : 'Group', sel.length > 1, grouped ? ungroupSelection : groupSelection], null,
    ['Select all', here().length > 0, actions.selectall],
  ];
  menu.innerHTML = items.map((it, i) => (it ? `<button type="button" data-i="${i}" ${it[1] ? '' : 'disabled'}>${it[0]}</button>` : '<hr>')).join('');
  menu.hidden = false;
  menu.style.left = Math.min(e.clientX, innerWidth - menu.offsetWidth - 4) + 'px';
  menu.style.top = Math.min(e.clientY, innerHeight - menu.offsetHeight - 4) + 'px';
  menu.onclick = (c) => { const i = c.target.dataset.i; menu.hidden = true; if (i !== undefined) items[+i][2](); };
});
for (const type of ['pointerdown', 'keydown', 'wheel', 'blur']) window.addEventListener(type, (e) => { if (!menu.hidden && !menu.contains(e.target)) menu.hidden = true; }, true);

$('#addvar').onclick = () => {
  let i = 1;
  while (state.label.variables.some((v) => v.name === 'var' + i)) i++;
  mutate((l) => l.variables.push({ name: 'var' + i, source: 'serial', ...defaultsFor('serial') }));
};

window.addEventListener('keydown', (e) => {
  const mod = e.ctrlKey || e.metaKey;
  const key = e.key.toLowerCase();
  if (!$('#station').hidden) return;
  if (mod && !$('dialog[open]')) {
    const always = { s: () => saveFile(e.shiftKey), o: openFile, p: actions.print, n: openStart }[key];
    if (always) { e.preventDefault(); always(); return; }
  }
  if (busy()) return;
  if (mod) {
    // Copy and paste also arrive as clipboard events; do not block those.
    if (key === 'c') { copy(); return; }
    if (key === 'x') { if (copy()) actions.del(); return; }
    if (key === 'v') { pasted = false; setTimeout(() => { if (!pasted) pasteOwn(); }, 120); return; }
    const act = {
      z: () => (e.shiftKey ? redo() : undo()), y: redo, d: actions.dup, a: actions.selectall,
      g: () => (state.multi.size > 1 && (e.shiftKey ? ungroupSelection() : groupSelection())),
      r: () => turn(e.shiftKey ? 270 : 90),
    }[key];
    if (act) { e.preventDefault(); act(); }
    return;
  }
  if (key === 'delete' || key === 'backspace') { e.preventDefault(); actions.del(); return; }
  if (key === 'escape') { select(null); return; }
  const s = e.shiftKey ? 5 : e.altKey ? 0.1 : 0.5;
  const move = { ArrowLeft: [-s, 0], ArrowRight: [s, 0], ArrowUp: [0, -s], ArrowDown: [0, s] }[e.key];
  const movers = selected().filter((o) => !isLocked(o));
  if (movers.length && move) {
    e.preventDefault();
    mutate(() => { for (const o of movers) { o.x_mm = round2(o.x_mm + move[0]); o.y_mm = round2(o.y_mm + move[1]); } }, 'nudge:' + movers.map((o) => o.id).join());
  }
});

// ---------- start ----------
if (TAURI) {
  TAURI.window.getCurrentWindow().onCloseRequested(async (e) => {
    if (!state.dirty) return;
    e.preventDefault();
    if (await ask(`Close without saving "${state.label.name}"?`)) {
      await call('autosave', {}).catch(() => {});
      TAURI.window.getCurrentWindow().destroy();
    }
  });
  TAURI.event.listen('open-files', openWaiting);
} else {
  window.addEventListener('beforeunload', (e) => { if (state.dirty) { e.preventDefault(); e.returnValue = ''; } });
}
/** Labels opened from the file manager. */
async function openWaiting() {
  if (!TAURI) return false;
  const files = await call('files_to_open');
  return files.length ? openPath(files[files.length - 1]) : false;
}

/** Someone has logged in: show them what is theirs. */
async function welcome() {
  await Promise.all([loadPrinters(), loadConnections()]);
  // An operator has the print station and nothing else.
  if (can('designer')) closeStation(); else await openStation();
  await versionsOpened();
  refresh();
}
onLogin(welcome);

async function start() {
  await signIn();
  const [sym, sms] = await Promise.all([call('symbologies'), call('sms_r1'), loadPrinters(), loadConnections()]);
  catalog.symbologies = sym;
  catalog.ribbons = sms.ribbons;
  catalog.tapes = sms.tapes;
  // The fonts of this computer, for the font boxes.
  call('fonts').then((list) => { $('#fontlist').innerHTML = ['Helvetica', ...list.filter((f) => f !== 'Helvetica')].map((f) => `<option>${esc(f)}</option>`).join(''); }).catch(() => {});
  $('#tape').innerHTML = sms.tapes.map((t) => `<option>${esc(t.name)}</option>`).join('');
  refresh();
  const saved = await call('autosaved').catch(() => null);
  if (saved?.label && (await ask(`LabelForge closed before "${saved.label.name}" was saved. Open the unsaved work?`))) load(saved.label, saved.path, true);
  else if (saved) autosaveClear();
  await openWaiting();
  if (!can('designer')) await openStation();
}
start().catch((e) => { status('Could not start: ' + why(e), true); refresh(); });
