// LabelForge print station: a big, simple screen for the people who print.
// Pick a label, scan or type, print. Labels cannot be changed here.
// Free software under the GNU AGPL v3 or later.

import { $, $$, call, esc, remember, state, status, why } from './core.js';
import { recordCopies } from './data.js';
import { runForm } from './forms.js';
import { openSettings } from './library.js';
import { printerOptions, promptFields, promptValues, reserve, send, waited } from './printing.js';
import { weighAll, withSamples } from './scales.js';
import { can, logOut, session } from './users.js';

let labels = [], forms = [], formPath = '';
let job = null; // { path, label, data, row, counters }
const box = $('#station');
const say = (t, kind = '') => { const m = $('#stmsg'); m.textContent = t; m.className = kind; };

export async function openStation() {
  box.hidden = false;
  box.innerHTML = `<header><b>Print station</b><input id="stfind" placeholder="Find a label…" autocomplete="off"><span class="grow"></span><button id="stfull">Full screen</button><button id="stexit">${can('designer') ? 'Back to the designer' : `Log out ${esc(session.user?.name || '')}`}</button></header>
    <main><nav id="stlist"></nav><section id="stjob"></section></main><footer id="stmsg"></footer>`;
  $('#stexit').onclick = () => { if (!can('designer')) { logOut(); return; } closeStation(); };
  $('#stfull').onclick = () => (document.fullscreenElement ? document.exitFullscreen() : box.requestFullscreen?.().catch(() => {}));
  $('#stfind').oninput = renderList;
  job = null; formPath = '';
  $('#stjob').innerHTML = '<p class="big">Choose a label on the left.</p>';
  try { labels = await call('list_labels'); forms = await call('list_forms'); } catch (e) {
    labels = []; forms = [];
    $('#stjob').innerHTML = `<p class="big">${esc(why(e))}</p>${can('admin') ? '<button class="huge" id="stset">Open Settings</button>' : ''}`;
    if ($('#stset')) $('#stset').onclick = () => openSettings(openStation);
  }
  renderList();
}
/** Close the print station (the next person may not be an operator). */
export function closeStation() {
  if (box.hidden) return;
  box.hidden = true; box.innerHTML = ''; job = null;
  if (document.fullscreenElement) document.exitFullscreen();
}
function renderList() {
  const q = $('#stfind').value.trim().toLowerCase();
  const has = (l) => !q || `${l.group} ${l.name}`.toLowerCase().includes(q);
  const list = labels.filter(has);
  let group = null, h = '';
  // Forms first: they are made for this screen.
  const mine = forms.filter(has);
  if (mine.length) h += '<h4>Forms</h4>' + mine.map((f) => `<button data-form="${esc(f.path)}" class="${formPath === f.path ? 'on' : ''}">${esc(f.name)}${f.group ? `<small>${esc(f.group)}</small>` : ''}</button>`).join('') + (list.some((l) => !l.group) ? '<h4>Labels</h4>' : '');
  for (const l of list) {
    if (l.group !== group) { group = l.group; if (group) h += `<h4>${esc(group)}</h4>`; }
    h += `<button data-path="${esc(l.path)}" class="${job?.path === l.path ? 'on' : ''} ${l.approved === false ? 'off' : ''}">${esc(l.name)}${l.approved === false ? '<small>not approved</small>' : ''}</button>`;
  }
  $('#stlist').innerHTML = h || '<p class="hint">No labels here.</p>';
}
box.addEventListener('click', (e) => {
  const b = e.target.closest('[data-path]'), f = e.target.closest('[data-form]');
  if (b) pick(b.dataset.path);
  if (f) pickForm(f.dataset.form);
});
async function pickForm(path) {
  say('');
  job = null; formPath = path;
  renderList();
  try { await runForm($('#stjob'), path, say); } catch (e) { formPath = ''; $('#stjob').innerHTML = ''; say(why(e), 'err'); renderList(); }
}

async function pick(path) {
  say('');
  formPath = '';
  try {
    const { label, version } = await call('label_for_print', { path });
    job = { path, label, version, data: null, row: null, counters: {} };
    if (label.data_source?.kind) { say('Reading data…'); job.data = await call('load_data', { source: label.data_source }); say(''); }
  } catch (e) { job = null; $('#stjob').innerHTML = ''; say(why(e), 'err'); renderList(); return; }
  const L = job.label;
  $('#stjob').innerHTML = `<h2>${esc(L.name)}</h2><div class="cols"><form id="stform" autocomplete="off">
      ${job.data ? `<label>Scan or type to find the record <input id="stscan" placeholder="${esc(job.data.columns.slice(0, 3).join(', '))}…"></label><div id="stfound"></div>` : ''}
      ${promptFields(L)}
      <label>${job.data ? 'Copies' : 'How many'} <span class="qty"><button type="button" data-q="-1">−</button><input id="stqty" type="number" min="1" max="10000" value="1"><button type="button" data-q="1">+</button></span></label>
      <label>Printer <select id="stprinter">${printerOptions(L.sheet ? '' : remember.get('printer', ''))}</select></label>
      <button class="huge go" id="stgo">Print</button></form><div id="stprev"></div></div>`;
  $('#stform').addEventListener('input', (e) => { if (e.target.id === 'stscan') look(e.target.value, false); else preview(); });
  $('#stform').addEventListener('click', (e) => {
    const q = e.target.dataset.q, r = e.target.closest('[data-row]');
    if (q) { $('#stqty').value = Math.max(1, (parseInt($('#stqty').value, 10) || 1) + +q); preview(); }
    if (r) choose(+r.dataset.row);
  });
  // Scanners send Enter after each code: go to the next field, print from
  // the button only.
  $('#stform').addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.target.id === 'stgo') return;
    e.preventDefault();
    if (e.target.id === 'stscan' && !look(e.target.value, true)) return;
    const fields = $$('input, select, #stgo', $('#stform')).filter((x) => x.id !== 'stprinter' && x.id !== 'stqty');
    const next = fields[fields.indexOf(e.target) + 1] || $('#stgo');
    next.focus();
    next.select?.();
  });
  $('#stform').addEventListener('submit', (e) => { e.preventDefault(); print(); });
  renderList();
  focusFirst();
  preview(true);
}
function focusFirst() {
  const f = $('#stscan') || $('#stform [data-p]') || $('#stqty');
  f.focus();
  f.select?.();
}

/** Find a record: an exact match in any column wins, else show some. */
function look(text, enter) {
  const q = text.trim().toLowerCase();
  const { rows, columns } = job.data;
  if (!q) { $('#stfound').innerHTML = ''; return false; }
  let hits = [];
  for (let c = 0; c < columns.length && !hits.length; c++) hits = rows.map((_, i) => i).filter((i) => (rows[i][c] ?? '').trim().toLowerCase() === q);
  if (hits.length === 1) { choose(hits[0]); return true; }
  if (!hits.length) hits = rows.map((_, i) => i).filter((i) => rows[i].some((v) => v.toLowerCase().includes(q)));
  if (enter && hits.length === 1) { choose(hits[0]); return true; }
  job.row = null;
  $('#stfound').innerHTML = hits.slice(0, 6).map((i) => `<button type="button" data-row="${i}">${esc(rows[i].slice(0, 4).join('  ·  '))}</button>`).join('') + (hits.length > 6 ? `<p class="hint">and ${hits.length - 6} more</p>` : '');
  if (enter) say(hits.length ? `${hits.length} records match. Choose one.` : `Nothing found for ${text}`, 'err');
  preview();
  return false;
}
function choose(i) {
  job.row = i;
  say('');
  $('#stfound').innerHTML = `<p class="found">${esc(job.data.rows[i].slice(0, 5).join('  ·  '))}</p>`;
  preview();
}
const record = () => (job.data && job.row !== null ? Object.fromEntries(job.data.columns.map((c, i) => [c, job.data.rows[job.row][i] ?? ''])) : {});
function run() {
  const qty = Math.max(1, parseInt($('#stqty').value, 10) || 1);
  const L = job.label;
  const records = job.data ? [{ values: record(), copies: recordCopies(job.data.rows[job.row], qty, job.data, L.data_source) }] : [];
  return { label: L, inputs: promptValues($('#stform')), index: 0, quantity: qty, records, counters: job.counters, cut_lines: L.model === 'sms-r1', version: job.version };
}
let seq = 0;
async function preview(quiet = false) {
  const s = ++seq;
  const go = $('#stgo');
  try {
    const L = job.label;
    if (L.variables.some((v) => v.source === 'global')) job.counters = await call('peek_counters', { label: L });
    const r = await call('render', { req: { label: L, inputs: withSamples(L, promptValues($('#stform'))), index: 0, outline: false, counters: job.counters, record: record() } });
    if (s !== seq || !job) return;
    $('#stprev').innerHTML = r.svg;
    const need = job.data && job.row === null;
    go.disabled = need || r.errors.length > 0;
    if (!need && r.errors.length && !quiet) say(r.errors.join('; '), 'err'); else if ($('#stmsg').className === 'err' && !need && !quiet) say('');
  } catch (e) { if (s === seq) { go.disabled = true; say(why(e), 'err'); } }
}
async function print() {
  const go = $('#stgo');
  if (go.disabled) return;
  go.disabled = true; // no double prints from a double press
  try {
    const name = $('#stprinter').value;
    remember.set('printer', name);
    await weighAll($('#stform'));
    const r = run();
    if (job.data && !r.records[0].copies) throw new Error('The quantity for this record is 0');
    say('Printing…');
    const msg = await send(await reserve(r), name, job.path);
    say(msg, waited ? 'wait' : 'ok');
    status(msg);
    if (job.data) { job.row = null; $('#stscan').value = ''; $('#stfound').innerHTML = ''; }
    for (const v of job.label.variables) {
      const el = v.source === 'prompt' && !v.rules?.remember && $$('[data-p]', box).find((x) => x.dataset.p === v.name);
      if (el) { if (el.tagName === 'SELECT') continue; el.value = v.rules?.scale ? '' : v.default || ''; if (v.rules?.scale) el.placeholder = 'weighed when you print'; }
    }
    $('#stqty').value = 1;
    await preview(true);
    focusFirst();
  } catch (e) { say('Not printed: ' + why(e), 'err'); go.disabled = false; }
}
