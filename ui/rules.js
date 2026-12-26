// LabelForge: rules that print what is new in Odoo, without an app in Odoo.
// Free software under the GNU AGPL v3 or later.

import { $, $$, call, esc, why } from './core.js';

// Ready-made moments: [name, kind of record, filter, copies].
const MOMENTS = [
  ['A receipt is done: one label', 'stock.picking', '[["state","=","done"],["picking_type_code","=","incoming"]]', ''],
  ['A receipt is done: labels for each product line', 'stock.move.line', '[["state","=","done"],["move_id.picking_code","=","incoming"]]', 'quantity'],
  ['A delivery is done: one label', 'stock.picking', '[["state","=","done"],["picking_type_code","=","outgoing"]]', ''],
  ['A manufacturing order is confirmed', 'mrp.production', '[["state","=","confirmed"]]', ''],
  ['A manufacturing order is done', 'mrp.production', '[["state","=","done"]]', ''],
  ['A lot or serial number is made', 'stock.lot', '', ''],
  ['A product is made', 'product.product', '', ''],
  ['A contact is made', 'res.partner', '', ''],
];
const blank = () => ({ name: '', on: true, model: '', domain: '', label: '', printer: '', copies: '', fill: '', note: false, set_field: '', set_value: '', old: false });

let set = null, rule = null, index = -1, labels = [];

/** The list in the settings. `settings` is changed in place. */
export function renderRules(settings) {
  set = settings;
  set.odoo_rules ||= [];
  const rows = set.odoo_rules.map((r, i) => `<div class="rule"><input type="checkbox" data-ruleon="${i}" title="On" ${r.on ? 'checked' : ''}>
    <span><b>${esc(r.name)}</b><small>${esc(r.model)} · ${esc(r.label)}${r.printer ? ' · ' + esc(r.printer) : ''}</small></span>
    <button type="button" class="small" data-rule="${i}">Change…</button></div>`).join('');
  $('#setrules').innerHTML = `<label class="check">Print by itself <span class="row"><button type="button" class="small" data-rule="-1">Add a rule…</button></span></label>
    <p class="hint">Works without the app in Odoo, so also with an Odoo you cannot install apps in. LabelForge asks Odoo every 10 seconds what is new or changed and prints each record once. Rules run while LabelForge is open on this computer.</p>${rows}<div id="rulestate"></div>`;
}
export function renderRuleState(s) {
  const any = set?.odoo_rules?.some((r) => r.on);
  $('#rulestate').innerHTML = s.rules_error ? `<p class="err">${esc(s.rules_error)}</p>` : !s.rules ? (any ? '<p class="hint">Save to start the rules.</p>' : '')
    : s.rules.error ? `<p class="err">Odoo: ${esc(s.rules.error)}</p>` : `<p class="ok">${s.rules.connected ? 'Watching Odoo.' : 'Connecting to Odoo…'}</p>`;
}

function fields() {
  const pick = MOMENTS.findIndex((m) => m[1] === rule.model && m[2] === rule.domain);
  const printers = set.printers.filter((p) => p.connection !== 'remote').map((p) => p.name);
  const opt = (list, cur, none) => `<option value="">${none}</option>` + [...new Set([...list, cur].filter(Boolean))].map((n) => `<option ${n === cur ? 'selected' : ''}>${esc(n)}</option>`).join('');
  $('#rulefields').innerHTML = `<label>Name <input data-r="name" value="${esc(rule.name)}" placeholder="e.g. Receipts"></label>
    <label>When <select id="rulewhen"><option value="-1">Something else: fill in below</option>${MOMENTS.map((m, i) => `<option value="${i}" ${i === pick ? 'selected' : ''}>${esc(m[0])}</option>`).join('')}</select></label>
    <label>Kind of record <input data-r="model" value="${esc(rule.model)}" placeholder="e.g. stock.picking"></label>
    <label>Filter <input data-r="domain" value="${esc(rule.domain)}" placeholder='all records, or e.g. [["state","=","done"]]'></label>
    <label>Label <select data-r="label">${opt(labels, rule.label, labels.length ? 'Choose…' : 'No labels in the labels folder')}</select></label>
    <label>Printer <select data-r="printer">${opt(printers, rule.printer, printers.length === 1 ? printers[0] : 'Choose…')}</select></label>
    <label>Labels each <input data-r="copies" value="${esc(rule.copies)}" placeholder="1, or a field such as quantity"></label>
    <label>Fill in <textarea data-r="fill" rows="3" placeholder="part = product_id.default_code&#10;lot = lot_id.name">${esc(rule.fill)}</textarea></label>
    <p class="hint">A value of the label that is called like a field of the record is filled in by itself. For the others, write one line each: name on the label = field in Odoo. A dot follows a link to another record.</p>
    <label class="check">Note it in Odoo <input type="checkbox" data-r="note" ${rule.note ? 'checked' : ''}></label>
    <label>Then set <span class="row"><input data-r="set_field" value="${esc(rule.set_field)}" placeholder="field, e.g. x_label_printed"><input data-r="set_value" value="${esc(rule.set_value)}" placeholder="true"></span></label>
    <label class="check">Also print what is there now <input type="checkbox" data-r="old" ${rule.old ? 'checked' : ''} ${index >= 0 ? 'disabled' : ''}></label>
    <p class="hint">${index >= 0 ? 'Records that this rule has seen are not printed again.' : 'Without this, only records that come or change after you save are printed.'}</p>`;
}
async function open(i) {
  index = i;
  rule = i >= 0 ? { ...set.odoo_rules[i] } : blank();
  $('#ruleerr').textContent = '';
  $('#rulecheck').innerHTML = '';
  $('#ruledel').hidden = i < 0;
  try { labels = (await call('list_labels')).map((l) => (l.group ? `${l.group}/${l.name}` : l.name)); } catch (e) { labels = []; $('#ruleerr').textContent = why(e); }
  fields();
  $('#ruledlg').showModal();
}
/** Throws what is wrong with the rule in the dialog. */
function checked() {
  for (const [k, what] of [['name', 'Give the rule a name'], ['model', 'Choose when to print'], ['label', 'Choose the label']]) if (!String(rule[k]).trim()) throw new Error(what);
  if (set.odoo_rules.some((r, i) => i !== index && r.name.trim().toLowerCase() === rule.name.trim().toLowerCase())) throw new Error('Another rule has this name');
  if (rule.domain.trim()) { let d; try { d = JSON.parse(rule.domain); } catch (e) { d = null; } if (!Array.isArray(d)) throw new Error('The filter must look like [["state","=","done"]]'); }
  if (!rule.printer && set.printers.filter((p) => p.connection !== 'remote').length !== 1) throw new Error('Choose the printer');
}
$('#setdlg').addEventListener('click', (e) => { if (e.target.dataset.rule) open(+e.target.dataset.rule); });
$('#setdlg').addEventListener('change', (e) => { const i = e.target.dataset.ruleon; if (i !== undefined) set.odoo_rules[+i].on = e.target.checked; });
$('#rulefields').addEventListener('change', (e) => {
  if (e.target.id === 'rulewhen') {
    const m = MOMENTS[+e.target.value];
    if (m) { Object.assign(rule, { model: m[1], domain: m[2], copies: m[3] }); if (!rule.name) rule.name = m[0].split(':')[0].replace(/^An? /, '').replace(/^./, (c) => c.toUpperCase()); fields(); }
    return;
  }
  const k = e.target.dataset.r;
  if (!k) return;
  rule[k] = e.target.type === 'checkbox' ? e.target.checked : e.target.value.trim();
  if (k === 'model' || k === 'domain') $('#rulewhen').value = MOMENTS.findIndex((m) => m[1] === rule.model && m[2] === rule.domain);
});
$('#ruletry').onclick = async () => {
  const out = $('#rulecheck');
  $('#ruleerr').textContent = '';
  out.innerHTML = '<p class="hint">Asking Odoo…</p>';
  try {
    checked();
    if (!set.odoo_connection) throw new Error('Choose the Odoo connection in the settings first');
    const r = await call('odoo_rule_check', { connection: set.odoo_connection, rule });
    const values = r.sample ? Object.entries(r.sample.values).filter(([k]) => k !== 'id').sort(([a], [b]) => a.localeCompare(b)) : [];
    out.innerHTML = `<p class="ok">${r.count} record${r.count === 1 ? ' matches' : 's match'} now.${r.sample ? ` The newest would print ${r.sample.copies} label${r.sample.copies === 1 ? '' : 's'} with:` : ''}</p>
      ${values.length ? `<table>${values.map(([k, v]) => `<tr><td>${esc(k)}</td><td>${v === '' ? '<i>empty</i>' : esc(v)}</td></tr>`).join('')}</table>` : r.sample ? '<p class="hint">The label takes no values from the record.</p>' : ''}
      ${r.usual.length ? `<p class="hint">Not taken from the record: ${r.usual.map(([k, v]) => `${esc(k)} (prints "${esc(v)}")`).join(', ')}. To take one from Odoo, add a line under Fill in.</p>` : ''}
      ${r.missing.length ? `<p class="err">The label also asks for ${r.missing.map(esc).join(', ')}, and the record has no field with that name. Add a line under Fill in.</p>` : ''}`;
  } catch (e) { out.innerHTML = ''; $('#ruleerr').textContent = why(e); }
};
$('#rulesave').onclick = () => {
  // A value that is still being typed.
  for (const el of $$('#rulefields [data-r]')) rule[el.dataset.r] = el.type === 'checkbox' ? el.checked : el.value.trim();
  try { checked(); } catch (e) { $('#ruleerr').textContent = why(e); return; }
  if (index >= 0) set.odoo_rules[index] = rule; else set.odoo_rules.push(rule);
  $('#ruledlg').close();
  renderRules(set);
  $('#rulestate').innerHTML = '<p class="hint">Save the settings to start it.</p>';
};
$('#ruledel').onclick = () => { set.odoo_rules.splice(index, 1); $('#ruledlg').close(); renderRules(set); };
