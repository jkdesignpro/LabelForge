// LabelForge symbol library: LabelForge's own simple line artwork, free to
// use under the GNU AGPL v3 or later like the rest of the app. These are
// general pictograms, not certified safety signs: where a standard (for
// example ISO 7010) is required, use the official artwork. The GHS
// diamonds at the end are the official ones, see ghs.js.

import { GHS } from './ghs.js';

const line = (w) => `fill="none" stroke="#000" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;
const S = line(6);
const F = 'fill="#000"';
const TRI = `<path d="M50 9 L93 87 H7 Z" ${S}/>`;
const CIRCLE = `<circle cx="50" cy="50" r="40" ${S}/>`;

// White pictogram on a solid disc; recolour it blue for a mandatory sign.
const ppe = (body) => `<circle cx="50" cy="50" r="48" ${F}/>${body}`;

const GROUPS = ['Safety', 'Protective equipment', 'Handling', 'Shop', 'Machine controls', 'Drawing', 'Geometric tolerances', 'Electrical', 'Arrows', 'General', 'GHS'];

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
  // Drawing symbols: characteristics and modifiers as in ISO 1101 / ASME Y14.5.
  ['Straightness', 'Geometric tolerances', `<path d="M10 50 H90" ${S}/>`],
  ['Flatness', 'Geometric tolerances', `<path d="M30 30 H92 L70 70 H8 Z" ${S}/>`],
  ['Circularity', 'Geometric tolerances', `<circle cx="50" cy="50" r="34" ${S}/>`],
  ['Cylindricity', 'Geometric tolerances', `<circle cx="50" cy="50" r="22" ${S}/><path d="M12 82 L36 18 M64 82 L88 18" ${S}/>`],
  ['Profile of a line', 'Geometric tolerances', `<path d="M12 68 A38 38 0 0 1 88 68" ${S}/>`],
  ['Profile of a surface', 'Geometric tolerances', `<path d="M12 68 A38 38 0 0 1 88 68 Z" ${S}/>`],
  ['Angularity', 'Geometric tolerances', `<path d="M84 28 L12 76 H90" ${S}/>`],
  ['Perpendicularity', 'Geometric tolerances', `<path d="M50 14 V82 M12 82 H88" ${S}/>`],
  ['Parallelism', 'Geometric tolerances', `<path d="M28 84 L50 16 M50 84 L72 16" ${S}/>`],
  ['Position', 'Geometric tolerances', `<circle cx="50" cy="50" r="24" ${S}/><path d="M50 8 V92 M8 50 H92" ${S}/>`],
  ['Concentricity', 'Geometric tolerances', `<circle cx="50" cy="50" r="36" ${S}/><circle cx="50" cy="50" r="17" ${S}/>`],
  ['Symmetry', 'Geometric tolerances', `<path d="M26 28 H74 M8 50 H92 M26 72 H74" ${S}/>`],
  ['Circular run-out', 'Geometric tolerances', `<path d="M22 82 L72 24" ${S}/><path d="M84 10 L78 42 L56 22 Z" ${F}/>`],
  ['Total run-out', 'Geometric tolerances', `<path d="M10 82 H56 M10 82 L42 38 M56 82 L82 38" ${S}/><path d="M56 18 L52 48 L31 32 Z M94 18 L91 48 L70 34 Z" ${F}/>`],
  ['Maximum material', 'Geometric tolerances', `${CIRCLE}<path d="M32 68 V32 L50 56 L68 32 V68" ${S}/>`],
  ['Least material', 'Geometric tolerances', `${CIRCLE}<path d="M40 30 V68 H64" ${S}/>`],
  ['Projected zone', 'Geometric tolerances', `${CIRCLE}<path d="M40 70 V30 H52 A11 11 0 0 1 52 53 H40" ${S}/>`],
  ['Free state', 'Geometric tolerances', `${CIRCLE}<path d="M40 70 V30 H64 M40 49 H60" ${S}/>`],
  ['Datum feature', 'Geometric tolerances', `<rect x="28" y="8" width="44" height="40" ${S}/><path d="M50 48 V68" ${S}/><path d="M34 90 L50 64 L66 90 Z" ${F}/>`],
  ['Diameter', 'Drawing', `<circle cx="50" cy="50" r="30" ${S}/><path d="M22 90 L78 10" ${S}/>`],
  ['Counterbore', 'Drawing', `<path d="M12 28 V74 H88 V28" ${S}/>`],
  ['Countersink', 'Drawing', `<path d="M12 22 L50 78 L88 22" ${S}/>`],
  ['Depth', 'Drawing', `<path d="M14 16 H86 M50 16 V66" ${S}/><path d="M34 60 H66 L50 90 Z" ${F}/>`],
  ['Square', 'Drawing', `<rect x="18" y="18" width="64" height="64" ${S}/>`],
  ['Surface texture', 'Drawing', `<path d="M14 54 L34 88 L82 8" ${S}/>`],
  ['Surface texture, machined', 'Drawing', `<path d="M14 54 L34 88 L82 8 M14 54 H54" ${S}/>`],
  ['Surface texture, no material removed', 'Drawing', `<path d="M14 54 L34 88 L82 8" ${S}/><circle cx="34" cy="62" r="13" ${S}/>`],
  ['First angle projection', 'Drawing', `<path d="M6 38 L42 26 V74 L6 62 Z M2 50 H46 M72 20 V80 M46 50 H98" ${line(3)}/><circle cx="72" cy="50" r="24" ${line(3)}/><circle cx="72" cy="50" r="12" ${line(3)}/>`],
  ['Third angle projection', 'Drawing', `<path d="M58 38 L94 26 V74 L58 62 Z M54 50 H98 M28 20 V80 M2 50 H54" ${line(3)}/><circle cx="28" cy="50" r="24" ${line(3)}/><circle cx="28" cy="50" r="12" ${line(3)}/>`],
  ['Wear eye protection', 'Protective equipment', ppe('<path d="M20 44 H80 M24 44 V52 A11 11 0 0 0 46 52 V48 Q50 44 54 48 V52 A11 11 0 0 0 76 52 V44" fill="#fff" stroke="#fff" stroke-width="4" stroke-linejoin="round"/>')],
  ['Wear ear protection', 'Protective equipment', ppe('<path d="M28 54 V46 A22 22 0 0 1 72 46 V54" fill="none" stroke="#fff" stroke-width="6"/><rect x="21" y="48" width="15" height="25" rx="5" fill="#fff"/><rect x="64" y="48" width="15" height="25" rx="5" fill="#fff"/>')],
  ['Wear a hard hat', 'Protective equipment', ppe('<path d="M24 60 A26 28 0 0 1 76 60 Z" fill="#fff"/><path d="M18 66 H82" stroke="#fff" stroke-width="6" stroke-linecap="round"/><path d="M42 33 V48 M58 33 V48" stroke="#000" stroke-width="3"/>')],
  ['Wear gloves', 'Protective equipment', ppe('<path d="M36 78 V56 L25 46 Q22 40 29 40 L37 46 V27 Q40 22 43 27 V42 V22 Q46.5 17 50 22 V42 V24 Q53.5 19 57 24 V43 V30 Q60.5 26 64 30 V62 L62 78 Z" fill="#fff"/><path d="M36 70 H62" stroke="#000" stroke-width="3"/>')],
  ['Wear safety boots', 'Protective equipment', ppe('<path d="M34 24 H54 V50 Q74 54 78 66 V72 H34 Z" fill="#fff"/><path d="M34 65 H78" stroke="#000" stroke-width="3"/>')],
  ['Wear a mask', 'Protective equipment', ppe('<circle cx="50" cy="44" r="24" fill="#fff"/><path d="M32 48 Q50 38 68 48 V58 Q50 74 32 58 Z" fill="#000"/><path d="M26 44 L33 49 M74 44 L67 49" stroke="#000" stroke-width="3"/><circle cx="42" cy="36" r="3" fill="#000"/><circle cx="58" cy="36" r="3" fill="#000"/>')],
  ['Pinch point', 'Safety', `${TRI}<circle cx="41" cy="52" r="9" fill="none" stroke="#000" stroke-width="4"/><circle cx="59" cy="70" r="9" fill="none" stroke="#000" stroke-width="4"/><path d="M61 42 L48 58" stroke="#000" stroke-width="4"/>`],
  ['Rotating parts', 'Safety', `${TRI}<path d="M36 66 A14 14 0 1 1 52 78" fill="none" stroke="#000" stroke-width="5"/><path d="M28 62 H45 L36 75 Z" ${F}/>`],
  ['Magnetic field', 'Safety', `${TRI}<path d="M38 52 V64 A12 12 0 0 0 62 64 V52" fill="none" stroke="#000" stroke-width="8"/><path d="M32 47 H44 M56 47 H68" stroke="#000" stroke-width="3"/>`],
  ['Emergency stop', 'Safety', `<circle cx="50" cy="50" r="44" ${S}/><circle cx="50" cy="50" r="26" ${F}/>`],
  ['Do not touch', 'Safety', `<path d="M38 74 V54 L29 46 Q26 40 32 40 L39 45 V28 Q42 24 45 28 V42 V24 Q48 20 51 24 V42 V26 Q54 22 57 26 V43 V32 Q60 28 63 32 V60 L61 74 Z" ${F}/><circle cx="50" cy="50" r="42" ${S}/><path d="M20 20 L80 80" stroke="#fff" stroke-width="12"/><path d="M20 20 L80 80" ${S}/>`],
  ['On', 'Machine controls', `<path d="M50 16 V84" ${line(9)}/>`],
  ['Off', 'Machine controls', `<circle cx="50" cy="50" r="33" ${line(9)}/>`],
  ['Standby', 'Machine controls', `<path d="M34 24 A32 32 0 1 0 66 24 M50 10 V46" ${line(8)}/>`],
  ['Clockwise', 'Machine controls', `<path d="M22 70 A34 34 0 1 1 78 70" ${line(7)}/><path d="M66 60 L90 62 L74 82 Z" ${F}/>`],
  ['Anticlockwise', 'Machine controls', `<path d="M78 70 A34 34 0 1 0 22 70" ${line(7)}/><path d="M34 60 L10 62 L26 82 Z" ${F}/>`],
  ['Coolant', 'Machine controls', `<path d="M50 8 C66 34 78 48 78 63 A28 28 0 0 1 22 63 C22 48 34 34 50 8 Z" ${S}/><path d="M36 62 A14 14 0 0 0 50 76" ${line(5)}/>`],
  ['Stacking limit', 'Handling', `<rect x="26" y="66" width="48" height="24" ${S}/><rect x="26" y="38" width="48" height="24" ${S}/><path d="M12 28 H88 M50 4 V20" ${S}/><path d="M38 14 H62 L50 28 Z" ${F}/>`],
  ['Do not stack', 'Handling', `<rect x="28" y="54" width="44" height="34" ${S}/><rect x="34" y="14" width="32" height="26" ${S}/><path d="M12 12 L88 88 M88 12 L12 88" ${line(5)}/>`],
  ['No hooks', 'Handling', `<path d="M50 14 V44 A17 17 0 1 1 33 61 M38 14 H62" ${line(7)}/><path d="M12 14 L88 88 M88 14 L12 88" ${line(5)}/>`],
  ['Centre of gravity', 'Handling', `<circle cx="50" cy="50" r="28" ${S}/><path d="M50 50 V22 A28 28 0 0 1 78 50 Z M50 50 V78 A28 28 0 0 1 22 50 Z" ${F}/><path d="M50 4 V96 M4 50 H96" ${line(4)}/>`],
  ['Heavy load', 'Handling', `<path d="M24 40 H76 L90 90 H10 Z" ${F}/><circle cx="50" cy="26" r="13" ${S}/>`],
].map(([name, group, body]) => ({ name, group, svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">${body}</svg>` }))
  .concat(Object.entries(GHS).map(([code, [name, svg]]) => ({ name: `${code} ${name}`, group: 'GHS', svg })))
  .sort((a, b) => GROUPS.indexOf(a.group) - GROUPS.indexOf(b.group));
