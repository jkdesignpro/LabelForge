// LabelForge data sources: files, databases, Odoo, and saved connections.
// Free software under the GNU AGPL v3 or later.

import { $, TAURI, ask, call, esc, state, status, why } from './core.js';
import { mutate, renderVars } from './app.js';
import { renderCanvas } from './canvas.js';

// ---------- data sources ----------
// state.data: { columns, rows, total, cur, off: Set of excluded row numbers }
const DB_KINDS = ['postgres', 'mysql', 'sqlserver', 'odbc'];
const FILE_KINDS = ['csv', 'excel', 'sqlite'];
const ODOO_MODELS = ['product.product', 'product.template', 'stock.lot', 'stock.location', 'mrp.production', 'stock.picking', 'res.partner'];
const DEFAULT_PORTS = { postgres: 5432, mysql: 3306, sqlserver: 1433 };
const ds = () => state.label.data_source;
const blankSource = (kind) => ({ kind, path: '', sheet: '', delimiter: '', connection: '', table: '', query: '', model: kind === 'odoo' ? 'product.product' : '', fields: [], domain: '', filter: '', quantity_column: '', limit: 0 });

export function currentRecord() {
  const d = state.data;
  if (!d || !d.rows.length) return {};
  const row = d.rows[Math.min(d.cur, d.rows.length - 1)];
  return Object.fromEntries(d.columns.map((c, i) => [c, row[i] ?? '']));
}
/** Labels to print for one row (`data` defaults to the designer's). */
export function recordCopies(row, mult, data = state.data, src = ds()) {
  const qc = src?.quantity_column;
  if (!qc) return mult;
  const i = data.columns.indexOf(qc);
  if (i < 0) throw new Error(`Quantity column '${qc}' not found`);
  const v = String(row[i] ?? '').trim();
  if (!v) return 0;
  const n = Number(v.replace(',', '.'));
  if (!isFinite(n) || n < 0 || n > 100000) throw new Error(`Quantity '${v}' is not a valid number`);
  return Math.round(n) * mult;
}
// Records to print, each with its number of labels.
export function runRecords(mult) {
  const d = state.data;
  return d.rows.map((row, i) => ({ i, row })).filter((r) => !d.off.has(r.i))
    .map((r) => ({ values: Object.fromEntries(d.columns.map((c, j) => [c, r.row[j] ?? ''])), copies: recordCopies(r.row, mult) }))
    .filter((r) => r.copies > 0);
}

export function renderDataPanel() {
  const p = $('#datapanel');
  const src = ds();
  if (!src || !src.kind) { p.innerHTML = 'No data source. Labels print from prompts and counters.'; return; }
  const name = src.kind === 'list' ? 'Typed list' : FILE_KINDS.includes(src.kind) ? (src.path.split(/[\\/]/).pop() || 'no file') : `${src.connection || 'no connection'}${src.kind === 'odoo' ? ' · ' + src.model : ''}`;
  const d = state.data;
  if (!d) { p.innerHTML = `${esc(name)}<br>Not loaded. <button class="small" id="dpload">Load</button>`; $('#dpload').onclick = () => loadData(); return; }
  const on = d.rows.length - d.off.size;
  p.innerHTML = `${esc(name)}: <b>${on}</b> of ${d.rows.length} records${d.total !== d.rows.length ? ` (${d.total} before filter)` : ''}
    <div class="nav"><button class="small" id="dpprev">◀</button><span>Preview record ${d.rows.length ? d.cur + 1 : 0}</span><button class="small" id="dpnext">▶</button><button class="small" id="dpload" title="Read the data again">↻</button></div>`;
  $('#dpprev').onclick = () => { d.cur = Math.max(0, d.cur - 1); renderDataPanel(); renderCanvas(); };
  $('#dpnext').onclick = () => { d.cur = Math.min(d.rows.length - 1, d.cur + 1); renderDataPanel(); renderCanvas(); };
  $('#dpload').onclick = () => loadData();
}

export async function loadData(quiet = false) {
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
    $('#dataerr').textContent = why(e);
    if (!quiet) status(why(e), true);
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
  if (src.kind === 'list') {
    h += `<label>List <textarea data-d="query" rows="8" placeholder="part,qty&#10;10098101,3&#10;10098102,1">${esc(src.query)}</textarea></label><p class="hint">The first line has the column names. You can paste cells from a spreadsheet. The list is saved in the label.</p>`;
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
    const p = await call('pick_file', { kind: src.kind });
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
  } catch (e) { $('#dataerr').textContent = why(e); }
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
export async function loadConnections() {
  try { state.connections = (await call('get_settings')).connections || []; } catch (e) { state.connections = []; }
}
function connFields(c) {
  const inp = (label, key, type = 'text', extra = '') => `<label>${label} <input type="${type}" data-c="${key}" value="${esc(c[key] ?? '')}" ${extra}></label>`;
  let h = '';
  if (c.kind === 'odoo') {
    h += inp('Odoo URL', 'url', 'text', 'placeholder="https://mycompany.odoo.com"') + inp('Database', 'database', 'text', 'placeholder="needed for Odoo before 19 or several databases"');
    h += inp('Login', 'user', 'text', 'placeholder="your Odoo login (e-mail)"');
    h += inp('API key', 'secret', 'password', 'placeholder="' + (c.name ? 'leave empty to keep the saved key' : 'Odoo: My Preferences > Security > Create API Key') + '"');
    $('#connhint').textContent = 'Data for labels is only read. It uses the JSON-2 API (Odoo 19 and later) and falls back to JSON-RPC for older versions.';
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
export function openConnections(name, kind) {
  const pick = $('#connpick');
  pick.innerHTML = `<option value="">New connection…</option>` + state.connections.map((c) => `<option ${c.name === name ? 'selected' : ''}>${esc(c.name)}</option>`).join('');
  editConnection(state.connections.find((c) => c.name === name) || { name: '', kind: kind && kind !== 'sqlite' ? kind : 'postgres', host: '', port: DEFAULT_PORTS[kind] || 0, database: '', user: '', odbc: '', url: '', tls: false });
  if (!$('#conndlg').open) $('#conndlg').showModal();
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
  try { out.textContent = await call('test_connection', connArgs()); out.className = 'ok'; } catch (e) { out.textContent = why(e); out.className = 'err'; }
};
$('#connsave').onclick = async () => {
  try {
    await call('save_connection', connArgs());
    await loadConnections();
    $('#connerr').className = 'ok'; $('#connerr').textContent = 'Saved.';
    if (ds() && ds().kind === connEditing.kind) setSource('connection', connEditing.name);
    openConnections(connEditing.name, connEditing.kind);
  } catch (e) { $('#connerr').className = 'err'; $('#connerr').textContent = why(e); }
};
$('#conndel').onclick = async () => {
  if (!connEditing.name) return;
  if (!(await ask(`Delete the connection '${connEditing.name}'?`))) return;
  try { await call('delete_connection', { name: connEditing.name }); await loadConnections(); openConnections('', connEditing.kind); } catch (e) { $('#connerr').textContent = why(e); }
};
$('#conndlg').addEventListener('close', () => renderDataForm());
