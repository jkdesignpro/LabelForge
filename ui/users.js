// LabelForge: who is at the computer, logging in and out, and the users in
// the settings. The rules themselves are kept by the core (users.rs); this
// only shows each person what is theirs to use.
// Free software under the GNU AGPL v3 or later.

import { $, $$, ask, call, esc, status, why } from './core.js';

export const session = { users: [], user: null, lock_minutes: 0, approval: false };
const LEVEL = { operator: 1, designer: 2, approver: 3, admin: 4 };
export const ROLES = [
  ['operator', 'Operator', 'prints at the print station'],
  ['designer', 'Designer', 'also makes and changes labels'],
  ['approver', 'Approver', 'also approves labels'],
  ['admin', 'Administrator', 'also settings, printers and users'],
];
const roleName = (r) => ROLES.find((x) => x[0] === r)?.[1] || r;
/** May the person at the computer do what this role may? Without users, yes. */
export const can = (role) => !session.users.length || (!!session.user && LEVEL[session.user.role] >= LEVEL[role]);

let whenIn = () => {};
/** Called each time someone has logged in (also at the start without users). */
export function onLogin(f) { whenIn = f; }

async function load() {
  Object.assign(session, await call('session'));
}
function show() {
  const u = session.user;
  document.body.dataset.role = u ? u.role : '';
  const b = $('#userbtn');
  b.hidden = !u;
  b.textContent = u ? u.name : '';
  b.title = u ? `${roleName(u.role)}. Log out or change your password.` : '';
}

/** Find out who is here; ask when there are users and nobody is logged in. */
export async function signIn() {
  await load();
  show();
  if (!session.users.length || session.user) return;
  const d = $('#logindlg');
  $('#loginname').innerHTML = session.users.map((n) => `<option>${esc(n)}</option>`).join('');
  const last = localStorage.getItem('lf.user');
  if (session.users.includes(last)) $('#loginname').value = last;
  $('#loginpass').value = '';
  $('#loginerr').textContent = '';
  if (!d.open) d.showModal();
  $('#loginpass').focus();
  await new Promise((done) => { d.addEventListener('close', done, { once: true }); });
  show();
}
// The window is of no use to someone who is not logged in.
$('#logindlg').addEventListener('cancel', (e) => e.preventDefault());
$('#loginform').addEventListener('submit', async (e) => {
  e.preventDefault();
  const go = $('#logingo');
  go.disabled = true;
  try {
    session.user = await call('login', { name: $('#loginname').value, password: $('#loginpass').value });
    localStorage.setItem('lf.user', session.user.name);
    $('#logindlg').close();
  } catch (err) {
    $('#loginerr').textContent = why(err);
    $('#loginpass').select();
  }
  go.disabled = false;
});

export async function logOut() {
  await call('logout').catch(() => {});
  for (const d of $$('dialog[open]')) if (d.id !== 'logindlg') d.close();
  await signIn();
  touched = Date.now();
  await whenIn();
}

// ---------- the person's own dialog ----------
$('#userbtn').onclick = () => {
  const u = session.user;
  $('#userwho').textContent = `${u.name}: ${roleName(u.role)}, ${ROLES.find((x) => x[0] === u.role)[2]}.`;
  for (const id of ['#pwold', '#pwnew', '#pwagain']) $(id).value = '';
  $('#usererr').textContent = '';
  $('#userdlg').showModal();
};
$('#userout').onclick = () => { $('#userdlg').close(); logOut(); };
$('#pwsave').onclick = async () => {
  const m = $('#usererr');
  m.className = 'err';
  try {
    if ($('#pwnew').value !== $('#pwagain').value) throw new Error('The two new passwords are not the same');
    await call('change_password', { old: $('#pwold').value, new: $('#pwnew').value });
    for (const id of ['#pwold', '#pwnew', '#pwagain']) $(id).value = '';
    m.className = 'ok';
    m.textContent = 'Your password is changed.';
  } catch (e) { m.textContent = why(e); }
};

// ---------- log out when nobody is there ----------
let touched = Date.now();
for (const type of ['pointerdown', 'keydown', 'wheel']) window.addEventListener(type, () => { touched = Date.now(); }, true);
setInterval(() => {
  if (session.user && session.lock_minutes > 0 && !$('#logindlg').open && Date.now() - touched > session.lock_minutes * 60000) logOut();
}, 5000);

// ---------- users in the settings ----------
let list = [];
let editing = null; // name of the user in the dialog, '' = a new one
export async function renderUsers(set) {
  const box = $('#setusers');
  const row = (k, name, hint) => `<label>${name} <span class="row"><input data-s="${k}" value="${esc(set[k] || '')}" placeholder="the settings folder of this computer"></span></label><p class="hint">${hint}</p>`;
  try { list = session.users.length ? await call('list_users') : []; } catch (e) { list = []; }
  box.innerHTML = `<div id="userlist">${list.map((u) => `<div class="rule"><span><b>${esc(u.name)}</b><small>${roleName(u.role)}</small></span><button type="button" class="small" data-user="${esc(u.name)}">Change…</button></div>`).join('')}</div>
    <p class="hint">${list.length ? 'Everyone logs in with their own password, and sees only what is theirs to do.' : 'There are no users: everyone who opens LabelForge can do everything. The first user must be an administrator.'}
      <button type="button" class="small" data-user="">Add a user…</button></p>
    ${row('users_dir', 'Users folder', 'Point several computers at one shared folder and they have the same users.')}
    <label>Log out after <span class="row"><input type="number" min="0" max="600" data-s="lock_minutes" value="${set.lock_minutes || 0}"> minutes without use (0 = never)</span></label>`;
}
$('#setusers').addEventListener('click', (e) => {
  const name = e.target.dataset.user;
  if (name === undefined) return;
  editing = name;
  const u = list.find((x) => x.name === name) || { name: '', role: list.length ? 'operator' : 'admin' };
  $('#edituserfields').innerHTML = `<label>Name <input id="euname" value="${esc(u.name)}" autocomplete="off"></label>
    <label>Role <select id="eurole">${ROLES.map(([v, n, what]) => `<option value="${v}" ${v === u.role ? 'selected' : ''}>${n}: ${what}</option>`).join('')}</select></label>
    <label>Password <input id="eupass" type="password" autocomplete="new-password" placeholder="${name ? 'leave empty to keep it' : 'at least 4 characters'}"></label>`;
  $('#eudel').hidden = !name;
  $('#euerr').textContent = '';
  $('#edituserdlg').showModal();
  $('#euname').focus();
});
async function after() {
  $('#edituserdlg').close();
  await load();
  show();
  document.dispatchEvent(new Event('lf-users'));
}
$('#eusave').onclick = async () => {
  try {
    await call('save_user', { old: editing, name: $('#euname').value, role: $('#eurole').value, password: $('#eupass').value });
    await after();
    status(`Saved the user ${$('#euname').value.trim()}`);
  } catch (e) { $('#euerr').textContent = why(e); }
};
$('#eudel').onclick = async () => {
  try {
    if (!(await ask(`Remove the user ${editing}?`))) return;
    await call('delete_user', { name: editing });
    await after();
    // Whoever removed themselves is out.
    if (session.users.length && !session.user) logOut();
  } catch (e) { $('#euerr').textContent = why(e); }
};
