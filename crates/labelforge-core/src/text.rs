//! Text measuring and layout: word wrap, shrink-to-fit and simple rich text
//! (`<b>`, `<i>`, `<u>`). Widths come from the real font files (system fonts
//! via fontdb), so line breaks are the same in the designer, exports and
//! direct printing.

use resvg::usvg::fontdb::{self, Database, Family, Query, Stretch, Style, Weight};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The system font database, shared with the rasteriser.
pub fn fonts() -> Arc<Database> {
    static DB: OnceLock<Arc<Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        // Make the generic families point at a font that exists here.
        for fam in ["Helvetica", "Arial", "Liberation Sans", "DejaVu Sans", "Segoe UI"] {
            if db.faces().any(|f| f.families.iter().any(|(n, _)| n == fam)) {
                db.set_sans_serif_family(fam);
                break;
            }
        }
        Arc::new(db)
    })
    .clone()
}

/// A piece of text with one style.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// Split `<b>…</b>`, `<i>…</i>` and `<u>…</u>` markup into spans. Unknown or
/// unbalanced tags are kept as text.
pub fn parse_rich(src: &str, bold: bool, italic: bool) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let (mut b, mut i, mut u) = (0i32, 0i32, 0i32);
    let mut cur = String::new();
    let mut rest = src;
    let push = |out: &mut Vec<Span>, cur: &mut String, b: i32, i: i32, u: i32| {
        if !cur.is_empty() {
            out.push(Span { text: std::mem::take(cur), bold: bold || b > 0, italic: italic || i > 0, underline: u > 0 });
        }
    };
    while let Some(pos) = rest.find('<') {
        cur.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let tag = ["<b>", "</b>", "<i>", "</i>", "<u>", "</u>"].into_iter().find(|t| rest.to_ascii_lowercase().starts_with(t));
        match tag {
            Some(t) => {
                push(&mut out, &mut cur, b, i, u);
                match t {
                    "<b>" => b += 1,
                    "</b>" => b = (b - 1).max(0),
                    "<i>" => i += 1,
                    "</i>" => i = (i - 1).max(0),
                    "<u>" => u += 1,
                    _ => u = (u - 1).max(0),
                }
                rest = &rest[t.len()..];
            }
            None => {
                cur.push('<');
                rest = &rest[1..];
            }
        }
    }
    cur.push_str(rest);
    push(&mut out, &mut cur, b, i, u);
    out
}

type FaceKey = (String, bool, bool);

/// Glyph advances (in em) for one font face, cached per character.
struct Metrics {
    id: Option<fontdb::ID>,
    advances: HashMap<char, f64>,
}

fn face_for(db: &Database, family: &str, bold: bool, italic: bool) -> Option<fontdb::ID> {
    let fams = [Family::Name(family), Family::Name("Helvetica"), Family::Name("Arial"), Family::SansSerif];
    db.query(&Query {
        families: &fams,
        weight: if bold { Weight::BOLD } else { Weight::NORMAL },
        stretch: Stretch::Normal,
        style: if italic { Style::Italic } else { Style::Normal },
    })
}

/// Width of `text` in mm at font size `size_mm`.
pub fn measure(family: &str, bold: bool, italic: bool, size_mm: f64, text: &str) -> f64 {
    static CACHE: OnceLock<Mutex<HashMap<FaceKey, Metrics>>> = OnceLock::new();
    let db = fonts();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    let m = cache
        .entry((family.to_string(), bold, italic))
        .or_insert_with(|| Metrics { id: face_for(&db, family, bold, italic), advances: HashMap::new() });
    let mut em = 0.0;
    let missing: Vec<char> = text.chars().filter(|c| !m.advances.contains_key(c)).collect();
    if !missing.is_empty() {
        let found: Vec<(char, f64)> = m
            .id
            .and_then(|id| {
                db.with_face_data(id, |data, index| {
                    let face = ttf_parser::Face::parse(data, index).ok()?;
                    let upem = face.units_per_em() as f64;
                    Some(
                        missing
                            .iter()
                            .map(|&c| {
                                let adv = face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).map(|a| a as f64 / upem).unwrap_or(0.55);
                                (c, adv)
                            })
                            .collect(),
                    )
                })
                .flatten()
            })
            .unwrap_or_else(|| missing.iter().map(|&c| (c, 0.55)).collect());
        m.advances.extend(found);
    }
    for c in text.chars() {
        em += m.advances.get(&c).copied().unwrap_or(0.55);
    }
    em * size_mm
}

/// One laid-out line: its spans and total width in mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub spans: Vec<Span>,
    pub width: f64,
}

/// Break spans into lines: at `\n` always, and at spaces when `wrap_mm` is
/// set (a word longer than the line is split between characters).
pub fn layout(spans: &[Span], family: &str, size_mm: f64, wrap_mm: Option<f64>) -> Vec<Line> {
    let w = |s: &Span| measure(family, s.bold, s.italic, size_mm, &s.text);
    let mut lines = vec![Line { spans: vec![], width: 0.0 }];
    // Words: (text, style) pieces, each ending in its trailing space if any.
    for sp in spans {
        for (k, para) in sp.text.split('\n').enumerate() {
            if k > 0 {
                lines.push(Line { spans: vec![], width: 0.0 });
            }
            let words: Vec<&str> = para.split_inclusive(' ').collect();
            for word in words {
                let piece = Span { text: word.to_string(), ..sp.clone() };
                let pw = w(&piece);
                let line = lines.last_mut().unwrap();
                let trimmed = Span { text: word.trim_end().to_string(), ..sp.clone() };
                let fits = match wrap_mm {
                    None => true,
                    Some(max) => line.width + w(&trimmed) <= max + 1e-6 || line.spans.is_empty(),
                };
                if fits {
                    // A single word wider than the line: split it by characters.
                    if let Some(max) = wrap_mm.filter(|&m| line.spans.is_empty() && w(&trimmed) > m) {
                        let mut chunk = String::new();
                        for c in word.chars() {
                            let mut t = chunk.clone();
                            t.push(c);
                            if !chunk.is_empty() && measure(family, sp.bold, sp.italic, size_mm, t.trim_end()) > max {
                                let s = Span { text: std::mem::take(&mut chunk), ..sp.clone() };
                                let l = lines.last_mut().unwrap();
                                l.width += w(&s);
                                l.spans.push(s);
                                lines.push(Line { spans: vec![], width: 0.0 });
                            }
                            chunk.push(c);
                        }
                        let s = Span { text: chunk, ..sp.clone() };
                        let l = lines.last_mut().unwrap();
                        l.width += w(&s);
                        l.spans.push(s);
                    } else {
                        line.width += pw;
                        line.spans.push(piece);
                    }
                } else {
                    lines.push(Line { spans: vec![piece], width: pw });
                }
            }
        }
    }
    // Trailing spaces do not count towards the width (alignment).
    for l in &mut lines {
        if let Some(last) = l.spans.last_mut() {
            let t = last.text.trim_end().to_string();
            if t.len() != last.text.len() {
                let before = measure(family, last.bold, last.italic, size_mm, &last.text);
                let after = measure(family, last.bold, last.italic, size_mm, &t);
                l.width -= before - after;
                last.text = t;
            }
        }
    }
    lines
}

/// Height of `n` lines: the first is one font size, each next adds a line.
pub fn block_height(n: usize, size_mm: f64, spacing: f64) -> f64 {
    if n == 0 {
        0.0
    } else {
        size_mm + (n - 1) as f64 * size_mm * spacing
    }
}

/// Lay out text, shrinking the font (down to `min_mm`) until it fits the
/// box when `shrink` is on. Returns the font size used and the lines.
pub fn fit(spans: &[Span], family: &str, size_mm: f64, box_w: f64, box_h: f64, wrap: bool, shrink: bool, spacing: f64, min_mm: f64) -> (f64, Vec<Line>) {
    let mut size = size_mm;
    loop {
        let lines = layout(spans, family, size, if wrap { Some(box_w) } else { None });
        let fits = lines.iter().all(|l| l.width <= box_w + 1e-6) && block_height(lines.len(), size, spacing) <= box_h + 1e-6;
        if !shrink || fits || size <= min_mm {
            return (size, lines);
        }
        size = (size * 0.94).max(min_mm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rich_markup() {
        let s = parse_rich("Part <b>{part}</b> <i>x</i><u>y</u> a<b", false, false);
        let t: Vec<_> = s.iter().map(|x| (x.text.as_str(), x.bold, x.italic, x.underline)).collect();
        assert_eq!(t, vec![("Part ", false, false, false), ("{part}", true, false, false), (" ", false, false, false), ("x", false, true, false), ("y", false, false, true), (" a<b", false, false, false)]);
    }

    #[test]
    fn measuring_and_wrapping() {
        let one = measure("Helvetica", false, false, 4.0, "M");
        assert!(one > 2.0 && one < 4.5, "{one}");
        assert!(measure("Helvetica", true, false, 4.0, "Hello") >= measure("Helvetica", false, false, 4.0, "Hello"));
        let spans = parse_rich("Stainless steel bush, 8 mm bore, ground finish", false, false);
        let width = measure("Helvetica", false, false, 3.0, "Stainless steel bush,");
        let lines = layout(&spans, "Helvetica", 3.0, Some(width + 0.5));
        assert!(lines.len() >= 2);
        assert_eq!(lines[0].spans.iter().map(|s| s.text.as_str()).collect::<String>(), "Stainless steel bush,");
        assert!(lines.iter().all(|l| l.width <= width + 0.5 + 1e-6));
        // No wrap: only newlines break.
        assert_eq!(layout(&parse_rich("a b\nc", false, false), "Helvetica", 3.0, None).len(), 2);
        // A long word is split.
        let long = layout(&parse_rich("ABCDEFGHIJKLMNOPQRSTUVWXYZ", false, false), "Helvetica", 3.0, Some(10.0));
        assert!(long.len() > 1 && long.iter().all(|l| l.width <= 10.0 + 1e-6));
    }

    #[test]
    fn shrink_to_fit() {
        let spans = parse_rich("10098101-A-0042", false, false);
        let (size, lines) = fit(&spans, "Helvetica", 10.0, 20.0, 10.0, false, true, 1.2, 1.0);
        assert!(size < 10.0);
        assert!(lines[0].width <= 20.0 + 1e-6);
        let (same, _) = fit(&spans, "Helvetica", 10.0, 20.0, 10.0, false, false, 1.2, 1.0);
        assert_eq!(same, 10.0);
    }
}
