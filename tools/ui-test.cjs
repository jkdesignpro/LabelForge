// Drives the user interface in a real browser against the dev server and
// checks the results. Needs Playwright with Chromium.
//
//   cargo build -p labelforge-dev && node tools/ui-test.cjs [screenshot folder]
//
// Free software under the GNU AGPL v3 or later.

const { chromium } = require('playwright');
const { spawn } = require('child_process');
const assert = require('assert');
const fs = require('fs');
const net = require('net');
const os = require('os');
const path = require('path');

const repo = path.join(__dirname, '..');
const shots = process.argv[2];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'lf-ui-'));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  const port = 8790 + Math.floor(Math.random() * 100);
  const server = spawn(path.join(repo, 'target/debug/labelforge-dev'), [], { env: { ...process.env, LABELFORGE_DEV_DIR: path.join(tmp, 'app'), LABELFORGE_DEV_ADDR: `127.0.0.1:${port}` }, stdio: 'ignore' });
  // A pretend network printer that keeps what it is sent.
  let printed = '';
  const printer = net.createServer((s) => s.on('data', (d) => { printed += d.toString('latin1'); })).listen(0, '127.0.0.1');
  await wait(800);
  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 1360, height: 860 }, acceptDownloads: true, permissions: ['clipboard-read', 'clipboard-write'] });
  const p = await context.newPage();
  p.setDefaultTimeout(8000);
  const problems = [];
  p.on('pageerror', (e) => problems.push(e.stack));
  p.on('console', (m) => { if (m.type() === 'error') problems.push(m.text()); });
  p.on('dialog', (d) => d.accept());
  let failed = 0;
  // A command that is refused on purpose shows in the console too.
  const refused = () => { for (let i = problems.length; i--;) if (/status of 400/.test(problems[i])) problems.splice(i, 1); };
  // Only the tests with this in their name: LF_ONLY=makers node tools/ui-test.cjs
  // (several with | between them: LF_ONLY='printers: set|sides and').
  const only = process.env.LF_ONLY?.split('|');
  const test = async (name, fn) => {
    if (only && !only.some((o) => name.includes(o))) return;
    try {
      await fn();
      assert.deepStrictEqual(problems, []);
      console.log('ok    ' + name);
    } catch (e) {
      failed++;
      console.log(`FAIL  ${name}\n      ${String(e.stack).split('\n').slice(0, 6).join('\n      ')}`);
      await p.screenshot({ path: path.join(tmp, `fail-${failed}.png`) });
      console.log(`      screenshot: ${path.join(tmp, `fail-${failed}.png`)}`);
      await p.evaluate(() => document.querySelectorAll('dialog[open]').forEach((d) => d.close()));
    }
    problems.length = 0;
  };
  const shot = async (n) => { if (shots) { await wait(250); await p.screenshot({ path: path.join(shots, n + '.png') }); } };
  // The state of the running page (same module instance).
  const st = (f, arg) => p.evaluate(async ([f, arg]) => { const { state } = await import('/core.js'); return new Function('s', 'a', `return ${f}`)(state, arg); }, [f, arg]);
  const settle = () => wait(200);
  const api = async (cmd, args = {}) => (await fetch(`http://127.0.0.1:${port}/api/${cmd}`, { method: 'POST', body: JSON.stringify(args) })).json();
  const template = async (name) => { await p.click('[data-act=new]'); await p.click(`#tplgrid button:has-text("${name}")`); await p.waitForSelector('#startdlg', { state: 'hidden' }); await settle(); };
  const drag = async (from, by, opt = {}) => {
    await p.mouse.move(from.x, from.y);
    if (opt.key) await p.keyboard.down(opt.key);
    await p.mouse.down();
    await p.mouse.move(from.x + by.x / 2, from.y + by.y / 2);
    await p.mouse.move(from.x + by.x, from.y + by.y, { steps: 4 });
    await p.mouse.up();
    if (opt.key) await p.keyboard.up(opt.key);
    await settle();
  };
  const middle = async (sel) => { const b = await p.locator(sel).boundingBox(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; };
  const blank = () => template('Blank label');
  const pxPerMm = async () => (await p.locator('#paper').boundingBox()).width / (await st('s.label.width_mm'));

  await p.goto(`http://127.0.0.1:${port}/`);
  await settle();

  await test('templates open and none has a problem', async () => {
    await p.click('[data-act=new]');
    await p.waitForSelector('#tplgrid button');
    const names = await p.$$eval('#tplgrid button b', (l) => l.map((x) => x.textContent));
    assert(names.length >= 15, `${names.length} templates`);
    await p.waitForFunction((n) => document.querySelectorAll('#tplgrid .thumb svg').length === n, names.length, { timeout: 30000 });
    await shot('templates');
    await p.click('#startdlg menu button[value=cancel]');
    const bad = [];
    for (const n of names) {
      await template(n);
      const r = await st('[...s.errors, ...s.warnings.filter((w) => !/quarter turn/.test(w))]');
      if (r.length) bad.push([n, r]);
    }
    assert.deepStrictEqual(bad, []);
  });

  await test('every shape and symbol button adds an object', async () => {
    await blank();
    for (const t of ['text', 'barcode', 'qr', 'datamatrix', 'rect', 'ellipse', 'line', 'cut']) await p.click(`[data-add=${t}]`);
    await p.selectOption('#addshape', 'star');
    await settle();
    assert.deepStrictEqual(await st('s.label.objects.map((o) => o.kind.type)'), ['text', 'barcode', 'barcode', 'barcode', 'rect', 'ellipse', 'line', 'rect', 'path']);
    assert.deepStrictEqual(await st('s.errors'), []);
  });

  await test('move snaps to the grid and to other objects, undo restores', async () => {
    await blank();
    await p.click('[data-add=rect]'); // 30 x 15 at 5,5
    const k = await pxPerMm();
    await p.uncheck('#guides');
    await drag(await middle('.hit.on'), { x: 10.2 * k, y: 7.3 * k });
    assert.deepStrictEqual(await st('[s.label.objects[0].x_mm, s.label.objects[0].y_mm]'), [15, 12.5]);
    await p.check('#guides');
    // Within reach of the label's middle: 50 - 15 = 35.
    await drag(await middle('.hit.on'), { x: 20.3 * k, y: 0 });
    assert.equal(await st('s.label.objects[0].x_mm'), 35);
    await p.keyboard.press('Control+z');
    await p.keyboard.press('Control+z');
    assert.deepStrictEqual(await st('[s.label.objects[0].x_mm, s.label.objects[0].y_mm]'), [5, 5]);
    await p.keyboard.press('Control+y');
    assert.equal(await st('s.label.objects[0].x_mm'), 15);
  });

  await test('handles resize from every side and turn', async () => {
    await blank();
    await p.click('[data-add=rect]');
    const k = await pxPerMm();
    await p.uncheck('#guides');
    await drag(await middle('.grip.nw'), { x: -2 * k, y: -3 * k });
    assert.deepStrictEqual(await st('(({x_mm, y_mm, w_mm, h_mm}) => [x_mm, y_mm, w_mm, h_mm])(s.label.objects[0])'), [3, 2, 32, 18]);
    await drag(await middle('.grip.e'), { x: 5 * k, y: 4 * k });
    assert.deepStrictEqual(await st('(({x_mm, y_mm, w_mm, h_mm}) => [x_mm, y_mm, w_mm, h_mm])(s.label.objects[0])'), [3, 2, 37, 18]);
    const c = await middle('.hit.on'), s = await middle('.spin');
    await drag(s, { x: c.x + 60 - s.x, y: c.y - s.y });
    assert.equal(await st('s.label.objects[0].rotation'), 90);
    // Resizing a turned object keeps the other side in place.
    await drag(await middle('.grip.e'), { x: 0, y: 3 * k });
    const o = await st('s.label.objects[0]');
    assert.equal(o.w_mm, 40);
    assert(Math.abs(o.y_mm + o.h_mm / 2 - o.w_mm / 2 - (11 - 18.5)) < 0.02, JSON.stringify(o));
    await p.check('#guides');
  });

  await test('double-click edits text in place', async () => {
    await blank();
    await p.click('[data-add=text]');
    await settle();
    const c = await middle('.hit.on');
    await p.mouse.dblclick(c.x, c.y);
    await p.keyboard.type('Hello 42');
    await p.keyboard.press('Control+Enter');
    await settle();
    assert.equal(await st('s.label.objects[0].kind.text'), 'Hello 42');
    assert.equal(await p.inputValue('#props [data-k="kind.text"]'), 'Hello 42');
    await p.locator('.hit').dblclick();
    await p.keyboard.type('no');
    await p.keyboard.press('Escape');
    assert.equal(await st('s.label.objects[0].kind.text'), 'Hello 42');
  });

  await test('copy and paste between labels brings the variables along', async () => {
    await template('Asset tag');
    await p.keyboard.press('Control+a');
    await p.keyboard.press('Control+c');
    await blank();
    await p.locator('#stage').click({ position: { x: 5, y: 5 } });
    await p.keyboard.press('Control+v');
    await wait(300);
    assert.equal(await st('s.label.objects.length'), 4);
    assert.deepStrictEqual(await st('s.label.variables.map((v) => v.name).sort()'), ['asset', 'owner']);
    await p.keyboard.press('Control+v');
    await wait(300);
    assert.equal(await st('new Set(s.label.objects.map((o) => o.id)).size'), 8);
    // Plain text from another program becomes a text object.
    await p.evaluate(() => navigator.clipboard.writeText('From Excel'));
    await p.keyboard.press('Control+v');
    await wait(300);
    assert.equal(await st('s.label.objects.at(-1).kind.text'), 'From Excel');
    await p.keyboard.press('Control+x');
    await settle();
    assert.equal(await st('s.label.objects.length'), 8);
  });

  await test('layers hide, lock and reorder', async () => {
    await blank();
    await p.click('[data-add=rect]');
    await p.click('#addlayer');
    await p.click('[data-add=text]');
    await settle();
    assert.equal(await st('s.label.objects[0].layer'), 'Layer 1');
    await p.click('#layers [data-y=locked]');
    await p.click('#objlist li:last-child');
    assert.equal(await p.locator('.grip').count(), 0);
    await p.keyboard.press('Delete');
    assert.equal(await st('s.label.objects.length'), 2);
    await p.click('#layers [data-y=visible]');
    await settle();
    assert.equal(await p.locator('.hit').count(), 1);
    await p.click('#layers [data-y=visible]');
    await p.fill('#layers [data-y=name]', 'Frame');
    await p.press('#layers [data-y=name]', 'Tab');
    assert.equal(await st('s.label.objects[0].layer'), 'Frame');
    await p.dragAndDrop('#objlist li:last-child span', '#objlist li:first-child', { targetPosition: { x: 20, y: 2 } });
    await settle();
    assert.deepStrictEqual(await st('s.label.objects.map((o) => o.kind.type)'), ['text', 'rect']);
  });

  await test('symbols: search, icon library, colour, own folder', async () => {
    fs.mkdirSync(path.join(tmp, 'logos/Customers'), { recursive: true });
    fs.writeFileSync(path.join(tmp, 'logos/Customers/Acme.svg'), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 5"><style>.a{fill:#123456}</style><rect class="a" width="10" height="5"/><circle cx="5" cy="2" r="1" style="fill:#fff"/></svg>');
    await blank();
    await p.click('[data-act=settings]');
    await p.fill('[data-s=symbol_dirs]', path.join(tmp, 'logos'));
    await p.click('#setsave');
    await p.waitForSelector('#seterr.ok');
    await shot('settings');
    await p.click('#setdlg menu button[value=cancel]');
    await p.click('[data-add=symbol]');
    await wait(400);
    await shot('symbols');
    await p.fill('#symfind', 'forklift');
    await p.waitForSelector('#symgrid button:has-text("forklift")');
    await p.selectOption('#symcolour', '#c8102e');
    await p.click('#symgrid button:has-text("forklift")');
    await settle();
    assert.match(Buffer.from((await st('s.label.objects[0].kind.data_uri')).split(',')[1], 'base64').toString(), /fill="#c8102e"/);
    await p.click('[data-add=symbol]');
    await p.selectOption('#symfrom', 'mine');
    await p.waitForSelector('#symgrid img[src^=data]');
    assert.match(await p.textContent('#symgrid h4'), /logos \/ Customers/);
    await p.selectOption('#symcolour', '#1f5fa8');
    await p.click('#symgrid button:has-text("Acme")');
    await settle();
    const own = Buffer.from((await st('s.label.objects[1].kind.data_uri')).split(',')[1], 'base64').toString();
    assert(own.includes('.a{fill:#1f5fa8}') && own.includes('fill:#fff'), own);
    assert.equal(await st('s.label.objects[1].h_mm'), 6);
    assert.deepStrictEqual(await st('s.errors'), []);
  });

  await test('SMS-R1 labels: ribbons, tape, cut line and outline import', async () => {
    await blank();
    await p.selectOption('[data-l=model]', 'sms-r1');
    await p.selectOption('#tape', 'Yellow');
    await p.click('[data-add=rect]');
    await p.selectOption('#props [data-k="kind.stroke"]', { label: 'Red' });
    await settle();
    let s = await st('s.sms');
    assert.deepStrictEqual([s.ribbons, s.cut], [['Red'], false]);
    fs.writeFileSync(path.join(tmp, 'cut.svg'), '<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20"><path d="M0 0H40L30 20H0Z"/></svg>');
    await p.setInputFiles('#svgfile', path.join(tmp, 'cut.svg'));
    await wait(400);
    const o = await st('s.label.objects[1]');
    assert.deepStrictEqual([o.kind.cut, o.w_mm, o.h_mm], [true, 40, 20]);
    s = await st('s.sms');
    assert.deepStrictEqual([s.cut, s.errors], [true, []]);
    assert.equal(await st('s.label.dpi'), 300);
    await shot('sms-r1');
    await p.fill('[data-l=width_mm]', '150');
    await p.fill('[data-l=height_mm]', '120');
    await p.press('[data-l=height_mm]', 'Tab');
    await settle();
    assert.match(await p.textContent('#checks .bad'), /103 mm across/);
  });

  await test('printers: set up, status, test label, driver and shared types', async () => {
    await p.click('[data-act=printers]');
    await p.fill('[data-p2=name]', 'Shop Godex');
    await p.selectOption('#prntype', 'ezpl');
    await p.fill('[data-p2=host]', '127.0.0.1');
    await p.fill('[data-p2=port]', String(printer.address().port));
    await p.selectOption('[data-p2=dpi]', '600');
    await p.click('#prnsave');
    await p.waitForSelector('#prnerr:has-text("Saved")');
    printed = '';
    await p.click('#prntest');
    await p.waitForSelector('#prnerr:has-text("Test label sent")');
    await wait(300);
    assert(printed.includes('^Q25,') && printed.includes('^W50'), printed.slice(0, 80));
    await shot('printers');
    await p.selectOption('#prnpick', '');
    await p.selectOption('#prntype', 'sms-r1');
    assert.match(await p.textContent('#prnfields'), /NOT PROVEN on a real SMS-R1/);
    assert(await p.isDisabled('#prnstatus'));
    await p.selectOption('#prntype', 'remote');
    assert.equal(await p.inputValue('[data-p2=port]'), '9180');
    await p.selectOption('#prntype', 'zpl');
    assert.equal(await p.inputValue('[data-p2=port]'), '9100');
    // A SATO printer keeps its own darkness, speed and cutter: only the picture is sent.
    await p.selectOption('#prntype', 'sbpl');
    assert.match(await p.textContent('#prnfields'), /NOT PROVEN on a real SATO printer/);
    assert.deepEqual([await p.$('[data-p2=darkness]'), await p.$('[data-p2=mode]'), await p.$('[data-p2=check_first]'), await p.isDisabled('#prnstatus')], [null, null, null, true]);
    await p.fill('[data-p2=name]', 'Line SATO');
    await p.fill('[data-p2=host]', '127.0.0.1');
    await p.fill('[data-p2=port]', String(printer.address().port));
    await p.press('[data-p2=port]', 'Tab');
    printed = '';
    await p.click('#prntest');
    await p.waitForSelector('#prnerr:has-text("Test label sent")');
    await wait(300);
    assert(/^\x1bA\x1bA1\d{8}\x1bV\d+\x1bH\d+\x1bGB\d{6}/.test(printed) && printed.endsWith('\x1bQ1\x1bZ'), JSON.stringify(printed.slice(0, 40)));
    await shot('printer-sato');
    await p.click('#prndlg menu button[value=cancel]');
  });

  await test('print a range, find it in the history, reprint one label', async () => {
    await template('Serial number plate');
    await p.fill('[data-l=name]', 'Plate');
    await p.press('[data-l=name]', 'Tab');
    printed = '';
    await p.click('[data-act=print]');
    await p.selectOption('#pprinter', 'Shop Godex');
    await p.fill('#pqty', '5');
    await p.fill('#pfrom', '2');
    await p.fill('#pto', '4');
    await settle();
    await shot('print');
    await p.click('#pgo');
    await p.waitForSelector('#status:has-text("Printed 3 labels")', { timeout: 8000 });
    await wait(300);
    assert.equal(printed.match(/\^L[\r\n]/g).length, 3);
    const next = await st('s.counters.serial');
    assert.equal(next, 6);
    await p.click('[data-act=history]');
    await p.fill('#histfind', 'plate');
    assert.equal(await p.locator('#histlist tbody tr').count(), 1);
    await shot('history');
    await p.click('[data-again]');
    await p.fill('#pfrom', '3');
    await p.fill('#pto', '3');
    await wait(400);
    assert.match(await p.textContent('#pdata'), /Printed before: 5 labels/);
    printed = '';
    await p.click('#pgo');
    await p.waitForSelector('#status:has-text("Printed 1 label ")', { timeout: 8000 });
    const h = await api('print_history');
    assert.equal(h[0].reprint, true);
    assert.match(h[0].first.sn, /-0003$/);
    assert.equal((await api('peek_counters', { label: await st('s.label') })).serial, 6, 'a reprint takes no new numbers');
  });

  await test('queue, backup printer and email alerts', async () => {
    // A pretend mail server that keeps what it is sent.
    const mails = [];
    const smtp = net.createServer((s) => {
      let data = false, buf = '', mail = '';
      s.write('220 test ESMTP\r\n');
      s.on('data', (d) => {
        buf += d.toString();
        for (let i; (i = buf.indexOf('\r\n')) >= 0;) {
          const line = buf.slice(0, i);
          buf = buf.slice(i + 2);
          if (data) { if (line === '.') { data = false; mails.push(mail); mail = ''; s.write('250 OK\r\n'); } else mail += line + '\n'; }
          else if (/^EHLO/i.test(line)) s.write('250-test\r\n250 8BITMIME\r\n');
          else if (/^DATA/i.test(line)) { data = true; s.write('354 go on\r\n'); }
          else if (/^QUIT/i.test(line)) { s.write('221 bye\r\n'); s.end(); }
          else s.write('250 OK\r\n');
        }
      });
    }).listen(0, '127.0.0.1');
    // A printer that is switched off: a port nothing listens on.
    const off = await new Promise((r) => { const s = net.createServer().listen(0, '127.0.0.1', () => { const n = s.address().port; s.close(() => r(n)); }); });

    // Email alerts in the settings, with a test email.
    await p.click('[data-act=settings]');
    await p.fill('[data-mail=host]', '127.0.0.1');
    await p.selectOption('[data-mail=security]', 'none');
    assert.equal(await p.getAttribute('[data-mail=port]', 'placeholder'), '25');
    await p.fill('[data-mail=port]', String(smtp.address().port));
    await p.fill('[data-mail=from]', 'labels@shop.example');
    await p.fill('[data-mail=to]', 'dan@shop.example, eve@shop.example');
    await p.press('[data-mail=to]', 'Tab');
    await p.click('#mailtest');
    await p.waitForSelector('#mailmsg.ok:has-text("Sent to dan@shop.example")');
    // A long header goes over two lines.
    const unfold = (m) => m.replace(/\n[ \t]+/g, ' ');
    assert.match(unfold(mails[0]), /Subject: LabelForge on .*: test/);
    assert.match(unfold(mails[0]), /To: dan@shop.example, eve@shop.example/);
    await p.check('[data-mail=on]');
    await p.click('#setsave');
    await p.waitForSelector('#seterr:has-text("choose at least one thing")');
    await p.check('[data-mail=backup]');
    await p.fill('#mailpass', 's3cret-word');
    await p.click('#setsave');
    await p.waitForSelector('#seterr:has-text("Saved")');
    await p.locator('#setmail').scrollIntoViewIfNeeded();
    await shot('email');
    assert.equal((await api('get_settings')).defaults.mail_password, true);
    assert(!fs.readFileSync(path.join(tmp, 'app/config/settings.json'), 'utf8').includes('s3cret-word'), 'the password is not in the settings file');
    await p.click('#setdlg menu button[value=cancel]');

    // Two printers: one that is off and keeps its jobs waiting, and a spare.
    await p.click('[data-act=printers]');
    for (const [name, to, hold] of [['Spare', printer.address().port, false], ['Line 2', off, true]]) {
      await p.selectOption('#prnpick', '');
      await p.fill('[data-p2=name]', name);
      await p.fill('[data-p2=host]', '127.0.0.1');
      await p.fill('[data-p2=port]', String(to));
      if (hold) await p.check('[data-p2=hold]');
      await p.click('#prnsave');
      await p.waitForSelector('#prnerr:has-text("Saved")');
    }
    await p.locator('[data-p2=hold]').scrollIntoViewIfNeeded();
    await shot('printer-cannot-print');
    await p.click('#prndlg menu button[value=cancel]');

    // The printer is off: the job waits, and the History button counts it.
    await template('Asset tag');
    const print = async (printerName, n, say) => {
      await p.click('[data-act=print]');
      await p.selectOption('#pprinter', printerName);
      await p.fill('#pqty', String(n));
      await p.click('#pgo');
      await p.waitForSelector(`#status:has-text("${say}")`, { timeout: 15000 });
    };
    await print('Line 2', 2, 'Not printed yet: 2 labels waiting for Line 2. Cannot reach printer');
    await p.waitForSelector('#queuecount:has-text("1")');
    assert.deepEqual(await api('print_history').then((h) => h.filter((x) => x.printer === 'Line 2')), []);
    await p.click('[data-act=history]');
    assert.equal(await p.locator('#queuelist tbody tr').count(), 1);
    assert.match(await p.textContent('#queuelist tbody tr'), /Asset tag.*Line 2.*2.*Cannot reach printer/s);
    await shot('queue');
    await p.click('[data-qnow]');
    await p.waitForSelector('#histerr:has-text("Still waiting. Cannot reach printer")');
    // Someone sends it to the spare printer.
    printed = '';
    const before = await p.locator('#histlist tbody tr').count();
    await p.selectOption('[data-qmove]', 'Spare');
    await p.waitForSelector('#queuelist tbody tr', { state: 'detached' });
    await wait(300);
    assert.equal(printed.match(/\^XA/g).length, 2);
    assert(await p.isHidden('#queuecount'));
    assert.equal(await p.locator('#histlist tbody tr').count(), before + 1);
    assert.match(await p.getAttribute('#histlist tbody tr:first-child td:nth-child(3)', 'title'), /^Waited for the printer since /);
    await p.click('#histdlg menu button[value=cancel]');

    // With a backup printer the job prints there, and an email says so.
    await p.click('[data-act=printers]');
    await p.selectOption('#prnpick', 'Line 2');
    await p.selectOption('[data-p2=backup]', 'Spare');
    await p.click('#prnsave');
    await p.waitForSelector('#prnerr:has-text("Saved")');
    await p.click('#prndlg menu button[value=cancel]');
    printed = '';
    await print('Line 2', 1, 'Printed 1 label on Spare. Line 2 could not print, so Spare did');
    await shot('backup-printed');
    assert.equal(printed.match(/\^XA/g).length, 1);
    for (let i = 0; i < 30 && mails.length < 2; i++) await wait(100);
    assert.match(unfold(mails[1]), /Subject: LabelForge on .*: Line 2 could not print, its backup printer did/);
    assert.match(unfold(mails[1]), /'Asset tag' for Line 2: 1 label printed/);

    // Without the backup it waits again; it can be removed,
    await p.click('[data-act=printers]');
    await p.selectOption('#prnpick', 'Line 2');
    await p.selectOption('[data-p2=backup]', '');
    await p.click('#prnsave');
    await p.waitForSelector('#prnerr:has-text("Saved")');
    await p.click('#prndlg menu button[value=cancel]');
    await print('Line 2', 4, 'Not printed yet: 4 labels waiting for Line 2');
    await p.click('[data-act=history]');
    await shot('queue-history');
    await p.click('[data-qdel]');
    await p.waitForSelector('#queuelist tbody tr', { state: 'detached' });
    await p.click('#histdlg menu button[value=cancel]');
    assert.deepEqual(await api('queue_list'), []);
    // or it prints by itself, in order, when the printer is back on.
    await print('Line 2', 3, 'Not printed yet: 3 labels waiting for Line 2');
    await print('Line 2', 1, 'Not printed yet: 1 label waiting for Line 2. Other jobs for this printer are waiting');
    await p.waitForSelector('#queuecount:has-text("2")');
    let late = '';
    const back = net.createServer((s) => s.on('data', (d) => { late += d.toString('latin1'); })).listen(off, '127.0.0.1');
    assert.deepEqual(await api('queue_retry'), []);
    await wait(300);
    assert.equal(late.match(/\^XA/g).length, 4);
    const h = await api('print_history');
    assert.deepEqual([h[0].printer, h[0].count, h[1].count], ['Line 2', 1, 3]);
    assert.match(h[0].note, /^Waited for the printer since /);

    // Tidy up for the tests that follow.
    await p.click('[data-act=printers]');
    for (const name of ['Line 2', 'Spare']) {
      await p.selectOption('#prnpick', name);
      await p.click('#prndel');
      await p.waitForFunction((n) => ![...document.querySelector('#prnpick').options].some((o) => o.value === n), name);
    }
    await p.click('#prndlg menu button[value=cancel]');
    const { defaults, printers, connections, ...settings } = await api('get_settings');
    settings.mail.on = false;
    await api('save_settings', { settings });
    back.close();
    smtp.close();
    refused();
  });

  await test('system dialog prints with cut lines and is logged', async () => {
    await template('First aid sign');
    await p.evaluate(() => { window.print = () => { window.printedPages = document.querySelector('#printroot').innerHTML; }; });
    await p.click('[data-act=print]');
    await p.selectOption('#pprinter', '');
    await settle();
    assert(await p.isChecked('#pcut'));
    await p.click('#pgo');
    await p.waitForSelector('#status:has-text("Sent 1 label")');
    assert.match(await p.evaluate(() => window.printedPages), /#ff00ff/i);
    assert.equal((await api('print_history'))[0].printer, 'System print dialog');
  });

  await test('data source: load, step through and print records', async () => {
    fs.writeFileSync(path.join(tmp, 'parts.csv'), 'part,name,qty\nP-1,Bolt,2\nP-2,Nut,1\nP-3,Washer,0\n');
    await blank();
    await p.click('#datasetup');
    await p.selectOption('[data-d=kind]', 'csv');
    await p.fill('[data-d=path]', path.join(tmp, 'parts.csv'));
    await p.press('[data-d=path]', 'Tab');
    await p.click('#dataload');
    await p.waitForSelector('#datapreview tbody tr');
    await p.selectOption('[data-d=quantity_column]', 'qty');
    await p.click('#datadlg menu button[value=cancel]');
    await p.click('[data-add=text]');
    await p.click('#addvar');
    await p.selectOption('#vars [data-v=source]', 'field');
    await p.selectOption('#vars [data-v=column]', 'name');
    await p.fill('#props [data-k="kind.text"]', '{var1}');
    await settle();
    await p.click('#dpnext');
    await settle();
    assert.equal(await st('s.values.var1'), 'Nut');
    await p.click('[data-act=print]');
    await settle();
    assert.match(await p.textContent('#pdata'), /2 records .* 3 labels/);
    await p.click('#printdlg menu button[value=cancel]');
  });

  await test('print station: scan a record, print, ready for the next', async () => {
    const label = await st('s.label');
    label.name = 'Part by scan';
    await api('write_label', { path: path.join(tmp, 'labels/Stores/Part by scan.lfl'), label });
    const s = await api('get_settings');
    await api('save_settings', { settings: { ...s, labels_dir: path.join(tmp, 'labels') } });
    await p.click('[data-act=station]');
    await p.click('#stlist button:has-text("Part by scan")');
    await p.waitForSelector('#stscan');
    assert(await p.isDisabled('#stgo'));
    await p.selectOption('#stprinter', 'Shop Godex');
    await p.fill('#stscan', 'p-1');
    await p.press('#stscan', 'Enter');
    await settle();
    await shot('station');
    assert(await p.isEnabled('#stgo'));
    printed = '';
    await p.click('#stgo');
    await p.waitForSelector('#stmsg.ok:has-text("Printed 2 labels on Shop Godex")', { timeout: 8000 });
    assert.equal(await p.inputValue('#stscan'), '');
    assert(await p.isDisabled('#stgo'));
    await p.fill('#stscan', 'nothing');
    await p.press('#stscan', 'Enter');
    assert.match(await p.textContent('#stmsg.err'), /Nothing found/);
    await p.click('#stexit');
  });

  await test('Odoo: connect in the settings, print a job, report back', async () => {
    const calls = [], lots = [{ id: 1, name: 'OLD', ref: false, write_date: '2026-12-01 08:00:00' }];
    const server = require('http').createServer((q, r) => {
      let b = '';
      q.on('data', (d) => { b += d; }).on('end', () => {
        const method = q.url.split('/').pop(), args = JSON.parse(b);
        calls.push([method, args]);
        const jobs = calls.filter((c) => c[0] === 'take').length === 1 ? [{ id: 7, label: 'odoo-tag', printer: 'Odoo test', track: 'sn', records: [{ values: { part: 'X-99' }, copies: 2 }] }] : [];
        // For the rules: lots, and a new one right after the first look.
        const ids = (args.domain || []).find((c) => c[0] === 'id');
        const answer = { take: jobs, search: lots.map((l) => l.id), search_count: lots.length, fields_get: { name: {}, ref: {}, write_date: {} },
          search_read: lots.filter((l) => !ids || ids[2].includes(l.id)) }[method] ?? true;
        if (method === 'search') lots.push({ id: 2, name: 'L-NEW', ref: 'Shelf 4', write_date: '2026-12-24 10:00:00' });
        r.setHeader('Content-Type', 'application/json');
        r.end(JSON.stringify(answer));
      });
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const net = require('net').createServer((c) => { let t = ''; c.on('data', (d) => { t += d; }).on('end', () => { calls.push(['printed', t]); c.end(); }); });
    await new Promise((r) => net.listen(0, '127.0.0.1', r));
    const labels = path.join(tmp, 'odoo-labels');
    fs.mkdirSync(labels, { recursive: true });
    fs.copyFileSync(path.join(__dirname, '../examples/part-tag.lfl'), path.join(labels, 'odoo-tag.lfl'));
    await api('save_printer', { printer: { name: 'Odoo test', host: '127.0.0.1', port: net.address().port }, old_name: '' });
    try {
      await p.click('[data-act=settings]');
      await p.fill('#setdlg [data-s=labels_dir]', labels);
      await p.check('#setdlg [data-s=odoo_jobs]');
      await p.click('#odooconn');
      await p.fill('#connform [data-c=name]', 'Shop Odoo');
      await p.fill('#connform [data-c=url]', `http://127.0.0.1:${server.address().port}`);
      await p.fill('#connform [data-c=secret]', 'KEY');
      await p.click('#connsave');
      await p.waitForFunction(() => document.querySelector('#connpick').value === 'Shop Odoo');
      await p.click('#conndlg menu button[value=cancel]');
      await p.waitForFunction(() => document.querySelector('#setdlg [data-s=odoo_connection]').value === 'Shop Odoo');
      await p.fill('#setdlg [data-s=station]', 'Bench 3');
      await p.click('#setsave');
      await p.waitForSelector('#odoostate .ok:has-text("Connected to Odoo")');
      await p.waitForSelector('#watchlog td:has-text("2 labels printed")');
      await shot('odoo');
      const of = (m) => calls.find((c) => c[0] === m)[1];
      assert.equal(of('register').station, 'Bench 3');
      assert.deepEqual(of('register').labels.map((l) => l.name), ['odoo-tag']);
      assert.equal(of('printed').split('^XA').length, 3);
      assert.equal(of('report').results[0].numbers[0].length, 2);
      await p.uncheck('#setdlg [data-s=odoo_jobs]');
      await p.click('#setsave');
      await p.waitForSelector('#odoostate', { state: 'attached' });
      await p.waitForFunction(() => !document.querySelector('#odoostate').textContent);
      const n = calls.length;
      await wait(3500);
      assert.equal(calls.length, n, 'it stops asking');

      // Without the app: a rule that prints each new lot.
      await p.click('[data-rule="-1"]');
      await p.selectOption('#rulewhen', { label: 'A lot or serial number is made' });
      assert.deepStrictEqual(await p.evaluate(() => ['name', 'model'].map((k) => document.querySelector(`[data-r=${k}]`).value)), ['Lot or serial number is made', 'stock.lot']);
      await p.click('#rulesave');
      assert.equal(await p.textContent('#ruleerr'), 'Choose the label');
      await p.selectOption('[data-r=label]', 'odoo-tag');
      await p.selectOption('[data-r=printer]', { index: await p.evaluate(() => [...document.querySelector('[data-r=printer]').options].findIndex((o) => o.value === 'Odoo test')) });
      await p.click('#ruletry');
      await p.waitForSelector('#rulecheck .hint:has-text("Not taken from the record: part (prints")');
      await p.fill('[data-r=fill]', 'part = name\nmaterial = ref');
      await p.check('[data-r=note]');
      await p.click('#ruletry');
      await p.waitForSelector('#rulecheck .ok:has-text("1 record matches now. The newest would print 1 label with:")');
      assert.match(await p.textContent('#rulecheck table'), /material\s*empty\s*part\s*OLD/);
      await shot('odoo-rule');
      await p.click('#rulesave');
      await p.click('#setsave');
      await p.waitForSelector('#rulestate .ok:has-text("Watching Odoo")');
      await p.waitForSelector('#watchlog td:has-text("L-NEW, 1 label printed")');
      await p.waitForSelector('#watchlog td:has-text("1 records that were already there are not printed")');
      const note = calls.find((c) => c[0] === 'message_post')[1];
      assert.deepStrictEqual([note.ids, note.body], [[2], "LabelForge printed 1 label 'odoo-tag' on Bench 3."]);
      assert.equal(calls.filter((c) => c[0] === 'printed').length, 2);
      await shot('odoo-rules');
      await p.click('[data-rule="0"]');
      await p.click('#ruledel');
      await p.click('#setsave');
      await p.waitForFunction(() => !document.querySelector('#rulestate').textContent);
      await p.click('#setdlg menu button[value=cancel]');
    } finally {
      await api('delete_printer', { name: 'Odoo test' });
      server.close();
      net.close();
    }
  });

  await test('variables: counter restart, remembered answers, input rules', async () => {
    await blank();
    await p.click('[data-add=text]');
    await p.click('#addvar');
    await p.selectOption('#vars [data-v=source]', 'global');
    await p.selectOption('#vars [data-v=reset]', 'month');
    assert.equal(await st('s.label.variables[0].reset'), 'month');
    await p.selectOption('#vars [data-v=source]', 'prompt');
    await p.click('#vars details.rules summary');
    await p.check('#vars [data-r=remember]');
    await p.fill('#props [data-k="kind.text"]', '{var1}');
    await settle();
    await p.click('[data-act=print]');
    await p.selectOption('#pprinter', 'Shop Godex');
    await p.fill('[data-p=var1]', 'Jo');
    await settle();
    await p.click('#pgo');
    await p.waitForSelector('#status:has-text("Printed 1 label ")', { timeout: 8000 });
    await p.click('[data-act=print]');
    assert.equal(await p.inputValue('[data-p=var1]'), 'Jo');
    await p.click('#printdlg menu button[value=cancel]');
  });

  await test('scales: set up, weigh for a label, weighed again when it prints', async () => {
    // A pretend scale that speaks MT-SICS. The weight is still moving the first time it is asked.
    let asked = 0, weight = '1.250';
    const scale = net.createServer((s) => s.on('data', (d) => {
      for (const _ of d.toString().matchAll(/SI\r\n/g)) s.write(++asked === 1 ? 'S D      1.310 kg\r\n' : `S S      ${weight} kg\r\n`);
    })).listen(0, '127.0.0.1');
    await p.click('[data-act=settings]');
    await p.click('#scaleadd');
    await p.fill('[data-sc=name]', 'Bench');
    await p.fill('[data-sc=host]', '127.0.0.1');
    await p.fill('[data-sc=port]', String(scale.address().port));
    await p.press('[data-sc=port]', 'Tab');
    await p.click('#sctest');
    await p.waitForSelector('#scerr.ok:has-text("1.250 kg, stable. The scale sent: S S")');
    await shot('scale');
    // A serial port has its own settings, and A&D scales want 7 data bits.
    await p.selectOption('[data-sc=connection]', 'serial');
    await p.selectOption('#sckind', 'and');
    assert.deepEqual([await p.inputValue('[data-sc=data_bits]'), await p.inputValue('[data-sc=parity]')], ['7', 'even']);
    await p.selectOption('#sckind', 'mt');
    await p.selectOption('[data-sc=connection]', 'tcp');
    await p.click('#scsave');
    await p.waitForSelector('#scaledlg', { state: 'hidden' });
    assert.match(await p.inputValue('#setscales input[readonly]'), /^127\.0\.0\.1:\d+, asked with SI\\r\\n$/);
    await p.click('#setdlg menu button[value=cancel]');

    // A value of the label comes from the scale, in grams.
    await blank();
    await p.click('[data-add=text]');
    await p.click('#addvar');
    await p.selectOption('#vars [data-v=source]', 'prompt');
    await p.click('#vars details.rules summary');
    await p.selectOption('#vars [data-r=scale]', 'Bench');
    await p.selectOption('#vars [data-r=scale_unit]', 'g');
    await p.selectOption('#vars [data-r=scale_decimals]', '0');
    await p.fill('#vars [data-r=min]', '100');
    await p.press('#vars [data-r=min]', 'Tab');
    await p.fill('#vars [data-v=default]', '999');
    await p.press('#vars [data-v=default]', 'Tab');
    await p.fill('#props [data-k="kind.text"]', '{var1} g');
    await settle();
    assert.deepEqual(await st('s.label.variables[0].rules'), { scale: 'Bench', scale_unit: 'g', scale_decimals: 0, min: '100' });
    const print = async (say) => {
      await p.evaluate(() => { document.querySelector('#status').textContent = ''; });
      await p.click('#pgo');
      await p.waitForSelector(`#status:has-text("${say}")`, { timeout: 15000 });
      return (await api('print_history'))[0].first.var1;
    };
    await p.click('[data-act=print]');
    await p.selectOption('#pprinter', 'Shop Godex');
    assert.deepEqual([await p.inputValue('[data-p=var1]'), await p.getAttribute('[data-p=var1]', 'placeholder')], ['', 'weighed when you print']);
    await p.waitForFunction(() => !document.querySelector('#pgo').disabled);
    // Weigh, look, weigh again, print what was weighed last.
    await p.click('[data-weigh]');
    await p.waitForFunction(() => document.querySelector('[data-p=var1]').value === '1250');
    weight = '2.000';
    await p.click('[data-weigh]');
    await p.waitForFunction(() => document.querySelector('[data-p=var1]').value === '2000');
    await shot('weigh');
    assert.equal(await print('Printed 1 label '), '2000');
    // Without pressing Weigh, the weight is read when it prints.
    weight = '0.750';
    await p.click('[data-act=print]');
    assert.equal(await p.inputValue('[data-p=var1]'), '');
    assert.equal(await print('Printed 1 label '), '750');
    // An empty scale, and a scale that is off, print nothing.
    const n = (await api('print_history')).length;
    weight = '0.020';
    await p.click('[data-act=print]');
    await print('Print failed: Label 1: var1 must be at least 100');
    scale.close();
    await p.click('[data-act=print]');
    await print('Print failed: Cannot reach Bench at 127.0.0.1');
    assert.equal((await api('print_history')).length, n);
    await api('delete_scale', { name: 'Bench' });
    refused();
  });

  await test('forms: build one, print its labels from the print station', async () => {
    let asked = 0;
    const scale = net.createServer((s) => s.on('data', () => { asked++; s.write('S S      1.250 kg\r\n'); })).listen(0, '127.0.0.1');
    await new Promise((r) => scale.once('listening', r));
    await api('save_scale', { scale: { name: 'Bench', connection: 'tcp', host: '127.0.0.1', port: scale.address().port, ask: 'SI\\r\\n', stable_only: true, timeout_s: 5 }, old_name: '' });
    await api('save_settings', { settings: { ...(await api('get_settings')), labels_dir: path.join(tmp, 'labels') } });
    await blank();
    await p.click('[data-add=text]');
    await settle();
    const base = await st('s.label');
    const label = (name, text, variables) => api('write_label', { path: path.join(tmp, `labels/${name}.lfl`), label: { ...base, name, objects: [{ ...base.objects[0], kind: { ...base.objects[0].kind, text } }], variables } });
    const q = (name, prompt, rules = {}) => ({ name, source: 'prompt', prompt, default: '', rules });
    await label('Part tag', '{part} {result}', [q('part', 'Part number', { required: true }), q('result', '')]);
    await label('Box label', '{part} {weight} g', [q('weight', 'Weight', { scale: '*', scale_unit: 'g', scale_decimals: 0 })]);

    // Build the form: the labels' questions, big buttons, a number that says how many box labels.
    await p.click('[data-act=forms]');
    await p.waitForSelector('#formdlg[open]');
    await p.fill('[data-fm=name]', 'Goods in');
    await p.fill('[data-fm=note]', 'One tag for each part, one label for each box.');
    await p.selectOption('#fmprops [data-k=label]', 'Part tag');
    await p.click('#fmfrom');
    await p.waitForSelector('#fmlist [data-field="1"]');
    assert.deepEqual(await p.$$eval('#fmlist [data-field]', (l) => l.map((b) => b.textContent.trim())), ['Part number Text', 'result Text']);
    await p.check('#fmprops [data-k=upper]');
    await p.click('#fmlist [data-field="1"]');
    await p.selectOption('#fmprops [data-k=kind]', 'buttons');
    await p.fill('#fmprops [data-k=caption]', 'Result');
    await p.fill('#fmprops [data-k=options]', 'OK\nHold');
    await p.press('#fmprops [data-k=options]', 'Tab');
    await p.selectOption('#fmprops [data-k=default]', 'OK');
    await p.selectOption('#fmadd', 'number');
    await p.fill('#fmprops [data-k=caption]', 'Boxes');
    await p.fill('#fmprops [data-k=name]', 'boxes');
    await p.fill('#fmprops [data-k=default]', '2');
    await p.click('#fmaddpart');
    await p.selectOption('#fmprops [data-k=label]', 'Box label');
    await p.fill('#fmprops [data-k=copies]', 'boxes');
    await p.selectOption('#fmprops [data-k=when]', 'result');
    await p.selectOption('#fmprops [data-k=is]', 'OK');
    await p.click('#fmfrom');
    await p.waitForSelector('#fmlist [data-field="3"]:has-text("Weight from a scale")');
    await p.selectOption('[data-fm=columns]', '2');
    // The form and its labels as they will look; a mistake is said before saving.
    await p.waitForFunction(() => document.querySelectorAll('#fmprev figure').length === 2 && document.querySelector('#fmprev li')?.textContent === 'Part number is required');
    assert.deepEqual(await p.$$eval('#fmprev figcaption', (l) => l.map((c) => c.textContent)), ['1 × Part tag', '2 × Box label']);
    await p.fill('#fmtry [data-f=part]', 'x1');
    await p.waitForFunction(() => !document.querySelector('#fmprev li') && document.querySelector('#fmprev').textContent.includes('X1 OK'));
    await shot('form-builder');
    await p.click('#fmsave');
    await p.waitForSelector('#status:has-text("Saved the form Goods in")');
    // The same name twice is refused; Enter does not close the window.
    await p.press('[data-fm=name]', 'Enter');
    assert(await p.isVisible('#formdlg'));
    await p.click('#fmclose');
    await p.waitForSelector('#formdlg', { state: 'hidden' });
    const saved = await api('read_form', { path: path.join(tmp, 'labels/Goods in.lff') });
    assert.deepEqual([saved.columns, saved.labels.map((l) => [l.label, l.copies, l.when, l.is]), saved.fields.map((f) => [f.name, f.kind, f.required])],
      [2, [['Part tag', '', '', ''], ['Box label', 'boxes', 'result', 'OK']], [['part', 'text', true], ['result', 'buttons', false], ['boxes', 'number', false], ['weight', 'weight', false]]]);

    // The print station lists forms first.
    await p.click('[data-act=station]');
    assert.equal(await p.textContent('#stlist h4'), 'Forms');
    await p.click('#stlist [data-form]:has-text("Goods in")');
    await p.waitForSelector('#stform [data-f=part]');
    await p.selectOption('#stprinter', 'Shop Godex');
    await p.waitForFunction(() => document.querySelector('#stgo').disabled);
    // A scanner sends Enter: on to the next field.
    await p.fill('#stform [data-f=part]', 'ab-7');
    await p.press('#stform [data-f=part]', 'Enter');
    assert.equal(await p.evaluate(() => document.activeElement.dataset.f), 'boxes');
    // Hold: no box labels.
    await p.click('#stform [data-choice=Hold]');
    await p.waitForFunction(() => document.querySelectorAll('#stprev figure').length === 1);
    await p.click('#stform [data-choice=OK]');
    await p.waitForFunction(() => document.querySelectorAll('#stprev figure').length === 2);
    await p.click('#stform [data-q="1"]');
    await p.click('#stform [data-q="1"]');
    await p.waitForFunction(() => document.querySelector('#stprev figcaption').textContent === '3 × Part tag');
    await p.click('#stform [data-weigh]');
    await p.waitForFunction(() => document.querySelector('#stform [data-f=weight]').value === '1250');
    await shot('form');
    await p.click('#stgo');
    await p.waitForSelector('#stmsg.ok:has-text("Printed 5 labels: 3 Part tag, 2 Box label")', { timeout: 15000 });
    let h = await api('print_history');
    assert.deepEqual([h[1].label, h[1].count, h[1].first.part, h[1].first.result, h[0].label, h[0].count, h[0].first.weight], ['Part tag', 3, 'AB-7', 'OK', 'Box label', 2, '1250']);
    // Ready for the next: what is not kept is as at the start.
    assert.deepEqual(await p.evaluate(() => [...document.querySelectorAll('#stform [data-f]')].map((x) => x.value ?? x.dataset.value)), ['', 'OK', '2', '']);
    assert.equal(await p.inputValue('#stqty'), '1');
    await p.waitForFunction(() => document.querySelector('#stgo').disabled);
    // Without Weigh, the scale is read when it prints.
    const before = asked;
    await p.fill('#stform [data-f=part]', 'ab-8');
    await p.fill('#stform [data-f=boxes]', '1');
    await p.waitForFunction(() => !document.querySelector('#stgo').disabled);
    await p.click('#stgo');
    await p.waitForSelector('#stmsg.ok:has-text("Printed 2 labels: 1 Part tag, 1 Box label")', { timeout: 15000 });
    h = await api('print_history');
    assert.deepEqual([h[0].first.weight, asked > before], ['1250', true]);
    // Boxes must be a whole number: said at once, nothing prints.
    await p.fill('#stform [data-f=part]', 'ab-9');
    await p.fill('#stform [data-f=boxes]', '1.5');
    await p.waitForSelector('#stmsg.err:has-text("Boxes must be a whole number")');
    assert(await p.isDisabled('#stgo'));
    await p.click('#stexit');

    // Delete the form: the labels stay.
    await p.click('[data-act=forms]');
    await p.waitForSelector('#fmprops');
    assert.equal(await p.inputValue('[data-fm=name]'), 'Goods in');
    await p.click('#fmdel');
    await p.waitForFunction(() => document.querySelector('[data-fm=name]').value === '');
    await p.click('#fmclose');
    assert.deepEqual([(await api('list_forms')).length, (await api('list_labels')).some((l) => l.name === 'Box label')], [0, true]);
    await api('delete_scale', { name: 'Bench' });
    scale.close();
    refused();
  });

  await test('phone or browser: the page of the sharing computer prints a label and a form', async () => {
    const free = await new Promise((r) => { const s = net.createServer().listen(0, '127.0.0.1', () => { const n = s.address().port; s.close(() => r(n)); }); });
    await api('save_settings', { settings: { ...(await api('get_settings')), labels_dir: path.join(tmp, 'labels'), share: true, share_port: free } });
    await blank();
    await p.click('[data-add=text]');
    await settle();
    const base = await st('s.label');
    const q = (name, prompt, rules = {}) => ({ name, source: 'prompt', prompt, default: '', rules });
    await api('write_label', { path: path.join(tmp, 'labels/Phone/Bin label.lfl'), label: { ...base, name: 'Bin label', objects: [{ ...base.objects[0], kind: { ...base.objects[0].kind, text: 'BIN {bin} {size}' } }], variables: [q('bin', 'Bin number', { required: true }), q('size', 'Size', { options: ['Small', 'Large'] })] } });
    await api('write_form', { path: '', form: { name: 'Bins by the row', note: 'One label for each bin of the row.', ask_quantity: false, labels: [{ label: 'Bin label', copies: 'bins' }],
      fields: [{ name: 'bin', caption: 'Row', kind: 'text', upper: true, required: true }, { name: 'bins', caption: 'Bins in the row', kind: 'number', default: '4', min: '1', max: '20' }, { name: 'size', caption: 'Size', kind: 'buttons', options: ['Small', 'Large'], default: 'Small' }] } });

    // Settings show the address and, for the phone's camera, a QR code with the key.
    await p.click('[data-act=settings]');
    await p.waitForSelector('#phoneurl');
    const url = await p.inputValue('#phoneurl');
    assert.match(url, new RegExp(`^http://[0-9.]+:${free}/$`));
    await p.click('#phoneqr');
    await p.waitForSelector('#phoneqrbox svg');
    await shot('phone-settings');
    await p.click('#setdlg menu button[value=cancel]');
    const key = (await api('share_status')).key;

    const phone = await browser.newContext({ viewport: { width: 390, height: 780 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
    const m = await phone.newPage();
    m.setDefaultTimeout(8000);
    const wrong = [];
    m.on('pageerror', (e) => wrong.push(e.stack));
    m.on('console', (c) => { if (c.type() === 'error' && !/status of 4\d\d/.test(c.text())) wrong.push(c.text()); });
    const mshot = async (n) => { if (shots) { await wait(300); await m.screenshot({ path: path.join(shots, n + '.png') }); } };
    try {
      // Without the key: asked for it, and a wrong one is refused.
      await m.goto(`http://127.0.0.1:${free}/`);
      await m.fill('#key', 'not-the-key');
      await m.fill('#who', 'Jacob');
      await m.click('#keyform button');
      await m.waitForSelector('#msg.err:has-text("That access key is not right.")');
      // The link of the QR code: in at once, and the key is gone from the address.
      await m.goto(`http://127.0.0.1:${free}/#key=${encodeURIComponent(key)}`);
      await m.waitForSelector('#list [data-form]');
      assert.equal(m.url(), `http://127.0.0.1:${free}/`);
      assert.deepEqual(await m.$$eval('#list h4', (l) => l.map((h) => h.textContent)).then((l) => l.slice(0, 1)), ['Forms']);
      await m.fill('#find', 'bin');
      assert.deepEqual(await m.$$eval('#list button', (l) => l.map((b) => b.textContent)), ['Bins by the row', 'Bin label']);
      await mshot('phone-list');

      // A label on its own: its questions, a picture, print.
      await m.click('#list [data-label="Phone/Bin label"]');
      await m.waitForSelector('#job [data-f=bin]');
      await m.waitForFunction(() => document.querySelector('#go').disabled);
      await m.fill('#job [data-f=bin]', 'A-12');
      await m.selectOption('#job [data-f=size]', 'Large');
      await m.click('#job [data-q="1"]');
      await m.selectOption('#printer', 'Shop Godex');
      await m.waitForFunction(() => document.querySelector('#prev figcaption')?.textContent === '2 × Bin label' && document.querySelector('#prev').textContent.includes('BIN A-12 Large') && !document.querySelector('#go').disabled);
      await m.click('#go');
      await m.waitForSelector('#msg.ok:has-text("Printed 2 labels")', { timeout: 15000 });
      let h = (await api('print_history'))[0];
      assert.deepEqual([h.label, h.count, h.first.bin, h.first.size, h.by, h.printer], ['Bin label', 2, 'A-12', 'Large', 'Jacob (phone or browser)', 'Shop Godex']);
      assert.equal(await m.inputValue('#job [data-f=bin]'), '');

      // A form: big buttons, the number of labels from a field, checked on the computer.
      await m.click('#back');
      await m.click('#list [data-form="Bins by the row"]');
      await m.waitForSelector('#job [data-f=bin]');
      assert.equal(await m.isVisible('#qty'), false);
      await m.fill('#job [data-f=bin]', 'c');
      await m.tap('#job [data-choice=Large]');
      await m.fill('#job [data-f=bins]', '40');
      await m.waitForSelector('#msg.err:has-text("Bins in the row must be at most 20")');
      assert(await m.isDisabled('#go'));
      await m.fill('#job [data-f=bins]', '3');
      await m.waitForFunction(() => document.querySelector('#prev figcaption')?.textContent === '3 × Bin label' && document.querySelector('#prev').textContent.includes('BIN C Large') && !document.querySelector('#go').disabled);
      await mshot('phone-form');
      await m.click('#go');
      await m.waitForSelector('#msg.ok:has-text("Printed 3 labels")', { timeout: 15000 });
      h = (await api('print_history'))[0];
      assert.deepEqual([h.count, h.first.bin, h.first.size], [3, 'C', 'Large']);
      await mshot('phone-printed');

      // A label with a data source: find the record by a scan or by typing, then print it.
      fs.writeFileSync(path.join(tmp, 'phone-parts.csv'), 'part,name,qty\nP-1,Bolt,2\nP-2,Bolt long,1\nP-3,Washer,0\n');
      const col = (name, column) => ({ name, source: 'field', column, default: '' });
      await api('write_label', { path: path.join(tmp, 'labels/Phone/Stock label.lfl'), label: { ...base, name: 'Stock label', objects: [{ ...base.objects[0], kind: { ...base.objects[0].kind, text: 'PART {pn} {what}' } }], variables: [col('pn', 'part'), col('what', 'name')],
        data_source: { kind: 'csv', path: path.join(tmp, 'phone-parts.csv'), quantity_column: 'qty' } } });
      await m.click('#back');
      await m.click('#list [data-label="Phone/Stock label"]');
      await m.waitForSelector('#scan:focus');
      assert.equal(await m.textContent('#found'), '3 records');
      await m.waitForFunction(() => document.querySelector('#go').disabled);
      await m.fill('#scan', 'bol');
      await m.waitForFunction(() => document.querySelectorAll('#found [data-row]').length === 2);
      await m.press('#scan', 'Enter');
      await m.waitForSelector('#msg.err:has-text("2 records match. Choose one.")');
      await mshot('phone-find');
      await m.tap('#found [data-row="1"]');
      await m.waitForFunction(() => document.querySelector('#prev figcaption')?.textContent === '1 × Stock label' && document.querySelector('#prev').textContent.includes('PART P-2 Bolt long') && !document.querySelector('#go').disabled);
      // A record with a quantity of 0 does not print.
      await m.fill('#scan', 'p-3');
      await m.waitForSelector('#msg.err:has-text("The quantity of this record is 0")');
      assert(await m.isDisabled('#go'));
      // A scan: the text and Enter. The quantity of the record times how many.
      await m.fill('#scan', 'P-1');
      await m.press('#scan', 'Enter');
      await m.click('#job [data-q="1"]');
      await m.waitForFunction(() => document.querySelector('#found .found')?.textContent.includes('Bolt') && document.querySelector('#prev figcaption')?.textContent === '4 × Stock label' && document.querySelector('#prev').textContent.includes('PART P-1 Bolt') && !document.querySelector('#go').disabled);
      await mshot('phone-record');
      await m.click('#go');
      await m.waitForSelector('#msg.ok:has-text("Printed 4 labels")', { timeout: 15000 });
      h = (await api('print_history'))[0];
      assert.deepEqual([h.label, h.count, h.first.pn, h.first.what, h.by], ['Stock label', 4, 'P-1', 'Bolt', 'Jacob (phone or browser)']);
      // Ready for the next scan, and nothing prints without one.
      await m.waitForFunction(() => document.activeElement?.id === 'scan' && document.querySelector('#scan').value === '' && document.querySelector('#go').disabled);

      // A new key on the computer: the phone must ask again.
      await api('new_share_key');
      await m.click('#back');
      await m.waitForSelector('#msg.err:has-text("That access key is not right.")');
      assert.deepEqual(wrong, []);
    } catch (e) { await m.screenshot({ path: path.join(tmp, 'fail-phone.png') }); console.log(`      phone: ${path.join(tmp, 'fail-phone.png')} ${await m.textContent('#msg')} | ${await m.textContent('#prev').catch(() => '')}`); throw e; } finally { await phone.close(); }
    await api('save_settings', { settings: { ...(await api('get_settings')), share: false } });
    await api('delete_form', { path: path.join(tmp, 'labels/Bins by the row.lff') });
    refused();
  });

  await test('makers: every one makes a label without a problem', async () => {
    await blank();
    await p.selectOption('[data-l=model]', '');
    for (const [key, about] of [['pipe', /ASME A13.1/], ['ghs', /safety data sheet/], ['sign', /ISO 7010/], ['lockout', /asked each time/], ['wire', /20 wires, 40 labels/], ['strip', /20 terminals/]]) {
      await p.click('[data-act=new]');
      await p.click(`[data-maker=${key}]`);
      await p.waitForSelector('#makeok:not([disabled])');
      assert.match(await p.textContent('#makeinfo'), about);
      assert.equal(await p.textContent('#makeerr'), '', key);
      await shot('maker-' + key);
      await p.click('#makeok');
      await p.waitForSelector('#startdlg', { state: 'hidden' });
      await settle();
      assert.deepStrictEqual(await st('s.errors'), [], key);
    }
    // The wire list came along as data.
    await p.click('[data-act=new]');
    await p.click('[data-maker=wire]');
    await p.fill('[data-m=ids]', 'X1:08-11, L1, PE, 100-20');
    await p.waitForFunction(() => document.querySelector('#makeinfo').textContent.startsWith('7 wires, 14 labels'));
    await p.click('#makeok');
    await p.waitForFunction(() => /7.* of 7 records/.test(document.querySelector('#datapanel').textContent));
    assert.deepStrictEqual(await st('s.data.rows.map((r) => r[0])'), ['X1:08', 'X1:09', 'X1:10', 'X1:11', 'L1', 'PE', '100-20']);
  });

  await test('makers: chemical label rules, and ribbons and cut lines for the SMS-R1', async () => {
    const rules = await p.evaluate(async () => {
      const { classify, parseCodes } = await import('/makers.js');
      const book = await (await fetch('/hp/en.json')).json();
      const c = (s) => { const r = classify(s.split(' ')); return `${r.signal} ${r.pictograms.join(' ')}`; };
      const known = Object.keys(book.H).filter((k) => /^H\d{3}$/.test(k) && !classify([k]).signal);
      return [c('H225 H319 H336'), c('H314 H315 H319 H335'), c('H301 H302 H411'), c('H334 H317 H319'), c('H318 H315'), c('H300+H310'), c('H360FD'), known.join(' '), parseCodes('h225, p305 + P351+p338', book).map((x) => x[0]).join(' ')];
    });
    assert.deepStrictEqual(rules, ['D GHS02 GHS07', 'D GHS05 GHS07', 'D GHS06 GHS09', 'D GHS08', 'D GHS05', 'D GHS06', 'D GHS08', 'H230 H231 H362 H411 H412 H413', 'H225 P305+P351+P338']);
    await p.click('[data-act=new]');
    await p.click('[data-maker=ghs]');
    await p.fill('[data-m=h]', 'H999');
    await p.waitForFunction(() => document.querySelector('#makeerr').textContent === 'There is no statement H999');
    assert(await p.isDisabled('#makeok'));
    await p.click('#makedlg button[value=cancel]');
    await p.click('#startdlg button[value=cancel]');
    await blank();
    await p.selectOption('[data-l=model]', 'sms-r1');
    await p.click('[data-act=new]');
    await p.click('[data-maker=pipe]');
    await p.selectOption('[data-m=standard]', 'DIN 2403');
    await p.selectOption('[data-m=din]', '4 Flammable gases');
    await p.waitForFunction(() => document.querySelector('#makeinfo').textContent.includes('ribbon colours of the SMS-R1'));
    await p.click('#makeok');
    await p.waitForSelector('#startdlg', { state: 'hidden' });
    await settle();
    assert.deepStrictEqual(await st('[s.label.model, s.errors.length, s.label.objects.filter((o) => o.kind.cut).length, s.sms.cut, s.sms.ribbons.slice().sort().join()]'), ['sms-r1', 0, 1, true, 'Black,Red,Yellow']);
    await shot('maker-sms');
  });

  await test('rough edges: undo by the word, sizes, renaming, several at once, right-click', async () => {
    await template('Machine shop part tag');
    const at = async (fx, fy) => { const b = await p.locator('#paper').boundingBox(); return { x: b.x + b.width * fx, y: b.y + b.height * fy }; };
    const title = await at(0.2, 0.15);
    await p.mouse.click(title.x, title.y);
    // A word typed is one step back, not one for each letter.
    await p.click('[data-k="kind.text"]');
    await p.keyboard.press('End');
    await p.keyboard.type(' today', { delay: 20 });
    assert.equal(await st('s.undo.length'), 1);
    await p.locator('#stage').click({ position: { x: 5, y: 5 } });
    await p.keyboard.press('Control+z');
    assert.equal(await st('s.label.objects.find((o) => o.id === "title").kind.text'), 'PART {part}');
    // A box cannot be inside out, and a label has a size.
    await p.mouse.click(title.x, title.y);
    await p.fill('[data-k="w_mm"]', '-5');
    await p.press('[data-k="w_mm"]', 'Tab');
    assert.equal(await st('s.label.objects.find((o) => o.id === "title").w_mm'), 0.1);
    await p.keyboard.press('Control+z');
    await p.fill('[data-l=width_mm]', '0');
    await p.press('[data-l=width_mm]', 'Tab');
    assert.deepStrictEqual([await st('s.label.width_mm'), await p.inputValue('[data-l=width_mm]')], [100, '100']);
    assert.match(await p.textContent('#status'), /between 1 and 5000 mm/);
    // A variable takes its new name along to where it is used.
    await p.fill('#vars input >> nth=0', 'partno');
    await p.press('#vars input >> nth=0', 'Tab');
    await settle();
    assert.deepStrictEqual(await st('[s.label.objects.find((o) => o.id === "title").kind.text, s.label.objects.find((o) => o.id === "qr").kind.data, s.warnings.length]'), ['PART {partno}', '{partno};{sn}', 0]);
    await p.fill('#vars input >> nth=0', 'sn');
    await p.press('#vars input >> nth=0', 'Tab');
    assert.equal(await st('s.label.variables[0].name'), 'partno', 'no two variables with one name');
    // Several objects: one size for all texts, and a lock.
    await p.keyboard.press('Control+a');
    await p.fill('#multisize', '7');
    assert.deepStrictEqual(await st('[...new Set(s.label.objects.filter((o) => o.kind.type === "text").map((o) => o.kind.size_pt))]'), [7]);
    await p.click('[data-multi=bold]');
    assert(await st('s.label.objects.filter((o) => o.kind.type === "text").every((o) => o.kind.bold)'));
    await shot('several');
    await p.keyboard.press('Control+z');
    await p.keyboard.press('Control+z');
    // A check takes you to its object.
    await p.keyboard.press('Escape');
    await p.mouse.click(title.x, title.y);
    await p.fill('[data-k="kind.text"]', 'A very long line of text that cannot fit in this box at all');
    await p.locator('#stage').click({ position: { x: 5, y: 5 } });
    await p.click('#checks li.go');
    assert.equal(await st('s.sel'), 'title');
    assert.match(await p.textContent('#checks li.go'), /^Text: A very long/);
    // Right-click.
    await p.mouse.click(title.x, title.y, { button: 'right' });
    await p.waitForSelector('#ctxmenu:not([hidden])');
    await shot('right-click');
    await p.click('#ctxmenu button:has-text("Duplicate")');
    assert.equal(await st('s.label.objects.length'), 8);
    assert(await p.isHidden('#ctxmenu'));
    await p.mouse.click(title.x, title.y, { button: 'right' });
    await p.keyboard.press('Escape');
    assert(await p.isHidden('#ctxmenu'));
    // New things fit on a small label, and one object is not "1 objects".
    await blank();
    for (const [k, v] of [['width_mm', '8'], ['height_mm', '4']]) { await p.fill(`[data-l=${k}]`, v); await p.press(`[data-l=${k}]`, 'Tab'); }
    await p.click('[data-add=text]');
    await settle();
    assert.deepStrictEqual(await st('[s.warnings.length, s.label.objects[0].w_mm <= 8, s.label.objects[0].kind.size_pt < 12]'), [0, true, true]);
    assert.match(await p.textContent('#status'), /1 object /);
    assert((await p.locator('#fontlist option').count()) > 1, 'fonts of this computer');
    for (const [k, v] of [['width_mm', '100'], ['height_mm', '50']]) { await p.fill(`[data-l=${k}]`, v); await p.press(`[data-l=${k}]`, 'Tab'); }
  });

  await test('versions and approval: each save is kept, the approved one prints', async () => {
    const at = async (fx, fy) => { const b = await p.locator('#paper').boundingBox(); return { x: b.x + b.width * fx, y: b.y + b.height * fy }; };
    const retitle = async (text) => { const t = await at(0.2, 0.15); await p.mouse.click(t.x, t.y); await p.fill('[data-k="kind.text"]', text); await p.locator('#stage').click({ position: { x: 5, y: 5 } }); };
    const save = async (n) => { await p.keyboard.press('Control+s'); await p.waitForSelector(`#status:has-text("as version ${n}")`); };
    const openShop = async (name) => { await p.click('[data-act=new]'); await p.click(`#shoplabels li:has-text("${name}")`); await p.waitForSelector('#startdlg', { state: 'hidden' }); await settle(); };
    await template('Machine shop part tag');
    const label = await st('s.label');
    assert(await p.isDisabled('[data-act=versions]'), 'a new label has no versions');
    const file = path.join(tmp, 'labels/Stores/Versioned.lfl');
    await api('save_settings', { settings: { ...(await api('get_settings')), labels_dir: path.join(tmp, 'labels') } });
    await api('write_label', { path: file, label: { ...label, name: 'Versioned' } });
    await api('write_label', { path: path.join(tmp, 'labels/Stores/Only a draft.lfl'), label: { ...label, name: 'Only a draft' } });

    // Open it from the labels folder, change it and save: version 2.
    await openShop('Versioned');
    await p.waitForSelector('#status:has-text("version 1")');
    await retitle('SECOND {part}');
    await save(2);
    await retitle('THIRD {part}');
    await save(3);
    await save(3); // nothing changed: no new version

    // The dialog shows what changed, keeps a note and approves.
    await p.click('[data-act=versions]');
    await p.waitForSelector('#verapprove');
    assert.equal(await p.locator('#verlist tr[data-n]').count(), 3);
    assert.match(await p.textContent('#verdiff'), /Text "THIRD \{part\}": changed text/);
    await p.click('#verlist tr[data-n="2"]');
    await p.waitForSelector('#verdiff:has-text("SECOND")');
    await p.fill('#vernote', 'New heading');
    await p.click('#vernotesave');
    await p.waitForSelector('#verlist tr[data-n="2"]:has-text("New heading")');
    await p.click('#verapprove');
    await p.waitForSelector('#verapprove:has-text("Take back the approval")');
    assert.match(await p.textContent('#verstate'), /Version 2 is approved/);
    await shot('versions');

    // Going back to version 1 is unsaved work, and a new version when saved.
    await p.click('#verlist tr[data-n="1"]');
    await p.waitForSelector('#verside:has-text("The first version")');
    await p.click('#veropen');
    await p.waitForSelector('#verdlg', { state: 'hidden' });
    assert.deepStrictEqual(await st('[s.label.objects.find((o) => o.id === "title").kind.text, s.dirty]'), ['PART {part}', true]);
    await save(4);
    assert.equal(await st('s.verText'), 'version 4, not approved (version 2 is)');
    assert.equal((await api('label_versions', { path: file })).versions[3].note, 'Back to version 1');

    // With approval asked for, the print station prints version 2 and no drafts.
    await p.click('[data-act=settings]');
    await p.check('[data-s=require_approval]');
    await p.click('#setsave');
    await p.waitForSelector('#seterr.ok');
    await p.click('#setdlg button[value=cancel]');
    await p.click('[data-act=station]');
    await p.waitForSelector('#stlist button.off:has-text("Only a draft")');
    await p.click('#stlist button:has-text("Versioned")');
    await p.waitForSelector('#stprev svg');
    await p.waitForFunction(() => document.querySelector('#stprev').textContent.includes('SECOND'));
    await p.click('#stlist button:has-text("Only a draft")');
    await p.waitForSelector('#stmsg.err:has-text("not approved")');
    await p.click('#stexit');
    await api('save_settings', { settings: { ...(await api('get_settings')), require_approval: false } });
    refused();
  });

  await test('users: log in, each role sees its own, log out', async () => {
    const file = path.join(tmp, 'labels/Stores/For users.lfl');
    await template('Machine shop part tag');
    await api('save_settings', { settings: { ...(await api('get_settings')), labels_dir: path.join(tmp, 'labels'), require_approval: true } });
    await api('write_label', { path: file, label: { ...(await st('s.label')), name: 'For users' } });
    const add = async (name, role, password) => {
      await p.click('#setusers [data-user=""]');
      await p.fill('#euname', name);
      await p.selectOption('#eurole', role);
      await p.fill('#eupass', password);
      await p.click('#eusave');
    };
    const login = async (name, password) => { await p.waitForSelector('#logindlg[open]'); await p.selectOption('#loginname', name); await p.fill('#loginpass', password); await p.click('#logingo'); };
    const raw = (cmd, args = {}) => p.evaluate(async ([cmd, args]) => { const r = await fetch('/api/' + cmd, { method: 'POST', body: JSON.stringify(args) }); return [r.status, await r.text()]; }, [cmd, args]);

    // The first user must be an administrator, and is logged in at once.
    await p.click('[data-act=settings]');
    await p.waitForSelector('#setusers:has-text("There are no users")');
    await add('Olly', 'operator', '1234');
    await p.waitForSelector('#euerr:has-text("first user must be an administrator")');
    await p.click('#edituserdlg button[value=cancel]');
    await add('Ada', 'admin', 'abc');
    await p.waitForSelector('#euerr:has-text("at least 4")');
    await p.fill('#eupass', 's3cret');
    await p.click('#eusave');
    await p.waitForSelector('#userbtn:has-text("Ada")');
    await add('Olly', 'operator', '1234');
    await p.waitForSelector('#userlist:has-text("Olly")');
    await add('Dan', 'designer', 'pencil');
    await p.waitForSelector('#userlist:has-text("Dan")');
    await shot('users');
    await p.click('#setdlg button[value=cancel]');

    // Log out: nothing works until someone logs in.
    await p.click('#userbtn');
    await p.click('#userout');
    await p.waitForSelector('#logindlg[open]');
    await p.keyboard.press('Escape');
    assert(await p.isVisible('#logindlg'), 'Escape does not get you in');
    assert.deepStrictEqual(await raw('get_settings'), [400, 'Log in first']);
    await login('Olly', 'wrong');
    await p.waitForSelector('#loginerr:has-text("Wrong name or password")');
    await shot('login');

    // The operator gets the print station and nothing else, and cannot print a draft.
    await login('Olly', '1234');
    await p.waitForSelector('#stexit:has-text("Log out Olly")');
    assert(await p.isHidden('[data-act=settings]'));
    assert.deepStrictEqual((await raw('save_settings', { settings: {} }))[1], 'Olly cannot do this. It needs an administrator.');
    assert.deepStrictEqual((await raw('write_label', { path: file, label: await st('s.label') }))[1], 'Olly cannot do this. It needs a designer.');
    await p.click('#stlist button:has-text("For users")');
    await p.waitForSelector('#stmsg.err:has-text("not approved")');

    // The designer changes the label and cannot approve it or open the settings.
    await p.click('#stexit');
    await login('Dan', 'pencil');
    await p.waitForSelector('#userbtn:has-text("Dan")');
    assert(await p.isHidden('#station') && await p.isHidden('[data-act=settings]') && await p.isHidden('[data-act=printers]'));
    await p.click('[data-act=new]');
    await p.click('#shoplabels li:has-text("For users")');
    await p.waitForSelector('#status:has-text("version 1, not approved")');
    const b = await p.locator('#paper').boundingBox();
    await p.mouse.click(b.x + b.width * 0.2, b.y + b.height * 0.15);
    await p.fill('[data-k="kind.text"]', 'BY DAN {part}');
    await p.keyboard.press('Control+s');
    await p.waitForSelector('#status:has-text("as version 2")');
    await p.click('[data-act=versions]');
    await p.waitForSelector('#verapprove');
    assert(await p.isDisabled('#verapprove'));
    assert.match(await p.textContent('#verlist tr[data-n="2"]'), /Dan/);
    await p.click('#verdlg button[value=cancel]');
    // Dan changes his own password.
    await p.click('#userbtn');
    await p.fill('#pwold', 'pencil'); await p.fill('#pwnew', 'marker'); await p.fill('#pwagain', 'marker');
    await p.click('#pwsave');
    await p.waitForSelector('#usererr.ok');
    await p.click('#userout');

    // The administrator approves; now the operator can print it, under their name.
    await login('Ada', 's3cret');
    await p.waitForSelector('#userbtn:has-text("Ada")');
    await p.click('[data-act=versions]');
    await p.click('#verapprove');
    await p.waitForSelector('#verapprove:has-text("Take back the approval")');
    assert.match(await p.textContent('#verlist tr[data-n="2"]'), /Dan.*by Ada/);
    await p.click('#verdlg button[value=cancel]');
    const net = require('net').createServer((c) => c.on('data', () => {})).listen(0, '127.0.0.1');
    await new Promise((r) => net.once('listening', r));
    await api('save_printer', { printer: { name: 'Users test', language: 'zpl', connection: 'tcp', host: '127.0.0.1', port: net.address().port, dpi: 203 }, old_name: '' });
    await p.click('#userbtn');
    await p.click('#userout');
    await login('Olly', '1234');
    await p.click('#stlist button:has-text("For users")');
    await p.waitForSelector('#stgo');
    await p.fill('#stform [data-p]', 'X-1');
    await p.selectOption('#stprinter', 'Users test');
    await p.click('#stgo');
    await p.waitForSelector('#stmsg.ok');
    const last = (await api('print_history'))[0];
    assert.deepStrictEqual([last.label, last.by, last.version], ['For users', 'Olly', '2']);

    // Remove the users again: everything is open as before.
    await p.click('#stexit');
    await login('Ada', 's3cret');
    await p.waitForSelector('#userbtn:has-text("Ada")');
    await api('delete_printer', { name: 'Users test' });
    net.close();
    await p.click('[data-act=settings]');
    for (const name of ['Dan', 'Olly', 'Ada']) {
      await p.click(`#setusers [data-user="${name}"]`);
      await p.click('#eudel');
      await p.waitForFunction((n) => !document.querySelector('#userlist').textContent.includes(n), name);
    }
    assert(await p.isHidden('#userbtn') && await p.isHidden('#logindlg'));
    await p.uncheck('[data-s=require_approval]');
    await p.click('#setsave');
    await p.waitForSelector('#seterr.ok');
    await p.click('#setdlg button[value=cancel]');
    assert.deepStrictEqual((await api('session')).users, []);
    refused();
  });

  await test('tables and lists', async () => {
    await blank();
    await p.click('[data-add=table]');
    await p.fill('[data-k=tablecells]', 'Part | Qty\nBolt M6 x 20 | 12\nNut M6\t12');
    await p.fill('[data-k=tablewidths]', '3 1');
    await p.fill('[data-k=tablealigns]', 'l r');
    await p.check('[data-k=headfill]');
    await settle();
    assert.deepStrictEqual(await st('(({ rows, col_widths, aligns, header_fill }) => [rows, col_widths, aligns, header_fill])(s.label.objects[0].kind)'),
      [[['Part', 'Qty'], ['Bolt M6 x 20', '12'], ['Nut M6', '12']], [3, 1], ['left', 'right'], '#000000']);
    assert.match(await p.textContent('#objlist'), /Table: Part, Qty/);
    const svg = () => p.innerHTML('#paper');
    assert((await svg()).includes('>Bolt M6 x 20<') && (await svg()).includes('text-anchor="end"'));
    assert.equal(await st('s.warnings.length'), 0);
    await p.selectOption('[data-k="kind.grid"]', 'none');
    await settle();
    assert(await p.isHidden('[data-k="kind.line_mm"]'));
    await p.keyboard.press('Control+z');
    // A text becomes a list.
    await p.click('[data-add=text]');
    await p.fill('[data-k="kind.text"]', 'Wear gloves\nKeep dry');
    await p.selectOption('[data-k="kind.list"]', 'bullet');
    await settle();
    assert.equal(((await svg()).match(/•/g) || []).length, 2);
    assert(await p.isHidden('[data-k="kind.align"]'));
    await p.selectOption('[data-k="kind.list"]', 'number');
    await settle();
    assert((await svg()).includes('>2.<'));
    await template('Box contents');
    assert.equal(await st('s.warnings.length'), 0);
    await shot('table');
  });

  await test('sides and batches: the back, header and end labels have their own design', async () => {
    await blank();
    await p.click('[data-add=text]');
    await p.fill('[data-k="kind.text"]', 'Label {batch_pos} of {batch_labels}');
    await settle();
    assert(await p.isHidden('#parts'));
    const svg = () => p.innerHTML('#svghost');
    assert((await svg()).includes('Label 1 of 1'));
    await p.click('#partspick');
    await p.check('#sbtwo');
    await p.check('#sbhead');
    await p.selectOption('#sbsplit', 'count');
    await p.fill('#sbcount', '2');
    await p.press('#sbcount', 'Tab');
    await settle();
    await shot('batches');
    await p.click('#partsdlg button[value=cancel]');
    assert.deepStrictEqual(await p.$$eval('#parts button', (l) => l.map((b) => b.textContent)), ['Front', 'Back', 'Header label']);
    assert.equal(await p.inputValue('#partsname'), 'Both sides, batches of 2, header');
    // The header label is empty until something is put on it.
    await p.click('#parts [data-part=header]');
    await settle();
    assert.equal(await p.locator('#objlist li').count(), 0);
    assert(!(await svg()).includes('Label 1'));
    await p.click('[data-add=text]');
    await p.fill('[data-k="kind.text"]', 'Box {batch_no} of {batch_of}, {batch_labels} labels');
    await settle();
    assert((await svg()).includes('Box 1 of 1, 1 labels'));
    await p.click('#parts [data-part=back]');
    await p.click('[data-add=rect]');
    await p.click('[data-add=text]');
    await p.fill('[data-k="kind.text"]', 'Back');
    await settle();
    assert.deepStrictEqual(await st('s.label.objects.map((o) => o.part || "")'), ['', 'header', 'back', 'back']);
    // Select all, copy and paste stay on the part that is open.
    await p.click('#stage', { position: { x: 5, y: 5 } });
    await p.keyboard.press('Control+a');
    assert.equal(await st('s.multi.size'), 2);
    await p.keyboard.press('Control+c');
    await p.click('#parts [data-part=""]');
    await settle();
    assert.equal(await st('s.multi.size'), 0);
    assert.equal(await p.locator('.hit').count(), 1);
    await p.keyboard.press('Control+v');
    await settle();
    assert.deepStrictEqual(await st('s.label.objects.slice(4).map((o) => o.part || "")'), ['', '']);
    await p.keyboard.press('Control+z');
    assert.equal(await st('s.label.objects.length'), 4);
    assert.deepStrictEqual(await st('s.warnings'), []);
    await shot('sides');

    // Five labels are three batches. This printer prints one side at a time.
    printed = '';
    await p.click('[data-act=print]');
    await p.selectOption('#pprinter', 'Shop Godex');
    await p.fill('#pqty', '5');
    await settle();
    assert.match(await p.textContent('#pbatch'), /^3 batches, each with a header label: 3 labels more\. This printer prints one side: the back of each label comes out as the next label\.$/);
    assert((await p.innerHTML('#pfirst')).includes('Label 1 of 2') && (await p.innerHTML('#plast')).includes('Label 1 of 1'));
    await shot('print-batches');
    await p.click('#pgo');
    await p.waitForSelector('#status:has-text("Printed 5 labels")', { timeout: 8000 });
    await wait(300);
    assert.equal(printed.match(/\^L[\r\n]/g).length, 3 + 5 + 5);
    // The print dialog gets a front and a back for every page.
    await p.evaluate(() => { window.print = () => { window.printedPages = document.querySelectorAll('#printroot .page').length; }; });
    await p.click('[data-act=print]');
    await p.selectOption('#pprinter', '');
    await p.fill('#pqty', '2');
    await settle();
    assert.match(await p.textContent('#pbatch'), /^1 batch, each with a header label: 1 label more\. Both sides: choose two-sided printing in the print dialog\.$/);
    await p.click('#pgo');
    await p.waitForSelector('#status:has-text("Sent 2 labels")');
    assert.equal(await p.evaluate(() => window.printedPages), 6);
    assert.equal((await api('print_history'))[0].count, 2);

    // A label with more than a front is saved as format 2; without, the parts go away.
    const [file] = await Promise.all([p.waitForEvent('download'), p.click('[data-act=save]')]);
    assert.equal(JSON.parse(fs.readFileSync(await file.path(), 'utf8')).schema, 2);
    await p.click('#parts [data-part=back]');
    await p.click('#partspick');
    await p.uncheck('#sbtwo');
    await p.uncheck('#sbhead');
    await settle();
    await p.click('#partsdlg button[value=cancel]');
    assert(await p.isHidden('#parts'));
    assert.equal(await st('s.part'), '');
    assert.equal(await p.locator('.hit').count(), 1);
    // The two templates with more than a front have nothing to fix on any part.
    for (const [name, part, has] of [['Parts in batches', 'header', 'BAG 1 OF 1'], ['Hang tag', 'back', 'Handling']]) {
      await template(name);
      await p.click(`#parts [data-part=${part}]`);
      await settle();
      assert((await svg()).includes(has), name);
      assert.deepStrictEqual(await st('[...s.errors, ...s.warnings]'), [], name);
    }
  });

  await test('a page of a PDF becomes a picture', async () => {
    // A PDF as other programs make them: two pages with text in a font, a drawing and a photo.
    const maker = await context.newPage();
    await maker.setContent(`<style>@page { size: 80mm 40mm; margin: 0 } body { margin: 0; font-family: serif } section { height: 40mm; padding: 4mm; box-sizing: border-box; break-after: page }</style>
      <section><h1 style="margin:0">Page one</h1></section>
      <section><b style="font-size:20pt">DRAWING 4711</b><svg width="60" height="40" style="display:block"><circle cx="20" cy="20" r="18" fill="none" stroke="black" stroke-width="3"/></svg>
      <img width="40" height="40" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFUlEQVR4nGP8z8DAwMDAxMDAwMDAAAANHQEDasKb6QAAAABJRU5ErkJggg=="></section>`);
    const file = path.join(tmp, 'drawing.pdf');
    await maker.pdf({ path: file, width: '80mm', height: '40mm', printBackground: true });
    await maker.close();
    // A blank label keeps the size of the label before it; this one has room for the page.
    await template('Box contents');
    await blank();
    await p.setInputFiles('#imagefile', file);
    await p.waitForSelector('#pdfdlg[open] #pdfview img');
    assert.equal(await p.textContent('#pdfof'), 'of 2');
    await p.fill('#pdfpage', '2');
    await p.waitForFunction(() => atob(document.querySelector('#pdfview img').src.split(',')[1]).length > 500);
    await p.fill('#pdfpage', '2');
    await wait(400);
    await p.click('#pdfok');
    await p.waitForFunction(async () => { const { state } = await import('/core.js'); return state.label.objects.length === 1; });
    await settle();
    const o = await st('(({ name, w_mm, h_mm, kind }) => [name, Math.round(w_mm), Math.round(h_mm), kind.type, kind.data_uri.slice(0, 26)])(s.label.objects[0])');
    assert.deepStrictEqual(o, ['drawing', 80, 40, 'image', 'data:image/svg+xml;base64,']);
    assert.equal(await st('s.warnings.length'), 0);
    await shot('pdf');
    // Not a PDF at all.
    const bad = path.join(tmp, 'bad.pdf');
    fs.writeFileSync(bad, 'hello');
    await p.setInputFiles('#imagefile', bad);
    await p.waitForSelector('#status.err:has-text("not a PDF")');
    refused();
  });

  await test('exports: PNG, PDF, SVG and saving', async () => {
    await template('Asset tag');
    for (const [f, head] of [['png', '\x89PNG'], ['pdf', '%PDF'], ['svg', '<svg'], ['svgcut', '<svg']]) {
      const [d] = await Promise.all([p.waitForEvent('download'), p.selectOption('#exportfmt', f)]);
      assert(fs.readFileSync(await d.path()).toString('latin1').startsWith(head), f);
    }
    const [d] = await Promise.all([p.waitForEvent('download'), p.keyboard.press('Control+s')]);
    assert.equal(JSON.parse(fs.readFileSync(await d.path())).schema, 1);
    assert.equal(await st('s.dirty'), false);
  });

  await test('unsaved work comes back after a crash', async () => {
    await p.click('[data-add=rect]');
    await p.fill('[data-l=name]', 'Half done');
    await p.press('[data-l=name]', 'Tab');
    await wait(1900);
    await p.reload();
    await wait(600);
    assert.deepStrictEqual(await st('[s.label.name, s.dirty]'), ['Half done', true]);
  });

  await browser.close();
  printer.close();
  server.kill();
  if (!failed) fs.rmSync(tmp, { recursive: true, force: true });
  console.log(failed ? `${failed} failed` : 'All passed');
  process.exit(failed ? 1 : 0);
})();
