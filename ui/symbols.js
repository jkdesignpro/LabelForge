// LabelForge symbol library: LabelForge's own simple line artwork, free to
// use under the GNU AGPL v3 or later like the rest of the app. These are
// general pictograms, not certified safety signs: where a standard (for
// example ISO 7010) is required, use the official artwork.

const line = (w) => `fill="none" stroke="#000" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;
const S = line(6);
const F = 'fill="#000"';
const TRI = `<path d="M50 9 L93 87 H7 Z" ${S}/>`;
const CIRCLE = `<circle cx="50" cy="50" r="40" ${S}/>`;

export const SYMBOLS = [
  ['Warning', 'Safety', `${TRI}<rect x="46" y="36" width="8" height="28" rx="2" ${F}/><circle cx="50" cy="74" r="5" ${F}/>`],
  ['Electricity', 'Safety', `${TRI}<path d="M56 32 L38 62 H50 L44 80 L64 50 H52 L58 32 Z" ${F}/>`],
  ['Hot surface', 'Safety', `${TRI}<path d="M38 76 q-6-7 0-14 q6-7 0-14 M50 76 q-6-7 0-14 q6-7 0-14 M62 76 q-6-7 0-14 q6-7 0-14" fill="none" stroke="#000" stroke-width="4" stroke-linecap="round"/><path d="M30 80 H70" ${S}/>`],
  ['Laser', 'Safety', `${TRI}<circle cx="50" cy="62" r="6" ${F}/><path d="M50 62 H76 M50 62 L38 50 M50 62 L38 74 M50 62 L50 44 M50 62 L62 50" fill="none" stroke="#000" stroke-width="3.5" stroke-linecap="round"/>`],
  ['Flammable', 'Safety', `<path d="M50 8 C70 34 82 50 72 74 C66 88 34 88 28 74 C20 54 38 44 40 26 C50 38 48 50 55 55 C60 44 57 28 50 8 Z" ${F}/>`],
  ['Prohibited', 'Safety', `${CIRCLE}<path d="M22 22 L78 78" ${S}/>`],
  ['Information', 'General', `${CIRCLE}<circle cx="50" cy="30" r="5" ${F}/><rect x="45" y="42" width="10" height="32" rx="2" ${F}/>`],
  ['Fragile', 'Handling', `<path d="M32 8 H68 L65 42 Q50 58 35 42 Z" ${S}/><path d="M50 52 V86 M34 90 H66" ${S}/><path d="M46 10 L52 22 L46 30 L50 38" fill="none" stroke="#000" stroke-width="3"/>`],
  ['Keep dry', 'Handling', `<path d="M10 50 Q50 0 90 50 Z" ${S}/><path d="M50 50 V80 q0 9 -9 9 q-8 0 -8 -8" ${S}/><path d="M22 14 L18 24 M80 14 L76 24" fill="none" stroke="#000" stroke-width="4" stroke-linecap="round"/>`],
  ['This way up', 'Handling', `<path d="M32 86 V18 M18 34 L32 14 L46 34 M68 86 V18 M54 34 L68 14 L82 34 M12 94 H88" ${S}/>`],
  ['Keep away from heat', 'Handling', `<circle cx="50" cy="46" r="14" ${S}/><path d="M50 12 V20 M50 72 V80 M16 46 H24 M76 46 H84 M26 22 L32 28 M68 64 L74 70 M74 22 L68 28 M32 64 L26 70" ${S}/><path d="M10 90 H90" ${S}/>`],
  ['Earth / ground', 'Electrical', `<path d="M50 10 V48 M18 48 H82 M30 64 H70 M42 80 H58" ${S}/>`],
  ['Lightning bolt', 'Electrical', `<path d="M58 6 L24 56 H46 L38 94 L76 40 H54 L62 6 Z" ${F}/>`],
  ['Plug', 'Electrical', `<path d="M36 10 V30 M64 10 V30" ${S}/><path d="M24 30 H76 V50 Q76 72 50 72 Q24 72 24 50 Z" ${S}/><path d="M50 72 V92" ${S}/>`],
  ['Arrow right', 'Arrows', `<path d="M10 50 H84 M60 26 L86 50 L60 74" ${S}/>`],
  ['Arrow left', 'Arrows', `<path d="M90 50 H16 M40 26 L14 50 L40 74" ${S}/>`],
  ['Arrow up', 'Arrows', `<path d="M50 90 V16 M26 40 L50 14 L74 40" ${S}/>`],
  ['Arrow down', 'Arrows', `<path d="M50 10 V84 M26 60 L50 86 L74 60" ${S}/>`],
  ['Check', 'General', `<path d="M14 52 L40 78 L88 22" ${line(9)}/>`],
  ['Cross', 'General', `<path d="M18 18 L82 82 M82 18 L18 82" ${line(9)}/>`],
  ['Location', 'General', `<path d="M50 92 C30 64 22 52 22 38 A28 28 0 0 1 78 38 C78 52 70 64 50 92 Z" ${S}/><circle cx="50" cy="38" r="9" ${S}/>`],
  ['Lock', 'General', `<rect x="22" y="44" width="56" height="44" rx="4" ${S}/><path d="M34 44 V30 A16 16 0 0 1 66 30 V44" ${S}/><circle cx="50" cy="64" r="5" ${F}/>`],
  ['Calendar', 'General', `<rect x="12" y="18" width="76" height="70" rx="4" ${S}/><path d="M12 38 H88 M32 10 V26 M68 10 V26" ${S}/><path d="M30 54 H38 M46 54 H54 M62 54 H70 M30 70 H38 M46 70 H54" fill="none" stroke="#000" stroke-width="5"/>`],
  ['Box', 'Handling', `<path d="M50 8 L90 28 V72 L50 92 L10 72 V28 Z M10 28 L50 48 L90 28 M50 48 V92" ${S}/>`],
  ['Gear', 'Shop', `<g ${F}>${[0, 45, 90, 135, 180, 225, 270, 315].map((a) => `<rect x="43" y="6" width="14" height="18" rx="2" transform="rotate(${a} 50 50)"/>`).join('')}</g><circle cx="50" cy="50" r="26" ${line(12)}/>`],
  ['Wrench', 'Shop', `<path d="M24 78 L58 44" ${line(14)}/><path d="M58 44 A22 22 0 0 1 84 14 L72 26 L74 34 L82 36 L94 24 A22 22 0 0 1 58 44 Z" ${F}/>`],
  ['Measure', 'Shop', `<rect x="8" y="34" width="84" height="32" rx="2" ${S}/><path d="M20 34 V48 M32 34 V44 M44 34 V48 M56 34 V44 M68 34 V48 M80 34 V44" fill="none" stroke="#000" stroke-width="4"/>`],
  ['Drill', 'Shop', `<path d="M40 8 H60 V30 H40 Z" ${F}/><path d="M42 30 L58 40 L42 50 L58 60 L42 70 L58 80 L50 94" ${S}/>`],
  ['Inspected', 'Shop', `${CIRCLE}<path d="M28 52 L44 68 L74 34" ${line(8)}/>`],
  ['Rejected', 'Shop', `${CIRCLE}<path d="M32 32 L68 68 M68 32 L32 68" ${line(8)}/>`],
].map(([name, group, body]) => ({ name, group, svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">${body}</svg>` }));
