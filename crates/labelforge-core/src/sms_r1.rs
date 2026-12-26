//! The Rebo SMS-R1: a thermal-transfer print-and-cut sign and label system.
//!
//! It prints solid ribbon colours (no grey, no mixing), one ribbon at a time,
//! on 103 mm tape and cuts any closed outline. It has a Windows driver only.
//!
//! Sources: Rebo's SMS-R1 user manual (label and tape limits, cut line rules)
//! and the colour table in Rebo's driver 1.21.8.1 (ribbon and tape colours).
//! NOT PROVEN on a real SMS-R1 yet.

use crate::vector::{is_closed, Drawing, Item, Rgb};
use resvg::tiny_skia::{FillRule, PathBuilder, Pixmap, Rect};
use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub name: &'static str,
    pub rgb: Rgb,
}

const fn m(name: &'static str, r: u8, g: u8, b: u8) -> Material {
    Material { name, rgb: [r, g, b] }
}

/// Ribbon colours. The driver picks the ribbon from the exact RGB value.
pub const RIBBONS: &[Material] = &[
    m("Black", 0, 0, 0),
    m("White", 255, 255, 255),
    m("Yellow", 255, 231, 14),
    m("Orange", 255, 102, 0),
    m("Red", 222, 13, 16),
    m("Green", 17, 120, 39),
    m("Brown", 177, 95, 42),
    m("Blue", 22, 54, 141),
    m("Pink", 250, 119, 189),
    m("Purple", 130, 33, 104),
    m("Gray", 134, 141, 147),
    m("Silver", 229, 229, 229),
    m("Gold", 204, 153, 51),
    m("Dark Blue", 22, 41, 136),
    m("Light Blue", 0, 255, 255),
];

/// Tape colours, for the preview.
pub const TAPES: &[Material] = &[
    m("White", 255, 255, 255),
    m("Transparent", 242, 242, 242),
    m("Yellow", 255, 196, 15),
    m("Yellow E", 237, 207, 69),
    m("Orange", 255, 102, 0),
    m("Pink", 250, 119, 189),
    m("Red", 193, 0, 1),
    m("Red Signalisation", 219, 31, 35),
    m("Green Signalisation", 15, 99, 49),
    m("Green Pipe Marker", 59, 177, 5),
    m("Green Dark", 7, 91, 41),
    m("Blue Signalisation", 22, 54, 141),
    m("Blue Pipe Marker", 60, 114, 202),
    m("Brown Pipe Marker", 177, 95, 42),
    m("Brown", 54, 31, 13),
    m("Brown Light", 160, 136, 76),
    m("Purple", 130, 33, 104),
    m("Gray", 191, 191, 191),
    m("Black", 0, 0, 0),
    m("Gold Brushed", 189, 165, 79),
    m("Aluminium Matt", 204, 204, 204),
    m("Silver Brushed", 229, 229, 229),
    m("Aluminium Gloss", 229, 229, 229),
    m("Aluminium Semi Gloss", 229, 229, 229),
    m("Photoluminescent", 246, 248, 227),
    m("Yellow RT", 250, 184, 41),
    m("Yellow Fluorescent", 255, 255, 71),
    m("Orange-Red Fluorescent", 255, 51, 50),
    m("Pink Fluorescent", 255, 31, 120),
    m("Green Fluorescent", 5, 232, 18),
];

pub const MAX_WIDTH_MM: f64 = 103.0;
pub const MAX_LENGTH_MM: f64 = 2500.0;
pub const MIN_LENGTH_MM: f64 = 10.0;

/// The ribbon closest to a colour, and whether it is that ribbon's exact value.
pub fn ribbon(c: Rgb) -> (&'static Material, bool) {
    let far = |r: &&Material| r.rgb.iter().zip(c).zip([3, 6, 1]).map(|((a, b), w)| (*a as i32 - b as i32).pow(2) * w).sum::<i32>();
    let best = RIBBONS.iter().min_by_key(far).unwrap();
    (best, best.rgb == c)
}

/// What a label will do on the SMS-R1.
#[derive(Serialize, Default, Debug, Clone, PartialEq)]
pub struct Check {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Ribbons the label needs, one print pass each.
    pub ribbons: Vec<&'static str>,
    /// The label has its own cut line (otherwise Rebo's Manager adds a rectangle).
    pub cut: bool,
}

/// Check a label against the machine's limits and colours.
pub fn check(d: &Drawing) -> Check {
    let mut c = Check::default();
    let (w, h) = (d.width_mm as f64, d.height_mm as f64);
    let mm = |v: f64| crate::render::num((v * 10.0).round() / 10.0);
    // The Manager can turn labels, so only the shorter side must fit the tape.
    if w.min(h) > MAX_WIDTH_MM + 0.05 {
        c.errors.push(format!("The label is {} x {} mm. The SMS-R1 prints up to {} mm across the tape.", mm(w), mm(h), mm(MAX_WIDTH_MM)));
    } else if w > MAX_WIDTH_MM + 0.05 {
        c.warnings.push(format!("The label is wider than the {} mm tape. Turn on quarter turn in the printer's settings.", mm(MAX_WIDTH_MM)));
    }
    if w.max(h) > MAX_LENGTH_MM {
        c.errors.push(format!("The label is {} mm long. The SMS-R1 takes up to {} mm.", mm(w.max(h)), mm(MAX_LENGTH_MM)));
    }
    if h < MIN_LENGTH_MM {
        c.warnings.push(format!("The label is {} mm long. The SMS-R1 needs at least {} mm of tape.", mm(h), mm(MIN_LENGTH_MM)));
    }
    let mut matched: Vec<(Rgb, &str)> = Vec::new();
    let mut picture = false;
    for i in &d.items {
        match i {
            Item::Fill { color, path, .. } => {
                let (r, exact) = ribbon(*color);
                if !c.ribbons.contains(&r.name) {
                    c.ribbons.push(r.name);
                }
                if *color == crate::vector::CUT_COLOR {
                    c.errors.push("Magenta (#ff00ff) means \"cut here\" on the SMS-R1. Use another colour, or make the object a cut line.".into());
                } else if !exact && !matched.iter().any(|x| x.0 == *color) {
                    matched.push((*color, r.name));
                }
                let b = path.bounds();
                if b.width().max(b.height()) > 0.0 && b.width().min(b.height()) < 0.08 {
                    c.warnings.push("A line is thinner than one printer dot (0.085 mm) and may not print.".into());
                }
            }
            Item::Image { .. } => picture = true,
            Item::Cut { path } => {
                c.cut = true;
                if !is_closed(path) {
                    c.errors.push("A cut line is open. The SMS-R1 only cuts closed shapes.".into());
                }
                let b = path.bounds();
                if b.left() < -0.05 || b.top() < -0.05 || b.right() as f64 > w + 0.05 || b.bottom() as f64 > h + 0.05 {
                    c.warnings.push("A cut line reaches past the edge of the label.".into());
                }
            }
            _ => {}
        }
    }
    for (rgb, name) in matched {
        c.warnings.push(format!("Colour #{:02x}{:02x}{:02x} is not a ribbon colour. It will print with the {name} ribbon.", rgb[0], rgb[1], rgb[2]));
    }
    if picture {
        c.warnings.push("The label has a photo, gradient or see-through object. The SMS-R1 prints solid colours only, so each dot becomes the closest ribbon colour. SVG artwork prints much better.".into());
    }
    c.errors.dedup();
    c.warnings.dedup();
    c
}

/// Make every colour an exact ribbon colour, and pictures solid shapes, so
/// the driver never has to guess. White parts of pictures print nothing.
pub fn to_ribbons(d: Drawing) -> Drawing {
    let dpi = d.dpi;
    let mut items = Vec::with_capacity(d.items.len());
    for i in d.items {
        match i {
            Item::Fill { path, color, rule } => items.push(Item::Fill { path, color: ribbon(color).0.rgb, rule }),
            Item::Image { x, y, pixels } => trace(x, y, &pixels, dpi, &mut items),
            other => items.push(other),
        }
    }
    Drawing { items, ..d }
}

/// Turn a picture into rectangles of ribbon colour.
fn trace(x0: i32, y0: i32, pm: &Pixmap, dpi: f64, out: &mut Vec<Item>) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let white = RIBBONS.iter().position(|r| r.name == "White").unwrap();
    let ink: Vec<usize> = pm
        .pixels()
        .iter()
        .map(|p| {
            let a = 255 - p.alpha() as u32;
            // Premultiplied, so adding the rest puts it on white.
            let on_white = [p.red(), p.green(), p.blue()].map(|v| (v as u32 + a).min(255) as u8);
            let r = ribbon(on_white).0;
            RIBBONS.iter().position(|x| x == r).unwrap()
        })
        .collect();
    let k = (25.4 / dpi) as f32;
    for (n, r) in RIBBONS.iter().enumerate().filter(|(n, _)| *n != white) {
        let mut pb = PathBuilder::new();
        // Runs of this colour in a row, joined with equal runs below.
        let mut open: Vec<(usize, usize, usize)> = Vec::new();
        for y in 0..=h {
            let mut runs = Vec::new();
            let mut x = 0;
            while y < h && x < w {
                let s = x;
                while x < w && ink[y * w + x] == n {
                    x += 1;
                }
                if x > s {
                    runs.push((s, x));
                } else {
                    x += 1;
                }
            }
            let mut next = Vec::with_capacity(runs.len());
            for (a, b) in runs {
                match open.iter().position(|o| (o.0, o.1) == (a, b)) {
                    Some(i) => next.push(open.swap_remove(i)),
                    None => next.push((a, b, y)),
                }
            }
            for (a, b, top) in std::mem::replace(&mut open, next) {
                let (l, t) = ((x0 as f32 + a as f32) * k, (y0 as f32 + top as f32) * k);
                if let Some(rect) = Rect::from_xywh(l, t, (b - a) as f32 * k, (y - top) as f32 * k) {
                    pb.push_rect(rect);
                }
            }
        }
        if let Some(path) = pb.finish() {
            out.push(Item::Fill { path, color: r.rgb, rule: FillRule::Winding });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::drawing;

    fn svg(w: f64, h: f64, body: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">{body}</svg>"#)
    }

    #[test]
    fn colours_and_limits() {
        assert_eq!(ribbon([0, 0, 0]), (&RIBBONS[0], true));
        assert_eq!(ribbon([210, 20, 20]).0.name, "Red");
        assert_eq!(ribbon([22, 54, 141]).0.name, "Blue");
        assert_eq!(ribbon([22, 41, 136]).0.name, "Dark Blue");
        let cut = r##"<circle cx="25" cy="25" r="24" fill="none" stroke="#ff00ff" stroke-width="0.05"/>"##;
        let good = check(&drawing(&svg(50.0, 50.0, &format!(r##"<rect x="9" y="9" width="9" height="9" fill="#de0d10"/><rect x="20" y="9" width="9" height="9"/>{cut}"##)), 300.0).unwrap());
        assert_eq!(good, Check { ribbons: vec!["Red", "Black"], cut: true, ..Default::default() });
        let bad = check(&drawing(&svg(150.0, 120.0, r##"<rect width="9" height="9" fill="#ff00ff"/><rect x="20" width="9" height="9" fill="#e01010"/><path d="M1 1 H9 V9" fill="none" stroke="#ff00ff" stroke-width="0.05"/>"##), 300.0).unwrap());
        assert_eq!(bad.errors.len(), 3, "{bad:?}");
        assert!(bad.warnings[0].contains("#e01010 is not a ribbon colour. It will print with the Red"), "{bad:?}");
        assert!(!check(&drawing(&svg(150.0, 100.0, ""), 300.0).unwrap()).warnings.is_empty());
        assert!(!check(&drawing(&svg(100.0, 2600.0, ""), 300.0).unwrap()).errors.is_empty());
    }

    #[test]
    fn pictures_become_solid_shapes() {
        let d = drawing(&crate::vector::tests::busy_svg(), 150.0).unwrap();
        let before = crate::vector::tests::replay(&d);
        let r = to_ribbons(d);
        assert!(r.items.iter().all(|i| !matches!(i, Item::Image { .. })));
        assert!(r.items.iter().all(|i| !matches!(i, Item::Fill { color, .. } if !ribbon(*color).1)));
        let after = crate::vector::tests::replay(&r);
        // The same dots carry ink; only shades moved to the nearest ribbon.
        let ink = |p: &Pixmap| p.pixels().iter().filter(|q| q.red().min(q.green()).min(q.blue()) < 100).count() as f64;
        assert!((ink(&before) / ink(&after) - 1.0).abs() < 0.08, "{} {}", ink(&before), ink(&after));
    }
}
