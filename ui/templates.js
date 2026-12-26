// LabelForge ready-made labels to start from.
// Free software under the GNU AGPL v3 or later.

import { SHAPES } from './shapes.js';
import { SYMBOLS } from './symbols.js';

export const text = (x, y, w, h, t, size, more = {}) => ({ x_mm: x, y_mm: y, w_mm: w, h_mm: h, kind: { type: 'text', text: t, font: 'Helvetica', size_pt: size, bold: false, italic: false, align: 'left', color: '#000000', inverse: false, ...more } });
export const bold = { bold: true };
export const mid = { align: 'center', valign: 'middle', shrink: true };
export const code = (x, y, w, h, symbology, data, more = {}) => ({ x_mm: x, y_mm: y, w_mm: w, h_mm: h, kind: { type: 'barcode', symbology, data, show_text: true, text_size_pt: 8, qr_ecc: '', columns: 0, maxi_mode: 0, maxi_primary: '', quiet_zone: false, color: '#000000', ...more } });
export const shape = (type, x, y, w, h, more = {}) => ({ x_mm: x, y_mm: y, w_mm: w, h_mm: h, kind: { type, stroke_mm: 0.3, stroke: '#000000', fill: '', radius_mm: 0, cut: false, ...more } });
export const rect = (...a) => shape('rect', ...a);
export const line = (x, y, w, h, mm = 0.3) => shape('line', x, y, w, h, { stroke_mm: mm });
export const solid = (fill, more = {}) => ({ stroke_mm: 0, fill, ...more });
export const cut = (more = {}) => ({ cut: true, stroke_mm: 0, ...more });
const outline = (key) => SHAPES.find((s) => s[0] === key)[2];
export const symbol = (name, x, y, size, color = '#000000') => ({ x_mm: x, y_mm: y, w_mm: size, h_mm: size, name, kind: { type: 'image', path: '', data_uri: 'data:image/svg+xml;base64,' + btoa(SYMBOLS.find((s) => s.name === name).svg.replaceAll('#000', color)) } });
export const ask = (name, prompt, def = '', rules = {}) => ({ name, source: 'prompt', prompt, default: def, rules });
const date = (name, pattern = '{DD}/{MM}/{YYYY}', more = {}) => ({ name, source: 'date', pattern, offset_days: 0, offset_months: 0, ...more });
const counter = (name, id, pattern, more = {}) => ({ name, source: 'global', counter: id, pattern, step: 1, reset: '', ...more });
const serial = (name, pattern) => ({ name, source: 'serial', pattern, start: 1, step: 1 });

export const label = (name, width_mm, height_mm, objects, variables = [], more = {}) => ({
  name,
  label: { schema: 1, name, width_mm, height_mm, corner_radius_mm: 2, dpi: 600, layers: [], variables, objects: objects.map((o, i) => ({ id: o.kind.type + (i + 1), rotation: 0, locked: false, ...o })), ...more },
});
// Ribbon colours of the Rebo SMS-R1, and its label settings.
const YELLOW = '#ffe70e', RED = '#de0d10', GREEN = '#117827', BLUE = '#16368d', WHITE = '#ffffff';
export const sms = (tape) => ({ model: 'sms-r1', dpi: 300, tape, corner_radius_mm: 0 });

export const TEMPLATES = [
  label('Raw material tag', 100, 60, [
    rect(1.5, 1.5, 97, 57, { stroke_mm: 0.5, radius_mm: 1.5 }),
    text(4, 4, 65, 9, '{material}', 20, { ...bold, shrink: true }), text(4, 15, 65, 5, 'Size: {size}', 11), text(4, 21, 65, 5, 'Heat / cast no: {heat}', 11), text(4, 27, 65, 5, 'Supplier: {supplier}', 11), text(4, 33, 65, 5, 'Received: {date}', 11),
    code(72, 5, 24, 24, 'datamatrix', '{material}|{size}|{heat}'), code(4, 41, 92, 15, 'code128', '{heat}'),
  ], [ask('material', 'Material', '316L stainless'), ask('size', 'Size', '25 mm round x 3 m'), ask('heat', 'Heat number', 'H48213', { required: true }), ask('supplier', 'Supplier'), date('date')]),
  label('Bin location', 100, 38, [
    text(3, 3, 60, 22, '{aisle}-{bay}-{shelf}', 48, { ...bold, valign: 'middle', shrink: true }), text(3, 27, 60, 8, '{part}', 14, { shrink: true, valign: 'middle' }), code(66, 3, 31, 31, 'qr', '{aisle}-{bay}-{shelf}'),
  ], [ask('aisle', 'Aisle', 'A'), ask('bay', 'Bay', '04'), ask('shelf', 'Shelf', '2'), ask('part', 'What is stored here', 'M8 cap screws')]),
  label('Tool drawer', 80, 20, [
    text(3, 2, 52, 10, '{tool}', 20, { ...bold, shrink: true, valign: 'middle' }), text(3, 12.5, 52, 5, '{detail}', 10, { shrink: true }), code(59, 1.5, 17, 17, 'datamatrix', '{tool}'),
  ], [ask('tool', 'Tool', '6 mm end mill'), ask('detail', 'Detail', '4 flute, TiAlN, stub')]),
  label('Quality: passed or rejected', 60, 40, [
    { ...symbol('Inspected', 3, 3, 16), condition: 'result = "PASSED"' }, { ...symbol('Rejected', 3, 3, 16), condition: 'result <> "PASSED"' },
    text(21, 3, 36, 16, '{result}', 22, { ...bold, shrink: true, valign: 'middle' }), line(3, 21, 54, 0), text(3, 23, 54, 5, 'Part {part}   Qty {qty}', 10, { shrink: true }), text(3, 28.5, 54, 5, 'By {who}   {date}', 10, { shrink: true }), text(3, 34, 54, 4, '{no}', 8),
  ], [ask('result', 'Result', 'PASSED', { options: ['PASSED', 'REJECTED', 'ON HOLD'] }), ask('part', 'Part number', '10098101'), ask('qty', 'Quantity', '1'), ask('who', 'Inspector', '', { remember: true }), date('date'), counter('no', 'inspection', 'QC-{YY}-{SEQ:00000}', { reset: 'year' })]),
  label('Calibration sticker', 38, 25, [
    rect(0.8, 0.8, 36.4, 7.2, solid('#000000', { radius_mm: 1 })), text(1, 0.8, 36, 7.2, 'CALIBRATED', 12, { ...bold, ...mid, color: '#ffffff' }),
    text(2, 9.5, 24, 4, 'ID: {id}', 8, { shrink: true }), text(2, 14, 24, 4, 'Done: {done}', 8), text(2, 18.5, 24, 5, 'Due: {due}', 9, bold), code(27, 10, 9.5, 9.5, 'datamatrix', '{id}'),
  ], [ask('id', 'Gauge number', 'MIC-014', { required: true }), date('done'), date('due', '{DD}/{MM}/{YYYY}', { offset_months: 12 })]),
  label('Asset tag', 50, 25, [
    text(2, 2, 28, 5, 'PROPERTY OF', 7), text(2, 5.5, 28, 7, '{owner}', 12, { ...bold, shrink: true }), text(2, 17, 28, 6, '{asset}', 13, bold), code(31, 4, 17, 17, 'qr', '{asset}'),
  ], [{ name: 'owner', source: 'fixed', value: 'My company' }, counter('asset', 'asset', 'A-{SEQ:00000}')]),
  label('Serial number plate', 60, 30, [
    rect(1, 1, 58, 28, { stroke_mm: 0.4, radius_mm: 1 }), text(3, 3, 54, 7, '{model}', 14, { ...bold, shrink: true }), text(3, 11, 34, 5, 'S/N {sn}', 10, bold), text(3, 16.5, 34, 5, 'Built {week}', 9), text(3, 22, 34, 5, '{rating}', 9, { shrink: true }), code(41, 11, 15.5, 15.5, 'datamatrix', '{sn}'),
  ], [{ name: 'model', source: 'fixed', value: 'Model 100' }, { name: 'rating', source: 'fixed', value: '230 V  50 Hz  1.5 kW' }, counter('sn', 'serial', '{YY}{WW}-{SEQ:0000}'), date('week', 'week {WW}, {YYYY}')]),
  label('Box contents', 100, 70, [
    text(4, 3, 92, 7, 'BOX {box}', 16, bold),
    text(4, 11, 92, 4.5, 'Order {order}   Packed {date}', 9),
    { x_mm: 4, y_mm: 18, w_mm: 92, h_mm: 26, kind: { type: 'table', rows: [['Part', 'Description', 'Qty'], ['{part1}', '{desc1}', '{qty1}'], ['{part2}', '{desc2}', '{qty2}'], ['{part3}', '{desc3}', '{qty3}']], col_widths: [2, 4, 1], aligns: ['left', 'left', 'right'], font: 'Helvetica', size_pt: 8, color: '#000000', header: true, header_fill: '#000000', grid: 'all', line_mm: 0.25, pad_mm: 0.8, wrap: true, shrink: true } },
    text(4, 47, 60, 20, 'Check the count before closing\nKeep dry\nThis side up', 8, { list: 'bullet', wrap: true }),
    code(70, 46, 22, 22, 'qr', '{box};{order}', { show_text: false }),
  ], [ask('box', 'Box number', '1 of 1'), ask('order', 'Order', 'SO-1001'), date('date'),
    ask('part1', 'Part 1', '10098101'), ask('desc1', 'Description 1', 'Bush, stainless'), ask('qty1', 'Quantity 1', '50'),
    ask('part2', 'Part 2', ''), ask('desc2', 'Description 2', ''), ask('qty2', 'Quantity 2', ''),
    ask('part3', 'Part 3', ''), ask('desc3', 'Description 3', ''), ask('qty3', 'Quantity 3', '')]),
  // A header label before every ten parts says what is in the batch.
  label('Parts in batches, with header label', 60, 30, [
    text(3, 2.5, 38, 7, '{part}', 14, { ...bold, shrink: true }), text(3, 10.5, 38, 5, 'S/N {sn}', 10, bold), text(3, 16.5, 38, 4.5, 'Order {order}', 9), text(3, 22, 38, 4.5, '{batch_pos} of {batch_labels} in bag {batch_no}', 8, { shrink: true }),
    code(42, 6, 15, 15, 'datamatrix', '{part};{sn}', { show_text: false }),
    { ...rect(1, 1, 58, 8, solid('#000000', { radius_mm: 1 })), part: 'header' }, { ...text(1, 1, 58, 8, 'BAG {batch_no} OF {batch_of}', 14, { ...bold, ...mid, color: '#ffffff' }), part: 'header' },
    { ...text(3, 10.5, 54, 6, '{part}', 12, { ...bold, shrink: true }), part: 'header' }, { ...text(3, 17, 54, 4.5, 'Pieces: {batch_labels}, order {order}', 9, { shrink: true }), part: 'header' }, { ...text(3, 22, 54, 4.5, 'S/N {first.sn} to {last.sn}', 9, { shrink: true }), part: 'header' },
  ], [ask('part', 'Part number', '10098101'), ask('order', 'Order', 'SO-1001'), serial('sn', '{SEQ:0000}')], { schema: 2, batch: { header: true, tail: false, split: 'count', count: 10, field: '' } }),
  label('Hang tag, both sides', 50, 80, [
    shape('ellipse', 22.5, 3, 5, 5, { stroke_mm: 0.3 }), text(3, 12, 44, 10, '{part}', 18, { ...bold, ...mid }), text(3, 23, 44, 6, '{name}', 11, { ...mid }), code(12.5, 33, 25, 25, 'qr', '{part}', { show_text: false }), text(3, 62, 44, 5, 'Lot {lot}', 10, { align: 'center' }), text(3, 69, 44, 5, '{date}', 9, { align: 'center' }),
    { ...shape('ellipse', 22.5, 3, 5, 5, { stroke_mm: 0.3 }), part: 'back' }, { ...text(4, 12, 42, 6, 'Handling', 12, bold), part: 'back' },
    { ...text(4, 20, 42, 30, 'Keep dry\nDo not stack\nReturn the tag with the parts', 9, { list: 'bullet', wrap: true }), part: 'back' }, { ...text(4, 62, 42, 12, 'Checked by: ___________', 9, { shrink: true }), part: 'back' },
  ], [ask('part', 'Part number', '10098101'), ask('name', 'Description', 'Bush, stainless'), ask('lot', 'Lot', 'L-2401'), date('date')], { schema: 2, two_sided: true, flip: '' }),
  label('Shipping label', 101.6, 152.4, [
    text(5, 5, 60, 4, 'FROM', 8), text(5, 9, 91, 18, '{from}', 10, { wrap: true }), line(3, 30, 95.6, 0, 0.6), text(5, 33, 60, 4, 'TO', 8), text(5, 38, 91, 42, '{to}', 18, { ...bold, wrap: true, shrink: true }), line(3, 83, 95.6, 0, 0.6),
    text(5, 86, 45, 5, 'Order {order}', 11), text(5, 92, 45, 5, 'Parcel {n} of {total}', 11), text(50, 86, 47, 5, 'Weight {weight} kg', 11), line(3, 100, 95.6, 0, 0.6), code(8, 105, 85, 28, 'code128', '{order}-{n}'), symbol('This way up', 66, 136, 13), symbol('Fragile', 82, 136, 13),
  ], [{ name: 'from', source: 'fixed', value: 'My company\nStreet 1\nTown' }, ask('to', 'Send to', 'Customer name, street, town'), ask('order', 'Order number', '10045', { required: true }), ask('weight', 'Weight in kg', '1.0'), ask('total', 'Number of parcels', '1'), serial('n', '{SEQ:0}')]),
  label('Shelf price', 60, 40, [
    text(3, 2, 54, 10, '{product}', 13, { ...bold, wrap: true, shrink: true }), text(3, 13, 54, 14, '{price}', 32, { ...bold, align: 'right', valign: 'middle', shrink: true }), code(3, 28, 34, 10, 'ean13', '{ean}'),
  ], [ask('product', 'Product', 'Hex key set, 9 pieces'), ask('price', 'Price', '12.50'), ask('ean', 'EAN (12 or 13 digits)', '590123412345')]),
  label('Cable flag', 60, 25, [
    text(1, 3, 28, 12, '{cable}', 18, { ...bold, ...mid }), text(1, 15, 28, 6, '{to}', 9, mid), text(31, 3, 28, 12, '{cable}', 18, { ...bold, ...mid }), text(31, 15, 28, 6, '{to}', 9, mid), { ...line(30, 0, 0, 25, 0.1), no_print: true, name: 'Fold here' },
  ], [serial('cable', 'W{SEQ:000}'), ask('to', 'Goes to', 'Cabinet 2, X4')]),
  label('Jar or storage label', 57, 32, [
    rect(1, 1, 55, 30, { stroke_mm: 0.5, radius_mm: 2 }), text(3, 4, 51, 12, '{what}', 22, { ...bold, ...mid }), line(8, 18, 41, 0), text(3, 20, 51, 5, 'Made {made}', 9, { align: 'center' }), text(3, 25, 51, 5, 'Use by {use}', 9, { align: 'center' }),
  ], [ask('what', 'What is in it', 'Strawberry jam'), date('made'), date('use', '{DD}/{MM}/{YYYY}', { offset_months: 12 })]),
  label('Warning sign (SMS-R1)', 100, 140, [
    rect(1, 1, 98, 138, cut({ radius_mm: 4 })), rect(4, 4, 92, 132, { stroke_mm: 1.5, radius_mm: 2.5 }),
    symbol('Electricity', 14, 12, 72), rect(4, 96, 92, 40, solid('#000000')), text(7, 98, 86, 16, 'DANGER', 48, { ...bold, ...mid, color: YELLOW }), text(7, 115, 86, 18, '{message}', 20, { ...bold, ...mid, color: YELLOW, wrap: true }),
  ], [ask('message', 'Message', '400 volts')], sms('Yellow')),
  label('Pipe marker (SMS-R1)', 260, 100, [
    shape('path', 2, 2, 256, 96, { d: outline('pipe_arrow'), ...cut() }),
    text(12, 20, 170, 38, '{fluid}', 100, { ...bold, ...mid, color: WHITE }), text(12, 62, 170, 18, '{detail}', 36, { ...mid, color: WHITE }), shape('path', 188, 30, 48, 40, { d: outline('arrow'), ...solid(WHITE) }),
  ], [ask('fluid', 'What is in the pipe', 'WATER'), ask('detail', 'Detail', 'Cooling, 6 bar')], sms('Green Pipe Marker')),
  label('Machine plate (SMS-R1)', 100, 60, [
    rect(1, 1, 98, 58, cut({ radius_mm: 3 })), rect(3, 3, 94, 14, solid(BLUE, { radius_mm: 2 })), text(5, 3, 90, 14, '{machine}', 26, { ...bold, ...mid, color: WHITE }),
    text(5, 21, 58, 7, 'No. {no}', 16, bold), text(5, 30, 58, 6, 'Service: {service}', 12), text(5, 38, 58, 6, 'Contact: {contact}', 12, { shrink: true }), code(68, 22, 26, 26, 'qr', '{no}'), text(5, 50, 90, 5, 'Scan for the manual', 9),
  ], [ask('machine', 'Machine', 'CNC LATHE 3'), ask('no', 'Machine number', 'M-0003'), ask('service', 'Service every', '6 months'), ask('contact', 'Contact')], sms('White')),
  label('Valve tag (SMS-R1)', 60, 60, [
    shape('ellipse', 1, 1, 58, 58, cut()), shape('ellipse', 3.5, 3.5, 53, 53, { stroke_mm: 1.2, stroke: RED }), text(8, 8, 44, 44, '{system}', 14, { ...bold, curve: 'top', color: RED }), text(12, 21, 36, 20, '{valve}', 40, { ...bold, ...mid }), text(8, 8, 44, 44, '{state}', 11, { curve: 'bottom' }),
  ], [ask('system', 'System', 'COMPRESSED AIR'), serial('valve', '{SEQ:00}'), ask('state', 'Normal position', 'NORMALLY OPEN', { options: ['NORMALLY OPEN', 'NORMALLY CLOSED'] })], sms('White')),
  label('First aid sign (SMS-R1)', 100, 100, [
    rect(1, 1, 98, 98, cut({ radius_mm: 4 })), rect(1, 1, 98, 98, solid(GREEN, { radius_mm: 4 })), shape('path', 28, 12, 44, 44, { d: outline('cross'), ...solid(WHITE) }), text(6, 64, 88, 26, 'First aid', 54, { ...bold, ...mid, color: WHITE }),
  ], [], sms('White')),
];
