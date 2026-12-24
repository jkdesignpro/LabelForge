//! A label as plain drawing steps (filled outlines, cut lines, pictures), for
//! printer drivers that take vectors.
//!
//! Text, strokes and barcodes all become filled outlines in millimetres, so a
//! driver needs no fonts and every printer gets the shapes of the designer.
//! Anything a printer driver cannot draw directly (gradients, masks, partly
//! transparent groups, photos) becomes a picture at the printer's resolution.

use resvg::tiny_skia::{FillRule, Path, Pixmap, Transform};
use resvg::usvg;

pub type Rgb = [u8; 3];

pub enum Item {
    /// A filled outline.
    Fill { path: Path, color: Rgb, rule: FillRule },
    /// The contour a print-and-cut machine cuts along.
    Cut { path: Path },
    /// A picture whose top-left corner is at (`x`, `y`) dots, one pixel per dot.
    Image { x: i32, y: i32, pixels: Pixmap },
    /// Only draw inside this outline until the matching `Unclip`.
    Clip { path: Path, rule: FillRule },
    Unclip,
}

pub struct Drawing {
    pub width_mm: f32,
    pub height_mm: f32,
    /// Resolution the pictures were made for.
    pub dpi: f64,
    pub items: Vec<Item>,
}

/// Colour that print-and-cut machines read as "cut here".
pub const CUT_COLOR: Rgb = [255, 0, 255];
/// Widest line that counts as a cut line. The SMS-R1 manual allows 0.09 mm.
pub const CUT_MAX_MM: f32 = 0.095;

/// Take a label SVG apart. `dpi` is the resolution for pictures.
pub fn drawing(svg: &str, dpi: f64) -> Result<Drawing, String> {
    let tree = crate::raster::tree(svg)?;
    let k = 25.4 / 96.0;
    let (w, h) = (tree.size().width() * k, tree.size().height() * k);
    let mut d = Drawing { width_mm: w, height_mm: h, dpi, items: Vec::new() };
    d.nodes(tree.root(), Transform::from_scale(k, k));
    Ok(d)
}

fn rgb(c: usvg::Color, opacity: f32) -> Rgb {
    // On white: printers have no transparency.
    [c.red, c.green, c.blue].map(|v| (v as f32 * opacity + 255.0 * (1.0 - opacity)).round() as u8)
}

impl Drawing {
    fn nodes(&mut self, g: &usvg::Group, t: Transform) {
        for n in g.children() {
            self.node(n, t);
        }
    }

    fn node(&mut self, n: &usvg::Node, t: Transform) {
        match n {
            usvg::Node::Group(g) => self.group(n, g, t),
            usvg::Node::Text(x) => {
                let g = x.flattened();
                self.nodes(g, t.pre_concat(g.transform()));
            }
            usvg::Node::Path(p) => {
                if p.is_visible() && self.path(p, t).is_none() {
                    self.picture(n, t);
                }
            }
            usvg::Node::Image(i) => match i.kind() {
                _ if !i.is_visible() => {}
                usvg::ImageKind::SVG(tree) => self.nodes(tree.root(), t),
                _ => self.picture(n, t),
            },
        }
    }

    fn group(&mut self, n: &usvg::Node, g: &usvg::Group, t: Transform) {
        let inner = t.pre_concat(g.transform());
        let effects = g.opacity().get() < 1.0 || g.mask().is_some() || !g.filters().is_empty() || g.blend_mode() != usvg::BlendMode::Normal;
        if effects {
            return self.picture(n, t);
        }
        let Some(c) = g.clip_path() else { return self.nodes(g, inner) };
        let (Some(usvg::Node::Path(p)), 1, None) = (c.root().children().first(), c.root().children().len(), c.clip_path()) else {
            return self.picture(n, t);
        };
        let ct = c.transform().pre_concat(c.root().transform()).pre_concat(p.abs_transform());
        let Some(path) = p.data().clone().transform(ct) else { return };
        // Most clips are the frame of a picture or page and cut nothing off.
        let (b, o) = (path.bounds(), g.stroke_bounding_box());
        let e = 0.01;
        if path.verbs().len() <= 6 && b.left() <= o.left() + e && b.top() <= o.top() + e && b.right() >= o.right() - e && b.bottom() >= o.bottom() - e {
            return self.nodes(g, inner);
        }
        let Some(path) = path.transform(inner) else { return };
        let rule = p.fill().map(|f| rule(f.rule())).unwrap_or(FillRule::Winding);
        self.items.push(Item::Clip { path, rule });
        self.nodes(g, inner);
        self.items.push(Item::Unclip);
    }

    /// `None` if the path has a gradient or pattern.
    fn path(&mut self, p: &usvg::Path, t: Transform) -> Option<()> {
        let solid = |x: &usvg::Paint| if let usvg::Paint::Color(c) = x { Some(*c) } else { None };
        let fill = p.fill().map(|f| Some((rgb(solid(f.paint())?, f.opacity().get()), rule(f.rule()))));
        let stroke = p.stroke().map(|s| Some((s, rgb(solid(s.paint())?, s.opacity().get()))));
        if matches!(fill, Some(None)) || matches!(stroke, Some(None)) {
            return None;
        }
        let mut items = Vec::new();
        if let Some(Some((color, rule))) = fill {
            if let Some(path) = p.data().clone().transform(t) {
                items.push(Item::Fill { path, color, rule });
            }
        }
        if let Some(Some((s, color))) = stroke {
            let (sx, sy) = t.get_scale();
            if fill.is_none() && color == CUT_COLOR && s.width().get() * sx.max(sy) <= CUT_MAX_MM {
                if let Some(path) = p.data().clone().transform(t) {
                    items.push(Item::Cut { path });
                }
            } else {
                // Curves are flattened for the size they print at.
                let res = sx.max(sy) * 40.0;
                let st = s.to_tiny_skia();
                let dashed = st.dash.as_ref().and_then(|d| p.data().dash(d, res));
                let outline = dashed.as_ref().unwrap_or(p.data()).stroke(&st, res).and_then(|o| o.transform(t));
                if let Some(path) = outline {
                    items.push(Item::Fill { path, color, rule: FillRule::Winding });
                }
            }
        }
        if p.paint_order() == usvg::PaintOrder::StrokeAndFill {
            items.reverse();
        }
        self.items.extend(items);
        Some(())
    }

    /// Draw a node as pixels.
    fn picture(&mut self, n: &usvg::Node, t: Transform) {
        let k = (self.dpi / 25.4) as f32;
        let t = t.post_scale(k, k);
        let area = match n {
            usvg::Node::Group(g) => g.layer_bounding_box().to_rect().transform(t.pre_concat(g.transform())),
            _ => n.stroke_bounding_box().transform(t),
        };
        let (Some(area), Some(origin)) = (area, n.abs_layer_bounding_box()) else { return };
        let (pw, ph) = ((self.width_mm * k).ceil(), (self.height_mm * k).ceil());
        let (x0, y0) = (area.left().floor().clamp(0.0, pw), area.top().floor().clamp(0.0, ph));
        let (x1, y1) = (area.right().ceil().clamp(0.0, pw), area.bottom().ceil().clamp(0.0, ph));
        let Some(mut pixels) = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32) else { return };
        // render_node moves the node's own box to 0,0; undo that.
        let t = t.post_translate(-x0, -y0).pre_translate(origin.x(), origin.y());
        resvg::render_node(n, t, &mut pixels.as_mut());
        self.items.push(Item::Image { x: x0 as i32, y: y0 as i32, pixels });
    }
}

fn rule(r: usvg::FillRule) -> FillRule {
    match r {
        usvg::FillRule::NonZero => FillRule::Winding,
        usvg::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

/// An outline taken from artwork, for a shape object.
#[derive(serde::Serialize, Debug)]
pub struct Outline {
    /// Path data in a 100 x 100 square.
    pub d: String,
    pub width_mm: f32,
    pub height_mm: f32,
}

/// Take the largest shape of an SVG file as an outline (for cut lines).
pub fn outline(svg: &str) -> Result<Outline, String> {
    let tree = crate::raster::tree(svg)?;
    fn walk(g: &usvg::Group, t: Transform, best: &mut Option<Path>) {
        let area = |p: &Path| p.bounds().width() * p.bounds().height();
        for n in g.children() {
            match n {
                usvg::Node::Group(g) => walk(g, t.pre_concat(g.transform()), best),
                usvg::Node::Path(p) => {
                    if let Some(p) = p.data().clone().transform(t) {
                        if best.as_ref().is_none_or(|b| area(&p) > area(b)) {
                            *best = Some(p);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut best = None;
    walk(tree.root(), Transform::identity(), &mut best);
    let p = best.ok_or("The file has no drawn shape in it")?;
    if !is_closed(&p) {
        return Err("The largest shape in the file is open. A cut line must be a closed shape.".into());
    }
    let b = p.bounds();
    if b.width() <= 0.0 || b.height() <= 0.0 {
        return Err("The largest shape in the file has no area".into());
    }
    let at = |q: resvg::tiny_skia::Point| format!("{:.4} {:.4}", (q.x - b.left()) / b.width() * 100.0, (q.y - b.top()) / b.height() * 100.0);
    use resvg::tiny_skia::PathSegment::*;
    let d: Vec<String> = p
        .segments()
        .map(|s| match s {
            MoveTo(a) => format!("M{}", at(a)),
            LineTo(a) => format!("L{}", at(a)),
            QuadTo(a, b) => format!("Q{} {}", at(a), at(b)),
            CubicTo(a, b, c) => format!("C{} {} {}", at(a), at(b), at(c)),
            Close => "Z".into(),
        })
        .collect();
    let k = 25.4 / 96.0;
    Ok(Outline { d: d.join(" "), width_mm: b.width() * k, height_mm: b.height() * k })
}

/// True if every part of the outline ends where it started.
pub fn is_closed(path: &Path) -> bool {
    use resvg::tiny_skia::PathSegment::*;
    let (mut start, mut at, mut closed) = (None, None, true);
    let near = |a: Option<resvg::tiny_skia::Point>, b: Option<resvg::tiny_skia::Point>| match (a, b) {
        (Some(a), Some(b)) => (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01,
        _ => true,
    };
    for s in path.segments() {
        match s {
            MoveTo(p) => {
                closed &= near(start, at);
                (start, at) = (Some(p), Some(p));
            }
            LineTo(p) | QuadTo(_, p) | CubicTo(_, _, p) => at = Some(p),
            Close => at = start,
        }
    }
    closed && near(start, at)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use resvg::tiny_skia::{Color, Mask, Paint, PixmapPaint};

    /// Draw the steps with tiny-skia, as a driver would.
    pub fn replay(d: &Drawing) -> Pixmap {
        let k = (d.dpi / 25.4) as f32;
        let t = Transform::from_scale(k, k);
        let mut pm = Pixmap::new((d.width_mm * k).round() as u32, (d.height_mm * k).round() as u32).unwrap();
        pm.fill(Color::WHITE);
        let mut clips: Vec<Mask> = Vec::new();
        for i in &d.items {
            match i {
                Item::Fill { path, color, rule } => {
                    let mut p = Paint::default();
                    p.set_color_rgba8(color[0], color[1], color[2], 255);
                    pm.fill_path(path, &p, *rule, t, clips.last());
                }
                Item::Image { x, y, pixels } => pm.draw_pixmap(*x, *y, pixels.as_ref(), &PixmapPaint::default(), Transform::identity(), clips.last()),
                Item::Clip { path, rule } => {
                    let mut m = Mask::new(pm.width(), pm.height()).unwrap();
                    m.fill_path(path, *rule, true, t);
                    clips.push(m);
                }
                Item::Unclip => drop(clips.pop()),
                Item::Cut { .. } => {}
            }
        }
        assert!(clips.is_empty());
        pm
    }

    /// Share of pixels that differ clearly.
    pub fn difference(a: &Pixmap, b: &Pixmap) -> f64 {
        assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        let far = a.pixels().iter().zip(b.pixels()).filter(|(p, q)| {
            (p.red() as i32 - q.red() as i32).abs().max((p.green() as i32 - q.green() as i32).abs()).max((p.blue() as i32 - q.blue() as i32).abs()) > 96
        });
        far.count() as f64 / (a.width() * a.height()) as f64
    }

    /// Text, curves, barcode, dashes, clip, gradient, opacity, nested pictures.
    pub fn busy_svg() -> String {
        let label = crate::Label::from_json(include_str!("../../../examples/part-tag.lfl")).unwrap();
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 24).unwrap().and_hms_opt(9, 0, 0).unwrap();
        let v = crate::resolve_values(&label, &Default::default(), 0, now).unwrap();
        let (svg, e) = crate::render::render_svg(&label, &v, &Default::default());
        assert!(e.is_empty());
        let symbol = crate::render::base64(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="none" stroke="#de0d10" stroke-width="12"/></svg>"##);
        let mut dot = Pixmap::new(4, 4).unwrap();
        dot.fill(Color::from_rgba8(0, 120, 0, 255));
        let png = crate::render::base64(&dot.encode_png().unwrap());
        let extra = format!(
            r##"<defs><linearGradient id="g"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient><clipPath id="c"><circle cx="60" cy="40" r="4"/></clipPath></defs>
            <rect x="70" y="2" width="10" height="6" fill="url(#g)"/><g clip-path="url(#c)"><rect x="55" y="35" width="10" height="10" fill="#16368d"/></g>
            <g opacity="0.5" transform="rotate(20 80 20)"><rect x="75" y="15" width="10" height="10"/></g>
            <path d="M70 12 H95" stroke="#000" stroke-width="0.6" stroke-dasharray="2 1"/>
            <image x="80" y="30" width="15" height="15" href="data:image/svg+xml;base64,{symbol}"/>
            <image transform="rotate(30 72 32)" x="70" y="30" width="5" height="5" href="data:image/png;base64,{png}"/>
            <rect x="1" y="1" width="98" height="48" rx="3" fill="none" stroke="#ff00ff" stroke-width="0.05"/></svg>"##
        );
        format!("{}{extra}", svg.trim_end_matches("</svg>"))
    }

    #[test]
    fn outline_from_artwork() {
        let o = outline(r##"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40"><circle cx="5" cy="5" r="2"/><g transform="translate(10 0)"><path d="M0 10 h40 v20 h-40 z"/></g></svg>"##).unwrap();
        assert_eq!(o.d, "M0.0000 0.0000 L100.0000 0.0000 L100.0000 100.0000 L0.0000 100.0000 Z");
        assert!((o.width_mm - 40.0).abs() < 0.01 && (o.height_mm - 20.0).abs() < 0.01, "{o:?}");
        assert!(outline(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><path d="M1 1 L5 5 L1 5"/></svg>"#).unwrap_err().contains("open"));
        assert!(outline(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"/>"#).is_err());
    }

    #[test]
    fn steps_match_the_picture() {
        let svg = busy_svg();
        let d = drawing(&svg, 300.0).unwrap();
        let count = |f: fn(&Item) -> bool| d.items.iter().filter(|i| f(i)).count();
        assert_eq!(count(|i| matches!(i, Item::Cut { .. })), 1);
        assert_eq!(count(|i| matches!(i, Item::Clip { .. })), 1, "picture frames are not clips");
        assert_eq!(count(|i| matches!(i, Item::Image { .. })), 3, "gradient, opacity, PNG");
        let want = crate::raster::pixmap(&svg.replace("#ff00ff", "none"), 300.0).unwrap();
        let diff = difference(&replay(&d), &want);
        // Barcode edges: the normal renderer rounds them to whole dots.
        assert!(diff < 0.015, "{:.3}% differs", diff * 100.0);
        assert!(d.items.iter().all(|i| !matches!(i, Item::Cut { path } if !is_closed(path))));
        let open = drawing(r##"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10"><path d="M1 1 H9 V9" fill="none" stroke="#f0f" stroke-width="0.05"/></svg>"##, 300.0).unwrap();
        assert!(matches!(&open.items[..], [Item::Cut { path }] if !is_closed(path)));
    }
}
