// LabelForge ready-made outlines for shapes and cut lines, in a 100 x 100
// square. Free software under the GNU AGPL v3 or later.

const poly = (n, turn = 0) => {
  const p = Array.from({ length: n }, (_, i) => {
    const a = ((i / n) * 360 + turn - 90) * (Math.PI / 180);
    return [Math.cos(a), Math.sin(a)];
  });
  const [x0, x1] = [Math.min(...p.map((q) => q[0])), Math.max(...p.map((q) => q[0]))];
  const [y0, y1] = [Math.min(...p.map((q) => q[1])), Math.max(...p.map((q) => q[1]))];
  const f = (v) => +v.toFixed(3);
  return p.map(([x, y], i) => `${i ? 'L' : 'M'}${f(((x - x0) / (x1 - x0)) * 100)} ${f(((y - y0) / (y1 - y0)) * 100)}`).join(' ') + ' Z';
};
const star = (n, inner) => {
  const p = Array.from({ length: n * 2 }, (_, i) => {
    const a = (i / n) * Math.PI - Math.PI / 2, r = i % 2 ? inner : 50;
    return `${i ? 'L' : 'M'}${(50 + r * Math.cos(a)).toFixed(3)} ${(50 + r * Math.sin(a)).toFixed(3)}`;
  });
  return p.join(' ') + ' Z';
};
// Circle with radius r as four curves.
const hole = (cx, cy, r) => {
  const k = r * 0.5523;
  return `M${cx - r} ${cy} C${cx - r} ${cy - k} ${cx - k} ${cy - r} ${cx} ${cy - r} C${cx + k} ${cy - r} ${cx + r} ${cy - k} ${cx + r} ${cy} C${cx + r} ${cy + k} ${cx + k} ${cy + r} ${cx} ${cy + r} C${cx - k} ${cy + r} ${cx - r} ${cy + k} ${cx - r} ${cy} Z`;
};

// [key, name, outline, width, height in mm when added]
export const SHAPES = [
  ['triangle', 'Triangle', 'M50 0 L100 100 L0 100 Z', 23, 20],
  ['round_triangle', 'Rounded triangle (warning)', 'M43.5 4 C46.4 -1.3 53.6 -1.3 56.5 4 L98.9 87 C101.8 93 98 100 92 100 L8 100 C2 100 -1.8 93 1.1 87 Z', 23, 20],
  ['right_triangle', 'Right-angled triangle', 'M0 0 L100 100 L0 100 Z', 20, 20],
  ['diamond', 'Diamond', 'M50 0 L100 50 L50 100 L0 50 Z', 20, 20],
  ['pentagon', 'Pentagon', poly(5), 20, 19],
  ['hexagon', 'Hexagon', poly(6, 90), 23, 20],
  ['octagon', 'Octagon (stop)', poly(8, 22.5), 20, 20],
  ['star', 'Star', star(5, 19.1), 20, 20],
  ['seal', 'Seal', star(16, 42), 25, 25],
  ['arrow', 'Arrow', 'M0 25 L60 25 L60 0 L100 50 L60 100 L60 75 L0 75 Z', 30, 15],
  ['pipe_arrow', 'Pipe marker', 'M0 0 L85 0 L100 50 L85 100 L0 100 Z', 60, 20],
  ['double_arrow', 'Double arrow', 'M0 50 L25 0 L25 25 L75 25 L75 0 L100 50 L75 100 L75 75 L25 75 L25 100 Z', 40, 15],
  ['cross', 'Cross', 'M35 0 L65 0 L65 35 L100 35 L100 65 L65 65 L65 100 L35 100 L35 65 L0 65 L0 35 L35 35 Z', 20, 20],
  ['shield', 'Shield', 'M50 0 C65 9 82 13 100 13 L100 50 C100 75 78 91 50 100 C22 91 0 75 0 50 L0 13 C18 13 35 9 50 0 Z', 20, 24],
  ['tag', 'Tag, cut corners', 'M12 0 L100 0 L100 100 L12 100 L0 75 L0 25 Z', 60, 30],
  ['tag_hole', 'Tag with a hole', `M12 0 L100 0 L100 100 L12 100 L0 75 L0 25 Z ${hole(10, 50, 4)}`, 60, 60],
  ['ring', 'Ring', `${hole(50, 50, 50)} ${hole(50, 50, 30)}`, 25, 25],
];
