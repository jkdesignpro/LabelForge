// Prints from a real Odoo through LabelForge to a pretend printer.
//
//   ODOO_URL=http://127.0.0.1:8069 ODOO_DB=shop ODOO_KEY=... node tools/odoo-test.cjs
//
// Needs an Odoo with the modules in odoo/ installed (use a test database: it
// makes products and transfers) and `cargo build -p labelforge-dev`.
const assert = require('assert');
const fs = require('fs');
const net = require('net');
const os = require('os');
const path = require('path');
const { spawn } = require('child_process');

const { ODOO_URL: url, ODOO_DB: db, ODOO_KEY: key } = process.env;
const repo = path.join(__dirname, '..');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'lf-odoo-'));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, f, ms = 20000) => {
  for (const end = Date.now() + ms; Date.now() < end; await wait(200)) { const v = await f(); if (v) return v; }
  throw new Error('Waited too long for ' + what);
};

async function odoo(model, method, args) {
  const r = await fetch(`${url}/json/2/${model}/${method}`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `bearer ${key}`, 'X-Odoo-Database': db }, body: JSON.stringify(args) });
  const v = await r.json();
  if (!r.ok) throw new Error(`${model}.${method}: ${v.message}`);
  return v;
}

(async () => {
  // A printer that keeps what it gets.
  const got = [];
  const sink = net.createServer((s) => { let t = ''; s.setEncoding('latin1'); s.on('data', (d) => { t += d; }); s.on('end', () => { got.push(t); s.end(); }); s.on('error', () => {}); });
  await new Promise((r) => sink.listen(0, '127.0.0.1', r));
  const labels = path.join(tmp, 'labels');
  fs.mkdirSync(path.join(labels, 'Shop'), { recursive: true });
  const label = JSON.parse(fs.readFileSync(path.join(repo, 'examples/part-tag.lfl'), 'utf8'));
  // A counter nobody else uses, so that the numbers are known.
  const name = 'e2e-' + Date.now();
  label.variables.push({ name: 'unit', source: 'global', counter: name, pattern: `${name}-{SEQ:000}` });
  fs.writeFileSync(path.join(labels, 'Shop', name + '.lfl'), JSON.stringify(label));

  const port = 8790;
  const start = () => {
    const p = spawn(path.join(repo, 'target/debug/labelforge-dev'), { env: { ...process.env, LABELFORGE_DEV_DIR: tmp, LABELFORGE_DEV_ADDR: `127.0.0.1:${port}` }, stdio: 'ignore' });
    return p;
  };
  const api = async (cmd, args = {}) => { const r = await fetch(`http://127.0.0.1:${port}/api/${cmd}`, { method: 'POST', body: JSON.stringify(args) }); const v = await r.json(); if (!r.ok) throw new Error(JSON.stringify(v)); return v; };
  const up = () => until('LabelForge', () => api('version').catch(() => null));
  const connect = async () => api('save_connection', { connection: { name: 'Odoo', kind: 'odoo', url, database: db }, secret: key });
  let lf = start();
  try {
    await up();
    await api('save_printer', { printer: { name: 'Godex', host: '127.0.0.1', port: sink.address().port, dpi: 600, model: 'RT863i' }, old_name: '' });
    await connect();
    await api('save_settings', { settings: { labels_dir: labels, odoo_jobs: true, odoo_connection: 'Odoo', station: 'e2e-pc' } });
    await until('the connection', async () => { const s = await api('share_status'); if (s.odoo?.error) throw new Error(s.odoo.error); return s.odoo?.connected; });
    const [lab] = await until('the label in Odoo', async () => { const l = await odoo('labelforge.label', 'search_read', { domain: [['name', '=', 'Shop/' + name]], fields: ['output_names'] }); return l.length && l; });
    assert(lab.output_names.includes('unit'));
    const [printer] = await odoo('labelforge.printer', 'search_read', { domain: [['station', '=', 'e2e-pc'], ['online', '=', true]].slice(0, 1), fields: ['name'], order: 'id desc', limit: 1 });
    assert.equal(printer.name, 'Godex');
    console.log('ok    LabelForge tells Odoo its labels and printers');

    // Serial numbers made by LabelForge become serial numbers in Odoo.
    await odoo('labelforge.label', 'write', { ids: [lab.id], vals: { printer_id: printer.id, copies: 'qty', auto: 'incoming', save_to: 'lot', save_value: 'unit' } });
    const [product] = await odoo('product.product', 'create', { vals_list: [{ name: 'Test pin', default_code: name, is_storable: true, tracking: 'lot' }] });
    await odoo('labelforge.label', 'write', { ids: [lab.id], vals: { product_domain: `[('id', '=', ${product})]` } });
    const [type] = await odoo('stock.picking.type', 'search_read', { domain: [['code', '=', 'incoming']], fields: ['default_location_src_id', 'default_location_dest_id'], limit: 1 });
    const from = type.default_location_src_id[0], to = type.default_location_dest_id[0];
    const receive = async (qty) => {
      const [picking] = await odoo('stock.picking', 'create', { vals_list: [{ picking_type_id: type.id, location_id: from, location_dest_id: to, move_ids: [[0, 0, { product_id: product, product_uom_qty: qty, location_id: from, location_dest_id: to }]] }] });
      await odoo('stock.picking', 'action_confirm', { ids: [picking] });
      const [move] = await odoo('stock.move', 'search', { domain: [['picking_id', '=', picking]] });
      await odoo('stock.move', 'write', { ids: [move], vals: { move_line_ids: [[5], [0, 0, { product_id: product, quantity: qty, lot_name: 'LOT' + picking, location_id: from, location_dest_id: to }]], picked: true } });
      await odoo('stock.picking', 'button_validate', { ids: [picking] });
      return picking;
    };
    const jobs = (state) => odoo('labelforge.job', 'search_read', { domain: [['label_id', '=', lab.id], ['state', '=', state]], fields: ['total', 'first', 'last', 'message', 'state'], order: 'id' });
    await receive(3);
    const [job] = await until('the print job', async () => { const j = await jobs('done'); return j.length && j; });
    assert.deepEqual([job.total, job.first, job.last, job.message], [3, name + '-001', name + '-003', false]);
    assert.equal(got.length, 1);
    assert.equal(got[0].split('^XA').length - 1, 3);
    const lots = await odoo('stock.lot', 'search_read', { domain: [['product_id', '=', product]], fields: ['name'], order: 'name' });
    assert.equal(lots.filter((l) => l.name.startsWith(name + '-')).length, 3);
    console.log('ok    a validated receipt prints 3 labels, and their serial numbers are in Odoo');

    // The printer does not answer: Odoo says so, and nothing repeats.
    const at = sink.address().port;
    await new Promise((r) => sink.close(r));
    await receive(1);
    const [bad] = await until('the failed job', async () => { const j = await jobs('failed'); return j.length && j; }, 40000);
    assert(bad.message, 'a reason');
    await new Promise((r) => sink.listen(at, '127.0.0.1', r));
    await wait(4000);
    assert.equal(got.length, 1);
    await odoo('labelforge.job', 'action_again', { ids: [bad.id] });
    await until('the second try', async () => (await jobs('done')).length === 2);
    assert.equal(got.length, 2);
    console.log('ok    a printer that is off gives a failed job with the reason, and prints after "Print again"');

    // LabelForge stops while it prints: never twice without being asked.
    lf.kill('SIGKILL');
    await receive(1);
    await receive(1);
    const [first, second] = await until('two waiting jobs', async () => { const j = await jobs('queued'); return j.length === 2 && j; });
    const { station_key } = JSON.parse(fs.readFileSync(path.join(tmp, 'config/settings.json'), 'utf8'));
    await odoo('labelforge.job', 'take', { key: station_key }); // handed out, then the computer stopped
    fs.writeFileSync(path.join(tmp, 'data/odoo-jobs.json'), JSON.stringify({ server: `${url} ${db}`, jobs: { [first.id]: null } }));
    lf = start();
    await up();
    await connect(); // the test server forgets passwords
    const state = async (id) => (await odoo('labelforge.job', 'read', { ids: [id], fields: ['state', 'message'] }))[0];
    await until('the job that had not started', async () => (await state(second.id)).state === 'done');
    const stopped = await state(first.id);
    assert.equal(stopped.state, 'failed');
    assert.match(stopped.message, /stopped while/);
    assert.equal(got.length, 3);
    console.log('ok    after a crash the job in progress is reported, and the next one prints once');

    // Without the app: rules in LabelForge that watch Odoo.
    await odoo('labelforge.label', 'write', { ids: [lab.id], vals: { auto: 'no' } });
    const text = fs.readFileSync(path.join(repo, 'ui/rules.js'), 'utf8');
    const moments = eval(text.slice(text.indexOf('[', text.indexOf('const MOMENTS')), text.indexOf('];', text.indexOf('const MOMENTS')) + 1));
    for (const [what, model, domain, copies] of moments) {
      const r = await api('odoo_rule_check', { connection: 'Odoo', rule: { name: what, model, domain, copies, label: 'Shop/' + name } });
      assert(r.count >= 0, what);
    }
    const mine = (d) => JSON.stringify([...JSON.parse(d), ['product_id', '=', product]]);
    const rules = [
      { name: 'Lines', on: true, model: 'stock.move.line', domain: mine(moments[1][2]), label: 'Shop/' + name, printer: 'Godex', copies: 'quantity', fill: 'part = product_id.default_code\nmaterial = lot_id.name' },
      { name: 'Receipts', on: true, model: 'stock.picking', domain: mine(moments[0][2]), label: 'Shop/' + name, printer: 'Godex', fill: 'part = name\nmaterial = partner_id.name', note: true, set_field: 'note', set_value: 'Label printed' },
    ];
    await api('save_settings', { settings: { labels_dir: labels, odoo_connection: 'Odoo', station: 'e2e-pc', odoo_rules: rules } });
    await until('the rules', async () => { const s = await api('share_status'); if (s.rules?.error) throw new Error(s.rules.error); return s.rules?.connected; });
    const before = got.length;
    const picking = await receive(2);
    await until('both rules to print', () => got.length === before + 2, 40000).catch(async (e) => { throw new Error(e.message + '\n' + JSON.stringify(await api('share_status'), null, 1)); });
    const runs = (await api('print_history')).slice(0, 2).map((h) => [h.count, h.first.part, h.first.material]).sort();
    const [pick] = await odoo('stock.picking', 'read', { ids: [picking], fields: ['name', 'note'] });
    assert.deepEqual(runs, [[1, pick.name, ''], [2, name, 'LOT' + picking]]);
    await until('the note in Odoo', async () => (await odoo('mail.message', 'search_count', { domain: [['model', '=', 'stock.picking'], ['res_id', '=', picking], ['body', 'ilike', 'LabelForge printed 1 label']] })) === 1);
    await until('the field in Odoo', async () => /Label printed/.test((await odoo('stock.picking', 'read', { ids: [picking], fields: ['note'] }))[0].note));
    // Odoo changed the receipt when it took the note: that must not print it again.
    await wait(12000);
    assert.equal(got.length, before + 2);
    const log = (await api('share_status')).log.map((l) => l.text).join('\n');
    assert.match(log, /that were already there are not printed/);
    console.log('ok    rules without the app: every Odoo moment is valid, a receipt prints once per rule, Odoo gets the note');
  } finally {
    lf.kill('SIGKILL');
    sink.close();
  }
  fs.rmSync(tmp, { recursive: true, force: true });
  console.log('All passed');
  process.exit(0);
})().catch((e) => { console.log('FAIL  ' + e.stack); process.exit(1); });
