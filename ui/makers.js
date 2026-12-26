// LabelForge makers: answer a few questions and get a finished pipe marker,
// chemical label, safety sign, lockout tag, wire label or terminal strip.
// Free software under the GNU AGPL v3 or later.

import { $, $$, call, catalog, esc, remember, state, status, why } from './core.js';
import { startFrom } from './app.js';
import { GHS } from './ghs.js';
import { SHAPES } from './shapes.js';
import { SYMBOLS } from './symbols.js';
import { ask, bold, label as entry, line, mid, rect, shape, solid, text } from './templates.js';

// ---------- measuring ----------
const pen = document.createElement('canvas').getContext('2d');
/** Width in mm of a text at a size in points. */
function widthOf(t, pt, isBold = true) {
  pen.font = `${isBold ? 'bold ' : ''}100px Helvetica, Arial, sans-serif`;
  return Math.max(...String(t).split('\n').map((l) => pen.measureText(l).width)) * (pt / 100) * 0.35278;
}
// Capitals are 0.72 and a small x is 0.52 of the letter size in Helvetica.
const ptForCapitals = (mm) => mm / 0.72 / 0.35278;
const ptForSmall = (mm) => mm / 0.52 / 0.35278;
const r1 = (v) => Math.round(v * 10) / 10;
const path = (d, x, y, w, h, fill, more = {}) => shape('path', x, y, w, h, { d, ...solid(fill), ...more });
const outline = (key) => SHAPES.find((s) => s[0] === key)[2];
const picture = (svg, name, x, y, size) => ({ x_mm: r1(x), y_mm: r1(y), w_mm: r1(size), h_mm: r1(size), name, kind: { type: 'image', path: '', data_uri: 'data:image/svg+xml;base64,' + btoa(svg) } });
const square = { corner_radius_mm: 0 };
/** A label from its size and objects. */
const label = (...a) => entry(...a).label;
const num = (v, min, max, what) => {
  const n = Number(String(v).replace(',', '.'));
  if (!isFinite(n) || n < min || n > max) throw new Error(`${what} must be between ${min} and ${max}`);
  return n;
};

/** `1-20`, `X1:1-10`, `W01-W12`, `L1, L2, PE` as a list. */
export function expandList(s) {
  const out = [];
  for (const part of s.split(/[,;\n\t]+/).map((x) => x.trim()).filter(Boolean)) {
    // Single letters: A-F.
    const abc = part.match(/^([A-Za-z])\s*(?:-|\.\.)\s*([A-Za-z])$/);
    if (abc && abc[1] < abc[2] && (abc[1] < 'a') === (abc[2] < 'a')) { for (let c = abc[1].charCodeAt(0); c <= abc[2].charCodeAt(0); c++) out.push(String.fromCharCode(c)); continue; }
    const m = part.match(/^(.*?)(\d+)\s*(?:-|\.\.)\s*(.*?)(\d+)$/);
    const [from, to] = m ? [+m[2], +m[4]] : [0, 0];
    // Not a range: a part number such as 100-20, or two different names.
    if (!m || (m[3] && m[3] !== m[1]) || to < from) { out.push(part); continue; }
    if (out.length + to - from > 5000) throw new Error('That is more than 5000 labels');
    for (let n = from; n <= to; n++) out.push(m[1] + String(n).padStart(m[2][0] === '0' ? m[2].length : 0, '0'));
  }
  return out;
}

// ---------- pipe markers ----------
const C = { white: '#ffffff', black: '#000000', yellow: '#ffd100', orange: '#ff6a13', brown: '#7a4a21', green: '#00843d', blue: '#0057b8', red: '#c8102e', gray: '#7c878e', purple: '#6a2c91' };
// Fluid: [background, letters, second colour].
const ASME = {
  'Compressed air': [C.blue, C.white], 'Flammable or oxidizing fluids': [C.yellow, C.black], 'Combustible fluids': [C.brown, C.white], 'Toxic or corrosive fluids': [C.orange, C.black],
  'Water: potable, cooling, boiler feed, other': [C.green, C.white], 'Fire quenching fluids': [C.red, C.white],
  'Your own meaning: purple': [C.purple, C.white], 'Your own meaning: white': [C.white, C.black], 'Your own meaning: gray': [C.gray, C.white], 'Your own meaning: black': [C.black, C.white],
};
const DIN = {
  '1 Water': [C.green, C.white], '2 Steam': [C.red, C.white], '3 Air': ['#8f999f', C.black], '4 Flammable gases': [C.yellow, C.black, C.red], '5 Non-flammable gases': [C.yellow, C.black, C.black],
  '6 Acids': [C.orange, C.black], '7 Alkalis': ['#76539b', C.white], '8 Flammable liquids and solids': [C.brown, C.white, C.red], '9 Non-flammable liquids and solids': [C.brown, C.white, C.black], '0 Oxygen': [C.blue, C.white],
};
// Close screen colours for the BS 4800 paint colours in the standard.
const BS = {
  'Water': ['#1f6b46', C.white], 'Steam': ['#b9b9b4', C.black], 'Oils': ['#6e4028', C.white], 'Gases (not air)': ['#c69348', C.black], 'Acids and alkalis': ['#8d7bab', C.white],
  'Air': ['#8fc3de', C.black], 'Other liquids': [C.black, C.white], 'Electrical and ventilation': ['#ef8023', C.black],
};
const BS_CODE = { 'None': '', 'Red: fire fighting': '#c8102e', 'Yellow: warning': '#ffd100', 'Blue: fresh water': '#0a5ea8', 'Grey: potable, not from the mains': '#8b9196' };
// ASME A13.1: pipe diameter in mm up to, length of colour, letter height.
const PIPE_SIZES = [[33, 200, 13], [61, 200, 19], [170, 300, 32], [254, 600, 64], [Infinity, 800, 89]];

function pipe(v) {
  const od = num(v.od, 1, 5000, 'The pipe diameter');
  const [, least, usual] = PIPE_SIZES.find(([to]) => od <= to);
  const letter = v.letter ? num(v.letter, 3, 200, 'The letter height') : usual;
  const h = Math.max(20, Math.ceil(letter * 1.8));
  const pt = ptForCapitals(letter);
  // Without words: what is in it, so that words and colour always agree.
  const contents = { 'ASME A13.1': v.asme, 'DIN 2403': v.din.slice(2), 'BS 1710': v.bs }[v.standard] || 'Contents';
  const words = (v.words.trim() || contents.replace(/^Your own meaning.*/, 'Contents').replace(/:.*| \(.*/, '')).toUpperCase();
  const wide = widthOf(words, pt) * 1.04 + letter;
  const arrows = { right: [0, 1], left: [1, 0], both: [1, 1], none: [0, 0] }[v.arrow];
  const note = `${letter} mm letters for a pipe of ${od} mm.${od < 19 ? ' A marker does not fit round a pipe this thin: hang it on as a tag.' : ''}`;
  if (v.standard === 'DIN 2403') {
    const [bg, fg, second] = DIN[v.din];
    const tip = h / 2, w = Math.ceil(wide + tip * (arrows[0] + arrows[1]) + letter);
    const at = (x) => (x / w) * 100;
    const body = `M${at(arrows[0] * tip)} 0 L${at(w - arrows[1] * tip)} 0 L${arrows[1] ? 100 : at(w)} ${arrows[1] ? 50 : 0} L${at(w - arrows[1] * tip)} 100 L${at(arrows[0] * tip)} 100 L0 ${arrows[0] ? 50 : 100} ${arrows[0] ? '' : 'L0 0'} Z`;
    const o = [{ ...path(body, 0, 0, w, h, bg), name: 'Marker' }];
    if (second && arrows[1]) o.push({ ...path('M0 0 L100 50 L0 100 Z', w - tip, 0, tip, h, second), name: 'Second colour' });
    if (second && arrows[0]) o.push({ ...path('M100 0 L0 50 L100 100 Z', 0, 0, tip, h, second), name: 'Second colour' });
    o.push(text(arrows[0] * tip + letter / 2, 0, w - tip * (arrows[0] + arrows[1]) - letter, h, words, pt, { ...bold, ...mid, color: fg }));
    return { label: label(`Pipe ${words}`, w, h, o, [], square), cut: [path(body, 0, 0, w, h, '')], note: `${note} DIN 2403 group ${v.din}.` };
  }
  if (v.standard === 'BS 1710') {
    const [bg, fg] = BS[v.bs], codeColour = BS_CODE[v.bscode];
    const side = Math.max(150, wide + letter), code = codeColour ? 100 : 0, w = Math.ceil(side * 2 + code);
    const o = [rect(0, 0, w, h, solid(bg, { radius_mm: 0 }))];
    if (codeColour) o.push({ ...rect(side, 0, code, h, solid(codeColour)), name: 'Code colour' });
    o.push(text(letter / 2, 0, side - letter, h, words, pt, { ...bold, ...mid, color: fg }));
    const aw = Math.min(side * 0.6, h * 1.8);
    if (v.arrow !== 'none') o.push({ ...path(outline({ right: 'arrow', left: 'arrow', both: 'double_arrow' }[v.arrow]), side + code + (side - aw) / 2, h * 0.2, aw, h * 0.6, fg), name: 'Flow', rotation: v.arrow === 'left' ? 180 : 0 });
    return { label: label(`Pipe ${words}`, w, h, o, [], square), note: `${note} Bands of ${Math.round(side)}${code ? `, ${code}` : ''} and ${Math.round(side)} mm. The colours on screen are close to the BS 4800 paint colours, not exact.` };
  }
  const own = v.standard === 'My own colours';
  const [bg, fg] = own ? [v.back, v.front] : ASME[v.asme];
  const aw = h * 0.95, room = aw + letter * 0.5;
  const w = Math.ceil(Math.max(own ? 0 : least, wide + room * (arrows[0] + arrows[1])));
  const o = [rect(0, 0, w, h, solid(bg, { radius_mm: 0 }))];
  if (arrows[0]) o.push({ ...path(outline('arrow'), letter * 0.4, h * 0.22, aw, h * 0.56, fg), rotation: 180, name: 'Flow' });
  if (arrows[1]) o.push({ ...path(outline('arrow'), w - aw - letter * 0.4, h * 0.22, aw, h * 0.56, fg), name: 'Flow' });
  o.push(text(arrows[0] * room + letter * 0.3, 0, w - room * (arrows[0] + arrows[1]) - letter * 0.6, h, words, pt, { ...bold, ...mid, color: fg }));
  return { label: label(`Pipe ${words}`, w, h, o, [], square), note: own ? note : `${note} ASME A13.1 asks for at least ${least} mm of colour.` };
}

// ---------- chemical labels (GHS / CLP) ----------
export const HP_LANGS = { en: 'English', nl: 'Dutch', de: 'German', fr: 'French', es: 'Spanish', it: 'Italian', pt: 'Portuguese', pl: 'Polish', da: 'Danish', sv: 'Swedish', fi: 'Finnish', cs: 'Czech', sk: 'Slovak', hu: 'Hungarian', ro: 'Romanian', bg: 'Bulgarian', el: 'Greek', hr: 'Croatian', sl: 'Slovenian', et: 'Estonian', lv: 'Latvian', lt: 'Lithuanian', ga: 'Irish', mt: 'Maltese' };
const SIGNAL = {
  en: ['Danger', 'Warning'], nl: ['Gevaar', 'Waarschuwing'], de: ['Gefahr', 'Achtung'], fr: ['Danger', 'Attention'], es: ['Peligro', 'Atención'], it: ['Pericolo', 'Attenzione'], pt: ['Perigo', 'Atenção'], pl: ['Niebezpieczeństwo', 'Uwaga'],
  da: ['Fare', 'Advarsel'], sv: ['Fara', 'Varning'], fi: ['Vaara', 'Varoitus'], cs: ['Nebezpečí', 'Varování'], sk: ['Nebezpečenstvo', 'Pozor'], hu: ['Veszély', 'Figyelem'], ro: ['Pericol', 'Atenție'], bg: ['Опасно', 'Внимание'],
  el: ['Κίνδυνος', 'Προσοχή'], hr: ['Opasnost', 'Upozorenje'], sl: ['Nevarno', 'Pozor'], et: ['Ettevaatust', 'Hoiatus'], lv: ['Bīstami', 'Uzmanību'], lt: ['Pavojinga', 'Atsargiai'], ga: ['Contúirt', 'Rabhadh'], mt: ['Periklu', 'Twissija'],
};
// Hazard statement -> pictograms and signal word (D or W, ? = depends on the category).
const HAZARDS = {
  'GHS01 D': 'H200 H201 H202 H203 H240', 'GHS01 W': 'H204', '- D': 'H205', '- W': 'H229', 'GHS01+GHS02 D': 'H241', 'GHS02 D': 'H206 H220 H222 H224 H225 H232 H250 H251 H260', 'GHS02 D?': 'H207 H221 H228 H242 H261',
  'GHS02 W': 'H208 H223 H226 H252', 'GHS03 D': 'H270 H271', 'GHS03 D?': 'H272', 'GHS04 W': 'H280 H281', 'GHS05 W': 'H290', 'GHS05 D': 'H314 H318', 'GHS06 D': 'H300 H301 H310 H311 H330 H331',
  'GHS07 W': 'H302 H312 H315 H317 H319 H332 H335 H336 H420', 'GHS08 D': 'H304 H334 H340 H350 H360 H370 H372', 'GHS08 W': 'H341 H351 H361 H371 H373', 'GHS09 W': 'H400 H410', 'GHS09 -': 'H411',
};
const HAZARD = {};
for (const [what, codes] of Object.entries(HAZARDS)) for (const c of codes.split(' ')) { const [p, s] = what.split(' '); HAZARD[c] = { pictograms: p === '-' ? [] : p.split('+'), signal: s[0], unsure: s.endsWith('?') }; }

/** Pictograms and signal word for hazard codes, with the CLP rules for which one leaves out another (article 26). */
export function classify(codes) {
  const single = codes.flatMap((c) => c.split('+')).map((c) => c.slice(0, 4)).filter((c) => HAZARD[c]);
  const has = (...l) => l.some((c) => single.includes(c));
  const set = new Set();
  for (const c of single) {
    for (const p of HAZARD[c].pictograms) {
      const irritant = ['H315', 'H319'].includes(c);
      if (p === 'GHS07' && irritant && has('H314', 'H318')) continue;
      if (p === 'GHS07' && (irritant || c === 'H317') && has('H334')) continue;
      set.add(p);
    }
  }
  if (set.has('GHS06')) set.delete('GHS07');
  const signals = single.map((c) => HAZARD[c].signal);
  return { pictograms: [...set].sort(), signal: signals.includes('D') ? 'D' : signals.includes('W') ? 'W' : '', unsure: single.filter((c) => HAZARD[c].unsure) };
}
/** Codes typed in any way, checked: `h225, H319 P305+P351 + P338`. */
export function parseCodes(s, book) {
  const out = [];
  for (const c of s.toUpperCase().replace(/\s*\+\s*/g, '+').split(/[\s,;]+/).filter(Boolean)) {
    const kind = c.startsWith('EUH') ? 'EUH' : c[0];
    const list = book[kind] || {};
    // EU books write H360FD and the like with small letters in between.
    const key = Object.keys(list).find((k) => k.toUpperCase() === c);
    if (key) out.push([key, list[key].replace(/\s*<[^>]*>/g, '').trim()]);
    else {
      const parts = c.split('+').map((x) => Object.keys(list).find((k) => k.toUpperCase() === x));
      if (parts.length < 2 || parts.some((x) => !x)) throw new Error(`There is no statement ${c}`);
      out.push([c, parts.map((x) => list[x].replace(/\s*<[^>]*>/g, '').trim()).join(' ')]);
    }
  }
  return out;
}
const books = {};
async function hpBook(lang) {
  if (!books[lang]) {
    const r = await fetch(`hp/${lang}.json`);
    if (!r.ok) throw new Error('The statements in this language could not be read');
    books[lang] = await r.json();
  }
  return books[lang];
}
// Package up to: smallest label, smallest pictogram (side), letter height of a small x.
const PACKAGES = {
  'Up to 0.5 litre': [74, 52, 16, 1.2], 'Up to 3 litres': [74, 52, 16, 1.4], 'Up to 50 litres': [105, 74, 23, 1.8], 'Up to 500 litres': [148, 105, 32, 2], 'More than 500 litres': [210, 148, 46, 2],
};
async function chemical(v) {
  const book = await hpBook(v.lang);
  const h = parseCodes(v.h, book), p = parseCodes(v.p, book);
  const auto = classify(h.map((x) => x[0]));
  const pictograms = v.auto ? auto.pictograms : Object.keys(GHS).filter((k) => v[k]);
  const signal = { auto: auto.signal, danger: 'D', warning: 'W', none: '' }[v.signal];
  const word = signal && SIGNAL[v.lang][signal === 'D' ? 0 : 1];
  const [w0, h0, side0, small] = PACKAGES[v.pack];
  const statements = [...h, ...p].map(([c, t]) => (v.codes ? `${c} ${t}` : t));
  const body = statements.map((s) => (/[.!]$/.test(s) ? s : s + '.')).join(v.lines ? '\n' : ' ');
  const pt = Math.ceil(ptForSmall(small) * 2) / 2;
  // Pictograms down the left side, or `across` the top with the text below.
  const make = (W, H, side, across) => {
    const m = W * 0.03, box = side * Math.SQRT2, title = pt * 1.7;
    const o = [rect(0.5, 0.5, W - 1, H - 1, { stroke_mm: 0.4, radius_mm: 1.5 })];
    const top = m + title * 0.45, foot = v.supplier.trim() ? Math.ceil(widthOf(v.supplier.replaceAll('\n', '  '), pt, false) * 1.05 / (W - 2 * m)) * pt * 0.43 + 0.6 : 0;
    o.push(text(m, m * 0.7, W - 2 * m, title * 0.46, v.name.trim() || 'Product name', title, { ...bold, shrink: true }));
    const rows = across ? 1 : Math.max(1, Math.floor((H - top - foot - m) / box)), cols = Math.ceil(pictograms.length / rows);
    if (rows * box > H - top - foot - m + 0.1 || cols * box > W - 2 * m) return null;
    pictograms.forEach((k, i) => o.push(picture(GHS[k][1], GHS[k][0], m + Math.floor(i / rows) * box, top + (i % rows) * box, box)));
    const x = across ? m : m + cols * box + (cols ? 1.5 : 0), tw = W - x - m;
    if (tw < W * 0.3) return null;
    // Signal word and contents: beside the diamonds if there is room, else under them.
    const beside = across && cols > 0 && W - 2 * m - cols * box > 32;
    const hx = beside ? m + cols * box + 1.5 : x, hw = W - hx - m;
    let y = top + 0.5 + (across && cols && !beside ? box : 0);
    if (word) { o.push(text(hx, y, hw, pt * 0.6, word.toUpperCase(), pt * 1.4, { ...bold, shrink: true })); y += pt * 0.62; }
    const extra = [v.contains.trim(), v.ufi.trim() && `UFI: ${v.ufi.trim()}`, v.amount.trim()].filter(Boolean).join('   ');
    if (extra) { o.push(text(hx, y, hw, pt * 0.43, extra, pt, { ...bold, shrink: true })); y += pt * 0.47; }
    if (beside) y = top + box + 0.5;
    const room = H - y - foot - m * 0.6;
    if (room < pt * 0.43) return null;
    o.push({ ...text(x, y, tw, room, body || 'Fill in the H and P codes from section 2.2 of the safety data sheet.', pt, { wrap: true }), name: 'Statements' });
    if (foot) o.push({ ...text(m, H - foot - m * 0.5, W - 2 * m, foot, v.supplier.replaceAll('\n', '  '), pt, { wrap: true }), name: 'Supplier' });
    return label(`${v.name.trim() || 'Chemical'} label`, W, H, o, [], { corner_radius_mm: 1.5 });
  };
  // The smallest label that the law allows for this package and that holds the text.
  const sizes = [[74, 52], [105, 74], [148, 105], [210, 148], [297, 210]].filter(([w]) => w >= w0);
  if (v.size !== 'auto') { const [w, hh] = v.size.split('x').map(Number); sizes.splice(0, sizes.length, [w, hh]); }
  let best = null;
  const sides = side0 === 16 ? [16, 10] : [side0];
  search: for (const [W, H] of sizes) {
    for (const side of sides) {
      for (const across of [false, true]) {
        const l = make(W, H, side, across);
        if (!l) continue;
        const r = await call('render', { req: { label: l } });
        const good = !r.warnings.length && !r.errors.length;
        if (good || !best || l.width_mm !== best.width_mm) best = l;
        if (good) break search;
      }
    }
  }
  if (!best) throw new Error('This does not fit. Choose a bigger label.');
  const notes = [`${best.width_mm} x ${best.height_mm} mm. The EU minimum for this package is ${w0} x ${h0} mm.`];
  if (auto.unsure.length) notes.push(`The signal word for ${auto.unsure.join(', ')} depends on the category: check it.`);
  if (/…|\.\.\./.test(body)) notes.push('Replace the dots in the statements with what the safety data sheet says.');
  if (p.length > 6) notes.push('More than six P statements are normally not needed.');
  if (pictograms.length) notes.push('The diamonds must have a red frame: a printer with one colour needs stock with red diamonds on it.');
  notes.push('Compare the label with section 2.2 of the safety data sheet before you use it.');
  return { label: best, note: notes.join(' ') };
}

// ---------- safety signs and lockout ----------
const ALERT = 'M50 2 L98 88 L2 88 Z M44.5 32 L55.5 32 L53.5 62 L46.5 62 Z M45 68 L55 68 L55 78 L45 78 Z';
const HEADERS = { DANGER: [C.red, C.white, true], WARNING: ['#ff7900', C.black, true], CAUTION: [C.yellow, C.black, true], NOTICE: [C.blue, C.white, false], 'SAFETY INSTRUCTIONS': [C.green, C.white, false] };
function header(word, x, y, w, h) {
  const [bg, fg, alert] = HEADERS[word];
  const pt = Math.min(ptForCapitals(h * 0.55), (ptForCapitals(h * 0.55) * (w * (alert ? 0.72 : 0.92))) / widthOf(word, ptForCapitals(h * 0.55)));
  const tw = widthOf(word, pt) * 1.03, icon = alert ? h * 0.72 : 0, left = x + (w - tw - icon * 1.25) / 2;
  const o = [{ ...rect(x, y, w, h, solid(bg)), name: 'Header' }];
  if (alert) o.push({ ...path(ALERT, left, y + h * 0.14, icon, h * 0.72, fg), name: 'Safety alert' });
  o.push(text(left + icon * 1.25, y, tw * 1.02, h, word, pt, { ...bold, valign: 'middle', shrink: true, italic: word === 'NOTICE', color: fg }));
  return o;
}
const signSymbols = SYMBOLS.filter((s) => ['Safety', 'Protective equipment', 'Electrical'].includes(s.group)).map((s) => s.name);
function sign(v) {
  const [w, h] = v.size.split('x').map(Number);
  const top = Math.min(h * 0.27, w * 0.2), m = w * 0.04;
  const o = [rect(0, 0, w, h, solid(C.white, { radius_mm: 0 })), ...header(v.word, 0, 0, w, top)];
  const side = v.symbol === 'No symbol' ? 0 : Math.min(h - top - 2 * m, w * 0.34);
  if (side) o.push(picture(SYMBOLS.find((s) => s.name === v.symbol).svg, v.symbol, m, top + (h - top - side) / 2, side));
  const x = m + side + (side ? m : 0), tw = w - x - m, room = h - top - 2 * m, [first, ...rest] = v.message.trim().split('\n');
  const split = rest.length ? 0.48 : 1;
  o.push(text(x, top + m, tw, room * split, first || 'Message', room * 0.9, { ...bold, wrap: true, shrink: true, valign: rest.length ? 'bottom' : 'middle', align: side ? 'left' : 'center' }));
  if (rest.length) o.push(text(x, top + m + room * 0.52, tw, room * 0.48, rest.join('\n'), room * 0.5, { wrap: true, shrink: true, align: side ? 'left' : 'center' }));
  return { label: label(`${v.word}: ${first}`.slice(0, 60), w, h, o, [], square), note: 'Header colours follow ANSI Z535 and ISO 3864. The pictograms are LabelForge\'s own; where ISO 7010 is required, add the official sign with Symbol.' };
}
function lockout(v) {
  if (v.kind === 'Energy source') {
    const letter = { Electrical: 'E', Pneumatic: 'P', Hydraulic: 'H', Gas: 'G', Steam: 'S', Water: 'W', Mechanical: 'M', Chemical: 'C', Thermal: 'T' }[v.energy];
    const o = [rect(0, 0, 80, 50, solid(C.yellow)), rect(1.5, 1.5, 77, 47, { stroke_mm: 0.8, radius_mm: 1.5 }), text(4, 4, 34, 24, `${letter}-{number}`, 60, { ...bold, ...mid }), line(40, 5, 0, 22, 0.6),
      text(42, 4, 34, 11, v.energy.toUpperCase(), 14, { ...bold, shrink: true, valign: 'middle' }), text(42, 15, 34, 13, '{level}', 24, { ...bold, shrink: true, valign: 'middle' }), line(4, 29.5, 72, 0, 0.6),
      text(4, 31, 72, 7.5, 'Lock out at: {place}', 12, { shrink: true, valign: 'middle' }), text(4, 39, 72, 7.5, 'Check by: {check}', 12, { shrink: true, valign: 'middle' })];
    return { label: label(`Energy source ${v.energy}`, 80, 50, o, [ask('number', 'Number of this source', '1', { required: true }), ask('level', 'Size of the energy', { Electrical: '400 V', Pneumatic: '6 bar', Hydraulic: '200 bar', Steam: '10 bar', Water: '4 bar', Gas: '100 mbar' }[v.energy] || ''), ask('place', 'Where it is locked out', 'Main switch Q1'), ask('check', 'How to check it is off', 'Press start: nothing moves')]),
      note: 'For the points where a machine is locked out. Print one for each energy source of the machine.' };
  }
  const W = 80, H = 145, row = (y, name, value) => [text(5, y, 26, 7, name, 10, { valign: 'middle' }), text(31, y, 44, 6.5, value, 12, { ...bold, shrink: true, valign: 'middle' }), line(31, y + 6.8, 44, 0, 0.25)];
  const o = [rect(0, 0, W, H, solid(C.white)), rect(1.5, 1.5, W - 3, H - 3, { stroke_mm: 0.8, radius_mm: 3 }), { ...shape('ellipse', W / 2 - 5, 5, 10, 10, { stroke_mm: 0.4 }), name: 'Hole' }, ...header('DANGER', 4, 19, W - 8, 20),
    text(5, 42, W - 10, 30, v.legend.toUpperCase(), 44, { ...bold, ...mid, wrap: true, color: C.red }), text(5, 73, W - 10, 8, 'This lock and tag may only be removed by:', 9, { ...mid }),
    ...row(82, 'Name', '{name}'), ...row(91, 'Department', '{department}'), ...row(100, 'Phone', '{phone}'), ...row(109, 'Date', '{date}'), ...row(118, 'Expected done', '{done}'), text(5, 129, W - 10, 11, '{reason}', 11, { ...mid, wrap: true })];
  return { label: label(`Lockout tag: ${v.legend}`, W, H, o, [ask('name', 'Name', '', { required: true, remember: true }), ask('department', 'Department', '', { remember: true }), ask('phone', 'Phone', '', { remember: true }), { name: 'date', source: 'date', pattern: '{DD}/{MM}/{YYYY} {HH}:{NN}', offset_days: 0, offset_months: 0 }, ask('done', 'Expected done'), ask('reason', 'Reason', 'Maintenance')], { corner_radius_mm: 4 }), cut: [rect(0, 0, W, H, { radius_mm: 4 }), shape('ellipse', W / 2 - 5, 5, 10, 10)],
    note: 'The name and date are asked each time you print. Use the lockout rules of your own company and country with it.' };
}

// ---------- wires and terminals ----------
function wire(v) {
  const ids = expandList(v.ids);
  if (!ids.length) throw new Error('Type the wire numbers, for example W1-W20');
  const od = num(v.od, 0.5, 200, 'The diameter'), len = num(v.length, 5, 200, 'The length');
  const round = Math.PI * od, longest = ids.reduce((a, b) => (widthOf(b, 10) > widthOf(a, 10) ? b : a));
  const sizeFor = (w, h) => Math.min(ptForCapitals(h) * 0.72, (10 * w) / widthOf(longest, 10) / 1.05);
  const o = [];
  let w = len, h, note;
  if (v.kind === 'Heat-shrink sleeve') {
    h = r1((Math.PI * od) / 2);
    const pt = sizeFor(w - 2, h * 0.8);
    o.push(text(1, 0, w - 2, h, '{id}', pt, { ...bold, ...mid }));
    note = `A sleeve of ${od} mm lies flat at ${h} mm.`;
  } else if (v.kind === 'Flag') {
    const flag = len, gap = Math.ceil(round + 1);
    w = flag * 2 + gap; h = num(v.height, 4, 100, 'The height');
    const pt = sizeFor(flag - 2, h * 0.7);
    for (const x of [1, flag + gap + 1]) o.push(text(x, 0, flag - 2, h, '{id}', pt, { ...bold, ...mid }));
    for (const x of [flag, flag + gap]) o.push({ ...line(x, 0, 0, h, 0.1), no_print: true, name: 'Fold' });
    note = `${gap} mm goes round the wire, then the two halves stick to each other.`;
  } else {
    const clear = v.kind === 'Wrap, self-laminating';
    // The printed part goes round once; the clear part covers it once more.
    const zone = Math.max(6, r1(round)), pt = Math.min(sizeFor(w - 2, zone * 0.8), 12), step = pt * 0.45;
    h = r1(clear ? zone + round + 4 : zone + 3);
    const rows = Math.max(1, Math.floor(zone / step));
    o.push(text(1, 0.3, w - 2, zone, Array(rows).fill('{id}').join('\n'), pt, { ...bold, align: 'center' }));
    if (clear) o.push({ ...line(0, zone + 0.5, w, 0, 0.1), no_print: true, name: 'Clear part starts here' });
    note = clear ? `Print on the first ${r1(zone + 0.5)} mm; the clear rest wraps over it. Choose a stock size at least this big: ${w} x ${h} mm.` : `Goes once round the wire with 3 mm overlap.`;
  }
  const per = num(v.per, 1, 100, 'Labels for each wire');
  const L = label('Wire labels', r1(w), h, o, [], { corner_radius_mm: 0, data_source: { kind: 'list', query: 'id,copies\n' + ids.map((x) => `"${x.replaceAll('"', '""')}",${per}`).join('\n'), quantity_column: 'copies' } });
  return { label: L, note: `${ids.length} wires, ${ids.length * per} labels. ${note}`, record: { id: longest } };
}
function strip(v) {
  const ids = expandList(v.ids);
  if (!ids.length) throw new Error('Type the terminals, for example 1-20');
  const pitch = num(v.pitch, 2, 100, 'The terminal width'), h = num(v.height, 3, 100, 'The height'), w = r1(pitch * ids.length);
  if (w > 2500) throw new Error('This strip is longer than 2.5 metres. Make two.');
  const turn = v.turn, [aw, ah] = turn ? [h, pitch] : [pitch, h];
  const longest = Math.max(...ids.map((x) => widthOf(x, 10)));
  const pt = r1(Math.min((ptForCapitals(ah) * 0.62), (10 * (aw - 0.8)) / longest / 1.05));
  const o = ids.map((id, i) => {
    const cx = pitch * (i + 0.5);
    return { ...text(r1(cx * 10) / 10 - aw / 2, (h - ah) / 2, aw, ah, id.replace(/[{}]/g, '$&$&'), pt, { ...bold, align: 'center', valign: 'middle' }), rotation: turn ? 270 : 0 };
  });
  if (v.lines) for (let i = 1; i < ids.length; i++) o.push(line(r1(pitch * i * 10) / 10, 0, 0, h, 0.15));
  return { label: label('Terminal strip', w, h, o, [], { corner_radius_mm: 0 }), note: `${ids.length} terminals of ${pitch} mm: ${w} mm long, letters of ${r1(pt * 0.35278 * 0.72)} mm.` };
}

// ---------- the dialog ----------
const PIPE_IS = (s) => (v) => v.standard === s;
const MAKERS = [
  { key: 'pipe', name: 'Pipe marker', make: pipe, fields: [
    ['standard', 'Standard', ['ASME A13.1', 'DIN 2403', 'BS 1710', 'My own colours']],
    ['asme', 'What is in it', Object.keys(ASME), PIPE_IS('ASME A13.1')], ['din', 'What is in it', Object.keys(DIN), PIPE_IS('DIN 2403')], ['bs', 'What is in it', Object.keys(BS), PIPE_IS('BS 1710')], ['bscode', 'Code colour', Object.keys(BS_CODE), PIPE_IS('BS 1710')],
    ['back', 'Background', '#ffffff', PIPE_IS('My own colours'), 'color'], ['front', 'Letters', '#000000', PIPE_IS('My own colours'), 'color'],
    ['words', 'Words', '', null, 'text', 'what is in it'], ['arrow', 'Flow arrow', [['right', 'To the right'], ['left', 'To the left'], ['both', 'Both ways'], ['none', 'None']]],
    ['od', 'Pipe diameter mm, with insulation', '34'], ['letter', 'Letter height mm', '', null, 'text', 'from the diameter']] },
  { key: 'ghs', name: 'Chemical label (GHS / CLP)', make: chemical, fields: [
    ['name', 'Product', 'Isopropanol'], ['h', 'H codes', 'H225 H319 H336'], ['p', 'P codes', 'P210 P233 P305+P351+P338'], ['lang', 'Language', Object.entries(HP_LANGS)], ['signal', 'Signal word', [['auto', 'From the H codes'], ['danger', 'Danger'], ['warning', 'Warning'], ['none', 'None']]],
    ['auto', 'Pictograms from the H codes', true], ...Object.entries(GHS).map(([k, [n]]) => [k, n, false, (v) => !v.auto]),
    ['contains', 'Contains', ''], ['ufi', 'UFI', ''], ['amount', 'Contents', '500 ml'], ['supplier', 'Supplier: name, address, phone', '', null, 'area'],
    ['pack', 'Package', Object.keys(PACKAGES)], ['size', 'Label size', [['auto', 'Smallest that fits'], '74x52', '100x50', '100x75', '105x74', '100x150', '148x105', '210x148', '297x210']], ['codes', 'Print the codes too', true], ['lines', 'Each statement on its own line', false]] },
  { key: 'sign', name: 'Safety sign', make: sign, fields: [
    ['word', 'Header', Object.keys(HEADERS)], ['message', 'Message (first line big)', 'Rotating parts\nStop the machine before you open the guard.', null, 'area'], ['symbol', 'Symbol', ['Warning', 'No symbol', ...signSymbols.filter((s) => s !== 'Warning')]],
    ['size', 'Size', [['150x100', '150 x 100 mm'], ['100x60', '100 x 60 mm'], ['100x100', '100 x 100 mm'], ['200x150', '200 x 150 mm'], ['297x210', 'A4'], ['250x100', '250 x 100 mm']]]] },
  { key: 'lockout', name: 'Lockout tag', make: lockout, fields: [
    ['kind', 'Type', ['Personal tag', 'Energy source']], ['legend', 'Text', ['Do not operate', 'Do not start', 'Do not open', 'Do not close', 'Do not energize'], (v) => v.kind === 'Personal tag'],
    ['energy', 'Energy', ['Electrical', 'Pneumatic', 'Hydraulic', 'Gas', 'Steam', 'Water', 'Mechanical', 'Chemical', 'Thermal'], (v) => v.kind === 'Energy source']] },
  { key: 'wire', name: 'Wire and cable labels', make: wire, fields: [
    ['kind', 'Type', ['Wrap, self-laminating', 'Wrap', 'Flag', 'Heat-shrink sleeve']], ['ids', 'Wires', 'W1-W20', null, 'area', 'W1-W20, L1, L2, PE'], ['od', 'Wire (or sleeve) diameter mm', '4'], ['length', 'Length along the wire mm', '25'], ['height', 'Height mm', '10', (v) => v.kind === 'Flag'], ['per', 'Labels for each wire', '2']] },
  { key: 'strip', name: 'Terminal or patch panel strip', make: strip, fields: [
    ['ids', 'Terminals', '1-20', null, 'area', '1-20, or X1:1-10, PE'], ['pitch', 'Terminal width mm', '5.2'], ['height', 'Strip height mm', '8'], ['turn', 'Turn the text', false], ['lines', 'Lines between them', true]] },
];

let maker = null, answers = {}, made = null, turn = 0;
export function renderMakerButtons() {
  $('#makerbtns').innerHTML = MAKERS.map((m) => `<button type="button" data-maker="${m.key}">${esc(m.name)}</button>`).join('');
}
const optionOf = (o) => (Array.isArray(o) ? o : [o, o]);
const usual = (d) => (Array.isArray(d) ? optionOf(d[0])[0] : d);
function openMaker(key) {
  maker = MAKERS.find((m) => m.key === key);
  answers = { ...Object.fromEntries(maker.fields.map(([k, , d]) => [k, usual(d)])), ...remember.get('maker.' + key, {}) };
  // A choice that no longer exists.
  for (const [k, , d] of maker.fields) if (Array.isArray(d) && !d.some((o) => optionOf(o)[0] === answers[k])) answers[k] = usual(d);
  $('#maketitle').textContent = maker.name;
  renderFields();
  // Nothing of the maker that was open before.
  made = null;
  $('#makeok').disabled = true;
  for (const id of ['#makeview', '#makeinfo', '#makeerr']) $(id).textContent = '';
  if (!$('#makedlg').open) $('#makedlg').showModal();
  preview();
}
function renderFields() {
  const field = ([k, name, d, , type, hint]) => {
    const v = answers[k];
    if (typeof d === 'boolean') return `<label class="check">${esc(name)} <input type="checkbox" data-m="${k}" ${v ? 'checked' : ''}></label>`;
    if (Array.isArray(d)) return `<label>${esc(name)} <select data-m="${k}">${d.map(optionOf).map(([o, t]) => `<option value="${esc(o)}" ${o === v ? 'selected' : ''}>${esc(t)}</option>`).join('')}</select></label>`;
    if (type === 'area') return `<label>${esc(name)} <textarea rows="3" data-m="${k}" placeholder="${esc(hint || '')}">${esc(v)}</textarea></label>`;
    return `<label>${esc(name)} <input type="${type || 'text'}" data-m="${k}" value="${esc(v)}" placeholder="${esc(hint || '')}"></label>`;
  };
  const shown = maker.fields.filter(([, , , when]) => !when || when(answers));
  const pictograms = shown.filter(([k]) => GHS[k]), first = shown.findIndex(([k]) => GHS[k]);
  $('#makefields').innerHTML = shown.map((f, i) => (!GHS[f[0]] ? field(f) : i === first ? `<div class="checks">${pictograms.map(field).join('')}</div>` : '')).join('');
}
/** Colours and size limits of the SMS-R1, when that is what the open label is made for. */
function forRebo({ label: l, cut }) {
  if (state.label.model !== 'sms-r1') return '';
  const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
  const far = (r, a) => r.rgb.reduce((s, x, i) => s + (x - a[i]) ** 2, 0);
  const near = (c) => { const a = rgb(c); return '#' + catalog.ribbons.reduce((b, r) => (far(r, a) < far(b, a) ? r : b)).rgb.map((x) => x.toString(16).padStart(2, '0')).join(''); };
  for (const o of l.objects) for (const k of ['fill', 'stroke', 'color']) if (/^#[0-9a-f]{6}$/i.test(o.kind[k] || '')) o.kind[k] = near(o.kind[k]);
  (cut || []).forEach((c, i) => { l.objects.push({ id: 'cut' + (i + 1), rotation: 0, locked: false, ...c, name: 'Cut line', kind: { ...c.kind, stroke_mm: 0, fill: '', cut: true } }); });
  Object.assign(l, { model: 'sms-r1', dpi: 300, tape: state.label.tape || catalog.tapes[0]?.name || '', corner_radius_mm: 0 });
  return Math.min(l.width_mm, l.height_mm) > 103 ? ' This is wider than the 103 mm tape of the SMS-R1.' : ' Uses the ribbon colours of the SMS-R1.';
}
async function preview() {
  const mine = ++turn;
  try {
    const m = await maker.make({ ...answers });
    const more = forRebo(m);
    const r = await call('render', { req: { label: m.label, record: m.record || {}, outline: true, inputs: Object.fromEntries(m.label.variables.filter((v) => v.source === 'prompt').map((v) => [v.name, v.default || `(${v.prompt.toLowerCase()})`])) } });
    if (mine !== turn) return;
    made = m.label;
    $('#makeview').innerHTML = r.svg;
    $('#makeinfo').textContent = m.note + more;
    $('#makeerr').textContent = [...r.errors, ...r.warnings.filter((w) => !/SMS-R1|quarter turn/.test(w))].join('  |  ');
  } catch (e) {
    if (mine !== turn) return;
    made = null;
    $('#makeinfo').textContent = '';
    $('#makeerr').textContent = why(e);
  }
  $('#makeok').disabled = !made;
}
$('#makerbtns').addEventListener('click', (e) => { const k = e.target.dataset.maker; if (k) openMaker(k); });
let typing = 0;
$('#makefields').addEventListener('input', (e) => {
  const k = e.target.dataset.m;
  if (!k) return;
  answers[k] = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
  remember.set('maker.' + maker.key, answers);
  // Another choice can need other questions.
  if (e.target.matches('select, [type=checkbox]') && maker.fields.some((f) => f[3])) {
    renderFields();
    $$(`[data-m="${k}"]`)[0]?.focus();
  }
  turn++; // an older preview must not show up any more
  $('#makeok').disabled = true;
  clearTimeout(typing);
  typing = setTimeout(preview, 200);
});
$('#makeok').onclick = async () => {
  if (!made) return;
  try {
    if (await startFrom(made)) { $('#makedlg').close(); $('#startdlg').close(); status(`Made "${made.name}". Change it as you like.`); }
  } catch (e) { $('#makeerr').textContent = why(e); }
};
