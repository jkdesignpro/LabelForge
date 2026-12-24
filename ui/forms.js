// LabelForge forms: print screens of the user's own. A form asks for a few
// things and prints one or more labels with the answers. This file has the
// form as the print station shows it, and the window that builds forms.
// Free software under the GNU AGPL v3 or later.

import { $, $$, ask, call, esc, remember, state, status, why } from './core.js';

const KINDS = [['text', 'Text'], ['number', 'Number'], ['list', 'Pick list'], ['buttons', 'Big buttons'], ['check', 'Tick box'], ['date', 'Date'], ['weight', 'Weight from a scale'], ['heading', 'Heading']];
const kindName = (k) => (KINDS.find((x) => x[0] === (k || 'text')) || KINDS[0])[1];
const today = () => new Date().toLocaleDateString('sv-SE'); // 2026-12-24
const ticked = (v) => /^(1|true|on|yes)$/i.test(v || '');
/** What a field holds before anybody answers. */
const start = (f) => (f.kind === 'weight' ? '' : f.kind === 'date' && /^today$/i.test(f.default || '') ? today() : f.default || '');

// ---------- a form on the screen ----------
function fieldHtml(f) {
  const cap = esc(f.caption || f.name) + (f.required ? ' *' : '');
  const n = `data-f="${esc(f.name)}"`;
  const v = start(f);
  const opts = f.options || [];
  switch (f.kind) {
    case 'heading': return `<h3>${esc(f.caption)}</h3>`;
    case 'number': return `<label>${cap} <input ${n} inputmode="decimal" value="${esc(v)}" autocomplete="off"></label>`;
    case 'list': return `<label>${cap} <select ${n}>${f.required && opts.includes(v) ? '' : '<option></option>'}${opts.map((o) => `<option ${o === v ? 'selected' : ''}>${esc(o)}</option>`).join('')}</select></label>`;
    case 'buttons': return `<div class="field"><span>${cap}</span><div class="choices" ${n} data-value="${esc(opts.includes(v) ? v : '')}">${opts.map((o) => `<button type="button" data-choice="${esc(o)}" class="${o === v ? 'on' : ''}">${esc(o)}</button>`).join('')}</div></div>`;
    case 'check': return `<label class="tick"><input type="checkbox" ${n} ${ticked(v) ? 'checked' : ''}> ${cap}</label>`;
    case 'date': return `<label>${cap} <input type="date" ${n} value="${esc(v)}"></label>`;
    case 'weight': return `<label>${cap} <span class="row"><input ${n} data-scale="${esc(f.scale || '*')}" data-unit="${esc(f.unit || '')}" data-dec="${f.decimals ?? ''}" placeholder="weighed when you print" autocomplete="off"><button type="button" data-weigh>Weigh</button></span></label>`;
    default: return `<label>${cap} <input ${n} value="${esc(v)}" autocomplete="off"></label>`;
  }
}
/** The fields of a form. The Weigh button works through scales.js. */
export function formFields(form) {
  const cols = Math.min(3, Math.max(1, form.columns || 1));
  return `<div class="ffields" style="grid-template-columns: repeat(${cols}, minmax(0, 1fr))">${(form.fields || []).map(fieldHtml).join('')}</div>`;
}
const answer = (x) => (x.type === 'checkbox' ? (x.checked ? '1' : '') : x.classList.contains('choices') ? x.dataset.value : x.value);
/** The answers in `el`, by the name of the value they fill in. */
export const formValues = (el) => Object.fromEntries($$('[data-f]', el).map((x) => [x.dataset.f, answer(x)]));
function put(x, v) {
  if (x.type === 'checkbox') x.checked = ticked(v);
  else if (x.classList.contains('choices')) { x.dataset.value = v; for (const b of $$('button', x)) b.classList.toggle('on', b.dataset.choice === v); } else x.value = v;
}
// Big buttons: one of them is on.
document.addEventListener('click', (e) => {
  const b = e.target.closest('.choices [data-choice]');
  if (!b) return;
  put(b.parentElement, b.dataset.choice);
  b.parentElement.dispatchEvent(new Event('input', { bubbles: true }));
});
const figures = (shown) => shown.filter((s) => s.svg).map((s) => `<figure><figcaption>${s.copies} × ${esc(s.label)}</figcaption>${s.svg}</figure>`).join('');
const mistakes = (shown) => shown.flatMap((s) => s.errors);
const qtyRow = '<label>How many <span class="qty"><button type="button" data-q="-1">−</button><input id="stqty" type="number" min="1" max="10000" value="1"><button type="button" data-q="1">+</button></span></label>';

/** Show a form in the print station and print from it. */
export async function runForm(host, path, say) {
  const form = await call('read_form', { path });
  const printers = state.printers.map((p) => p.name);
  const last = remember.get('printer', '');
  host.innerHTML = `<h2>${esc(form.name)}</h2>${form.note ? `<p class="note">${esc(form.note)}</p>` : ''}<div class="cols"><form id="stform" autocomplete="off">
      ${formFields(form)}${form.ask_quantity ? qtyRow : ''}
      ${form.printer ? '' : `<label>Printer <select id="stprinter">${printers.map((p) => `<option ${p === last ? 'selected' : ''}>${esc(p)}</option>`).join('') || '<option value="">No printer is set up</option>'}</select></label>`}
      <button class="huge go" id="stgo">Print</button></form><div id="stprev"></div></div>`;
  const el = $('#stform'), go = $('#stgo');
  const quantity = () => (form.ask_quantity ? Math.max(1, parseInt($('#stqty').value, 10) || 1) : 1);
  const first = () => { const f = $('input[data-f]:not([type=checkbox]):not([data-scale]), select[data-f]', el) || go; f.focus(); f.select?.(); };
  let seq = 0;
  async function preview(quiet = false) {
    const s = ++seq;
    try {
      const shown = await call('form_preview', { form, values: formValues(el), quantity: quantity() });
      if (s !== seq || !el.isConnected) return;
      $('#stprev').innerHTML = figures(shown);
      const bad = mistakes(shown);
      go.disabled = bad.length > 0;
      if (bad.length && !quiet) say(bad.join('; '), 'err'); else if ($('#stmsg').className === 'err' && !quiet) say('');
    } catch (e) { if (s === seq) { go.disabled = true; say(why(e), 'err'); } }
  }
  el.addEventListener('input', () => preview());
  el.addEventListener('click', (e) => {
    const q = e.target.dataset.q;
    if (q) { $('#stqty').value = Math.max(1, (parseInt($('#stqty').value, 10) || 1) + +q); preview(); }
  });
  // Scanners send Enter after each code: go to the next field, print from
  // the button only.
  el.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.target.id === 'stgo') return;
    e.preventDefault();
    const fields = $$('input[data-f]:not([type=checkbox]), select[data-f], #stgo', el);
    const next = fields[fields.indexOf(e.target) + 1] || go;
    next.focus();
    next.select?.();
  });
  el.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (go.disabled) return;
    go.disabled = true; // no double prints from a double press
    try {
      const printer = form.printer || $('#stprinter').value;
      if (!form.printer) remember.set('printer', printer);
      say($$('[data-scale]', el).some((x) => !x.value.trim()) ? 'Weighing…' : 'Printing…');
      const done = await call('print_form', { path, values: formValues(el), quantity: quantity(), printer });
      say(done.text, done.waiting ? 'wait' : 'ok');
      status(done.text);
      for (const f of form.fields) {
        const x = !f.keep && f.name && $$('[data-f]', el).find((y) => y.dataset.f === f.name);
        if (x) put(x, start(f));
      }
      if (form.ask_quantity) $('#stqty').value = 1;
      await preview(true);
      first();
    } catch (err) { say('Not printed: ' + why(err), 'err'); go.disabled = false; }
  });
  first();
  preview(true);
}

// ---------- the window that builds forms ----------
const BLANK = () => ({ name: '', note: '', labels: [{ label: '', copies: '', when: '', is: '', printer: '' }], fields: [], columns: 1, ask_quantity: true, printer: '' });
const dlg = $('#formdlg');
let forms = [], labels = [], cur = null, curPath = '', sel = null, dirty = false;
const questions = new Map(); // label path -> its "Ask when printing" variables
const fullName = (l) => (l.group ? `${l.group}/${l.name}` : l.name);
const fileOf = (name) => labels.find((l) => fullName(l).toLowerCase() === name.trim().toLowerCase()) || labels.find((l) => l.name.toLowerCase() === name.trim().toLowerCase());
const err = (t) => { $('#fmerr').textContent = t; };
const inp = (label, k, v, extra = '') => `<label>${label} <input data-k="${k}" value="${esc(v ?? '')}" autocomplete="off" ${extra}></label>`;
const pick = (label, k, v, opts) => `<label>${label} <select data-k="${k}">${opts.map(([val, t]) => `<option value="${esc(val)}" ${String(v ?? '') === String(val) ? 'selected' : ''}>${esc(t)}</option>`).join('')}</select></label>`;
const tick = (label, k, v) => `<label class="check">${label} <input type="checkbox" data-k="${k}" ${v ? 'checked' : ''}></label>`;
const hint = (t) => `<p class="hint">${t}</p>`;
const named = () => cur.fields.filter((f) => f.kind !== 'heading' && f.name);

export async function openForms() {
  try { [forms, labels] = await Promise.all([call('list_forms'), call('list_labels')]); } catch (e) { status(why(e), true); return; }
  await load(forms[0]?.path || '');
  dlg.showModal();
}
function drawPick() {
  $('#fmpick').innerHTML = forms.map((f) => `<option value="${esc(f.path)}" ${f.path === curPath ? 'selected' : ''}>${esc(f.group ? `${f.group}/${f.name}` : f.name)}</option>`).join('') + `<option value="" ${curPath ? '' : 'selected'}>New form…</option>`;
}
async function load(path) {
  err('');
  try { cur = path ? { ...BLANK(), ...(await call('read_form', { path })) } : BLANK(); curPath = path; } catch (e) { cur = BLANK(); curPath = ''; err(why(e)); }
  sel = cur.fields.length ? { field: 0 } : { part: 0 };
  dirty = false;
  drawPick();
  $('#fmdel').hidden = !curPath;
  $('#fmedit').innerHTML = `<div id="fmhead">
      <label>Name <input data-fm="name" value="${esc(cur.name)}" placeholder="e.g. Goods in" autocomplete="off"></label>
      <label>Note <input data-fm="note" value="${esc(cur.note)}" placeholder="A line for the person who prints" autocomplete="off"></label>
      <label>Side by side <select data-fm="columns">${[1, 2, 3].map((n) => `<option value="${n}" ${n === (cur.columns || 1) ? 'selected' : ''}>${n === 1 ? 'One field in a row' : `${n} fields in a row`}</option>`).join('')}</select></label>
      <label class="check">Ask how many <input type="checkbox" data-fm="ask_quantity" ${cur.ask_quantity ? 'checked' : ''}></label>
      <label>Printer <select data-fm="printer"><option value="">The person chooses</option>${state.printers.map((p) => `<option ${p.name === cur.printer ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}${cur.printer && !state.printers.some((p) => p.name === cur.printer) ? `<option selected>${esc(cur.printer)}</option>` : ''}</select></label>
    </div><div id="fmlist"></div><div id="fmprops" class="props"></div><datalist id="fmvars"></datalist><datalist id="fmnums"></datalist>`;
  drawList();
  drawProps();
  drawTry();
  loadQuestions();
}
function drawList() {
  const part = (p, i) => `<div class="frow"><button type="button" class="name ${sel?.part === i ? 'on' : ''}" data-part="${i}">${esc(p.label || 'Choose a label…')} <small>${esc(p.copies ? `× ${p.copies}` : '')}${p.when ? esc(` when ${p.when} is ${p.is}`) : ''}</small></button>${cur.labels.length > 1 ? `<button type="button" class="small" data-del-part="${i}" title="Take this label off the form">×</button>` : ''}</div>`;
  const field = (f, i) => `<div class="frow"><button type="button" class="name ${sel?.field === i ? 'on' : ''}" data-field="${i}">${esc(f.caption || f.name || '(no name)')} <small>${esc(kindName(f.kind))}</small></button><button type="button" class="small" data-up="${i}" title="Move up" ${i ? '' : 'disabled'}>↑</button><button type="button" class="small" data-down="${i}" title="Move down" ${i < cur.fields.length - 1 ? '' : 'disabled'}>↓</button><button type="button" class="small" data-del-field="${i}" title="Take this field off the form">×</button></div>`;
  $('#fmlist').innerHTML = `<h3>Labels it prints</h3>${cur.labels.map(part).join('')}
    <div class="frow"><button type="button" class="small" id="fmaddpart">Add a label</button></div>
    <h3>What it asks for</h3>${cur.fields.map(field).join('') || hint('Nothing yet. Add fields below, or take over the questions of the labels.')}
    <div class="frow"><select id="fmadd"><option value="">Add a field…</option>${KINDS.map(([k, t]) => `<option value="${k}">${t}</option>`).join('')}</select><button type="button" class="small" id="fmfrom" title="A field for each 'Ask when printing' variable of the labels">Add the labels' questions</button></div>`;
  $('#fmnums').innerHTML = named().filter((f) => f.kind === 'number').map((f) => `<option value="${esc(f.name)}">`).join('');
}
function drawProps() {
  const box = $('#fmprops');
  const p = sel?.part !== undefined && cur.labels[sel.part], f = sel?.field !== undefined && cur.fields[sel.field];
  if (p) {
    const known = fileOf(p.label);
    const whenField = named().find((x) => x.name === p.when);
    const choices = whenField?.kind === 'check' ? [whenField.yes || 'Yes', whenField.no || ''] : whenField?.options || [];
    box.innerHTML = pick('Label', 'label', known ? fullName(known) : p.label, [['', 'Choose a label…'], ...labels.map((l) => [fullName(l), fullName(l)]), ...(p.label && !known ? [[p.label, `${p.label} (not in the labels folder)`]] : [])])
      + inp('How many', 'copies', p.copies, `list="fmnums" placeholder="${cur.ask_quantity ? 'the quantity that is asked for' : '1'}"`)
      + hint('Leave empty, write a number, or write the name of a number field of this form.')
      + pick('Only when', 'when', p.when, [['', 'Always'], ...named().map((x) => [x.name, x.caption || x.name])])
      + (p.when ? (choices.length ? pick('Is', 'is', p.is, [...new Set([p.is, ...choices])].map((c) => [c, c || '(empty)'])) : inp('Is', 'is', p.is)) : '')
      + pick('Printer', 'printer', p.printer, [['', "The form's printer"], ...state.printers.map((x) => [x.name, x.name])]);
    return;
  }
  if (!f) { box.innerHTML = ''; return; }
  const k = f.kind || 'text';
  let h = pick('Kind', 'kind', k, KINDS) + inp(k === 'heading' ? 'Text' : 'Caption', 'caption', f.caption, k === 'heading' ? '' : `placeholder="${esc(f.name)}"`);
  if (k !== 'heading') {
    h += inp('Fills in', 'name', f.name, 'list="fmvars"') + hint('The name of the value in the labels that gets the answer: a variable of the label, or {name} in a text.');
    if (k === 'list' || k === 'buttons') {
      h += `<label>Choices <textarea data-k="options" rows="4" placeholder="One on each line">${esc((f.options || []).join('\n'))}</textarea></label>`;
      h += pick('At the start', 'default', f.default, [['', '(nothing chosen)'], ...(f.options || []).map((o) => [o, o])]);
    } else if (k === 'check') {
      h += `<label class="check">At the start <input type="checkbox" data-k="default" ${ticked(f.default) ? 'checked' : ''}></label>` + inp('Ticked gives', 'yes', f.yes, 'placeholder="Yes"') + inp('Not ticked', 'no', f.no, 'placeholder="(nothing)"');
    } else if (k === 'date') {
      h += inp('At the start', 'default', f.default, 'placeholder="today, or 2026-12-24"') + inp('Written as', 'format', f.format, 'placeholder="{YYYY}-{MM}-{DD}"') + hint('For example {DD}/{MM}/{YYYY} or {DD} {MON} {YY}, as in a pattern of a label.');
    } else if (k === 'weight') {
      h += pick('Scale', 'scale', f.scale === '*' ? '' : f.scale, [['', 'The first scale'], ...state.scales.map((s) => [s, s])]);
      h += pick('Weight in', 'unit', f.unit, [['', 'As the scale says'], ['g', 'g'], ['kg', 'kg'], ['mg', 'mg'], ['t', 't'], ['lb', 'lb'], ['oz', 'oz']]) + inp('Decimals', 'decimals', f.decimals ?? '', 'type="number" min="0" max="6" placeholder="as the scale says"');
      h += inp('Sample', 'default', f.default, 'placeholder="0"') + hint('The sample is only for the picture. The label is weighed when it prints, or with the Weigh button.');
    } else h += inp('At the start', 'default', f.default);
    if (k === 'number' || k === 'weight') h += inp('Smallest', 'min', f.min) + inp('Largest', 'max', f.max);
    if (k === 'text') h += tick('Capital letters', 'upper', f.upper);
    if (k !== 'weight') h += tick(k === 'check' ? 'Must be ticked' : 'Must be filled', 'required', f.required) + tick('Keep answer', 'keep', f.keep) + hint('Keep answer: the field is not emptied after a print.');
  }
  box.innerHTML = h;
}
let tryTimer = 0, trySeq = 0;
function drawTry() {
  $('#fmtry').innerHTML = `<h2>${esc(cur.name || 'New form')}</h2>${cur.note ? `<p class="note">${esc(cur.note)}</p>` : ''}${formFields(cur)}${cur.ask_quantity ? qtyRow.replace('id="stqty"', '') : ''}<button type="button" class="huge go" disabled>Print</button>`;
  showLabels();
}
function showLabels() {
  clearTimeout(tryTimer);
  tryTimer = setTimeout(async () => {
    const s = ++trySeq;
    const box = $('#fmprev');
    if (!cur.labels.some((p) => p.label)) { box.innerHTML = hint('Choose the label that the form prints.'); return; }
    try {
      const shown = await call('form_preview', { form: cur, values: formValues($('#fmtry')), quantity: 1 });
      if (s !== trySeq) return;
      const bad = mistakes(shown);
      box.innerHTML = (bad.length ? `<ul>${bad.map((b) => `<li>${esc(b)}</li>`).join('')}</ul>` : '') + figures(shown);
    } catch (e) { if (s === trySeq) box.innerHTML = `<ul><li>${esc(why(e))}</li></ul>`; }
  }, 250);
}
$('#fmtry').addEventListener('input', showLabels);

/** The questions of the form's labels, for the list of names and for "Add the labels' questions". */
async function loadQuestions() {
  const names = new Set();
  for (const p of cur.labels) {
    const file = p.label && fileOf(p.label);
    if (!file) continue;
    if (!questions.has(file.path)) {
      try { questions.set(file.path, (await call('label_for_print', { path: file.path })).label.variables.filter((v) => v.source === 'prompt')); } catch { questions.set(file.path, []); }
    }
    for (const v of questions.get(file.path)) names.add(v.name);
  }
  if ($('#fmvars')) $('#fmvars').innerHTML = [...names].map((n) => `<option value="${esc(n)}">`).join('');
  return cur.labels.flatMap((p) => questions.get(fileOf(p.label || '')?.path) || []);
}
const changed = () => { dirty = true; err(''); };
function unique(base) {
  let n = 1;
  while (cur.fields.some((f) => f.name === `${base}${n}`)) n++;
  return `${base}${n}`;
}

$('#fmedit').addEventListener('input', (e) => {
  const t = e.target, d = t.dataset;
  if (d.fm) {
    cur[d.fm] = t.type === 'checkbox' ? t.checked : d.fm === 'columns' ? +t.value : t.value;
    changed();
    drawTry();
    if (d.fm === 'ask_quantity') drawProps();
    return;
  }
  const item = sel?.part !== undefined ? cur.labels[sel.part] : cur.fields[sel?.field];
  if (!d.k || !item) return;
  let v = t.type === 'checkbox' ? t.checked : t.value;
  if (d.k === 'options') v = v.split('\n').map((x) => x.trim()).filter(Boolean);
  if (d.k === 'default' && t.type === 'checkbox') v = v ? '1' : '';
  if (d.k === 'decimals') v = v === '' ? null : Math.max(0, parseInt(v, 10) || 0);
  if (d.k === 'kind' && v === 'heading') item.name = '';
  if (d.k === 'kind' && item.kind === 'heading' && v !== 'heading') item.name = unique('value');
  item[d.k] = v;
  changed();
  drawList();
  // What else is asked depends on these.
  if (['kind', 'when', 'label'].includes(d.k)) { drawProps(); $(`#fmprops [data-k="${d.k}"]`)?.focus(); }
  if (d.k === 'label') loadQuestions();
  drawTry();
});
// The choices of "At the start" follow the list of choices.
$('#fmedit').addEventListener('change', (e) => { if (e.target.dataset.k === 'options') drawProps(); });
$('#fmedit').addEventListener('change', (e) => {
  if (e.target.id !== 'fmadd' || !e.target.value) return;
  const kind = e.target.value;
  cur.fields.push(kind === 'heading' ? { kind, name: '', caption: 'Heading' } : { kind, name: unique(kind === 'weight' ? 'weight' : 'value'), caption: '', options: kind === 'list' || kind === 'buttons' ? ['A', 'B'] : [], default: '', required: false, keep: false });
  sel = { field: cur.fields.length - 1 };
  changed(); drawList(); drawProps(); drawTry();
  $('#fmprops [data-k="caption"]')?.focus();
});
$('#fmedit').addEventListener('click', async (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  const d = b.dataset;
  const swap = (i, j) => { [cur.fields[i], cur.fields[j]] = [cur.fields[j], cur.fields[i]]; sel = { field: j }; };
  if (d.part !== undefined) sel = { part: +d.part };
  else if (d.field !== undefined) sel = { field: +d.field };
  else if (d.up !== undefined) { swap(+d.up, +d.up - 1); changed(); } else if (d.down !== undefined) { swap(+d.down, +d.down + 1); changed(); } else if (d.delField !== undefined) {
    cur.fields.splice(+d.delField, 1);
    sel = cur.fields.length ? { field: Math.min(+d.delField, cur.fields.length - 1) } : { part: 0 };
    changed();
  } else if (d.delPart !== undefined) { cur.labels.splice(+d.delPart, 1); sel = { part: 0 }; changed(); } else if (b.id === 'fmaddpart') {
    cur.labels.push({ label: '', copies: '', when: '', is: '', printer: '' });
    sel = { part: cur.labels.length - 1 };
    changed();
  } else if (b.id === 'fmfrom') {
    const have = new Set(cur.fields.map((f) => f.name));
    let added = 0;
    for (const v of await loadQuestions()) {
      if (have.has(v.name)) continue;
      have.add(v.name);
      const r = v.rules || {};
      cur.fields.push({ name: v.name, caption: v.prompt || '', kind: r.scale ? 'weight' : r.options?.length ? 'list' : 'text', options: r.options || [], default: v.default || '', required: !!r.required, keep: !!r.remember, scale: r.scale || '', unit: r.scale_unit || '', decimals: r.scale_decimals ?? null, min: r.min || '', max: r.max || '' });
      added++;
    }
    if (!added) { err(cur.labels.some((p) => fileOf(p.label || '')) ? 'The form already has a field for every question of its labels.' : 'Choose the label first.'); return; }
    sel = { field: cur.fields.length - added };
    changed();
  } else return;
  drawList(); drawProps(); drawTry();
});

async function leave() {
  return !dirty || ask('Leave this form without saving the changes?');
}
$('#fmpick').onchange = async (e) => {
  if (await leave()) await load(e.target.value); else drawPick();
};
$('#fmsave').onclick = async () => {
  try {
    curPath = await call('write_form', { form: cur, path: curPath });
    forms = await call('list_forms');
    dirty = false;
    drawPick();
    $('#fmdel').hidden = false;
    err('');
    status(`Saved the form ${cur.name}. It is in the print station under Forms.`);
  } catch (e) { err(why(e)); }
};
$('#fmdel').onclick = async () => {
  if (!(await ask(`Delete the form '${cur.name}'? The labels stay.`))) return;
  try {
    await call('delete_form', { path: curPath });
    forms = await call('list_forms');
    await load(forms[0]?.path || '');
  } catch (e) { err(why(e)); }
};
$('#fmclose').onclick = async () => { if (await leave()) dlg.close(); };
dlg.addEventListener('cancel', async (e) => {
  if (!dirty) return;
  e.preventDefault();
  if (await leave()) dlg.close();
});
// Enter in a field must not close the window.
dlg.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') e.preventDefault(); });
