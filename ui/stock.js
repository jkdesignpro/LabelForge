// LabelForge label stock library. Free software under the GNU AGPL v3 or later.
// Sizes in mm. Sheet layouts are worked out from the published sizes of each
// stock code; always check the first print against your packet, because
// makers change layouts. Brand names identify compatible stock only.

export const ROLLS = [
  ['100 x 50 mm', 100, 50], ['100 x 100 mm', 100, 100], ['100 x 150 mm (4 x 6 in shipping)', 101.6, 152.4],
  ['102 x 76 mm (4 x 3 in)', 101.6, 76.2], ['76 x 51 mm (3 x 2 in)', 76.2, 50.8], ['60 x 40 mm', 60, 40],
  ['57 x 32 mm', 57, 32], ['50 x 25 mm', 50, 25], ['40 x 20 mm', 40, 20], ['38 x 25 mm', 38, 25], ['25 x 12 mm', 25, 12],
];

// Rebo SMS-R1: 103 mm wide tape, labels up to 2500 mm long (Rebo's manual).
export const SMS_R1 = [
  ['103 x 50 mm', 103, 50], ['103 x 103 mm', 103, 103], ['103 x 150 mm', 103, 150], ['103 x 210 mm', 103, 210], ['103 x 300 mm', 103, 300],
  ['103 x 500 mm', 103, 500], ['103 x 1000 mm', 103, 1000],
  ['Round sign, 100 mm', 100, 100], ['Pipe marker 103 x 260 mm', 103, 260], ['Machine plate 80 x 50 mm', 80, 50], ['Asset tag 50 x 25 mm', 50, 25],
];

const A4 = [210, 297], LETTER = [215.9, 279.4];
// [name, page, label w, label h, columns, rows, left, top, pitch x, pitch y]
const SHEETS_RAW = [
  ['Avery L7160 / J8160 (21 per A4)', A4, 63.5, 38.1, 3, 7, 7.21, 15.15, 66.04, 38.1],
  ['Avery L7159 / J8159 (24 per A4)', A4, 63.5, 33.9, 3, 8, 7.21, 12.9, 66.04, 33.9],
  ['Avery L7163 / J8163 (14 per A4)', A4, 99.1, 38.1, 2, 7, 4.65, 15.15, 101.6, 38.1],
  ['Avery L7173 (10 per A4)', A4, 99.1, 57, 2, 5, 4.65, 6, 101.6, 57],
  ['Avery L7165 / J8165 (8 per A4)', A4, 99.1, 67.7, 2, 4, 4.65, 13.1, 101.6, 67.7],
  ['Avery L7166 / J8166 (6 per A4)', A4, 99.1, 93.1, 2, 3, 4.65, 8.85, 101.6, 93.1],
  ['Avery L7169 / J8169 (4 per A4)', A4, 99.1, 139, 2, 2, 4.65, 9.5, 101.6, 139],
  ['Avery L7168 / J8168 (2 per A4)', A4, 199.6, 143.5, 1, 2, 5.2, 5, 199.6, 143.5],
  ['Avery L7167 / J8167 (1 per A4)', A4, 199.6, 289.1, 1, 1, 5.2, 3.95, 199.6, 289.1],
  ['Avery L7651 / J8651 (65 per A4)', A4, 38.1, 21.2, 5, 13, 4.67, 10.7, 40.64, 21.2],
  ['Avery 5160 / 8160 (30 per Letter)', LETTER, 66.675, 25.4, 3, 10, 4.7625, 12.7, 69.85, 25.4],
  ['Avery 5161 / 8161 (20 per Letter)', LETTER, 101.6, 25.4, 2, 10, 3.969, 12.7, 106.363, 25.4],
  ['Avery 5163 / 8163 (10 per Letter)', LETTER, 101.6, 50.8, 2, 5, 3.969, 12.7, 106.363, 50.8],
  ['Avery 5164 / 8164 (6 per Letter)', LETTER, 101.6, 84.667, 2, 3, 3.969, 12.7, 106.363, 84.667],
  ['Avery 5168 / 8168 (4 per Letter)', LETTER, 88.9, 127, 2, 2, 12.7, 12.7, 101.6, 127],
  ['Avery 5167 / 8167 (80 per Letter)', LETTER, 44.45, 12.7, 4, 20, 7.62, 12.7, 52.07, 12.7],
];

export const SHEETS = SHEETS_RAW.map(([name, [pw, ph], w, h, columns, rows, left, top, px, py]) => ({
  name, w, h, sheet: { name, page_width_mm: pw, page_height_mm: ph, columns, rows, left_mm: left, top_mm: top, pitch_x_mm: px, pitch_y_mm: py, down_first: false },
}));
