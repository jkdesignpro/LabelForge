// LabelForge: earlier versions of a label in the labels folder, and approval.
// Free software under the GNU AGPL v3 or later.

import { $, $$, call, esc, state, status, why } from './core.js';
import { can, session } from './users.js';

const real = (p) => !!p && /^(\/|\\\\|[A-Za-z]:[\\/])/.test(p);
let hooks = { open: async () => false };
/** `open(label, path, note)`: put an earlier version in the designer. */
export function setVersionHooks(h) { hooks = h; }

/** What is known about the versions of the open label. */
function blank() { return { kept: false, required: false, versions: [], open: 0 }; }
state.ver = blank();

function tell() {
  const v = state.ver;
  const b = $('[data-act=versions]');
  b.disabled = !v.kept;
  b.title = v.kept ? 'Earlier versions of this label, and approval' : 'Labels in the labels folder (Settings) keep their earlier versions';
  const ok = v.versions.filter((x) => x.approved_at).pop();
  state.verText = !v.kept || !v.open ? '' : `version ${v.open}${v.required || ok ? (ok?.n === v.open ? ', approved' : ok ? `, not approved (version ${ok.n} is)` : ', not approved') : ''}`;
}
/** After a label was opened: look up its versions. */
export async function versionsOpened() {
  state.ver = blank();
  if (real(state.path)) {
    try {
      const r = await call('label_versions', { path: state.path });
      state.ver = { ...r, open: r.versions.length ? r.versions[r.versions.length - 1].n : 0 };
    } catch (e) { /* a folder that is offline: the label still opens */ }
  }
  tell();
}
/** After a save: `v` is the version it became, if versions are kept. */
export async function versionsSaved(v) {
  if (!v) { state.ver = blank(); tell(); return; }
  await versionsOpened();
}
/** The version to write in the print history. */
export const printedVersion = () => (state.dirty || !state.ver.open ? '' : String(state.ver.open));

// ---------- what changed between two versions ----------
const name = (o) => {
  const k = o.kind, t = (k.text ?? k.data ?? k.path ?? '').toString().replace(/\s+/g, ' ').slice(0, 28);
  return `${{ text: 'Text', barcode: 'Barcode', rect: 'Rectangle', ellipse: 'Ellipse', line: 'Line', image: 'Picture', path: 'Shape', table: 'Table' }[k.type] || k.type}${t ? ` "${t}"` : ''}${{ back: ' on the back', header: ' on the header label', tail: ' on the end label' }[o.part] || ''}`;
};
export function changes(from, to) {
  const out = [];
  if (from.width_mm !== to.width_mm || from.height_mm !== to.height_mm) out.push(`Size ${from.width_mm} × ${from.height_mm} mm became ${to.width_mm} × ${to.height_mm} mm`);
  if (from.name !== to.name) out.push(`Name "${from.name}" became "${to.name}"`);
  const old = new Map(from.objects.map((o) => [o.id, o]));
  for (const o of to.objects) {
    const was = old.get(o.id);
    old.delete(o.id);
    if (!was) { out.push(`Added: ${name(o)}`); continue; }
    if (JSON.stringify(was) === JSON.stringify(o)) continue;
    const what = [];
    if (was.x_mm !== o.x_mm || was.y_mm !== o.y_mm) what.push('moved');
    if (was.w_mm !== o.w_mm || was.h_mm !== o.h_mm) what.push('resized');
    const rest = (x) => JSON.stringify({ ...x, x_mm: 0, y_mm: 0, w_mm: 0, h_mm: 0 });
    if (rest(was) !== rest(o)) {
      const keys = [...new Set([...Object.keys(was.kind), ...Object.keys(o.kind)])].filter((k) => JSON.stringify(was.kind[k]) !== JSON.stringify(o.kind[k]));
      what.push(keys.length ? `changed ${keys.slice(0, 4).join(', ').replaceAll('_', ' ')}${keys.length > 4 ? '…' : ''}` : 'changed');
    }
    out.push(`${name(o)}: ${what.join(', ')}`);
  }
  for (const o of old.values()) out.push(`Removed: ${name(o)}`);
  const vars = (l) => JSON.stringify(l.variables || []);
  if (vars(from) !== vars(to)) out.push('Variables changed');
  if (JSON.stringify(from.data_source || null) !== JSON.stringify(to.data_source || null)) out.push('Data source changed');
  const other = (l) => JSON.stringify({ ...l, objects: 0, variables: 0, data_source: 0, name: 0, width_mm: 0, height_mm: 0 });
  if (other(from) !== other(to)) out.push('Label setup changed');
  return out;
}

// ---------- the dialog ----------
let chosen = 0;
const cache = new Map();
const labelOf = async (n) => { if (!cache.has(n)) cache.set(n, await call('read_version', { path: state.path, n })); return cache.get(n); };

function renderList() {
  const v = state.ver;
  const ok = v.versions.filter((x) => x.approved_at).pop();
  $('#verstate').textContent = v.required
    ? ok ? `The print station and other programs print version ${ok.n}.` : 'No version is approved, so the print station and other programs do not print this label.'
    : ok ? `Version ${ok.n} is approved. Approval is not asked for here (Settings), so the newest version prints.` : 'Each save is kept here. The newest version prints.';
  $('#verlist').innerHTML = `<table><thead><tr><th></th><th>Saved</th><th>By</th><th>Note</th><th>Approved</th></tr></thead><tbody>${[...v.versions].reverse().map((x) =>
    `<tr data-n="${x.n}" class="${x.n === chosen ? 'on' : ''}"><td>${x.n}${x.n === v.open && !state.dirty ? ' (open)' : ''}</td><td>${esc(x.at.slice(0, 16))}</td><td>${esc(x.by)}</td><td>${esc(x.note)}</td><td>${x.approved_at ? `${esc(x.approved_at.slice(0, 16))}${x.approved_by ? ' by ' + esc(x.approved_by) : ''}` : ''}</td></tr>`).join('')}</tbody></table>`;
}
async function renderChosen() {
  const v = state.ver.versions.find((x) => x.n === chosen);
  const side = $('#verside');
  if (!v) { side.innerHTML = ''; return; }
  const n = chosen;
  side.innerHTML = '<p class="hint">Reading…</p>';
  try {
    const label = await labelOf(n);
    const before = state.ver.versions.filter((x) => x.n < n).pop();
    const diff = before ? changes(await labelOf(before.n), label) : [];
    const pic = await call('render', { req: { label, inputs: {}, index: 0, outline: false, counters: {}, record: {} } });
    if (n !== chosen) return;
    side.innerHTML = `<div id="verpic">${pic.svg}</div>
      <label>Note <span class="row"><input id="vernote" value="${esc(v.note)}" placeholder="what changed, or why" ${can('designer') ? '' : 'disabled'}><button type="button" class="small" id="vernotesave" ${can('designer') ? '' : 'disabled'}>Keep</button></span></label>
      <h4>${before ? `Changed since version ${before.n}` : 'The first version'}</h4>
      <ul id="verdiff">${before ? (diff.length ? diff.map((d) => `<li>${esc(d)}</li>`).join('') : '<li>Nothing that shows</li>') : ''}</ul>
      <div class="btngrid">
        <button type="button" id="veropen" ${can('designer') ? '' : 'disabled'} title="Puts this version in the designer. It becomes a new version when you save.">Open this version</button>
        <button type="button" id="verapprove" class="${v.approved_at ? '' : 'primary'}" ${can('approver') ? '' : 'disabled title="Needs an approver"'}>${v.approved_at ? 'Take back the approval' : 'Approve'}</button>
      </div>`;
    $('#vernotesave').onclick = () => act('note_version', { note: $('#vernote').value });
    $('#verapprove').onclick = () => act('approve_version', { on: !v.approved_at });
    $('#veropen').onclick = async () => { if (await hooks.open(structuredClone(label), state.path, n)) $('#verdlg').close(); };
  } catch (e) { if (n === chosen) side.innerHTML = `<p class="err">${esc(why(e))}</p>`; }
}
async function act(cmd, args) {
  $('#vererr').textContent = '';
  try {
    state.ver.versions = await call(cmd, { path: state.path, n: chosen, ...args });
    tell();
    renderList();
    await renderChosen();
    document.dispatchEvent(new Event('lf-version'));
  } catch (e) { $('#vererr').textContent = why(e); }
}
export async function openVersions() {
  if (!state.ver.kept) return;
  cache.clear();
  $('#vererr').textContent = state.dirty ? 'The label has changes that are not saved yet. They are not a version until you save.' : '';
  await versionsOpened();
  if (session.users.length && !session.user) return;
  chosen = state.ver.versions.length ? state.ver.versions[state.ver.versions.length - 1].n : 0;
  $('#vertitle').textContent = `Versions of ${state.label.name}`;
  renderList();
  $('#verdlg').showModal();
  await renderChosen();
}
$('#verlist').addEventListener('click', (e) => {
  const n = +(e.target.closest('[data-n]')?.dataset.n || 0);
  if (!n || n === chosen) return;
  chosen = n;
  for (const r of $$('#verlist tr[data-n]')) r.classList.toggle('on', +r.dataset.n === n);
  renderChosen();
});
tell();
