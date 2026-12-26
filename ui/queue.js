// LabelForge print queue (jobs that wait for a printer) and email alerts.
// Free software under the GNU AGPL v3 or later.

import { $, ask, call, esc, state, why } from './core.js';
import { can } from './users.js';

const plural = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;

// ---------- the queue ----------
let jobs = [];
function show() {
  const n = jobs.length;
  const badge = $('#queuecount');
  badge.hidden = !n;
  badge.textContent = n;
  badge.title = n ? `${plural(n, 'print job')} waiting for a printer` : '';
  const box = $('#queuelist');
  if (!n) { box.innerHTML = ''; return; }
  const design = can('designer');
  const others = (w) => state.printers.filter((p) => p.name !== w.printer).map((p) => `<option>${esc(p.name)}</option>`).join('');
  box.innerHTML = `<h3>Waiting for a printer</h3>
    <div class="datapreview"><table><thead><tr><th>Since</th><th>Label</th><th>Printer</th><th>By</th><th>Labels</th><th>Why</th><th></th></tr></thead><tbody>${jobs.map((w) => `<tr class="${w.failed ? 'stuck' : ''}">
      <td>${esc(w.time)}</td><td title="${esc(w.file)}">${esc(w.label || 'A label')}</td><td>${esc(w.printer)}</td><td>${esc(w.by)}</td><td>${w.count}</td>
      <td class="why" title="${esc(w.reason)}">${w.failed ? 'Cannot print as it is: ' : ''}${esc(w.reason)}</td>
      <td><button type="button" class="small" data-qnow="${esc(w.id)}">Print now</button>${design ? `<select class="small" data-qmove="${esc(w.id)}" title="Print it on another printer"><option value="">Move to…</option>${others(w)}</select><button type="button" class="small" data-qdel="${esc(w.id)}">Remove</button>` : ''}</td></tr>`).join('')}</tbody></table></div>
    <p class="hint">These print by themselves, in this order, as soon as their printer works again. A job that cannot print as it is waits until you press Print now, move it or remove it.</p>`;
}
/** Read the queue again and show it. */
export async function refreshQueue() {
  try { jobs = await call('queue_list'); } catch (e) { jobs = []; }
  show();
  return jobs;
}
async function act(fn) {
  const before = jobs.length;
  $('#histerr').textContent = '';
  try { jobs = await fn(); } catch (e) { $('#histerr').textContent = why(e); await refreshQueue(); }
  show();
  // Something printed: it is in the history now.
  if (jobs.length < before) document.dispatchEvent(new Event('lf-queue'));
}
$('#queuelist').addEventListener('click', async (e) => {
  const { qnow, qdel } = e.target.dataset;
  if (qnow) {
    e.target.disabled = true;
    await act(() => call('queue_retry', { id: qnow }));
    const w = jobs.find((x) => x.id === qnow);
    if (w && !$('#histerr').textContent) $('#histerr').textContent = `Still waiting. ${w.reason}`;
  }
  if (qdel) {
    const w = jobs.find((x) => x.id === qdel);
    if (w && await ask(`Remove '${w.label || 'the label'}' (${plural(w.count, 'label')} for ${w.printer}) from the queue? It is then not printed.`)) await act(() => call('queue_remove', { id: qdel }));
  }
});
$('#queuelist').addEventListener('change', async (e) => {
  const id = e.target.dataset.qmove;
  if (id && e.target.value) await act(() => call('queue_move', { id, printer: e.target.value }));
});
// Jobs can go into the queue from Odoo, a watched folder or another computer.
setInterval(() => { if (!document.hidden) refreshQueue(); }, 20000);

// ---------- email alerts ----------
const SECURITY = [['', 'STARTTLS (usual, port 587)'], ['tls', 'TLS from the start (port 465)'], ['none', 'Not encrypted (port 25)']];
const PORT = { '': 587, tls: 465, none: 25 };
/** The email part of the settings dialog. */
export function renderMail(set) {
  const m = (set.mail ||= {});
  const inp = (label, key, extra = '') => `<label>${label} <input data-mail="${key}" value="${esc(m[key] ?? '')}" ${extra}></label>`;
  const check = (label, key) => `<label class="check">${label} <input type="checkbox" data-mail="${key}" ${m[key] ? 'checked' : ''}></label>`;
  $('#setmail').innerHTML = `${check('Send emails', 'on')}
    <p class="hint">An email when printing needs a person. At most one about the same thing in ten minutes.</p>
    ${inp('Mail server', 'host', 'placeholder="smtp.example.com"')}
    <label>Security <select data-mail="security">${SECURITY.map(([v, t]) => `<option value="${v}" ${v === (m.security || '') ? 'selected' : ''}>${t}</option>`).join('')}</select></label>
    <label>Port <input type="number" min="0" max="65535" data-mail="port" value="${m.port || ''}" placeholder="${PORT[m.security || '']}"></label>
    ${inp('User name', 'user', 'placeholder="empty = no log-in" autocomplete="off"')}
    <label>Password <input id="mailpass" type="password" autocomplete="new-password" placeholder="${set.defaults.mail_password ? 'leave empty to keep the saved one' : ''}"></label>
    ${inp('From', 'from', 'placeholder="labels@example.com"')}
    ${inp('To', 'to', 'placeholder="one or more addresses, with commas"')}
    ${check('A print fails', 'failed')}
    <p class="hint">When a print that nobody watches is not printed: from Odoo, a watched folder or another program.</p>
    <label>Waiting longer than <span class="row"><input type="number" min="0" data-mail="waiting_minutes" value="${m.waiting_minutes || 0}"><span>minutes (0 = never)</span></span></label>
    <p class="hint">When a job has waited this long for its printer. Jobs wait when "Jobs wait" is ticked for their printer.</p>
    ${check('Backup printed', 'backup')}
    <p class="hint">When a printer could not print and its backup printer did.</p>
    <div class="btnrow"><button type="button" class="small" id="mailtest">Send a test email</button><span id="mailmsg" class="hint"></span></div>
    <p class="hint">The password is kept in the keychain of this computer, not in the settings file. NOT PROVEN against a real mail server yet: send a test email.</p>`;
  $('#mailtest').onclick = async () => {
    const msg = $('#mailmsg');
    msg.className = 'hint'; msg.textContent = 'Sending…';
    try { msg.textContent = await call('test_mail', { mail: set.mail, password: $('#mailpass').value }); msg.className = 'ok'; } catch (e) { msg.textContent = why(e); msg.className = 'err'; }
  };
}
$('#setmail').addEventListener('change', (e) => {
  const k = e.target.dataset.mail;
  if (!k || !mailSet) return;
  const v = e.target.type === 'checkbox' ? e.target.checked : e.target.value.trim();
  mailSet.mail[k] = k === 'port' || k === 'waiting_minutes' ? Math.max(0, parseInt(v, 10) || 0) : v;
  if (k === 'security') $('[data-mail="port"]').placeholder = PORT[v];
});
let mailSet = null;
/** The settings object the email fields write to. */
export function mailFor(set) { mailSet = set; renderMail(set); }
/** Check the email settings and keep a newly typed password. Call before the settings are saved. */
export async function saveMail(set) {
  const m = set.mail || {};
  if (m.on) {
    if (!m.host) throw new Error('Email alerts: give the mail server');
    if (!m.from || !m.to) throw new Error('Email alerts: give the From and To addresses');
    if (!m.failed && !m.waiting_minutes && !m.backup) throw new Error('Email alerts: choose at least one thing to send an email about');
  }
  const p = $('#mailpass').value;
  if (p) await call('mail_password', { password: p });
}
