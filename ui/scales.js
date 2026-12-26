// LabelForge weighing scales: setting them up, and weighing for a label.
// Free software under the GNU AGPL v3 or later.

import { $, $$, ask, call, esc, state, why } from './core.js';

// ---------- weighing for a label ----------
/** The variables of a label that take their value from a scale. */
export const weighed = (label) => label.variables.filter((v) => v.source === 'prompt' && v.rules?.scale);
/** The field for a weight, with a button to weigh now. */
export function weightField(v, text) {
  const r = v.rules;
  return `<label>${text} <span class="row"><input data-p="${esc(v.name)}" data-scale="${esc(r.scale)}" data-unit="${esc(r.scale_unit || '')}" data-dec="${r.scale_decimals ?? ''}" placeholder="weighed when you print" autocomplete="off"><button type="button" class="small" data-weigh>Weigh</button></span></label>`;
}
async function weigh(input) {
  const d = input.dataset;
  const r = await call('read_scale', { name: d.scale, unit: d.unit, decimals: d.dec === '' ? null : +d.dec });
  input.value = r.text;
  input.dispatchEvent(new Event('input', { bubbles: true }));
}
/** Weigh for every weight field in `el` that is still empty. */
export async function weighAll(el) {
  for (const input of $$('[data-scale]', el)) if (!input.value.trim()) await weigh(input);
}
/** For a preview: a sample weight where nothing was weighed yet. */
export function withSamples(label, inputs) {
  const out = { ...inputs };
  for (const v of weighed(label)) if (!(out[v.name] || '').trim()) out[v.name] = v.default || '0';
  return out;
}
document.addEventListener('click', async (e) => {
  const b = e.target.closest('[data-weigh]');
  if (!b) return;
  const input = b.previousElementSibling;
  b.disabled = true;
  input.value = '';
  input.placeholder = 'weighing…';
  try { await weigh(input); } catch (err) { input.placeholder = why(err); }
  b.disabled = false;
});

// ---------- settings ----------
// [key, name, what the scale is asked with, serial settings from the maker's manual]
const KINDS = [
  ['mt', 'Mettler Toledo (MT-SICS)', 'SI\\r\\n', {}],
  ['and', 'A&D and scales that answer the same way', 'Q\\r\\n', { data_bits: 7, parity: 'even' }],
  ['ohaus', 'Ohaus', 'IP\\r\\n', { data_bits: 8, parity: '' }],
  ['self', 'It sends by itself (print key, or all the time)', '', {}],
  ['other', 'Another scale that must be asked', null, {}],
];
const BASE = { name: '', connection: 'tcp', host: '', port: 0, device: '', baud: 9600, data_bits: 8, parity: '', stop_bits: 1, flow: '', ask: '', stable_only: true, timeout_s: 5 };
let set = null, cur = null, oldName = '', kind = 'mt', ports = [];
const kindOf = (s) => (KINDS.find((k) => k[2] === s.ask) || KINDS[4])[0];
const summary = (s) => `${s.connection === 'serial' ? `${s.device || 'no port'}, ${s.baud} baud` : `${s.host || 'no address'}:${s.port}`}, ${s.ask ? `asked with ${s.ask}` : 'sends by itself'}`;

/** The list of scales in the settings dialog. */
export function renderScales(settings) {
  set = settings;
  const list = set.scales || [];
  $('#setscales').innerHTML = `<p class="hint">A label can take a weight from a scale: give a variable the source "Ask when printing" and choose the scale in its input rules. Labels that do not name a scale use the first one.</p>
    ${list.map((s, i) => `<label>${esc(s.name)} <span class="row"><input readonly value="${esc(summary(s))}"><button type="button" class="small" data-scale-edit="${i}">Change…</button></span></label>`).join('')}
    <div class="btnrow"><button type="button" class="small" id="scaleadd">Add a scale…</button></div>`;
  $('#scaleadd').onclick = () => open(null);
}
$('#setscales').addEventListener('click', (e) => { const i = e.target.dataset.scaleEdit; if (i !== undefined) open(set.scales[+i]); });

function fields() {
  const s = cur;
  const inp = (label, key, type = 'text', extra = '') => `<label>${label} <input type="${type}" data-sc="${key}" value="${esc(s[key] ?? '')}" ${extra}></label>`;
  const sel = (label, key, opts) => `<label>${label} <select data-sc="${key}">${opts.map(([v, t]) => `<option value="${esc(v)}" ${String(s[key]) === String(v) ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
  let h = inp('Name', 'name', 'text', 'placeholder="e.g. Bench scale"');
  h += `<label>Scale <select id="sckind">${KINDS.map(([k, t]) => `<option value="${k}" ${k === kind ? 'selected' : ''}>${t}</option>`).join('')}</select></label>`;
  if (kind === 'other') h += inp('Ask with', 'ask', 'text', 'placeholder="e.g. W\\r\\n"') + '<p class="hint">What the scale wants to be sent, from its manual. Write \\r for carriage return, \\n for line feed, \\x05 for other codes.</p>';
  h += sel('Connection', 'connection', [['tcp', 'Network'], ['serial', 'Serial port (RS-232, USB)']]);
  if (s.connection === 'serial') {
    h += `<label>Port <span class="row"><input data-sc="device" value="${esc(s.device)}" list="scports" placeholder="COM3, /dev/ttyUSB0"><datalist id="scports">${ports.map((p) => `<option value="${esc(p)}">`).join('')}</datalist></span></label>`;
    h += sel('Speed', 'baud', [1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200].map((b) => [b, `${b} baud`]));
    h += sel('Data bits', 'data_bits', [[8, '8'], [7, '7']]) + sel('Parity', 'parity', [['', 'None'], ['even', 'Even'], ['odd', 'Odd']]);
    h += sel('Stop bits', 'stop_bits', [[1, '1'], [2, '2']]) + sel('Handshake', 'flow', [['', 'None'], ['xonxoff', 'Xon/Xoff'], ['rtscts', 'RTS/CTS']]);
    h += '<p class="hint">Speed, data bits, parity and handshake must be the same as in the menu of the scale.</p>';
  } else {
    h += inp('Address', 'host', 'text', 'placeholder="192.168.1.60"') + inp('Port', 'port', 'number', 'min="1" max="65535"');
    h += '<p class="hint">A scale with a network socket, or a serial scale behind a serial-to-network box.</p>';
  }
  h += `<label class="check">Stable only <input type="checkbox" data-sc="stable_only" ${s.stable_only ? 'checked' : ''}></label>`;
  h += '<p class="hint">Waits until the weight has come to rest. A scale that does not say so must send the same weight twice.</p>';
  h += inp('Wait seconds', 'timeout_s', 'number', 'min="1" max="60"');
  h += '<p class="hint">NOT PROVEN on a real scale yet. Press Read now with a known weight on the scale and compare.</p>';
  $('#scfields').innerHTML = h;
}
const msg = (t, ok) => { $('#scerr').textContent = t; $('#scerr').className = ok ? 'ok' : 'err'; };
function open(scale) {
  cur = { ...BASE, ...(scale || { ask: KINDS[0][2] }) };
  oldName = scale ? scale.name : '';
  kind = kindOf(cur);
  msg('', true);
  fields();
  $('#scdel').hidden = !scale;
  $('#scaledlg').showModal();
  call('serial_ports').then((p) => { ports = p; if (cur.connection === 'serial') fields(); }).catch(() => {});
}
$('#scfields').addEventListener('change', (e) => {
  if (e.target.id === 'sckind') {
    kind = e.target.value;
    const k = KINDS.find((x) => x[0] === kind);
    if (k[2] !== null) cur.ask = k[2];
    else if (kindOf(cur) !== 'other') cur.ask = '';
    Object.assign(cur, k[3]);
    fields();
    return;
  }
  const k = e.target.dataset.sc;
  if (!k) return;
  let v = e.target.type === 'checkbox' ? e.target.checked : e.target.value.trim();
  if (e.target.type === 'number' || ['baud', 'data_bits', 'stop_bits'].includes(k)) v = parseInt(v, 10) || 0;
  cur[k] = v;
  if (k === 'connection') fields();
});
async function reload() {
  const s = await call('get_settings');
  set.scales = s.scales;
  state.scales = s.scales.map((x) => x.name);
  renderScales(set);
}
$('#scsave').onclick = async () => {
  try {
    if (kind === 'other' && !cur.ask) throw new Error('Say what the scale is asked with, or choose "It sends by itself"');
    await call('save_scale', { scale: cur, old_name: oldName });
    await reload();
    $('#scaledlg').close();
  } catch (e) { msg(why(e)); }
};
$('#scdel').onclick = async () => {
  if (!(await ask(`Delete the scale '${oldName}'?`))) return;
  try { await call('delete_scale', { name: oldName }); await reload(); $('#scaledlg').close(); } catch (e) { msg(why(e)); }
};
$('#sctest').onclick = async () => {
  msg(cur.ask ? 'Weighing…' : 'Waiting for the scale to send…', true);
  try {
    const r = await call('test_scale', { scale: cur });
    msg(`${r.text} ${r.unit}${r.stable === true ? ', stable' : r.stable === false ? ', moving' : ''}. The scale sent: ${r.raw}`, true);
  } catch (e) { msg(why(e)); }
};
