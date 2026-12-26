// LabelForge sides and batches: the back of a label, and the header and end
// labels of a batch. Each is a part of the label with its own objects.
// Free software under the GNU AGPL v3 or later.

import { $, esc, state } from './core.js';
import { mutate, selectMany } from './app.js';

const PARTS = [['', 'Front'], ['back', 'Back'], ['header', 'Header label'], ['tail', 'End label']];
const batchOf = (L) => L.batch || {};

/** The parts this label prints, the front first. */
export function partsOf(L = state.label) {
  const b = batchOf(L);
  return PARTS.filter(([p]) => !p || (p === 'back' ? L.two_sided : p === 'header' ? b.header : b.tail));
}
/** The label has more than a front (also when that part is switched off). */
export const usesParts = (L) => !!L.two_sided || !!batchOf(L).header || !!batchOf(L).tail || L.objects.some((o) => o.part);

export function setPart(p) {
  if (p === state.part) return;
  state.part = p;
  selectMany([]);
}

function summary(L) {
  const b = batchOf(L);
  const out = [];
  if (L.two_sided) out.push('Both sides');
  if (b.split === 'count') out.push(`batches of ${b.count || 1}`);
  if (b.split === 'change' && b.field) out.push(`batch per ${b.field}`);
  if (b.header) out.push('header');
  if (b.tail) out.push('end label');
  const t = out.join(', ');
  return t && t[0].toUpperCase() + t.slice(1);
}

/** The buttons above the label and the line in the label form. */
export function renderParts() {
  const parts = partsOf();
  // The part can go away under us: undo, or another label.
  if (!parts.some(([p]) => p === state.part)) { state.part = ''; state.sel = null; state.multi = new Set(); }
  const bar = $('#parts');
  bar.hidden = parts.length < 2;
  bar.innerHTML = parts.map(([p, t]) => `<button type="button" data-part="${p}" class="${p === state.part ? 'on' : ''}">${t}</button>`).join('');
  $('#partsname').value = summary(state.label);
  if ($('#partsdlg').open) renderForm();
}
$('#parts').addEventListener('click', (e) => {
  const b = e.target.closest('[data-part]');
  if (b) setPart(b.dataset.part);
});

function renderForm() {
  const L = state.label, b = batchOf(L);
  const set = (id, v) => { const el = $(id); if (document.activeElement !== el) el[el.type === 'checkbox' ? 'checked' : 'value'] = v; };
  set('#sbtwo', !!L.two_sided);
  set('#sbflip', L.flip || '');
  set('#sbsplit', b.split || '');
  set('#sbcount', b.count || 10);
  set('#sbhead', !!b.header);
  set('#sbtail', !!b.tail);
  $('#sbfliprow').style.display = L.two_sided ? '' : 'none';
  $('#sbcountrow').style.display = b.split === 'count' ? '' : 'none';
  $('#sbfieldrow').style.display = b.split === 'change' ? '' : 'none';
  // Variables and data columns, as the last preview knew them.
  const names = Object.keys(state.values).filter((k) => !k.startsWith('batch_') && !k.includes('.')).sort();
  if (b.field && !names.includes(b.field)) names.unshift(b.field);
  $('#sbfield').innerHTML = `<option value="">Choose…</option>` + names.map((n) => `<option ${n === b.field ? 'selected' : ''}>${esc(n)}</option>`).join('');
}
$('#partspick').onclick = () => { renderForm(); $('#partsdlg').showModal(); };
$('#partsform').addEventListener('change', () => {
  const count = Math.min(100000, Math.max(1, parseInt($('#sbcount').value, 10) || 1));
  mutate((l) => {
    l.two_sided = $('#sbtwo').checked;
    l.flip = $('#sbflip').value;
    l.batch = { header: $('#sbhead').checked, tail: $('#sbtail').checked, split: $('#sbsplit').value, count, field: $('#sbfield').value };
  });
});
