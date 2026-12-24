// LabelForge printing: the print dialog, printers and print history.
// Free software under the GNU AGPL v3 or later.

import { $, $$, TAURI, ask, call, esc, exportText, remember, state, status, why } from './core.js';
import { runRecords } from './data.js';
import { renderCanvas } from './canvas.js';
import { printedVersion } from './versions.js';
import { refreshQueue } from './queue.js';
import { weighAll, weightField, withSamples } from './scales.js';

const plural = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
export const runTotal = (run) => (run.records?.length ? run.records.reduce((n, r) => n + r.copies, 0) : run.quantity);

// ---------- questions ----------
const askKey = (label, v) => `ask.${label.name}.${v.name}`;
/** Input fields for the values a label asks for. */
export function promptFields(label) {
  return label.variables.filter((v) => v.source === 'prompt').map((v) => {
    const opts = v.rules?.options || [];
    const text = esc(v.prompt || v.name) + (v.rules?.required ? ' *' : '');
    if (v.rules?.scale) return weightField(v, text);
    const val = v.rules?.remember ? remember.get(askKey(label, v), v.default || '') : v.default || '';
    if (opts.length) return `<label>${text} <select data-p="${esc(v.name)}">${opts.map((o) => `<option ${o === val ? 'selected' : ''}>${esc(o)}</option>`).join('')}</select></label>`;
    const mx = v.rules?.max_len ? `maxlength="${v.rules.max_len}"` : '';
    return `<label>${text} <input data-p="${esc(v.name)}" value="${esc(val)}" ${mx} autocomplete="off"></label>`;
  }).join('');
}
export const promptValues = (el) => Object.fromEntries($$('[data-p]', el).map((x) => [x.dataset.p, x.value]));
function rememberAnswers(run) {
  for (const v of run.label.variables) if (v.source === 'prompt' && v.rules?.remember && !v.rules.scale && run.inputs[v.name] !== undefined) remember.set(askKey(run.label, v), run.inputs[v.name]);
}

// ---------- sending ----------
const now = () => new Date().toLocaleString('sv-SE'); // 2026-12-24 09:30:00
/** Take the numbers this run needs from the shared counters. */
export async function reserve(run) {
  if (!run.label.variables.some((v) => v.source === 'global')) return run;
  return { ...run, counters: await call('reserve_counters', { label: run.label, quantity: runTotal(run) }) };
}
/** Whether the last run that was sent waits in the queue for its printer. */
export let waited = false;
/** Print a run on a saved printer, or with '' through the system dialog. */
export async function send(run, printerName, file = '', reprintOf = '') {
  rememberAnswers(run);
  waited = false;
  const total = run.only ? run.only[1] - run.only[0] + 1 : runTotal(run);
  if (printerName) {
    const printer = state.printers.find((p) => p.name === printerName);
    if (!printer) throw new Error(`The printer '${printerName}' is no longer set up`);
    status(`Sending ${plural(total, 'label')} to ${printerName}…`);
    const rec = await call('print_direct', { req: { run, printer }, file, reprint_of: reprintOf });
    waited = !!rec.waiting;
    if (waited) {
      refreshQueue();
      return `Not printed yet: ${plural(rec.count, 'label')} waiting for ${printerName}. ${rec.waiting}. ${printer.connection === 'remote' ? 'They wait on the computer that shares the printer and print when it works again.' : 'They print by themselves when it works again (see History).'}`;
    }
    // Its backup printer may have printed instead.
    return `Printed ${plural(rec.count, 'label')} on ${rec.printer || printerName}${rec.note ? `. ${rec.note}` : ''}`;
  }
  run = { ...run, at: run.at || now() };
  const pages = await call('render_pages', { req: run });
  const L = run.label;
  const [pw, ph] = L.sheet ? [L.sheet.page_width_mm, L.sheet.page_height_mm] : [L.width_mm, L.height_mm];
  let style = $('#pagestyle');
  if (!style) { style = document.createElement('style'); style.id = 'pagestyle'; document.head.appendChild(style); }
  style.textContent = `@page { size: ${pw}mm ${ph}mm; margin: 0; } #printroot .page { width: ${pw}mm; height: ${ph}mm; }`;
  $('#printroot').innerHTML = pages.map((svg) => `<div class="page">${svg}</div>`).join('');
  if (TAURI) await call('print_page'); else window.print();
  // The dialog does not say whether the user printed; log it as sent.
  await call('log_print', { run, file, reprint_of: reprintOf });
  return `Sent ${plural(total, 'label')} to the print dialog`;
}
export function printerOptions(current) {
  return `<option value="">System print dialog (any printer, sheets)</option>` + state.printers.map((p) => `<option ${p.name === current ? 'selected' : ''}>${esc(p.name)}</option>`).join('');
}

// ---------- print dialog ----------
let again = null; // { run, id } while reprinting from the history
/** The run as the print window has it. For a preview, weights that were not read yet are samples. */
function printJob(preview = false) {
  const num = (id, min) => Math.max(min, parseInt($(id).value, 10) || min);
  let run;
  if (again) run = { ...again.run };
  else {
    const L = state.label;
    const typed = promptValues($('#promptfields'));
    run = { label: L, inputs: preview ? withSamples(L, typed) : typed, index: num('#pstart', 0), counters: state.counters, skip: L.sheet ? num('#pskip', 0) : 0, quantity: num('#pqty', 1), records: state.data ? runRecords(num('#pqty', 1)) : [] };
  }
  const total = run.records?.length || (!again && state.data) ? runTotal({ ...run, quantity: 0 }) : run.quantity;
  const from = parseInt($('#pfrom').value, 10) || 1, to = parseInt($('#pto').value, 10) || total;
  run.only = from > 1 || to < total ? [from, to] : null;
  run.cut_lines = $('#pcut').checked;
  return { run, total };
}
/** What a run prints besides its labels: header and end labels, and backs. */
export async function extras(run, printerName) {
  const L = run.label, b = L.batch || {};
  const out = [];
  if (b.header || b.tail || b.split) {
    const p = await call('run_plan', { req: run });
    const each = [b.header && 'a header label', b.tail && 'an end label'].filter(Boolean).join(' and ');
    out.push(`${p.batches} ${p.batches === 1 ? 'batch' : 'batches'}${each ? `, each with ${each}: ${plural(p.headers + p.tails, 'label')} more` : ''}.`);
  }
  if (L.two_sided) {
    const p = state.printers.find((x) => x.name === printerName);
    out.push(!p ? 'Both sides: choose two-sided printing in the print dialog.'
      : p.connection === 'remote' ? 'Both sides: printed the way the printer on the other computer can.'
        : p.language === 'driver' ? 'Both sides: the printer driver is asked to turn the page.'
          : 'This printer prints one side: the back of each label comes out as the next label.');
  }
  return out.join(' ');
}
let previewSeq = 0;
async function updatePrintPreview() {
  const seq = ++previewSeq;
  const err = $('#perr');
  try {
    const { run, total } = printJob(true);
    $('#pdata').textContent = again ? `Printed before: ${plural(total, 'label')}, with the same numbers and dates.`
      : state.data ? `${plural(run.records.length, 'record')} from the data source, ${plural(total, 'label')} in all.` : '';
    $('#pto').placeholder = total;
    const direct = !!$('#pprinter').value;
    $('#pcutrow').style.display = !direct && run.label.objects.some((o) => o.kind.cut) ? '' : 'none';
    if (!total) throw new Error('Nothing to print: no records selected, or every quantity is 0');
    if (total > 100000) throw new Error(`${total} labels is more than the 100000 per run limit`);
    const [from, to] = run.only || [1, total];
    if (from > to || to > total) throw new Error(`Choose labels between 1 and ${total}`);
    // The record that label number `n` prints from, and how it renders.
    const one = (n) => {
      let i = n - 1, record = {};
      for (const r of run.records || []) { if (i < r.copies) { record = r.values; break; } i -= r.copies; }
      // With batches a label shows its place in its batch, which only the whole run knows.
      const b = run.label.batch || {};
      if (b.header || b.tail || b.split) return call('run_label', { req: { ...run, only: null, at: run.at || null }, n });
      // outline: false applies the input rules, so problems show before printing.
      return call('render', { req: { label: run.label, inputs: run.inputs, index: (run.index || 0) + n - 1, outline: false, counters: run.counters, record, at: run.at || null } });
    };
    const [first, last, more] = await Promise.all([one(from), one(to), extras(run, $('#pprinter').value)]);
    if (seq !== previewSeq) return;
    $('#pbatch').textContent = more;
    $('#pfirst').innerHTML = first.svg;
    $('#plast').innerHTML = last.svg;
    const errs = [...new Set([...first.errors, ...last.errors])];
    $('#pwarn').textContent = [...new Set([...first.warnings, ...last.warnings])].join('; ');
    err.textContent = errs.join('; ');
    $('#pgo').disabled = errs.length > 0;
  } catch (e) { if (seq === previewSeq) { err.textContent = why(e); $('#pgo').disabled = true; } }
}
export function openPrint(old = null) {
  again = old;
  const label = old ? old.run.label : state.label;
  $('#printdlg h2').textContent = old ? `Reprint: ${label.name}` : 'Print';
  $('#promptfields').innerHTML = old ? '' : promptFields(label);
  $('#pprinter').innerHTML = printerOptions(label.sheet ? '' : remember.get('printer', ''));
  if (label.sheet) $('#pprinter').value = '';
  $('#pqtylabel').textContent = state.data ? 'Copies of each record' : 'Quantity';
  for (const id of ['#pqtyrow', '#pstartrow', '#pstarthint']) $(id).style.display = old ? 'none' : '';
  $('#pskiprow').style.display = label.sheet && !old ? '' : 'none';
  $('#pcut').checked = label.model === 'sms-r1';
  $('#pqty').value = 1;
  $('#pskip').value = $('#pstart').value = 0;
  $('#pfrom').value = $('#pto').value = '';
  $('#pwarn').textContent = $('#pbatch').textContent = '';
  $('#printdlg').returnValue = '';
  $('#printdlg').showModal();
  updatePrintPreview();
}
$('#printdlg').addEventListener('input', updatePrintPreview);
$('#printdlg').addEventListener('close', async () => {
  if ($('#printdlg').returnValue !== 'default') return;
  try {
    if (!again) await weighAll($('#promptfields'));
    const { run } = printJob();
    if (!again) run.version = printedVersion();
    const name = $('#pprinter').value;
    remember.set('printer', name);
    const msg = await send(again ? run : await reserve(run), name, again ? '' : state.path || '', again ? again.id : '');
    await renderCanvas();
    status(msg);
  } catch (e) { status('Print failed: ' + why(e), true); }
});

// ---------- label printers ----------
const BASE = { name: '', language: 'zpl', model: '', connection: 'tcp', host: '', port: 9100, queue: '', dpi: 203, darkness: -1, speed: 0, offset_x_mm: 0, offset_y_mm: 0, media: 'gap', gap_mm: 3, mode: 'tear', threshold: 160, upside_down: false, quarter_turn: false, ribbon: '', driver_settings: '', key: '' };
// [key, name, settings]
const TYPES = [
  ['zpl', 'Zebra, Honeywell (ZSim2), or any printer that understands ZPL', { language: 'zpl', model: '' }],
  ['ezpl', 'Godex (EZPL)', { language: 'ezpl', model: '' }],
  ['tspl', 'TSC and compatibles (TSPL)', { language: 'tspl', model: '' }],
  ['sbpl', 'SATO (SBPL)', { language: 'sbpl', model: '' }],
  ['sms-r1', 'Rebo SMS-R1 (print and cut)', { language: 'driver', model: 'sms-r1', dpi: 300 }],
  ['driver', 'Any other printer installed on this computer', { language: 'driver', model: '' }],
  ['remote', 'A printer shared by LabelForge on another computer', { connection: 'remote', port: 9180, model: '' }],
];
const typeOf = (p) => (p.connection === 'remote' ? 'remote' : p.model || p.language);
const WINDOWS = /Windows/.test(navigator.userAgent);
let cur = null, oldName = '', queues = [], shared = [];
export async function loadPrinters() {
  try { const s = await call('get_settings'); state.printers = s.printers || []; state.scales = (s.scales || []).map((x) => x.name); } catch (e) { state.printers = []; }
}
function prnFields() {
  const p = cur, type = typeOf(p);
  const inp = (label, key, kind = 'text', extra = '') => `<label>${label} <input type="${kind}" data-p2="${key}" value="${esc(p[key] ?? '')}" ${extra}></label>`;
  const sel = (label, key, opts) => `<label>${label} <select data-p2="${key}">${opts.map(([v, t]) => `<option value="${esc(v)}" ${String(p[key]) === String(v) ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
  const list = (label, names) => `<label>${label} <select data-p2="queue"><option value="">Choose…</option>${[...new Set([...names, p.queue].filter(Boolean))].map((q) => `<option ${q === p.queue ? 'selected' : ''}>${esc(q)}</option>`).join('')}</select></label>`;
  const check = (label, key) => `<label class="check">${label} <input type="checkbox" data-p2="${key}" ${p[key] ? 'checked' : ''}></label>`;
  const dpi = sel('Resolution', 'dpi', [[203, '203 dpi (8 dots/mm)'], [300, '300 dpi (12 dots/mm)'], [600, '600 dpi (24 dots/mm)']]);
  let h = inp('Name', 'name', 'text', 'placeholder="e.g. Godex shop floor"');
  h += `<label>Printer type <select id="prntype">${TYPES.map(([k, t]) => `<option value="${k}" ${k === type ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
  let hint;
  if (type === 'remote') {
    h += inp('Address', 'host', 'text', 'placeholder="192.168.1.50"') + inp('Port', 'port', 'number', 'min="1" max="65535"');
    h += inp('Access key', 'key', 'text', `placeholder="${oldName ? 'leave empty to keep the saved key' : 'from Settings > Sharing on the other computer'}" autocomplete="off"`);
    h += `${list('Printer there', shared)}<div class="btnrow"><button type="button" class="small" id="prnfind">List its printers</button></div>`;
    hint = 'On the other computer, turn on Settings > Sharing. Use this only on a network you trust.';
  } else if (p.language === 'driver') {
    h += list(type === 'sms-r1' ? 'SMS-R1 printer' : 'Installed printer', queues);
    if (type === 'driver') h += dpi;
    if (WINDOWS) h += `<div class="btnrow"><button type="button" class="small" id="prnset">Driver settings…</button><span class="hint">${p.driver_settings ? 'Your choices are saved with this printer.' : "Using the driver's own defaults."}</span></div>`;
    h += check('Turn 90°', 'quarter_turn');
    hint = type === 'sms-r1'
      ? "Rebo makes a driver for Windows only. Install it (network or USB), then pick the printer here. To print from a Mac or Linux computer, share it from the Windows one. Ribbon colours and cut lines are sent the way Rebo's manual asks. NOT PROVEN on a real SMS-R1 yet."
      : 'Uses the printer\'s own driver, so any label or office printer works. Paper size follows the label.';
  } else {
    h += sel('Connection', 'connection', [['tcp', 'Network'], ['queue', 'USB (print queue on this computer)']]);
    h += p.connection === 'tcp' ? inp('IP address / name', 'host', 'text', 'placeholder="192.168.1.50"') + inp('Port', 'port', 'number', 'min="1" max="65535"') : list('Queue', queues);
    h += dpi;
    const own = p.language !== 'sbpl'; // SATO: these stay as set on the printer
    if (own) h += inp('Darkness', 'darkness', 'number', `min="-1" max="${{ zpl: 30, tspl: 15, ezpl: 19 }[p.language]}" title="-1 = keep the printer's setting"`);
    if (own) {
      h += inp('Speed in/s', 'speed', 'number', 'min="0" max="14" title="0 = keep the printer\'s setting"');
      h += '<p class="hint">Darkness -1 and speed 0 leave the printer as it is set.</p>';
      h += sel('Print method', 'ribbon', [['', "Keep the printer's setting"], ['transfer', 'With a ribbon'], ['direct', 'Heat-sensitive labels']]);
      h += sel('Media', 'media', [['gap', 'Labels with gaps'], ['mark', 'Black mark'], ['continuous', 'Continuous']]);
      if (p.language !== 'zpl') h += inp('Gap mm', 'gap_mm', 'number', 'step="0.1" min="0"');
      h += sel('After printing', 'mode', [['tear', 'Tear off'], ['peel', 'Peel off'], ['cut', 'Cut every label'], ['cut_end', 'Cut at the end of the job']]);
    } else h += '<p class="hint">Darkness, speed, ribbon or heat-sensitive labels, the label sensor and the cutter stay as they are set on the SATO printer itself. LabelForge sends the size of the label and its picture.</p>';
    h += inp('Shift right mm', 'offset_x_mm', 'number', 'step="0.1"') + inp('Shift down mm', 'offset_y_mm', 'number', 'step="0.1"');
    h += inp('Black below', 'threshold', 'number', 'min="1" max="254" title="Grey level 0-255 that prints black"');
    h += '<p class="hint">For pictures and grey: a higher number prints more of it black (1 to 254).</p>';
    h += check('Upside down', 'upside_down') + check('Turn 90°', 'quarter_turn');
    hint = own ? 'NOT PROVEN on a real printer yet: EZPL, TSPL, cutter and peel modes, RFID. Print a test label first.'
      : 'NOT PROVEN on a real SATO printer yet. Made from SATO\'s programming manual for the CL4NX and CL6NX. Print a test label first. See docs/PRINTERS.md.';
  }
  // What happens when it cannot print.
  const spare = state.printers.filter((x) => x.name !== oldName && x.name !== p.name).map((x) => [x.name, esc(x.name)]);
  if (p.backup && !spare.some(([n]) => n === p.backup)) spare.push([p.backup, `${esc(p.backup)} (not set up)`]);
  h += '<h3>If it cannot print</h3>';
  h += sel('Backup printer', 'backup', [['', 'None'], ...spare]);
  h += '<p class="hint">Prints the job instead when this printer cannot be reached or is not ready. Choose one that takes the same labels.</p>';
  h += check('Jobs wait', 'hold');
  h += '<p class="hint">A job that cannot print waits and prints by itself when the printer works again, in the order it came. Without this it fails. Waiting jobs are in History.</p>';
  if (p.language !== 'driver' && p.language !== 'sbpl' && type !== 'remote' && p.connection === 'tcp') {
    h += check('Ask if ready', 'check_first');
    h += '<p class="hint">Asks the printer before each job. Out of labels or ribbon, an open lid or a pause then counts as cannot print. NOT PROVEN on a real printer yet.</p>';
  }
  $('#prnfields').innerHTML = `${h}<p class="hint">${hint}</p>`;
  $('#prnstatus').disabled = (p.language === 'driver' || p.language === 'sbpl') && type !== 'remote';
  if ($('#prnfind')) $('#prnfind').onclick = act(async () => {
    shared = (await call('remote_printers', { printer: withOldKey() })).map((x) => x.name);
    if (!p.queue && shared.length === 1) p.queue = shared[0];
    prnFields();
    return shared.length ? `Found ${plural(shared.length, 'printer')}.` : 'Connected, but it has no printers to share.';
  });
  if ($('#prnset')) $('#prnset').onclick = act(async () => {
    const r = await call('driver_settings', { printer: p });
    if (!r) return '';
    p.driver_settings = r;
    prnFields();
    return 'Press Save to keep these driver settings.';
  });
}
// The saved key is stored under the saved name.
const withOldKey = () => (cur.key || !oldName ? cur : { ...cur, name: oldName });
const prnMsg = (t, ok) => { $('#prnerr').textContent = t; $('#prnerr').className = ok ? 'ok' : 'err'; };
const act = (fn) => async () => {
  prnMsg('Working…', true);
  try { prnMsg(await fn(), true); } catch (e) { prnMsg(why(e)); }
};
export function openPrinters(name = '') {
  $('#prnpick').innerHTML = `<option value="">New printer…</option>` + state.printers.map((p) => `<option ${p.name === name ? 'selected' : ''}>${esc(p.name)}</option>`).join('');
  const p = state.printers.find((x) => x.name === name);
  cur = { ...BASE, ...(p || {}) };
  oldName = p ? p.name : '';
  prnMsg('', true);
  prnFields();
  if (!$('#prndlg').open) $('#prndlg').showModal();
  call('list_queues').then((q) => { queues = q; if (cur.connection === 'queue') prnFields(); }).catch(() => {});
}
$('#prnpick').onchange = (e) => openPrinters(e.target.value);
$('#prnfields').addEventListener('change', (e) => {
  if (e.target.id === 'prntype') {
    const t = TYPES.find((x) => x[0] === e.target.value);
    const was = cur.connection;
    Object.assign(cur, t[2]);
    if (t[0] !== 'remote') {
      cur.connection = t[2].language === 'driver' ? 'queue' : was === 'remote' ? 'tcp' : was;
      if (was === 'remote') cur.port = 9100;
    }
    if (was === 'remote' || t[0] === 'remote') cur.queue = '';
    prnFields();
    return;
  }
  const k = e.target.dataset.p2;
  if (!k) return;
  let v = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
  if (e.target.type === 'number' || k === 'dpi') v = parseFloat(v) || 0;
  // Driver settings belong to one installed printer.
  if (k === 'queue' && v !== cur.queue) cur.driver_settings = '';
  cur[k] = v;
  if (k === 'connection' || k === 'queue') prnFields();
});
$('#prnsave').onclick = act(async () => {
  await call('save_printer', { printer: cur, old_name: oldName });
  await loadPrinters();
  openPrinters(cur.name.trim());
  return 'Saved.';
});
$('#prntest').onclick = act(() => call('test_printer', { printer: withOldKey() }));
$('#prnstatus').onclick = act(async () => {
  const s = await call('printer_status', { printer: withOldKey() });
  if (!s.ok) throw new Error(s.text);
  return s.text;
});
$('#prndel').onclick = async () => {
  if (!oldName || !(await ask(`Delete the printer '${oldName}'?`))) return;
  try { await call('delete_printer', { name: oldName }); await loadPrinters(); openPrinters(''); } catch (e) { prnMsg(why(e)); }
};

// ---------- print history ----------
let history = [];
// Values that change within the run say the most, so they come first.
// The batch values say nothing when the run was one batch.
const keyValues = (h, v) => Object.entries(v || {}).filter(([k]) => !/^batch_(no|of|labels|pos)$/.test(k) || (h.first?.batch_of ?? '1') !== '1').sort(([a], [b]) => (h.first?.[a] === h.last?.[a]) - (h.first?.[b] === h.last?.[b])).slice(0, 4).map(([k, x]) => `${k}=${x}`).join(', ');
function renderHistory() {
  const q = $('#histfind').value.trim().toLowerCase();
  const rows = history.map((h, i) => [h, i]).filter(([h]) => !q || JSON.stringify([h.time, h.label, h.file, h.printer, h.by, h.first, h.last, h.note]).toLowerCase().includes(q));
  $('#histlist').innerHTML = rows.length
    ? `<table><thead><tr><th>Time</th><th>Label</th><th>Printer</th><th>By</th><th>Labels</th><th>First</th><th>Last</th><th></th></tr></thead><tbody>${rows.map(([h, i]) => `<tr><td>${esc(h.time)}</td><td title="${esc(h.file)}">${esc(h.label)}${h.version ? ` v${esc(h.version)}` : ''}${h.reprint ? ' (reprint)' : ''}</td><td title="${esc(h.note || '')}">${esc(h.printer)}${h.note ? ' <span class="note">*</span>' : ''}</td><td>${esc(h.by || '')}</td><td>${h.count}</td><td title="${esc(keyValues(h, h.first))}">${esc(keyValues(h, h.first))}</td><td title="${esc(keyValues(h, h.last))}">${esc(keyValues(h, h.last))}</td><td>${h.job ? `<button type="button" class="small" data-again="${i}">Reprint…</button>` : ''}</td></tr>`).join('')}</tbody></table>`
    : `<p class="hint" style="padding:6px">${history.length ? 'Nothing found.' : 'Nothing printed yet.'}</p>`;
}
export async function openHistory() {
  try { history = await call('print_history'); } catch (e) { history = []; status(why(e), true); }
  $('#histfind').value = '';
  $('#histerr').textContent = '';
  renderHistory();
  await refreshQueue();
  $('#histdlg').showModal();
}
// A waiting job was printed from the queue.
document.addEventListener('lf-queue', async () => {
  if (!$('#histdlg').open) return;
  try { history = await call('print_history'); renderHistory(); } catch (e) { /* the list stays */ }
});
$('#histfind').addEventListener('input', renderHistory);
$('#histlist').addEventListener('click', async (e) => {
  const i = e.target.dataset.again;
  if (i === undefined) return;
  try {
    const run = await call('load_job', { id: history[i].job });
    $('#histdlg').close();
    openPrint({ run, id: history[i].job });
    if (state.printers.some((p) => p.name === history[i].printer)) $('#pprinter').value = history[i].printer;
    updatePrintPreview();
  } catch (err) { $('#histerr').textContent = why(err); }
});
$('#histcsv').onclick = () => {
  // A leading = + - @ would run as a formula in a spreadsheet.
  const q = (s) => `"${String(s ?? '').replace(/^(?=[=+@]|-\D)/, "'").replace(/"/g, '""')}"`;
  const vars = [...new Set(history.flatMap((h) => Object.keys(h.first || {})))];
  const csv = [['time', 'label', 'file', 'printer', 'count', 'reprint', ...vars.map((v) => 'first ' + v), ...vars.map((v) => 'last ' + v)].map(q).join(',')]
    .concat(history.map((h) => [h.time, h.label, h.file, h.printer, h.count, h.reprint ? 'yes' : '', ...vars.map((v) => h.first?.[v]), ...vars.map((v) => h.last?.[v])].map(q).join(','))).join('\r\n');
  exportText('print-history.csv', 'csv', csv, 'text/csv');
};
