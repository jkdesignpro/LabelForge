// LabelForge canvas: drawing the label, the grid, and mouse work on objects.
// Free software under the GNU AGPL v3 or later.

import { $, MM_PX, call, state, status, obj, selected, isLocked, layerOf, round2, why, remember, onPart, here } from './core.js';
import { commit, snapshot, refresh, refreshLight, select, selectMany, groupOf, renderVars, renderChecks, editText } from './app.js';
import { currentRecord } from './data.js';

const scale = () => MM_PX * state.zoom;

// ---------- drawing ----------
let renderSeq = 0;
export async function renderCanvas() {
  const seq = ++renderSeq, began = performance.now();
  try {
    if (state.label.variables.some((v) => v.source === 'global')) {
      try { state.counters = await call('peek_counters', { label: state.label }); } catch (e) { /* shown by render */ }
    }
    const res = await call('render', { req: { label: state.label, inputs: {}, index: 0, outline: true, counters: state.counters, record: currentRecord(), part: state.part } });
    if (seq !== renderSeq) return; // a newer render is on its way
    state.boxes = Object.fromEntries(res.boxes.map((b) => [b.id, b]));
    const changedValues = JSON.stringify(res.values) !== JSON.stringify(state.values);
    state.values = res.values;
    if (!drag?.box) renderOverlay();
    if (changedValues) renderVars();
    const host = $('#svghost');
    host.innerHTML = res.svg;
    const svg = $('svg', host);
    const w = state.label.width_mm * scale(), h = state.label.height_mm * scale();
    svg.setAttribute('width', w);
    svg.setAttribute('height', h);
    $('#paper').style.width = w + 'px';
    $('#paper').style.height = h + 'px';
    renderRulers();
    renderGrid();
    state.errors = res.errors;
    state.warnings = res.warnings;
    state.sms = res.sms_r1 || null;
    renderChecks();
    const L = state.label;
    if (res.errors.length) status(res.errors.join('  |  '), true, began);
    else status(`${L.name}  ·  ${L.width_mm} × ${L.height_mm} mm  ·  ${here().length} object${here().length === 1 ? '' : 's'}${res.warnings.length ? `  ·  ${res.warnings.length} to check` : ''}${state.dirty ? '  ·  unsaved' : ''}${state.verText ? '  ·  ' + state.verText : ''}${state.path ? '  ·  ' + state.path : ''}`, false, began);
  } catch (e) {
    if (seq === renderSeq) status('Render failed: ' + why(e), true);
  }
}

// mm rulers along the top and left of the label.
export function renderRulers() {
  const on = $('#rulers').checked;
  for (const id of ['#rulerx', '#rulery']) $(id).style.display = on ? '' : 'none';
  if (!on) return;
  const z = scale();
  const step = z >= 6 ? 1 : z >= 2 ? 2 : z >= 0.8 ? 5 : 10; // smallest tick in mm
  const ruler = (len, horizontal) => {
    const px = len * z;
    let ticks = '';
    for (let mm = 0; mm <= len + 1e-9; mm += step) {
      const p = Math.round(mm * z) + 0.5;
      const big = mm % 10 === 0, mid = mm % 5 === 0;
      const t = big ? 10 : mid ? 6 : 3;
      ticks += horizontal ? `<line x1="${p}" y1="18" x2="${p}" y2="${18 - t}"/>` : `<line x1="18" y1="${p}" x2="${18 - t}" y2="${p}"/>`;
      if (big && (z >= 1.5 || mm % 50 === 0)) ticks += horizontal ? `<text x="${p + 2}" y="8">${mm}</text>` : `<text x="2" y="${p - 2}">${mm}</text>`;
    }
    return horizontal
      ? `<svg width="${px + 1}" height="18">${ticks}</svg>`
      : `<svg width="18" height="${px + 1}">${ticks}</svg>`;
  };
  $('#rulerx').innerHTML = ruler(state.label.width_mm, true);
  $('#rulery').innerHTML = ruler(state.label.height_mm, false);
}

/** Grid spacing in mm (0 = no snapping). */
export const gridStep = () => parseFloat($('#snap').value) || 0;

function renderGrid() {
  const g = $('#grid');
  const step = gridStep();
  if (!$('#showgrid').checked || !step) { g.style.display = 'none'; return; }
  // Draw every nth line when zoomed out, so the grid stays readable.
  const mm = step * ([1, 2, 10, 20, 100, 200].find((n) => step * n * scale() >= 7) || 1000);
  g.style.display = '';
  g.style.backgroundSize = `${mm * scale()}px ${mm * scale()}px`;
}

// ---------- overlay: outlines and handles ----------
const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];
export function renderOverlay() {
  const ov = $('#overlay');
  const z = scale();
  ov.innerHTML = '';
  for (const o of here()) {
    if (layerOf(o)?.visible === false) continue;
    const d = document.createElement('div');
    const locked = isLocked(o);
    d.className = 'hit' + (state.multi.has(o.id) ? ' on' : '') + (locked ? ' locked' : '');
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
    if (o.id === state.sel && state.multi.size === 1 && !locked) {
      for (const n of HANDLES) {
        const g = document.createElement('div');
        g.className = 'grip ' + n;
        g.dataset.grip = n;
        d.appendChild(g);
      }
      const r = document.createElement('div');
      r.className = 'spin';
      r.dataset.grip = 'spin';
      r.title = 'Turn (hold Shift for any angle)';
      d.appendChild(r);
    }
    ov.appendChild(d);
  }
}

// ---------- mouse: select, move, resize, turn, box-select ----------
let drag = null;

function guides(lines) {
  for (const e of document.querySelectorAll('.guide')) e.remove();
  const z = scale();
  for (const [axis, mm] of lines) {
    const g = document.createElement('div');
    g.className = 'guide ' + axis;
    g.style[axis === 'x' ? 'left' : 'top'] = mm * z + 'px';
    $('#paper').appendChild(g);
  }
}

/** Edges and centres other things line up with. */
function targets(moving) {
  const L = state.label;
  const xs = [0, L.width_mm / 2, L.width_mm], ys = [0, L.height_mm / 2, L.height_mm];
  for (const o of L.objects) {
    const b = state.boxes[o.id];
    if (moving.has(o.id) || (o.rotation || 0) % 180 || !b?.visible || !onPart(o)) continue;
    xs.push(b.x_mm, b.x_mm + o.w_mm / 2, b.x_mm + o.w_mm);
    ys.push(b.y_mm, b.y_mm + o.h_mm / 2, b.y_mm + o.h_mm);
  }
  return { xs, ys };
}

/** Closest line-up for any of `points`: how far to move, and the line. */
function lineUp(points, lines) {
  if (!$('#guides').checked) return null;
  let best = null;
  const reach = 5 / scale();
  for (const p of points) for (const l of lines) {
    const d = l - p;
    if (Math.abs(d) <= reach && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, at: l };
  }
  return best;
}
const snapTo = (v) => { const s = gridStep(); return s ? Math.round(v / s) * s : v; };

$('#overlay').addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  const hit = e.target.closest('.hit');
  const add = e.shiftKey || e.ctrlKey || e.metaKey;
  if (document.activeElement !== document.body) document.activeElement.blur();
  if (!hit) {
    // Drag a box on empty space to select every object inside it.
    const r = $('#overlay').getBoundingClientRect();
    const band = document.createElement('div');
    band.className = 'band';
    $('#overlay').appendChild(band);
    drag = { box: true, x0: e.clientX - r.left, y0: e.clientY - r.top, add, band };
    e.preventDefault();
    return;
  }
  const o = obj(hit.dataset.id);
  const grip = e.target.dataset.grip;
  if (add && !grip) { select(o.id, true); return; }
  if (!state.multi.has(o.id)) select(o.id);
  else if (state.sel !== o.id) select(o.id, false, true);
  const movers = grip ? [o] : selected().filter((x) => !isLocked(x));
  if (!movers.length) return;
  const start = movers.map((m) => ({ m, x: m.x_mm, y: m.y_mm, w: m.w_mm, h: m.h_mm, bx: state.boxes[m.id]?.x_mm ?? m.x_mm, by: state.boxes[m.id]?.y_mm ?? m.y_mm }));
  drag = { before: snapshot(), grip, sx: e.clientX, sy: e.clientY, start, targets: targets(new Set(movers.map((m) => m.id))) };
  if (grip === 'spin') {
    const r = hit.getBoundingClientRect();
    drag.cx = r.left + r.width / 2;
    drag.cy = r.top + r.height / 2;
  }
  e.preventDefault();
});

function moveTo(dx, dy, free) {
  const { start } = drag;
  const lines = [];
  // Move everything by the same amount, worked out from the first object's box.
  const [f] = start;
  if (!free) {
    const x0 = Math.min(...start.map((s) => s.bx)), x1 = Math.max(...start.map((s) => s.bx + s.w));
    const y0 = Math.min(...start.map((s) => s.by)), y1 = Math.max(...start.map((s) => s.by + s.h));
    const gx = lineUp([x0 + dx, (x0 + x1) / 2 + dx, x1 + dx], drag.targets.xs);
    const gy = lineUp([y0 + dy, (y0 + y1) / 2 + dy, y1 + dy], drag.targets.ys);
    if (gx) { dx += gx.d; lines.push(['x', gx.at]); } else dx = snapTo(f.x + dx) - f.x;
    if (gy) { dy += gy.d; lines.push(['y', gy.at]); } else dy = snapTo(f.y + dy) - f.y;
  }
  for (const s of start) { s.m.x_mm = round2(s.x + dx); s.m.y_mm = round2(s.y + dy); }
  guides(lines);
}

function resizeTo(dx, dy, e) {
  const [s] = drag.start;
  const { m } = s;
  const min = m.kind.type === 'line' ? 0 : 0.5;
  const a = ((m.rotation || 0) * Math.PI) / 180;
  const g = drag.grip;
  const [sx, sy] = [g.includes('e') ? 1 : g.includes('w') ? -1 : 0, g.includes('s') ? 1 : g.includes('n') ? -1 : 0];
  const lines = [];
  if (!a && !e.altKey) {
    // Snap the edge being dragged.
    if (sx) {
      const edge = sx > 0 ? s.bx + s.w : s.bx;
      const gx = lineUp([edge + dx], drag.targets.xs);
      if (gx) { dx += gx.d; lines.push(['x', gx.at]); } else dx = snapTo(edge + dx) - edge;
    }
    if (sy) {
      const edge = sy > 0 ? s.by + s.h : s.by;
      const gy = lineUp([edge + dy], drag.targets.ys);
      if (gy) { dy += gy.d; lines.push(['y', gy.at]); } else dy = snapTo(edge + dy) - edge;
    }
  }
  // Mouse movement in the object's own directions.
  const lx = dx * Math.cos(a) + dy * Math.sin(a), ly = -dx * Math.sin(a) + dy * Math.cos(a);
  let w = Math.max(min, s.w + sx * lx), h = Math.max(min, s.h + sy * ly);
  // Pictures keep their shape at the corners; Shift swaps that.
  const keep = (m.kind.type === 'image') !== e.shiftKey;
  if (keep && sx && sy && s.w > 0 && s.h > 0) {
    const k = Math.max(w / s.w, h / s.h);
    w = s.w * k; h = s.h * k;
    lines.length = 0;
  }
  // Keep the opposite side where it is on the label.
  const mx = (sx * (w - s.w)) / 2, my = (sy * (h - s.h)) / 2;
  const cx = s.x + s.w / 2 + mx * Math.cos(a) - my * Math.sin(a), cy = s.y + s.h / 2 + mx * Math.sin(a) + my * Math.cos(a);
  m.w_mm = round2(w); m.h_mm = round2(h);
  m.x_mm = round2(cx - w / 2); m.y_mm = round2(cy - h / 2);
  guides(lines);
}

let frame = 0;
window.addEventListener('pointermove', (e) => {
  if (!drag) return;
  if (drag.box) {
    const r = $('#overlay').getBoundingClientRect();
    const x = e.clientX - r.left, y = e.clientY - r.top;
    Object.assign(drag.band.style, { left: Math.min(x, drag.x0) + 'px', top: Math.min(y, drag.y0) + 'px', width: Math.abs(x - drag.x0) + 'px', height: Math.abs(y - drag.y0) + 'px' });
    drag.x1 = x; drag.y1 = y;
    return;
  }
  // A click with a shaky hand is not a move.
  if (!drag.moved && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 3) return;
  drag.moved = true;
  const dx = (e.clientX - drag.sx) / scale(), dy = (e.clientY - drag.sy) / scale();
  if (drag.grip === 'spin') {
    const deg = (Math.atan2(e.clientY - drag.cy, e.clientX - drag.cx) * 180) / Math.PI + 90;
    const step = e.shiftKey ? 1 : 15;
    drag.start[0].m.rotation = (((Math.round(deg / step) * step) % 360) + 360) % 360;
  } else if (drag.grip) resizeTo(dx, dy, e);
  else moveTo(dx, dy, e.altKey);
  if (!frame) frame = requestAnimationFrame(() => { frame = 0; renderOverlay(); refreshLight(); renderCanvas(); });
});

window.addEventListener('pointerup', () => {
  if (!drag) return;
  const d = drag;
  drag = null;
  guides([]);
  if (d.box) {
    d.band.remove();
    if (d.x1 === undefined || Math.abs(d.x1 - d.x0) + Math.abs(d.y1 - d.y0) < 4) { if (!d.add) select(null); return; }
    const z = scale();
    const [x0, x1] = [Math.min(d.x0, d.x1) / z, Math.max(d.x0, d.x1) / z], [y0, y1] = [Math.min(d.y0, d.y1) / z, Math.max(d.y0, d.y1) / z];
    const inside = here().filter((o) => {
      const b = state.boxes[o.id] || o;
      return layerOf(o)?.visible !== false && b.x_mm >= x0 && b.y_mm >= y0 && b.x_mm + o.w_mm <= x1 && b.y_mm + o.h_mm <= y1;
    }).map((o) => o.id);
    const ids = new Set(d.add ? state.multi : []);
    for (const id of inside) for (const g of groupOf(id)) ids.add(g);
    selectMany([...ids], inside[0]);
    return;
  }
  if (!d.moved) return;
  commit(d.before);
  refresh();
});

$('#overlay').addEventListener('dblclick', (e) => {
  const hit = e.target.closest('.hit');
  const o = hit && obj(hit.dataset.id);
  if (!o || isLocked(o)) return;
  if (o.kind.type === 'text') editText(o, hit);
  else {
    // Go to the field most people want to change.
    const f = $('#props [data-k="kind.data"], #props [data-k="kind.stroke_mm"], #props [data-k="kind.path"]');
    if (f) { f.focus(); f.select?.(); }
  }
});

for (const id of ['rulers', 'showgrid', 'guides', 'snap']) {
  const el = $('#' + id);
  const saved = remember.get('view.' + id, null);
  if (saved !== null) { if (el.type === 'checkbox') el.checked = saved; else el.value = saved; }
  el.addEventListener('change', () => { remember.set('view.' + id, el.type === 'checkbox' ? el.checked : el.value); renderRulers(); renderGrid(); });
}
