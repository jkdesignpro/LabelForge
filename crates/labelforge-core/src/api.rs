//! JSON request/response types shared by the desktop app and the dev server,
//! so the user interface talks to both in exactly the same way.

use crate::{counters, render, resolve, Label, Run, VarSource};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Deserialize, Clone)]
pub struct RenderRequest {
    pub label: Label,
    #[serde(default)]
    pub inputs: HashMap<String, String>,
    /// Position in the print run (0-based), drives serial counters.
    #[serde(default)]
    pub index: i64,
    /// Draw the label outline (designer) or not (printing). Designer renders
    /// also skip prompt input rules and show hidden objects faintly.
    #[serde(default)]
    pub outline: bool,
    /// First value of each global counter for this run.
    #[serde(default)]
    pub counters: HashMap<String, i64>,
    /// Data record this label prints from (column -> value).
    #[serde(default)]
    pub record: HashMap<String, String>,
}

#[derive(Serialize)]
pub struct RenderResponse {
    pub svg: String,
    pub values: HashMap<String, String>,
    /// Problems to show the user (bad barcode data, bad pattern...).
    pub errors: Vec<String>,
    /// Final position and visibility of each object (after anchors/conditions).
    pub boxes: Vec<render::Placed>,
}

pub fn render(req: RenderRequest) -> RenderResponse {
    let now = chrono::Local::now().naive_local();
    let mut errors = Vec::new();
    let run = Run { index: req.index, inputs: Some(&req.inputs), counters: Some(&req.counters), check_rules: !req.outline, record: Some(&req.record) };
    let values = match resolve(&req.label, &run, now) {
        Ok(v) => v,
        Err(e) => {
            errors.push(e);
            req.inputs.clone()
        }
    };
    let r = render::render_full(&req.label, &values, &render::RenderOptions { outline: req.outline });
    errors.extend(r.errors);
    RenderResponse { svg: r.svg, values, errors, boxes: r.boxes }
}

/// Render a whole print run: `quantity` labels, or each record `copies` times.
/// One data record in a print run and how many labels it gets.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct RunRecord {
    pub values: HashMap<String, String>,
    pub copies: u32,
}

#[derive(Deserialize, Clone)]
pub struct RunRequest {
    pub label: Label,
    #[serde(default)]
    pub inputs: HashMap<String, String>,
    #[serde(default)]
    pub index: i64,
    /// Labels to print when there are no records.
    pub quantity: u32,
    #[serde(default)]
    pub counters: HashMap<String, i64>,
    /// Data records, printed in order (each `copies` times). Serial and
    /// global counters keep counting across records.
    #[serde(default)]
    pub records: Vec<RunRecord>,
    /// Sheet stock: label positions to leave empty on the first page (for a
    /// part-used sheet).
    #[serde(default)]
    pub skip: u32,
}

pub const MAX_RUN: u64 = 100_000;

/// Number of labels the run prints.
pub fn run_total(req: &RunRequest) -> u64 {
    if req.records.is_empty() {
        req.quantity as u64
    } else {
        req.records.iter().map(|r| r.copies as u64).sum()
    }
}

pub fn render_run(req: RunRequest) -> Result<Vec<RenderResponse>, String> {
    let total = run_total(&req);
    if total == 0 || total > MAX_RUN {
        return Err(format!("A print run must have between 1 and {MAX_RUN} labels (this one has {total})"));
    }
    let single = [RunRecord { values: HashMap::new(), copies: req.quantity }];
    let records: &[RunRecord] = if req.records.is_empty() { &single } else { &req.records };
    let mut out = Vec::with_capacity(total as usize);
    let mut i = 0i64;
    for (n, rec) in records.iter().enumerate() {
        for _ in 0..rec.copies {
            let r = render(RenderRequest {
                label: req.label.clone(),
                inputs: req.inputs.clone(),
                index: req.index + i,
                outline: false,
                counters: req.counters.clone(),
                record: rec.values.clone(),
            });
            if !r.errors.is_empty() {
                let which = if req.records.is_empty() { String::new() } else { format!(" (record {})", n + 1) };
                return Err(format!("Label {}{which}: {}", i + 1, r.errors.join("; ")));
            }
            out.push(r);
            i += 1;
        }
    }
    Ok(out)
}

/// Global counters used by a label, with the amount one label consumes.
pub fn label_counters(label: &Label) -> HashMap<String, i64> {
    let mut m: HashMap<String, i64> = HashMap::new();
    for v in &label.variables {
        if let VarSource::Global { counter, step, .. } = &v.source {
            let e = m.entry(counter.clone()).or_insert(1);
            *e = (*e).max(step.abs().max(1));
        }
    }
    m
}

/// Current next values (for previews; nothing is reserved).
pub fn peek_counters(dir: &Path, label: &Label) -> Result<HashMap<String, i64>, String> {
    label_counters(label).into_keys().map(|c| counters::peek(dir, &c).map(|v| (c, v))).collect()
}

/// Reserve the numbers a run of `quantity` labels needs; returns first values.
pub fn reserve_counters(dir: &Path, label: &Label, quantity: u32) -> Result<HashMap<String, i64>, String> {
    label_counters(label)
        .into_iter()
        .map(|(c, step)| counters::reserve(dir, &c, step * quantity as i64).map(|v| (c, v)))
        .collect()
}

/// Barcode types for the UI: key, name, group and example data.
pub fn symbologies() -> serde_json::Value {
    serde_json::to_value(crate::barcode::SYMBOLOGIES).unwrap()
}

/// PNG of one label at `dpi` (no outline).
#[derive(Deserialize)]
pub struct PngRequest {
    #[serde(flatten)]
    pub render: RenderRequest,
    #[serde(default = "default_dpi")]
    pub dpi: f64,
}

fn default_dpi() -> f64 {
    300.0
}

pub fn png(req: PngRequest) -> Result<Vec<u8>, String> {
    let mut r = req.render;
    r.outline = false;
    let out = render(r);
    if !out.errors.is_empty() {
        return Err(out.errors.join("; "));
    }
    crate::raster::png(&out.svg, req.dpi)
}

/// The run as printable pages: one label per page, or for sheet stock the
/// labels placed on full pages.
pub fn render_pages(req: RunRequest) -> Result<Vec<String>, String> {
    let label = req.label.clone();
    let skip = req.skip;
    let labels: Vec<String> = render_run(req)?.into_iter().map(|p| p.svg).collect();
    Ok(match &label.sheet {
        Some(sh) if sh.page_width_mm > 0.0 && sh.page_height_mm > 0.0 => sheet_pages(&label, sh, &labels, skip),
        _ => labels,
    })
}

/// Place label SVGs on sheet pages.
pub fn sheet_pages(label: &Label, sh: &crate::Sheet, labels: &[String], skip: u32) -> Vec<String> {
    let per = sh.per_page();
    let skip = skip % per;
    let mut pages = Vec::new();
    let mut page = String::new();
    let head = |s: &mut String| {
        *s = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#,
            w = crate::render::num(sh.page_width_mm),
            h = crate::render::num(sh.page_height_mm)
        );
    };
    for (n, svg) in labels.iter().enumerate() {
        let slot = (n as u32 + skip) % per;
        if slot == 0 || n == 0 {
            if n > 0 {
                page.push_str("</svg>");
                pages.push(std::mem::take(&mut page));
            }
            head(&mut page);
        }
        let (x, y) = sh.position(slot);
        // The label's own <svg> is kept as a nested viewport, so it is
        // clipped to the label and keeps its mm coordinates.
        let inner = svg.replacen("<svg ", &format!(r#"<svg x="{}" y="{}" "#, crate::render::num(x), crate::render::num(y)), 1)
            .replacen(&format!(r#"width="{}mm""#, crate::render::num(label.width_mm)), &format!(r#"width="{}""#, crate::render::num(label.width_mm)), 1)
            .replacen(&format!(r#"height="{}mm""#, crate::render::num(label.height_mm)), &format!(r#"height="{}""#, crate::render::num(label.height_mm)), 1);
        page.push_str(&inner);
    }
    if !page.is_empty() {
        page.push_str("</svg>");
        pages.push(page);
    }
    pages
}

/// A print run sent straight to a label printer.
#[derive(Deserialize, Clone)]
pub struct DirectRequest {
    pub run: RunRequest,
    pub printer: crate::printer::Printer,
}

/// What a finished print run did (for the print history).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PrintRecord {
    pub time: String,
    pub label: String,
    pub file: String,
    pub printer: String,
    pub count: u64,
    /// Variable values of the first and last label.
    pub first: HashMap<String, String>,
    pub last: HashMap<String, String>,
}

/// Render the run at the printer's resolution, build the job and send it.
pub fn print_direct(req: DirectRequest) -> Result<PrintRecord, String> {
    let label = req.run.label.clone();
    if label.sheet.is_some() {
        return Err("This label is set up for sheets. Print sheets with the system print dialog.".into());
    }
    let p = req.printer;
    let rendered = render_run(req.run)?;
    let mut labels = Vec::with_capacity(rendered.len());
    for r in &rendered {
        let epc = if label.rfid_epc.trim().is_empty() {
            None
        } else {
            let e = crate::render::fill(&label.rfid_epc, &r.values).replace(' ', "").to_ascii_uppercase();
            if e.is_empty() || e.len() % 4 != 0 || !e.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("RFID EPC '{e}' must be hex digits in groups of 4 (e.g. 24 digits for 96 bits)"));
            }
            Some(e)
        };
        let bitmap = crate::raster::mono(&r.svg, p.dpi as f64, p.threshold)?;
        labels.push(crate::printer::JobLabel { bitmap, rfid_epc: epc });
    }
    let data = crate::printer::job(&labels, &p, label.width_mm, label.height_mm)?;
    crate::printer::send(&p, &data)?;
    Ok(PrintRecord {
        time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        label: label.name.clone(),
        printer: p.name.clone(),
        count: rendered.len() as u64,
        first: rendered.first().map(|r| r.values.clone()).unwrap_or_default(),
        last: rendered.last().map(|r| r.values.clone()).unwrap_or_default(),
        ..Default::default()
    })
}

/// A one-label run for testing a printer: a frame, the printer name and a
/// 10 mm scale.
pub fn test_run(name: &str) -> RunRequest {
    use crate::{Kind, Object, Shape, Text};
    let mut label = Label { name: "Printer test".into(), width_mm: 50.0, height_mm: 25.0, ..Default::default() };
    label.objects = vec![
        Object { id: "frame".into(), x_mm: 1.0, y_mm: 1.0, w_mm: 48.0, h_mm: 23.0, kind: Kind::Rect(Shape { stroke_mm: 0.4, ..Default::default() }), ..Default::default() },
        Object { id: "name".into(), x_mm: 3.0, y_mm: 3.0, w_mm: 44.0, h_mm: 8.0, kind: Kind::Text(Text { text: format!("LabelForge test\n{name}"), size_pt: 9.0, shrink: true, ..Default::default() }), ..Default::default() },
        Object { id: "scale".into(), x_mm: 3.0, y_mm: 18.0, w_mm: 10.0, h_mm: 0.0, kind: Kind::Line(Shape { stroke_mm: 0.5, ..Default::default() }), ..Default::default() },
        Object { id: "mm".into(), x_mm: 14.0, y_mm: 15.5, w_mm: 30.0, h_mm: 4.0, kind: Kind::Text(Text { text: "= 10 mm".into(), size_pt: 7.0, ..Default::default() }), ..Default::default() },
    ];
    RunRequest { label, inputs: Default::default(), index: 0, quantity: 1, counters: Default::default(), records: vec![], skip: 0 }
}

/// Append a finished run to the print history (`print-history.jsonl`).
pub fn log_print(dir: &Path, rec: &PrintRecord) -> Result<(), String> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| format!("History folder: {e}"))?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("print-history.jsonl")).map_err(|e| format!("History: {e}"))?;
    writeln!(f, "{}", serde_json::to_string(rec).unwrap()).map_err(|e| format!("History: {e}"))
}

/// The newest `limit` history entries, newest first.
pub fn read_history(dir: &Path, limit: usize) -> Vec<PrintRecord> {
    let text = std::fs::read_to_string(dir.join("print-history.jsonl")).unwrap_or_default();
    let mut v: Vec<PrintRecord> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.reverse();
    v.truncate(limit);
    v
}

/// PDF of the run (one page per label, or sheet pages).
pub fn pdf(req: RunRequest) -> Result<Vec<u8>, String> {
    crate::raster::pdf(&render_pages(req)?)
}

#[cfg(test)]
mod run_tests {
    use super::*;
    use crate::{Variable, VarSource};

    #[test]
    fn records_and_copies() {
        let mut l = Label::default();
        l.objects.clear();
        l.variables = vec![
            Variable { name: "pn".into(), source: VarSource::Field { column: "part".into(), default: "none".into() } },
            Variable { name: "sn".into(), source: VarSource::Serial { pattern: "{pn}-{SEQ:000}".into(), start: 1, step: 1 } },
        ];
        let rec = |p: &str, n| RunRecord { values: [("part".to_string(), p.to_string()), ("mat".to_string(), "303".to_string())].into(), copies: n };
        let req = RunRequest { label: l.clone(), inputs: Default::default(), index: 0, quantity: 1, counters: Default::default(), records: vec![rec("A", 2), rec("", 0), rec("B", 1)], skip: 0 };
        assert_eq!(run_total(&req), 3);
        let out = render_run(req).unwrap();
        let sn: Vec<_> = out.iter().map(|r| r.values["sn"].clone()).collect();
        assert_eq!(sn, vec!["A-001", "A-002", "B-003"]);
        assert_eq!(out[0].values["mat"], "303");
        // A variable named like a column keeps its own value.
        let mut l2 = l.clone();
        l2.variables.push(Variable { name: "mat".into(), source: VarSource::Fixed { value: "316".into() } });
        let req = RunRequest { label: l2, inputs: Default::default(), index: 0, quantity: 1, counters: Default::default(), records: vec![rec("A", 1)], skip: 0 };
        assert_eq!(render_run(req).unwrap()[0].values["mat"], "316");
        let none = RunRequest { label: l, inputs: Default::default(), index: 0, quantity: 1, counters: Default::default(), records: vec![rec("", 1)], skip: 0 };
        assert_eq!(render_run(none).unwrap()[0].values["pn"], "none");
    }
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn labels_on_sheets() {
        let mut l = Label { width_mm: 63.5, height_mm: 38.1, ..Default::default() };
        l.sheet = Some(crate::Sheet { name: "3 x 7".into(), page_width_mm: 210.0, page_height_mm: 297.0, columns: 3, rows: 7, left_mm: 7.2, top_mm: 15.1, pitch_x_mm: 66.0, pitch_y_mm: 38.1, down_first: false });
        let req = RunRequest { label: l.clone(), inputs: Default::default(), index: 0, quantity: 25, counters: Default::default(), records: vec![], skip: 20 };
        let pages = render_pages(req.clone()).unwrap();
        // 20 skipped + 25 labels = 45 positions = 3 pages of 21.
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].matches("<svg").count(), 2, "one label on the part-used sheet");
        assert_eq!(pages[1].matches("<svg").count(), 22);
        assert!(pages[0].contains(r#"<svg x="139.2" y="243.7" "#), "{}", &pages[0][..400]);
        let pdf = pdf(req).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let png = crate::raster::png(&pages[1], 50.0).unwrap();
        assert!(png.len() > 100);
    }
}

#[cfg(test)]
mod direct_tests {
    use super::*;

    #[test]
    fn direct_print_and_history() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut v = Vec::new();
            std::io::Read::read_to_end(&mut s, &mut v).unwrap();
            v
        });
        let mut label: Label = Label::from_json(include_str!("../../../examples/part-tag.lfl")).unwrap();
        label.rfid_epc = "3034 257B F719 4E40 0000 1A85".into();
        let run = RunRequest { label, inputs: Default::default(), index: 0, quantity: 2, counters: Default::default(), records: vec![], skip: 0 };
        let printer = crate::printer::Printer { name: "Test ZPL".into(), host: "127.0.0.1".into(), port, dpi: 203, ..Default::default() };
        let rec = print_direct(DirectRequest { run, printer }).unwrap();
        let sent = String::from_utf8(h.join().unwrap()).unwrap();
        assert_eq!(sent.matches("^XA").count(), 2);
        assert!(sent.contains("^PW799\n^LL400\n"), "{}", &sent[..80]);
        assert!(sent.contains("^RFW,H^FD3034257BF7194E4000001A85^FS"));
        assert_eq!(rec.count, 2);
        assert_eq!(rec.first["sn"], "LF-".to_string() + &chrono::Local::now().format("%y%m").to_string() + "-0001");
        let dir = std::env::temp_dir().join(format!("lfhist-{}", std::process::id()));
        log_print(&dir, &rec).unwrap();
        log_print(&dir, &PrintRecord { label: "second".into(), ..rec.clone() }).unwrap();
        let hist = read_history(&dir, 10);
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].label, "second");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
