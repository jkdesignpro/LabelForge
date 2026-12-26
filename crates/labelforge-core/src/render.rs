//! Render a label to SVG (millimetre user units).
//!
//! The SVG is used for the on-screen designer, print preview, printing
//! through the system driver, and PDF/PNG export.

use crate::{barcode, text};
use crate::model::*;
use std::collections::HashMap;
use std::fmt::Write;

const PT_TO_MM: f64 = 25.4 / 72.0;

#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    /// Draw the label outline (designer/preview). Off when printing.
    pub outline: bool,
    /// Include cut lines as print-and-cut machines expect them (thin, magenta).
    pub cut_lines: bool,
    /// Time used by conditions; `None` = now.
    pub now: Option<chrono::NaiveDateTime>,
    /// The part of the label to draw: empty = the front, `back`, `header`
    /// or `tail` (see [`Object::part`]).
    pub part: String,
}

/// Replace `{name}` with variable values. `{{`/`}}` give literal braces.
/// Unknown names are left as `{name}` so the designer shows what is missing.
pub fn fill(template: &str, values: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find(['{', '}']) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
        } else if tail.starts_with('{') {
            match tail.find('}') {
                Some(end) => {
                    let key = &tail[1..end];
                    match values.get(key) {
                        Some(v) => out.push_str(v),
                        None => out.push_str(&tail[..=end]),
                    }
                    rest = &tail[end + 1..];
                }
                None => {
                    out.push_str(tail);
                    rest = "";
                }
            }
        } else {
            out.push('}');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Number formatting used in label SVG (up to 3 decimals).
pub fn num(v: f64) -> String {
    n(v)
}

fn n(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Render the whole label. Returns the SVG and a list of per-object errors
/// (e.g. data a barcode cannot encode), which are also drawn in red.
pub fn render_svg(label: &Label, values: &HashMap<String, String>, opt: &RenderOptions) -> (String, Vec<String>) {
    let r = render_full(label, values, opt);
    (r.svg, r.errors)
}

/// Where an object ended up after anchors and conditions.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct Placed {
    pub id: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub w_mm: f64,
    pub h_mm: f64,
    pub visible: bool,
    /// Barcodes: printed width of the narrowest bar or cell, mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_mm: Option<f64>,
}

pub struct Rendered {
    pub svg: String,
    pub errors: Vec<String>,
    /// Things that print but probably not as meant (see [`check_box`]).
    pub warnings: Vec<String>,
    pub boxes: Vec<Placed>,
}

/// Evaluate conditions and anchors for every object.
pub fn layout(label: &Label, values: &HashMap<String, String>, now: Option<chrono::NaiveDateTime>) -> (Vec<Placed>, Vec<String>) {
    let now = now.unwrap_or_else(|| chrono::Local::now().naive_local());
    let env = crate::expr::Env { vars: values, now };
    let mut errors = Vec::new();
    let mut layer_on: HashMap<&str, bool> = HashMap::new();
    for l in &label.layers {
        let on = crate::expr::condition(&l.condition, &env).unwrap_or_else(|e| {
            errors.push(format!("Layer '{}': condition: {e}", l.name));
            true
        });
        layer_on.insert(&l.name, on);
    }
    let visible: Vec<bool> = label
        .objects
        .iter()
        .map(|o| {
            let own = crate::expr::condition(&o.condition, &env).unwrap_or_else(|e| {
                errors.push(format!("{}: condition: {e}", o.id));
                true
            });
            own && *layer_on.get(o.layer.as_str()).unwrap_or(&true)
        })
        .collect();
    let idx: HashMap<&str, usize> = label.objects.iter().enumerate().map(|(i, o)| (o.id.as_str(), i)).collect();
    let mut pos: Vec<Option<(f64, f64)>> = vec![None; label.objects.len()];
    fn place(
        i: usize, label: &Label, idx: &HashMap<&str, usize>, visible: &[bool], pos: &mut Vec<Option<(f64, f64)>>,
        depth: usize, errors: &mut Vec<String>,
    ) -> (f64, f64) {
        if let Some(p) = pos[i] {
            return p;
        }
        let o = &label.objects[i];
        let mut p = (o.x_mm, o.y_mm);
        if let Some(a) = &o.anchor {
            match idx.get(a.to.as_str()) {
                Some(&t) if t != i && depth < 32 => {
                    let tp = place(t, label, idx, visible, pos, depth + 1, errors);
                    let to = &label.objects[t];
                    let shown = visible[t];
                    p.0 = match a.horizontal.as_str() {
                        "right" if shown => tp.0 + to.w_mm + o.x_mm,
                        "right" => tp.0,
                        "left" => tp.0 + o.x_mm,
                        _ => o.x_mm,
                    };
                    p.1 = match a.vertical.as_str() {
                        "below" if shown => tp.1 + to.h_mm + o.y_mm,
                        "below" => tp.1,
                        "top" => tp.1 + o.y_mm,
                        _ => o.y_mm,
                    };
                }
                Some(_) => errors.push(format!("{}: anchor loop", o.id)),
                None if a.to.is_empty() => {}
                None => errors.push(format!("{}: anchored to missing object '{}'", o.id, a.to)),
            }
        }
        pos[i] = Some(p);
        p
    }
    let mut out = Vec::new();
    for i in 0..label.objects.len() {
        let (x, y) = place(i, label, &idx, &visible, &mut pos, 0, &mut errors);
        let o = &label.objects[i];
        out.push(Placed { id: o.id.clone(), x_mm: x, y_mm: y, w_mm: o.w_mm, h_mm: o.h_mm, visible: visible[i], module_mm: None });
    }
    (out, errors)
}

pub fn render_full(label: &Label, values: &HashMap<String, String>, opt: &RenderOptions) -> Rendered {
    let (w, h) = (label.width_mm, label.height_mm);
    let mut s = String::new();
    let (mut boxes, mut errors) = layout(label, values, opt.now);
    let mut warnings = Vec::new();
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#,
        w = n(w),
        h = n(h)
    );
    if opt.outline {
        let _ = write!(
            s,
            r##"<rect x="0" y="0" width="{}" height="{}" rx="{r}" ry="{r}" fill="{}" stroke="#9aa0a6" stroke-width="0.2"/>"##,
            n(w),
            n(h),
            crate::sms_r1::TAPES.iter().find(|t| label.model == "sms-r1" && t.name == label.tape).map_or("#ffffff".into(), |t| format!("#{:02x}{:02x}{:02x}", t.rgb[0], t.rgb[1], t.rgb[2])),
            r = n(label.corner_radius_mm)
        );
    }
    for (orig, b) in label.objects.iter().zip(&mut boxes) {
        if orig.part != opt.part {
            continue;
        }
        // Hidden objects are left out of prints; the designer shows them faintly.
        if !b.visible && !opt.outline {
            continue;
        }
        let layer = label.layers.iter().find(|l| !l.name.is_empty() && l.name == orig.layer);
        let prints = !orig.no_print && layer.is_none_or(|l| l.print);
        if if opt.outline { layer.is_some_and(|l| !l.visible) } else { !prints } {
            continue;
        }
        let mut obj = orig.clone();
        obj.x_mm = b.x_mm;
        obj.y_mm = b.y_mm;
        if let Kind::Rect(sh) | Kind::Ellipse(sh) | Kind::Path { shape: sh, .. } = &mut obj.kind {
            if sh.cut {
                if !opt.outline && !opt.cut_lines {
                    continue;
                }
                sh.fill = String::new();
                sh.stroke = "#ff00ff".into();
                // Easier to see in the designer.
                sh.stroke_mm = if opt.outline { 0.25 } else { 0.05 };
            }
        }
        let mut body = String::new();
        let mut info = Info::default();
        let res = render_object(&obj, values, label.dpi, &mut body, &mut info);
        b.module_mm = info.module_mm;
        if b.visible && prints {
            check_box(&obj, w, h, &mut info);
            warnings.extend(info.warnings.iter().map(|m| format!("{}: {m}", title(&obj))));
        }
        if let Err(e) = res {
            errors.push(format!("{}: {}", title(&obj), e));
            let _ = write!(
                body,
                r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ffecec" stroke="#d93025" stroke-width="0.3" stroke-dasharray="1 0.6"/><text x="{}" y="{}" font-family="Helvetica" font-size="2.2" fill="#d93025">{}</text>"##,
                n(obj.x_mm), n(obj.y_mm), n(obj.w_mm), n(obj.h_mm),
                n(obj.x_mm + 0.8), n(obj.y_mm + 2.8), esc(&e)
            );
        }
        let faint = if b.visible && prints { "" } else { r#" opacity="0.25""# };
        if obj.rotation.rem_euclid(360.0) != 0.0 {
            let (cx, cy) = (obj.x_mm + obj.w_mm / 2.0, obj.y_mm + obj.h_mm / 2.0);
            let _ = write!(s, r#"<g data-id="{}"{} transform="rotate({} {} {})">{}</g>"#, esc(&obj.id), faint, n(obj.rotation), n(cx), n(cy), body);
        } else {
            let _ = write!(s, r#"<g data-id="{}"{}>{}</g>"#, esc(&obj.id), faint, body);
        }
    }
    s.push_str("</svg>");
    Rendered { svg: s, errors, warnings, boxes }
}

/// What rendering one object found out about it.
#[derive(Default)]
struct Info {
    warnings: Vec<String>,
    module_mm: Option<f64>,
}

/// Name for messages: the user's name for the object, or its id.
fn title(o: &Object) -> &str {
    if o.name.trim().is_empty() { &o.id } else { &o.name }
}

/// Names used as `{name}` in a template.
pub fn names(template: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        rest = &rest[i..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            rest = &rest[2..];
        } else if let (true, Some(end)) = (rest.starts_with('{'), rest.find('}')) {
            out.push(&rest[1..end]);
            rest = &rest[end + 1..];
        } else {
            rest = &rest[1..];
        }
    }
    out
}

/// Names used in a template that have no value.
fn missing(template: &str, values: &HashMap<String, String>, info: &mut Info) {
    for n in names(template).into_iter().filter(|n| !values.contains_key(*n)) {
        info.warnings.push(format!("there is no variable or column called {{{n}}}"));
    }
}

/// Warn about an object that reaches past the edge of the label.
fn check_box(o: &Object, label_w: f64, label_h: f64, info: &mut Info) {
    let (sin, cos) = o.rotation.to_radians().sin_cos();
    let (hw, hh) = ((o.w_mm * cos).abs() + (o.h_mm * sin).abs(), (o.w_mm * sin).abs() + (o.h_mm * cos).abs());
    let (cx, cy) = (o.x_mm + o.w_mm / 2.0, o.y_mm + o.h_mm / 2.0);
    let out = [hw / 2.0 - cx, cx + hw / 2.0 - label_w, hh / 2.0 - cy, cy + hh / 2.0 - label_h].into_iter().fold(0.0, f64::max);
    if out > 0.05 {
        info.warnings.push(format!("reaches {} mm past the edge of the label", (out * 10.0).ceil() / 10.0));
    }
}

fn render_object(o: &Object, values: &HashMap<String, String>, dpi: u32, s: &mut String, info: &mut Info) -> Result<(), String> {
    let (x, y, w, h) = (o.x_mm, o.y_mm, o.w_mm, o.h_mm);
    match &o.kind {
        Kind::Text(t) => {
            missing(&t.text, values, info);
            let spans: Vec<text::Span> = if t.rich {
                text::parse_rich(&t.text, t.bold, t.italic).into_iter().map(|sp| text::Span { text: fill(&sp.text, values), ..sp }).collect()
            } else {
                vec![text::Span { text: fill(&t.text, values), bold: t.bold, italic: t.italic, underline: false }]
            };
            if !t.curve.is_empty() {
                return curved_text(o, t, &spans, s, info);
            }
            let spacing = if t.line_spacing > 0.0 { t.line_spacing } else { 1.2 };
            if !t.list.is_empty() {
                list_text(o, t, values, spacing, s, info);
                return Ok(());
            }
            let (size, lines) = text::fit(&spans, &t.font, t.size_pt * PT_TO_MM, w, h, t.wrap, t.shrink, spacing, 3.0 * PT_TO_MM);
            if t.inverse {
                let _ = write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#, n(x), n(y), n(w), n(h), esc(&t.color));
            }
            let (anchor, tx) = match t.align {
                Align::Left => ("start", x),
                Align::Center => ("middle", x + w / 2.0),
                Align::Right => ("end", x + w),
            };
            let block = text::block_height(lines.len(), size, spacing);
            let widest = lines.iter().map(|l| l.width).fold(0.0, f64::max);
            // Without wrap or shrink a loose box is normal, so allow some slack.
            let slack = if t.wrap || t.shrink { 0.05 } else { size * 0.35 };
            if widest > w + slack || block > h + slack {
                info.warnings.push(format!("text needs {} x {} mm, its box is {} x {} mm", n1(widest), n1(block), n1(w), n1(h)));
            }
            let top = match t.valign {
                VAlign::Top => y,
                VAlign::Middle => y + (h - block) / 2.0,
                VAlign::Bottom => y + h - block,
            };
            let color = if t.inverse { "#ffffff".to_string() } else { t.color.clone() };
            let style = Style { font: &t.font, size, bold: t.bold, italic: t.italic, color: &color };
            text_open(s, &style, anchor);
            for (i, line) in lines.iter().enumerate() {
                text_line(s, &style, tx, top + size * 0.8 + i as f64 * size * spacing, line);
            }
            s.push_str("</text>");
        }
        Kind::Table(t) => table(o, t, values, s, info),
        Kind::Rect(sh) => {
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{r}" ry="{r}" fill="{}" stroke="{}" stroke-width="{}"/>"#,
                n(x), n(y), n(w), n(h),
                fill_attr(&sh.fill), esc(&sh.stroke), n(sh.stroke_mm),
                r = n(sh.radius_mm)
            );
        }
        Kind::Ellipse(sh) => {
            let _ = write!(
                s,
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{}" stroke="{}" stroke-width="{}"/>"#,
                n(x + w / 2.0), n(y + h / 2.0), n(w / 2.0), n(h / 2.0),
                fill_attr(&sh.fill), esc(&sh.stroke), n(sh.stroke_mm)
            );
        }
        Kind::Path { d, shape: sh } => {
            let _ = write!(
                s,
                r#"<path d="{}" fill="{}" fill-rule="evenodd" stroke="{}" stroke-width="{}" stroke-linejoin="miter"/>"#,
                place_path(d, x, y, w, h)?, fill_attr(&sh.fill), esc(&sh.stroke), n(sh.stroke_mm)
            );
        }
        Kind::Line(sh) => {
            let _ = write!(
                s,
                r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}" stroke-linecap="square"/>"#,
                n(x), n(y), n(x + w), n(y + h), esc(&sh.stroke), n(sh.stroke_mm)
            );
        }
        Kind::Image { data_uri, path } => {
            let file = fill(path, values);
            let uri = if file.trim().is_empty() { data_uri.clone() } else { image_file(file.trim())? };
            if !uri.starts_with("data:image/") {
                return Err("Image must be an embedded PNG, JPEG or SVG".into());
            }
            let _ = write!(
                s,
                r#"<image x="{}" y="{}" width="{}" height="{}" href="{}" preserveAspectRatio="xMidYMid meet"/>"#,
                n(x), n(y), n(w), n(h), esc(&uri)
            );
        }
        Kind::Barcode(b) => {
            missing(&b.data, values, info);
            let data = fill(&b.data, values);
            let opts = |bar_height: f64| barcode::Options {
                show_text: b.show_text,
                ecc: &b.qr_ecc,
                columns: b.columns,
                maxi_mode: b.maxi_mode,
                maxi_primary: &b.maxi_primary,
                bar_height,
                quiet_zone: b.quiet_zone,
            };
            let first = barcode::encode(&b.symbology, &data, &opts(0.0))?;
            let unit = 1.0; // Zint units per module (set by the shim)
            let z = if first.fixed_ratio {
                first
            } else {
                // Fit the width, then re-encode with the bar height that fills the box.
                let module_mm = dot_snap(w / (first.width / unit), dpi);
                let extra = first.height / unit - first.bar_height; // text, guards, row gaps
                let rows = first.rows.max(1) as f64;
                let want = (h / module_mm - extra).max(rows);
                barcode::encode(&b.symbology, &data, &opts(want))?
            };
            let width_mod = z.width / unit;
            let height_mod = z.height / unit;
            // Whole printer dots per module keeps every bar the same width when
            // printed, which matters for scanning. The symbol is centred in its box.
            let module_mm = if z.fixed_ratio {
                dot_snap((w / width_mod).min(h / height_mod), dpi)
            } else {
                dot_snap(w / width_mod, dpi)
            };
            let k = module_mm / unit;
            info.module_mm = Some(module_mm);
            if z.width * k > w + 0.05 {
                info.warnings.push(format!("the barcode is {} mm wide at one printer dot per bar and does not fit its {} mm box", n1(z.width * k), n1(w)));
            } else if module_mm < 0.17 {
                info.warnings.push(format!("bars are only {:.2} mm wide; many scanners need 0.17 mm or more. Make the barcode wider or its data shorter", module_mm));
            }
            let ox = x + (w - z.width * k) / 2.0;
            let oy = y + (h - z.height * k) / 2.0;
            let _ = write!(
                s,
                r#"<g color="{}" transform="translate({} {}) scale({})">{}</g>"#,
                esc(&b.color), n(ox), n(oy), format!("{:.6}", k), z.fragment
            );
        }
    }
    Ok(())
}

/// Stretch path data from its 100 x 100 square over a box.
/// How a run of text looks.
struct Style<'a> {
    font: &'a str,
    /// Font size in mm.
    size: f64,
    bold: bool,
    italic: bool,
    color: &'a str,
}

fn text_open(s: &mut String, st: &Style, anchor: &str) {
    let _ = write!(
        s,
        r#"<text font-family="{}, Helvetica, Arial, sans-serif" font-size="{}" font-weight="{}" font-style="{}" fill="{}" text-anchor="{}" xml:space="preserve">"#,
        esc(st.font), n(st.size),
        if st.bold { "bold" } else { "normal" },
        if st.italic { "italic" } else { "normal" },
        esc(st.color), anchor
    );
}

/// One positioned `<tspan>` for a line (`y` is its baseline), with a styled
/// `<tspan>` inside it for each span that differs from the rest.
fn text_line(s: &mut String, st: &Style, x: f64, y: f64, line: &text::Line) {
    let _ = write!(s, r#"<tspan x="{}" y="{}">"#, n(x), n(y));
    for sp in &line.spans {
        if sp.bold == st.bold && sp.italic == st.italic && !sp.underline {
            s.push_str(&esc(&sp.text));
        } else {
            let _ = write!(
                s,
                r#"<tspan font-weight="{}" font-style="{}"{}>{}</tspan>"#,
                if sp.bold { "bold" } else { "normal" },
                if sp.italic { "italic" } else { "normal" },
                if sp.underline { r#" text-decoration="underline""# } else { "" },
                esc(&sp.text)
            );
        }
    }
    s.push_str("</tspan>");
}

/// A text of which each line is an item with a bullet, dash or number.
/// Lines that wrap are indented under their own text.
fn list_text(o: &Object, t: &Text, values: &HashMap<String, String>, spacing: f64, s: &mut String, info: &mut Info) {
    let (x, y, w, h) = (o.x_mm, o.y_mm, o.w_mm, o.h_mm);
    let mut count = 0;
    let items: Vec<(String, Vec<text::Span>)> = t
        .text
        .split('\n')
        .map(|line| {
            let spans: Vec<text::Span> = if t.rich {
                text::parse_rich(line, t.bold, t.italic).into_iter().map(|sp| text::Span { text: fill(&sp.text, values), ..sp }).collect()
            } else {
                vec![text::Span { text: fill(line, values), bold: t.bold, italic: t.italic, underline: false }]
            };
            // An empty line is a gap, not an item.
            let mark = if spans.iter().all(|sp| sp.text.trim().is_empty()) {
                String::new()
            } else {
                count += 1;
                match t.list.as_str() {
                    "number" => format!("{count}."),
                    "dash" => "\u{2013}".into(),
                    _ => "\u{2022}".into(),
                }
            };
            (mark, spans)
        })
        .collect();
    let widest_mark = if t.list == "number" { format!("{count}.") } else { "\u{2013}".to_string() };
    let at = |size: f64| {
        let indent = text::measure(&t.font, t.bold, t.italic, size, &widest_mark) + size * 0.45;
        let lines: Vec<Vec<text::Line>> = items.iter().map(|(_, sp)| text::layout(sp, &t.font, size, t.wrap.then_some((w - indent).max(size)))).collect();
        (indent, lines)
    };
    let fits = |size: f64, indent: f64, lines: &[Vec<text::Line>]| {
        let count: usize = lines.iter().map(|l| l.len()).sum();
        lines.iter().flatten().all(|l| l.width <= w - indent + 0.05) && text::block_height(count, size, spacing) <= h + 0.05
    };
    let (mut size, min) = (t.size_pt * PT_TO_MM, 3.0 * PT_TO_MM);
    let (mut indent, mut lines) = at(size);
    while t.shrink && size > min && !fits(size, indent, &lines) {
        size = (size * 0.94).max(min);
        (indent, lines) = at(size);
    }
    let total: usize = lines.iter().map(|l| l.len()).sum();
    let block = text::block_height(total, size, spacing);
    if !fits(size, indent, &lines) {
        let widest = lines.iter().flatten().map(|l| l.width).fold(0.0, f64::max) + indent;
        info.warnings.push(format!("text needs {} x {} mm, its box is {} x {} mm", n1(widest), n1(block), n1(w), n1(h)));
    }
    if t.inverse {
        let _ = write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#, n(x), n(y), n(w), n(h), esc(&t.color));
    }
    let top = match t.valign {
        VAlign::Top => y,
        VAlign::Middle => y + (h - block) / 2.0,
        VAlign::Bottom => y + h - block,
    };
    let color = if t.inverse { "#ffffff".to_string() } else { t.color.clone() };
    let style = Style { font: &t.font, size, bold: t.bold, italic: t.italic, color: &color };
    text_open(s, &style, "start");
    let mut row = 0;
    for ((mark, _), item) in items.iter().zip(&lines) {
        for (i, line) in item.iter().enumerate() {
            let by = top + size * 0.8 + row as f64 * size * spacing;
            if i == 0 && !mark.is_empty() {
                let _ = write!(s, r#"<tspan x="{}" y="{}">{}</tspan>"#, n(x), n(by), esc(mark));
            }
            text_line(s, &style, x + indent, by, line);
            row += 1;
        }
    }
    s.push_str("</text>");
}

/// A grid of text cells. Each row is as tall as its tallest cell; height
/// that is left over is shared between the rows.
fn table(o: &Object, t: &Table, values: &HashMap<String, String>, s: &mut String, info: &mut Info) {
    let (x, y, w, h) = (o.x_mm, o.y_mm, o.w_mm, o.h_mm);
    let cols = t.rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return;
    }
    let shares: Vec<f64> = (0..cols).map(|i| t.col_widths.get(i).copied().filter(|v| *v > 0.0).unwrap_or(1.0)).collect();
    let whole: f64 = shares.iter().sum();
    let widths: Vec<f64> = shares.iter().map(|v| v / whole * w).collect();
    let (size, pad, spacing) = (t.size_pt * PT_TO_MM, t.pad_mm.max(0.0), 1.2);
    let head = |r: usize| t.header && r == 0;

    // Lay out every cell, to know how tall the rows are.
    let mut cells: Vec<Vec<(f64, Vec<text::Line>)>> = Vec::new();
    let mut tight = false;
    for (r, row) in t.rows.iter().enumerate() {
        let mut out = Vec::new();
        for c in 0..cols {
            let template = row.get(c).map(String::as_str).unwrap_or("");
            missing(template, values, info);
            let spans = [text::Span { text: fill(template, values), bold: head(r), italic: false, underline: false }];
            let inner = (widths[c] - 2.0 * pad).max(0.1);
            let (sz, lines) = text::fit(&spans, &t.font, size, inner, f64::MAX, t.wrap, t.shrink, spacing, 3.0 * PT_TO_MM);
            tight |= lines.iter().any(|l| l.width > inner + sz * 0.1);
            out.push((sz, lines));
        }
        cells.push(out);
    }
    let natural: Vec<f64> = cells.iter().map(|row| row.iter().map(|(sz, l)| text::block_height(l.len().max(1), *sz, spacing)).fold(0.0, f64::max) + 2.0 * pad).collect();
    let need: f64 = natural.iter().sum();
    let extra = ((h - need) / natural.len() as f64).max(0.0);
    let heights: Vec<f64> = natural.iter().map(|v| v + extra).collect();
    if need > h + 0.05 {
        info.warnings.push(format!("the table needs {} mm of height, its box is {} mm", n1(need), n1(h)));
    }
    if tight {
        info.warnings.push("text in the table is wider than its column".into());
    }

    if head(0) && !t.header_fill.is_empty() {
        let _ = write!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#, n(x), n(y), n(w), n(heights[0]), esc(&t.header_fill));
    }
    let mut top = y;
    for (r, row) in cells.iter().enumerate() {
        let mut left = x;
        for (c, (sz, lines)) in row.iter().enumerate() {
            let (anchor, tx) = match t.aligns.get(c).copied().unwrap_or_default() {
                Align::Left => ("start", left + pad),
                Align::Center => ("middle", left + widths[c] / 2.0),
                Align::Right => ("end", left + widths[c] - pad),
            };
            if lines.iter().any(|l| !l.spans.is_empty()) {
                let color = if head(r) && !t.header_fill.is_empty() { "#ffffff" } else { t.color.as_str() };
                let style = Style { font: &t.font, size: *sz, bold: head(r), italic: false, color };
                let first = top + (heights[r] - text::block_height(lines.len(), *sz, spacing)) / 2.0 + sz * 0.8;
                text_open(s, &style, anchor);
                for (i, line) in lines.iter().enumerate() {
                    text_line(s, &style, tx, first + i as f64 * sz * spacing, line);
                }
                s.push_str("</text>");
            }
            left += widths[c];
        }
        top += heights[r];
    }

    // The lines, as one path.
    if t.line_mm > 0.0 && t.grid != "none" {
        let total: f64 = heights.iter().sum();
        let mut d = format!("M{} {}h{}v{}h{}z", n(x), n(y), n(w), n(total), n(-w));
        if t.grid == "all" || t.grid == "rows" {
            let mut at = y;
            for hgt in &heights[..heights.len() - 1] {
                at += hgt;
                let _ = write!(d, "M{} {}h{}", n(x), n(at), n(w));
            }
        }
        if t.grid == "all" {
            let mut at = x;
            for wd in &widths[..cols - 1] {
                at += wd;
                let _ = write!(d, "M{} {}v{}", n(at), n(y), n(total));
            }
        }
        let _ = write!(s, r#"<path d="{d}" fill="none" stroke="{}" stroke-width="{}"/>"#, esc(&t.color), n(t.line_mm));
    }
}

fn place_path(d: &str, x: f64, y: f64, w: f64, h: f64) -> Result<String, String> {
    let mut out = String::with_capacity(d.len() * 2);
    let mut rest = d.trim_start();
    while let Some(c) = rest.chars().next() {
        // Which axis each number of the command belongs to.
        let axes: &[bool] = match c {
            'M' | 'L' | 'C' | 'Q' => &[true, false],
            'H' => &[true],
            'V' => &[false],
            'Z' => &[],
            _ => return Err(format!("Shape outline: '{c}' is not supported")),
        };
        out.push(c);
        rest = rest[1..].trim_start();
        let mut count = 0;
        loop {
            let end = rest.char_indices().find(|(i, ch)| !(ch.is_ascii_digit() || *ch == '.' || (*ch == '-' && *i == 0))).map_or(rest.len(), |(i, _)| i);
            if end == 0 {
                break;
            }
            let v: f64 = rest[..end].parse().map_err(|_| format!("Shape outline: '{}' is not a number", &rest[..end]))?;
            let Some(across) = axes.get(count % axes.len().max(1)) else { return Err("Shape outline: number after Z".into()) };
            let v = if *across { x + v / 100.0 * w } else { y + v / 100.0 * h };
            let _ = write!(out, "{} ", format!("{v:.4}"));
            count += 1;
            rest = rest[end..].trim_start_matches([' ', ',', '\n', '\t', '\r']);
        }
        let per = match c { 'C' => 6, 'Q' => 4, 'H' | 'V' => 1, _ => 2 };
        if (c == 'Z') != (count == 0) || count % per != 0 {
            return Err(format!("Shape outline: wrong number of values after '{c}'"));
        }
    }
    if out.starts_with('M') { Ok(out) } else { Err("Shape outline must start with M".into()) }
}

fn n1(v: f64) -> String {
    n((v * 10.0).round() / 10.0)
}

/// Text on a circle that fills the box, along the top or the bottom.
fn curved_text(o: &Object, t: &Text, spans: &[text::Span], s: &mut String, info: &mut Info) -> Result<(), String> {
    let bottom = match t.curve.as_str() {
        "top" => false,
        "bottom" => true,
        c => return Err(format!("Unknown text curve '{c}'")),
    };
    let line: Vec<text::Span> = spans.iter().map(|sp| text::Span { text: sp.text.replace('\n', " "), ..sp.clone() }).collect();
    let outer = o.w_mm.min(o.h_mm) / 2.0;
    let mut size = t.size_pt * PT_TO_MM;
    let min = 3.0 * PT_TO_MM;
    // Baseline radius: the tops (or feet) of the letters touch the circle.
    let radius = |size: f64| outer - size * if bottom { 0.25 } else { 0.8 };
    loop {
        let r = radius(size);
        let width: f64 = line.iter().map(|sp| text::measure(&t.font, sp.bold, sp.italic, size, &sp.text)).sum();
        let room = r * std::f64::consts::TAU * 0.97;
        if r > size * 0.5 && width <= room {
            break;
        }
        if !t.shrink || size <= min {
            info.warnings.push(format!("text is {} mm long, the circle has room for {} mm", n1(width), n1(room.max(0.0))));
            if r <= 0.0 {
                return Err("The text is too large for this circle".into());
            }
            break;
        }
        size = (size * 0.94).max(min);
    }
    let r = radius(size);
    let (cx, cy) = (o.x_mm + o.w_mm / 2.0, o.y_mm + o.h_mm / 2.0);
    // A full circle starting opposite the text, so the text's middle is half way.
    let (y0, y1, sweep) = if bottom { (cy - r, cy + r, 0) } else { (cy + r, cy - r, 1) };
    let id: String = o.id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let _ = write!(
        s,
        r##"<path id="curve_{id}" d="M {cx} {y0} A {r} {r} 0 0 {sweep} {cx} {y1} A {r} {r} 0 0 {sweep} {cx} {y0}" fill="none"/><text font-family="{}, Helvetica, Arial, sans-serif" font-size="{}" font-weight="{}" font-style="{}" fill="{}" text-anchor="middle" xml:space="preserve"><textPath href="#curve_{id}" startOffset="{}">"##,
        esc(&t.font), n(size),
        if t.bold { "bold" } else { "normal" },
        if t.italic { "italic" } else { "normal" },
        esc(&t.color), n(r * std::f64::consts::PI),
        cx = n(cx), y0 = n(y0), y1 = n(y1), r = n(r)
    );
    for sp in &line {
        let _ = write!(
            s,
            r#"<tspan font-weight="{}" font-style="{}">{}</tspan>"#,
            if sp.bold { "bold" } else { "normal" },
            if sp.italic { "italic" } else { "normal" },
            esc(&sp.text)
        );
    }
    s.push_str("</textPath></text>");
    Ok(())
}

/// Round a module size down to a whole number of printer dots (at least one).
fn dot_snap(mm: f64, dpi: u32) -> f64 {
    if dpi == 0 {
        return mm;
    }
    let dot = 25.4 / dpi as f64;
    (mm / dot).floor().max(1.0) * dot
}

/// Read a picture file for a variable image as a `data:` URI.
pub fn image_file(path: &str) -> Result<String, String> {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "",
        _ => return Err(format!("Picture '{path}': use a PNG, JPEG, SVG, GIF, WebP or PDF file")),
    };
    let meta = std::fs::metadata(path).map_err(|e| format!("Picture '{path}': {e}"))?;
    if meta.len() > 20 * 1024 * 1024 {
        return Err(format!("Picture '{path}' is larger than 20 MB"));
    }
    let data = std::fs::read(path).map_err(|e| format!("Picture '{path}': {e}"))?;
    if mime.is_empty() {
        // The first page of a PDF.
        return crate::pdf_in::page(data, 1).map(|p| p.data_uri).map_err(|e| format!("Picture '{path}': {e}"));
    }
    Ok(format!("data:{mime};base64,{}", base64(&data)))
}

/// Standard base64 (for embedding files and returning binary data as text).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { T[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn fill_attr(f: &str) -> String {
    if f.is_empty() { "none".into() } else { esc(f) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_tables() {
        let vals: HashMap<String, String> = [("qty".to_string(), "12".to_string())].into();
        let render = |kind: Kind, w: f64, h: f64| {
            let l = Label { objects: vec![Object { id: "o".into(), x_mm: 2.0, y_mm: 2.0, w_mm: w, h_mm: h, kind, ..Default::default() }], ..Default::default() };
            let r = render_full(&l, &vals, &RenderOptions::default());
            (r.svg, r.warnings)
        };
        // A list: one mark for each item, wrapped lines go under the text, an empty line is a gap.
        let list = |list: &str, text: &str, w: f64, h: f64| render(Kind::Text(Text { text: text.into(), size_pt: 8.0, wrap: true, list: list.into(), ..Default::default() }), w, h);
        let (svg, warn) = list("bullet", "Wear gloves\nKeep away from heat and from open flames\n\nQty {qty}", 30.0, 20.0);
        assert_eq!((svg.matches('\u{2022}').count(), warn.len()), (3, 0), "{warn:?}");
        assert!(svg.contains(">Qty 12<") && svg.matches("<tspan x=").count() >= 3 + 4);
        let xs: Vec<&str> = svg.split("<tspan x=\"").skip(1).map(|t| t.split('"').next().unwrap()).collect();
        assert_eq!(xs[0], "2", "the mark is at the left edge");
        assert!(xs.iter().all(|v| *v == "2" || *v == xs[1]) && xs.iter().filter(|v| **v == "2").count() == 3 && xs[1].parse::<f64>().unwrap() > 3.0, "every line of text is indented alike: {xs:?}");
        let (svg, _) = list("number", "a\nb\nc", 30.0, 20.0);
        assert!(svg.contains(">1.<") && svg.contains(">3.<") && !svg.contains(">4.<"));
        assert!(list("dash", "a", 30.0, 20.0).0.contains('\u{2013}'));
        assert!(list("bullet", "one\ntwo\nthree\nfour", 30.0, 6.0).1[0].contains("text needs"));

        // A table: cells are filled in, the heading is bold, rows share the height.
        let rows = vec![vec!["Item".to_string(), "Qty".to_string()], vec!["Bolt M6 x 20 stainless".to_string(), "{qty}".to_string()], vec!["Nut".to_string()]];
        let t = Table { rows, col_widths: vec![3.0, 1.0], aligns: vec![Align::Left, Align::Right], ..Default::default() };
        let (svg, warn) = render(Kind::Table(t.clone()), 40.0, 18.0);
        assert!(warn.is_empty(), "{warn:?}");
        assert!(svg.contains(r##"font-weight="bold" font-style="normal" fill="#000000" text-anchor="start" xml:space="preserve"><tspan x="2.8""##) && svg.contains(">Item<"));
        assert!(svg.contains(r#"text-anchor="end""#) && svg.contains(">12<"));
        // Frame, two lines between the rows, one between the columns at 3/4 of the width.
        let d = svg.split("<path d=\"").nth(1).unwrap().split('"').next().unwrap();
        assert_eq!((d.matches('M').count(), d.contains("M32 2v18")), (4, true), "{d}");
        // The lines to draw, and a heading with a fill has white text.
        let lines = |grid: &str| render(Kind::Table(Table { grid: grid.into(), ..t.clone() }), 40.0, 18.0).0.split("<path d=\"").nth(1).map(|d| d.split('"').next().unwrap().matches('M').count());
        assert_eq!((lines("rows"), lines("outer"), lines("none")), (Some(3), Some(1), None));
        let (svg, _) = render(Kind::Table(Table { header_fill: "#000000".into(), ..t.clone() }), 40.0, 18.0);
        assert!(svg.contains(r##"fill="#000000"/><text"##) && svg.contains(r##"fill="#ffffff" text-anchor="start""##));
        // Too little room is said.
        assert!(render(Kind::Table(t.clone()), 40.0, 6.0).1[0].contains("the table needs"));
        assert!(render(Kind::Table(Table { wrap: false, ..t.clone() }), 12.0, 18.0).1.iter().any(|w| w.contains("wider than its column")));
        assert!(render(Kind::Table(Table { rows: vec![vec!["{nope}".into()]], ..t }), 40.0, 18.0).1[0].contains("{nope}"));
    }

    #[test]
    fn fill_variables() {
        let mut v = HashMap::new();
        v.insert("a".to_string(), "1".to_string());
        assert_eq!(fill("x{a}y{b}{{z}}", &v), "x1y{b}{z}");
    }

    #[test]
    fn warnings_layers_and_curves() {
        let text = |id: &str, t: &str| Object { id: id.into(), x_mm: 2.0, y_mm: 2.0, w_mm: 40.0, h_mm: 8.0, kind: Kind::Text(Text { text: t.into(), size_pt: 8.0, ..Default::default() }), ..Default::default() };
        let mut l = Label { objects: vec![text("a", "ok"), text("b", "{nope}"), text("c", "past"), text("d", "background"), text("e", "extra")], ..Default::default() };
        l.objects[2].x_mm = 70.0;
        l.objects[2].name = "Edge text".into();
        l.objects[3].no_print = true;
        l.objects[4].layer = "Export".into();
        l.layers = vec![Layer { name: "Export".into(), condition: "country <> \"UK\"".into(), ..Default::default() }];
        let mut v = HashMap::new();
        v.insert("country".to_string(), "UK".to_string());
        let r = render_full(&l, &v, &RenderOptions::default());
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.warnings, vec!["b: there is no variable or column called {nope}", "Edge text: reaches 10 mm past the edge of the label"]);
        assert!(!r.svg.contains("background") && !r.svg.contains("extra"));
        v.insert("country".to_string(), "DE".to_string());
        assert!(render_full(&l, &v, &RenderOptions::default()).svg.contains("extra"));
        l.layers[0].print = false;
        assert!(!render_full(&l, &v, &RenderOptions::default()).svg.contains("extra"));
        let designer = render_full(&l, &v, &RenderOptions { outline: true, ..Default::default() }).svg;
        assert!(designer.contains("background") && designer.contains("extra"));
        l.layers[0].visible = false;
        assert!(!render_full(&l, &v, &RenderOptions { outline: true, ..Default::default() }).svg.contains("extra"));

        // Curved text really follows the circle in the rasteriser too.
        let mut c = Label { width_mm: 40.0, height_mm: 40.0, ..Default::default() };
        let mut o = Object { id: "round".into(), x_mm: 0.0, y_mm: 0.0, w_mm: 40.0, h_mm: 40.0, ..text("x", "VALVE 101") };
        o.id = "round".into();
        for (curve, top) in [("top", true), ("bottom", false)] {
            if let Kind::Text(t) = &mut o.kind {
                t.curve = curve.into();
            }
            c.objects = vec![o.clone()];
            let r = render_full(&c, &v, &RenderOptions::default());
            assert!(r.errors.is_empty() && r.warnings.is_empty(), "{:?} {:?}", r.errors, r.warnings);
            let m = crate::raster::mono(&r.svg, 203.0, 160).unwrap();
            let ink = |y0: u32, y1: u32| (y0..y1).any(|y| (0..m.width).any(|x| m.get(x, y)));
            assert_eq!(ink(0, m.height / 4), top, "{curve}");
            assert_eq!(ink(m.height * 3 / 4, m.height), !top, "{curve}");
        }
        // A barcode squeezed below what scanners read.
        c.objects = vec![Object { id: "bc".into(), x_mm: 1.0, y_mm: 1.0, w_mm: 12.0, h_mm: 8.0, kind: Kind::Barcode(Barcode { data: "10098101-0001".into(), ..Default::default() }), ..Default::default() }];
        c.dpi = 600;
        let r = render_full(&c, &v, &RenderOptions::default());
        assert!(r.warnings[0].contains("bars are only"), "{:?}", r.warnings);
        assert!(r.boxes[0].module_mm.unwrap() < 0.17);
    }

    #[test]
    fn shapes_and_cut_lines() {
        assert_eq!(place_path("M0 0 L100,50 H0 Z", 10.0, 20.0, 50.0, 40.0).unwrap(), "M10.0000 20.0000 L60.0000 40.0000 H10.0000 Z");
        for bad in ["", "L1 1", "M1", "M0 0 a1 1", "M0 0 C1 1 2 2 Z", "M0 0 Z 4"] {
            assert!(place_path(bad, 0.0, 0.0, 1.0, 1.0).is_err(), "{bad}");
        }
        let shape = Shape { cut: true, fill: "#000000".into(), stroke_mm: 3.0, ..Default::default() };
        let o = |id: &str, kind| Object { id: id.into(), kind, ..Default::default() };
        let l = Label { objects: vec![o("tag", Kind::Path { d: "M0 0 H100 L50 100 Z".into(), shape: shape.clone() }), o("round", Kind::Ellipse(shape))], ..Default::default() };
        // The cut shape is part of the file format.
        let j = l.to_json();
        assert!(j.contains(r#""type": "path""#) && j.contains(r#""cut": true"#));
        assert_eq!(Label::from_json(&j).unwrap(), l);
        let svg = |opt: RenderOptions| render_full(&l, &HashMap::new(), &opt).svg;
        assert!(!svg(RenderOptions::default()).contains("ff00ff"));
        let d = crate::vector::drawing(&svg(RenderOptions { cut_lines: true, ..Default::default() }), 300.0).unwrap();
        assert_eq!(d.items.iter().filter(|i| matches!(i, crate::vector::Item::Cut { path } if crate::vector::is_closed(path))).count(), 2);
        assert_eq!(d.items.len(), 2);
    }

    #[test]
    fn wrapped_rich_text_and_variable_picture() {
        let mut l = Label::default();
        l.objects = vec![Object {
            id: "t".into(), x_mm: 0.0, y_mm: 0.0, w_mm: 30.0, h_mm: 20.0,
            kind: Kind::Text(Text { text: "Bush <b>{part}</b> stainless steel, ground".into(), size_pt: 10.0, wrap: true, rich: true, valign: VAlign::Middle, ..Default::default() }),
            ..Default::default()
        }];
        let mut v = HashMap::new();
        v.insert("part".to_string(), "10098102".to_string());
        let r = render_full(&l, &v, &RenderOptions::default());
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(r.svg.matches(r#"<tspan x="#).count() >= 2, "wrapped: {}", r.svg);
        assert!(r.svg.contains(r#"<tspan font-weight="bold" font-style="normal">10098102</tspan>"#), "{}", r.svg);

        let dir = std::env::temp_dir().join(format!("lfimg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("10098102.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect width="1" height="1"/></svg>"#).unwrap();
        l.objects[0].kind = Kind::Image { data_uri: String::new(), path: format!("{}/{{part}}.svg", dir.display()) };
        let r = render_full(&l, &v, &RenderOptions::default());
        assert!(r.errors.is_empty() && r.svg.contains("data:image/svg+xml;base64,"), "{:?}", r.errors);
        v.insert("part".to_string(), "missing".to_string());
        assert!(!render_full(&l, &v, &RenderOptions::default()).errors.is_empty());
        assert_eq!(base64(b"Ma"), "TWE=");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renders_all_kinds() {
        let mut l = Label::default();
        for (i, kind) in [
            Kind::Text(Text { text: "Part {part}\n<&>".into(), ..Default::default() }),
            Kind::Rect(Shape::default()),
            Kind::Ellipse(Shape::default()),
            Kind::Line(Shape::default()),
            Kind::Barcode(Barcode::default()),
            Kind::Barcode(Barcode { symbology: "qr".into(), ..Default::default() }),
            Kind::Barcode(Barcode { symbology: "ean13".into(), data: "abc".into(), ..Default::default() }),
        ]
        .into_iter()
        .enumerate()
        {
            l.objects.push(Object { id: format!("o{i}"), kind, ..Default::default() });
        }
        let mut v = HashMap::new();
        v.insert("part".into(), "10098101".into());
        let (svg, errs) = render_svg(&l, &v, &RenderOptions { outline: true, ..Default::default() });
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        assert!(svg.contains("Part 10098101"));
        assert!(svg.contains("&lt;&amp;&gt;"));
        assert_eq!(errs.len(), 1, "EAN-13 with letters must report an error: {errs:?}");
        assert!(errs[0].starts_with("o6"));
    }

    #[test]
    fn conditions_and_anchors() {
        let mut l = Label::default();
        let t = |id: &str, y: f64| Object { id: id.into(), x_mm: 2.0, y_mm: y, w_mm: 30.0, h_mm: 5.0, ..Default::default() };
        let mut a = t("a", 2.0);
        a.condition = "NOT EMPTY(lot)".into();
        let mut b = t("b", 1.0);
        b.anchor = Some(Anchor { to: "a".into(), horizontal: "none".into(), vertical: "below".into() });
        let mut c = t("c", 0.0);
        c.anchor = Some(Anchor { to: "a".into(), horizontal: "right".into(), vertical: "top".into() });
        l.objects = vec![b, a, c]; // order must not matter
        let mut v = HashMap::new();
        v.insert("lot".to_string(), "L42".to_string());
        let (boxes, errs) = layout(&l, &v, None);
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!((boxes[0].y_mm, boxes[1].visible), (2.0 + 5.0 + 1.0, true)); // b below a + 1 mm gap
        assert_eq!((boxes[2].x_mm, boxes[2].y_mm), (2.0 + 30.0 + 2.0, 2.0));
        v.insert("lot".to_string(), "".to_string());
        let (boxes, _) = layout(&l, &v, None);
        assert!(!boxes[1].visible);
        assert_eq!(boxes[0].y_mm, 2.0); // b moves up into a's place
        let (svg, _) = render_svg(&l, &v, &RenderOptions::default());
        assert!(!svg.contains(r#"data-id="a""#));
    }

    #[test]
    fn modules_are_whole_dots() {
        let dot = 25.4 / 203.0;
        let m = dot_snap(0.33, 203);
        assert!((m / dot - (m / dot).round()).abs() < 1e-9 && m <= 0.33);
        assert_eq!(dot_snap(0.01, 203), dot);
    }
}
