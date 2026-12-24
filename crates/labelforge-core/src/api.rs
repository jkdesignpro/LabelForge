//! JSON request/response types shared by the desktop app and the dev server,
//! so the user interface talks to both in exactly the same way.

use crate::{counters, render, resolve, Label, Run, VarSource};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// How times are written in runs and in the print history.
const TIME: &str = "%Y-%m-%d %H:%M:%S";

fn parse_time(at: &Option<String>) -> Result<NaiveDateTime, String> {
    match at {
        None => Ok(chrono::Local::now().naive_local()),
        Some(t) => NaiveDateTime::parse_from_str(t, TIME).map_err(|_| format!("'{t}' is not a time like 2026-12-24 09:30:00")),
    }
}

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
    /// Date and time to print as (`2026-12-24 09:30:00`); empty = now.
    #[serde(default)]
    pub at: Option<String>,
    /// Include cut lines (always shown in the designer).
    #[serde(default)]
    pub cut_lines: bool,
}

#[derive(Serialize)]
pub struct RenderResponse {
    pub svg: String,
    pub values: HashMap<String, String>,
    /// Problems that stop printing (bad barcode data, bad pattern...).
    pub errors: Vec<String>,
    /// Things that print, but probably not as meant.
    pub warnings: Vec<String>,
    /// Final position and visibility of each object (after anchors/conditions).
    pub boxes: Vec<render::Placed>,
    /// Labels made for the SMS-R1: ribbons needed and whether it can print it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sms_r1: Option<crate::sms_r1::Check>,
}

/// What changes from label to label in a run.
struct One<'a> {
    inputs: &'a HashMap<String, String>,
    counters: &'a HashMap<String, i64>,
    record: &'a HashMap<String, String>,
    index: i64,
    now: NaiveDateTime,
    outline: bool,
    cut_lines: bool,
}

fn render_one(label: &Label, one: &One) -> RenderResponse {
    let mut errors = Vec::new();
    let run = Run { index: one.index, inputs: Some(one.inputs), counters: Some(one.counters), check_rules: !one.outline, record: Some(one.record) };
    let values = resolve(label, &run, one.now).unwrap_or_else(|e| {
        errors.push(e);
        one.inputs.clone()
    });
    let r = render::render_full(label, &values, &render::RenderOptions { outline: one.outline, cut_lines: one.cut_lines, now: Some(one.now) });
    errors.extend(r.errors);
    RenderResponse { svg: r.svg, values, errors, warnings: r.warnings, boxes: r.boxes, sms_r1: None }
}

pub fn render(req: RenderRequest) -> RenderResponse {
    let now = parse_time(&req.at);
    let mut one = One {
        inputs: &req.inputs,
        counters: &req.counters,
        record: &req.record,
        index: req.index,
        now: now.clone().unwrap_or_default(),
        outline: req.outline,
        cut_lines: req.cut_lines,
    };
    let mut r = render_one(&req.label, &one);
    r.errors.extend(now.err());
    if req.label.model == "sms-r1" {
        (one.outline, one.cut_lines) = (false, true);
        let print = render_one(&req.label, &one).svg;
        match crate::vector::drawing(&print, 300.0) {
            Ok(d) => {
                let c = crate::sms_r1::check(&d);
                r.warnings.extend(c.warnings.iter().chain(&c.errors).cloned());
                r.sms_r1 = Some(c);
            }
            Err(e) => r.errors.push(e),
        }
    }
    r
}

/// One data record in a print run and how many labels it gets.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct RunRecord {
    pub values: HashMap<String, String>,
    pub copies: u32,
}

/// A whole print run: `quantity` labels, or each record `copies` times.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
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
    /// Date and time to print as (`2026-12-24 09:30:00`); empty = now. The
    /// whole run uses one time, and a reprint uses the first print's time.
    #[serde(default)]
    pub at: Option<String>,
    /// Print only labels `first` to `last` of the run (counted from 1).
    #[serde(default)]
    pub only: Option<(u64, u64)>,
    /// Include cut lines, for print-and-cut machines.
    #[serde(default)]
    pub cut_lines: bool,
    /// Who prints, and which version of the label, for the history.
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub version: String,
}

pub const MAX_RUN: u64 = 100_000;

/// Number of labels in the run (before `only`).
pub fn run_total(req: &RunRequest) -> u64 {
    if req.records.is_empty() {
        req.quantity as u64
    } else {
        req.records.iter().map(|r| r.copies as u64).sum()
    }
}

pub fn render_run(req: &RunRequest) -> Result<Vec<RenderResponse>, String> {
    let total = run_total(req);
    if total == 0 || total > MAX_RUN {
        return Err(format!("A print run must have between 1 and {MAX_RUN} labels (this one has {total})"));
    }
    let (first, last) = req.only.unwrap_or((1, total));
    if first < 1 || last < first || last > total {
        return Err(format!("Labels {first} to {last} are not in this run of {total}"));
    }
    let now = parse_time(&req.at)?;
    let single = [RunRecord { values: HashMap::new(), copies: req.quantity }];
    let records: &[RunRecord] = if req.records.is_empty() { &single } else { &req.records };
    let mut out = Vec::with_capacity((last - first + 1) as usize);
    let mut before = 0u64;
    for (n, rec) in records.iter().enumerate() {
        for i in before.max(first - 1)..(before + rec.copies as u64).min(last) {
            let one = One { inputs: &req.inputs, counters: &req.counters, record: &rec.values, index: req.index + i as i64, now, outline: false, cut_lines: req.cut_lines };
            let r = render_one(&req.label, &one);
            if !r.errors.is_empty() {
                let which = if req.records.is_empty() { String::new() } else { format!(" (record {})", n + 1) };
                return Err(format!("Label {}{which}: {}", i + 1, r.errors.join("; ")));
            }
            out.push(r);
        }
        before += rec.copies as u64;
    }
    Ok(out)
}

/// A value that a label takes from outside: a question or a data column.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Needed {
    pub name: String,
    /// `prompt` or `field`.
    pub kind: String,
    pub default: String,
}

/// The values a label takes, and the names of the numbers it makes itself.
pub fn label_values(label: &Label) -> (Vec<Needed>, Vec<String>) {
    let (mut needs, mut makes): (Vec<Needed>, Vec<String>) = Default::default();
    let mut add = |name: &str, kind: &str, default: &str| {
        if !name.is_empty() && !needs.iter().any(|n| n.name == name) {
            needs.push(Needed { name: name.into(), kind: kind.into(), default: default.into() });
        }
    };
    for v in &label.variables {
        match &v.source {
            VarSource::Prompt { default, .. } => add(&v.name, "prompt", default),
            VarSource::Field { column, default } => add(if column.is_empty() { &v.name } else { column }, "field", default),
            VarSource::Serial { .. } | VarSource::Global { .. } => makes.push(v.name.clone()),
            // Often made from a serial number, so it can be the number to keep.
            VarSource::Formula { .. } => makes.push(v.name.clone()),
            _ => {}
        }
    }
    // Columns can also be used straight in a text or barcode.
    for o in &label.objects {
        let templates: Vec<&String> = match &o.kind {
            crate::Kind::Text(t) => vec![&t.text],
            crate::Kind::Barcode(b) => vec![&b.data],
            crate::Kind::Table(t) => t.rows.iter().flatten().collect(),
            _ => continue,
        };
        for n in templates.into_iter().flat_map(|t| render::names(t)) {
            if !label.variables.iter().any(|v| v.name == n) {
                add(n, "field", "");
            }
        }
    }
    (needs, makes)
}

/// The value called `name` on every label of a run, one list per record.
/// Counters and time must be set in the run.
pub fn run_numbers(req: &RunRequest, name: &str) -> Result<Vec<Vec<String>>, String> {
    let now = parse_time(&req.at)?;
    let single = [RunRecord { values: HashMap::new(), copies: req.quantity }];
    let records: &[RunRecord] = if req.records.is_empty() { &single } else { &req.records };
    let mut index = req.index;
    records
        .iter()
        .map(|rec| {
            (0..rec.copies)
                .map(|_| {
                    let run = Run { index, inputs: Some(&req.inputs), counters: Some(&req.counters), check_rules: true, record: Some(&rec.values) };
                    index += 1;
                    resolve(&req.label, &run, now)?.remove(name).ok_or_else(|| format!("The label has no value called '{name}'"))
                })
                .collect()
        })
        .collect()
}

/// Now, as it is written in [`RunRequest::at`].
pub fn time_now() -> String {
    chrono::Local::now().format(TIME).to_string()
}

/// Global counters used by a label: the amount one label consumes and the
/// period the counter is in now (see [`counters::period`]).
pub fn label_counters(label: &Label) -> Result<HashMap<String, (i64, String)>, String> {
    let now = chrono::Local::now().naive_local();
    let mut m: HashMap<String, (i64, String)> = HashMap::new();
    for v in &label.variables {
        if let VarSource::Global { counter, step, reset, .. } = &v.source {
            let period = counters::period(reset, now)?;
            let e = m.entry(counter.clone()).or_insert((1, period.clone()));
            if e.1 != period {
                return Err(format!("Counter '{counter}' is used twice with different reset settings"));
            }
            e.0 = e.0.max(step.abs().max(1));
        }
    }
    Ok(m)
}

/// Current next values (for previews; nothing is reserved).
pub fn peek_counters(dir: &Path, label: &Label) -> Result<HashMap<String, i64>, String> {
    label_counters(label)?.into_iter().map(|(c, (_, period))| counters::peek_in(dir, &c, &period).map(|v| (c, v))).collect()
}

/// Reserve the numbers a run of `quantity` labels needs; returns first values.
pub fn reserve_counters(dir: &Path, label: &Label, quantity: u32) -> Result<HashMap<String, i64>, String> {
    label_counters(label)?
        .into_iter()
        .map(|(c, (step, period))| counters::reserve_in(dir, &c, step * quantity as i64, &period).map(|v| (c, v)))
        .collect()
}

/// Barcode types for the UI: key, name, group and example data.
pub fn symbologies() -> serde_json::Value {
    serde_json::to_value(crate::barcode::SYMBOLOGIES).unwrap()
}

/// Ribbon and tape colours of the SMS-R1, for the colour pickers.
pub fn sms_r1_materials() -> serde_json::Value {
    serde_json::json!({ "ribbons": crate::sms_r1::RIBBONS, "tapes": crate::sms_r1::TAPES, "max_width_mm": crate::sms_r1::MAX_WIDTH_MM })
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

/// Size of a printed page: the sheet, or the label itself.
pub fn page_size(label: &Label) -> (f64, f64) {
    match &label.sheet {
        Some(s) if s.page_width_mm > 0.0 && s.page_height_mm > 0.0 => (s.page_width_mm, s.page_height_mm),
        _ => (label.width_mm, label.height_mm),
    }
}

/// The run as printable pages: one label per page, or for sheet stock the
/// labels placed on full pages.
pub fn render_pages(req: &RunRequest) -> Result<Vec<String>, String> {
    Ok(pages(req, render_run(req)?.into_iter().map(|p| p.svg).collect()))
}

fn pages(req: &RunRequest, labels: Vec<String>) -> Vec<String> {
    match &req.label.sheet {
        Some(sh) if sh.page_width_mm > 0.0 && sh.page_height_mm > 0.0 => sheet_pages(&req.label, sh, &labels, req.skip),
        _ => labels,
    }
}

fn svg_open(w: f64, h: f64) -> String {
    use crate::render::num;
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{0}mm" height="{1}mm" viewBox="0 0 {0} {1}">"#, num(w), num(h))
}

/// Place a `w` x `h` mm SVG inside another one. It keeps its own <svg> as a
/// nested viewport, so it is clipped and keeps its mm coordinates.
fn nest(svg: &str, x: f64, y: f64, w: f64, h: f64) -> String {
    use crate::render::num;
    svg.replacen("<svg ", &format!(r#"<svg x="{}" y="{}" "#, num(x), num(y)), 1)
        .replacen(&format!(r#"width="{}mm""#, num(w)), &format!(r#"width="{}""#, num(w)), 1)
        .replacen(&format!(r#"height="{}mm""#, num(h)), &format!(r#"height="{}""#, num(h)), 1)
}

/// Place label SVGs on sheet pages.
pub fn sheet_pages(label: &Label, sh: &crate::Sheet, labels: &[String], skip: u32) -> Vec<String> {
    let per = sh.per_page();
    let skip = skip % per;
    let mut pages = Vec::new();
    let mut page = String::new();
    for (n, svg) in labels.iter().enumerate() {
        let slot = (n as u32 + skip) % per;
        if slot == 0 || n == 0 {
            if n > 0 {
                page.push_str("</svg>");
                pages.push(std::mem::take(&mut page));
            }
            page = svg_open(sh.page_width_mm, sh.page_height_mm);
        }
        let (x, y) = sh.position(slot);
        page.push_str(&nest(svg, x, y, label.width_mm, label.height_mm));
    }
    if !page.is_empty() {
        page.push_str("</svg>");
        pages.push(page);
    }
    pages
}

/// Turn a page a quarter clockwise.
fn quarter_turn(svg: &str, w: f64, h: f64) -> String {
    format!(r#"{}<g transform="translate({} 0) rotate(90)">{}</g></svg>"#, svg_open(h, w), crate::render::num(h), nest(svg, 0.0, 0.0, w, h))
}

/// A print run sent straight to a label printer.
#[derive(Deserialize, Serialize, Clone)]
pub struct DirectRequest {
    pub run: RunRequest,
    pub printer: crate::printer::Printer,
}

/// What a finished print run did (for the print history).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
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
    /// Stored run this can be printed again from (see [`load_job`]).
    pub job: String,
    /// This was a reprint of that run.
    pub reprint: bool,
    /// Who printed (a user, or the program that asked), and which version
    /// of the label. Empty when unknown.
    pub by: String,
    pub version: String,
}

/// Bitmaps made and sent at a time, to keep long runs out of memory.
const BATCH: usize = 200;

/// Render the run at the printer's resolution, build the job and send it.
pub fn print_direct(req: &DirectRequest) -> Result<PrintRecord, String> {
    let p = &req.printer;
    if p.connection == "remote" {
        return crate::remote::print(req);
    }
    let mut run = req.run.clone();
    // Barcode bars must be whole dots of this printer.
    run.label.dpi = p.dpi;
    let driver = p.language == "driver";
    run.cut_lines = driver && p.model == "sms-r1";
    let label = &run.label;
    let rendered = render_run(&run)?;
    let (mut w, mut h) = page_size(label);
    let mut svgs = pages(&run, rendered.iter().map(|r| r.svg.clone()).collect());
    if p.quarter_turn {
        svgs = svgs.iter().map(|s| quarter_turn(s, w, h)).collect();
        (w, h) = (h, w);
    }
    if driver {
        if p.model == "sms-r1" {
            check_sms_r1(&svgs)?;
        }
        let title = if label.name.trim().is_empty() { "LabelForge" } else { label.name.trim() };
        crate::driver::print(p, &crate::driver::Job { title, pages: &svgs, width_mm: w, height_mm: h, to_file: "" })?;
    } else {
        let mut epcs = vec![None; svgs.len()];
        if !label.rfid_epc.trim().is_empty() {
            if label.sheet.is_some() {
                return Err("RFID labels cannot be printed several to a page".into());
            }
            for (e, r) in epcs.iter_mut().zip(&rendered) {
                *e = Some(rfid_epc(&label.rfid_epc, &r.values)?);
            }
        }
        let batches = svgs.len().div_ceil(BATCH);
        for (n, (svgs, epcs)) in svgs.chunks(BATCH).zip(epcs.chunks(BATCH)).enumerate() {
            let mut labels: Vec<crate::printer::JobLabel> = Vec::with_capacity(svgs.len());
            for (i, (svg, epc)) in svgs.iter().zip(epcs).enumerate() {
                let bitmap = match labels.last() {
                    Some(l) if svgs[i - 1] == *svg => l.bitmap.clone(),
                    _ => crate::raster::mono(svg, p.dpi as f64, p.threshold)?,
                };
                labels.push(crate::printer::JobLabel { bitmap, rfid_epc: epc.clone() });
            }
            // Only the last batch ends the job.
            let tear = crate::printer::Printer { mode: "tear".into(), ..p.clone() };
            let p = if p.mode == "cut_end" && n + 1 < batches { &tear } else { p };
            crate::printer::send(p, &crate::printer::job(&labels, p, w, h)?)?;
        }
    }
    Ok(PrintRecord {
        time: time_now(),
        label: label.name.clone(),
        printer: p.name.clone(),
        count: rendered.len() as u64,
        first: rendered.first().map(|r| r.values.clone()).unwrap_or_default(),
        last: rendered.last().map(|r| r.values.clone()).unwrap_or_default(),
        ..Default::default()
    })
}

fn check_sms_r1(pages: &[String]) -> Result<(), String> {
    let mut last = None;
    for svg in pages {
        if last != Some(svg) {
            let c = crate::sms_r1::check(&crate::vector::drawing(svg, 300.0)?);
            if !c.errors.is_empty() {
                return Err(c.errors.join(" "));
            }
            last = Some(svg);
        }
    }
    Ok(())
}

fn rfid_epc(template: &str, values: &HashMap<String, String>) -> Result<String, String> {
    let e = crate::render::fill(template, values).replace(' ', "").to_ascii_uppercase();
    if e.is_empty() || e.len() % 4 != 0 || !e.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("RFID EPC '{e}' must be hex digits in groups of 4 (e.g. 24 digits for 96 bits)"));
    }
    Ok(e)
}

/// Print a run directly and put it in the history, from where it can be
/// printed again. `reprint_of` names the stored run this repeats.
pub fn print_and_log(history: &Path, req: &DirectRequest, file: &str, reprint_of: &str) -> Result<PrintRecord, String> {
    let mut req = req.clone();
    if req.run.at.is_none() {
        req.run.at = Some(time_now());
    }
    let mut rec = print_direct(&req)?;
    rec.file = file.into();
    finish(history, rec, &req.run, reprint_of)
}

/// Put a run printed through the system print dialog in the history.
pub fn log_dialog_print(history: &Path, run: &RunRequest, file: &str, reprint_of: &str) -> Result<PrintRecord, String> {
    let total = run_total(run);
    let (first, last) = run.only.unwrap_or((1, total));
    let ends = |n| render_run(&RunRequest { only: Some((n, n)), ..run.clone() }).map(|mut v| v.remove(0).values);
    let rec = PrintRecord {
        time: time_now(),
        label: run.label.name.clone(),
        file: file.into(),
        printer: "System print dialog".into(),
        count: last + 1 - first,
        first: ends(first)?,
        last: ends(last)?,
        ..Default::default()
    };
    finish(history, rec, run, reprint_of)
}

fn finish(history: &Path, mut rec: PrintRecord, run: &RunRequest, reprint_of: &str) -> Result<PrintRecord, String> {
    rec.by = run.by.clone();
    rec.version = run.version.clone();
    if reprint_of.is_empty() {
        // The labels are out; a run too big to keep must not look like a failed print.
        rec.job = save_job(history, run).unwrap_or_default();
    } else {
        rec.job = reprint_of.into();
        rec.reprint = true;
    }
    log_print(history, &rec)?;
    Ok(rec)
}

/// Stored runs to keep, and the largest one worth keeping.
const KEEP_JOBS: usize = 300;
const MAX_JOB_BYTES: usize = 30 * 1024 * 1024;

fn save_job(history: &Path, run: &RunRequest) -> Result<String, String> {
    let dir = history.join("jobs");
    std::fs::create_dir_all(&dir).map_err(|e| format!("History folder: {e}"))?;
    let json = serde_json::to_vec(run).map_err(|e| e.to_string())?;
    if json.len() > MAX_JOB_BYTES {
        return Err("Run too large to keep for reprinting".into());
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    // Several computers may share the folder: never write over another job.
    for n in 0..100 {
        let id = format!("{stamp}-{n:02}");
        match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{id}.json"))) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, &json).map_err(|e| format!("History: {e}"))?;
                let mut old: Vec<_> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
                old.sort();
                for p in old.iter().take(old.len().saturating_sub(KEEP_JOBS)) {
                    let _ = std::fs::remove_file(p);
                }
                return Ok(id);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("History: {e}")),
        }
    }
    Err("History folder is busy".into())
}

/// A stored run, exactly as it was printed.
pub fn load_job(history: &Path, id: &str) -> Result<RunRequest, String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Err("This print was not stored".into());
    }
    let text = std::fs::read_to_string(history.join("jobs").join(format!("{id}.json"))).map_err(|_| format!("This run is no longer stored (the last {KEEP_JOBS} are kept)"))?;
    serde_json::from_str(&text).map_err(|e| format!("Stored run {id} is damaged: {e}"))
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
    RunRequest { label, quantity: 1, ..Default::default() }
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
pub fn pdf(req: &RunRequest) -> Result<Vec<u8>, String> {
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
        let req = RunRequest { label: l.clone(), quantity: 1, records: vec![rec("A", 2), rec("", 0), rec("B", 1)], ..Default::default() };
        assert_eq!(run_total(&req), 3);
        let out = render_run(&req).unwrap();
        // Part of a run keeps the numbers and records of the whole run.
        let part = render_run(&RunRequest { only: Some((2, 3)), ..req.clone() }).unwrap();
        assert_eq!(part.iter().map(|r| r.values["sn"].as_str()).collect::<Vec<_>>(), ["A-002", "B-003"]);
        assert!(render_run(&RunRequest { only: Some((3, 4)), ..req.clone() }).is_err());
        let sn: Vec<_> = out.iter().map(|r| r.values["sn"].clone()).collect();
        assert_eq!(sn, vec!["A-001", "A-002", "B-003"]);
        assert_eq!(out[0].values["mat"], "303");
        // A variable named like a column keeps its own value.
        let mut l2 = l.clone();
        l2.variables.push(Variable { name: "mat".into(), source: VarSource::Fixed { value: "316".into() } });
        let req = RunRequest { label: l2, quantity: 1, records: vec![rec("A", 1)], ..Default::default() };
        assert_eq!(render_run(&req).unwrap()[0].values["mat"], "316");
        let none = RunRequest { label: l, quantity: 1, records: vec![rec("", 1)], ..Default::default() };
        assert_eq!(render_run(&none).unwrap()[0].values["pn"], "none");
    }
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn labels_on_sheets() {
        let mut l = Label { width_mm: 63.5, height_mm: 38.1, ..Default::default() };
        l.sheet = Some(crate::Sheet { name: "3 x 7".into(), page_width_mm: 210.0, page_height_mm: 297.0, columns: 3, rows: 7, left_mm: 7.2, top_mm: 15.1, pitch_x_mm: 66.0, pitch_y_mm: 38.1, down_first: false });
        let req = RunRequest { label: l.clone(), quantity: 25, skip: 20, ..Default::default() };
        let pages = render_pages(&req).unwrap();
        // 20 skipped + 25 labels = 45 positions = 3 pages of 21.
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].matches("<svg").count(), 2, "one label on the part-used sheet");
        assert_eq!(pages[1].matches("<svg").count(), 22);
        assert!(pages[0].contains(r#"<svg x="139.2" y="243.7" "#), "{}", &pages[0][..400]);
        let pdf = pdf(&req).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let png = crate::raster::png(&pages[1], 50.0).unwrap();
        assert!(png.len() > 100);
    }
}

#[cfg(test)]
mod direct_tests {
    use super::*;
    use crate::printer::Printer;

    /// A printer that keeps what it is sent, one job per connection.
    fn fake_printer(jobs: usize) -> (u16, std::thread::JoinHandle<Vec<Vec<u8>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            (0..jobs)
                .map(|_| {
                    let (mut s, _) = l.accept().unwrap();
                    let mut v = Vec::new();
                    std::io::Read::read_to_end(&mut s, &mut v).unwrap();
                    v
                })
                .collect()
        });
        (port, h)
    }

    fn part_tag() -> Label {
        Label::from_json(include_str!("../../../examples/part-tag.lfl")).unwrap()
    }

    #[test]
    fn direct_print_history_and_reprint() {
        let (port, h) = fake_printer(2);
        let mut label = part_tag();
        label.rfid_epc = "3034 257B F719 4E40 0000 1A85".into();
        let run = RunRequest { label, quantity: 2, ..Default::default() };
        let printer = Printer { name: "Test ZPL".into(), host: "127.0.0.1".into(), port, dpi: 203, ..Default::default() };
        let dir = std::env::temp_dir().join(format!("lfhist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let req = DirectRequest { run, printer };
        let rec = print_and_log(&dir, &req, "tag.lfl", "").unwrap();
        assert_eq!((rec.count, rec.file.as_str(), rec.reprint), (2, "tag.lfl", false));
        assert_eq!(rec.first["sn"], "LF-".to_string() + &chrono::Local::now().format("%y%m").to_string() + "-0001");

        // Reprint only the second label: same number and same time.
        let mut run = load_job(&dir, &rec.job).unwrap();
        assert!(run.at.is_some());
        run.only = Some((2, 2));
        let again = print_and_log(&dir, &DirectRequest { run, ..req.clone() }, "tag.lfl", &rec.job).unwrap();
        assert_eq!((again.count, again.reprint, &again.job), (1, true, &rec.job));
        assert_eq!(again.first, rec.last);
        let sent: Vec<String> = h.join().unwrap().into_iter().map(|b| String::from_utf8(b).unwrap()).collect();
        assert_eq!(sent[0].matches("^XA").count(), 2);
        assert!(sent[0].contains("^PW799\n^LL400\n"), "{}", &sent[0][..80]);
        assert!(sent[0].contains("^RFW,H^FD3034257BF7194E4000001A85^FS"));
        assert!(sent[0].ends_with(&sent[1]), "the reprint is byte for byte the second label");

        let hist = read_history(&dir, 10);
        assert_eq!(hist, vec![again, rec]);
        let rec = log_dialog_print(&dir, &RunRequest { label: part_tag(), quantity: 3, ..Default::default() }, "", "").unwrap();
        assert!(rec.last["sn"].ends_with("-0003") && load_job(&dir, &rec.job).unwrap().quantity == 3);
        for bad in ["", "../x", "20260101-000000-000-00"] {
            assert!(load_job(&dir, bad).is_err());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn long_runs_sheets_and_turns() {
        // 201 different labels are two batches; the cutter runs once, at the end.
        let (port, h) = fake_printer(2);
        let mut label = part_tag();
        label.objects.retain(|o| o.id == "sn" || matches!(o.kind, crate::Kind::Text(_)));
        let printer = Printer { host: "127.0.0.1".into(), port, dpi: 203, mode: "cut_end".into(), ..Default::default() };
        let run = RunRequest { label: label.clone(), quantity: BATCH as u32 + 1, ..Default::default() };
        assert_eq!(print_direct(&DirectRequest { run, printer: printer.clone() }).unwrap().count, 201);
        let sent: Vec<String> = h.join().unwrap().into_iter().map(|b| String::from_utf8(b).unwrap()).collect();
        assert_eq!((sent[0].matches("^XA").count(), sent[1].matches("^XA").count()), (200, 1));
        assert_eq!((sent[0].matches("^MMC").count(), sent[1].matches("^MMC").count()), (0, 1));

        // Two across on a roll, turned: 100 x 50 labels, page 204 x 50.
        let (port, h) = fake_printer(1);
        label.sheet = Some(crate::Sheet { page_width_mm: 204.0, page_height_mm: 50.0, columns: 2, rows: 1, pitch_x_mm: 102.0, pitch_y_mm: 50.0, ..Default::default() });
        let run = RunRequest { label, quantity: 4, ..Default::default() };
        print_direct(&DirectRequest { run, printer: Printer { port, quarter_turn: true, ..printer } }).unwrap();
        let sent = String::from_utf8(h.join().unwrap().remove(0)).unwrap();
        assert_eq!(sent.matches("^XA").count(), 2);
        assert!(sent.contains("^PW400\n^LL1630\n"), "{}", &sent[..60]);
    }

    #[test]
    fn turning_moves_the_top_to_the_right() {
        let svg = format!(r#"{}<rect width="10" height="2"/></svg>"#, svg_open(10.0, 6.0));
        let m = crate::raster::mono(&quarter_turn(&svg, 10.0, 6.0), 254.0, 128).unwrap();
        assert_eq!((m.width, m.height), (60, 100));
        assert!(m.get(50, 5) && m.get(50, 95) && !m.get(30, 50));
    }

    #[test]
    fn sms_r1_checks() {
        let mut label = part_tag();
        label.model = "sms-r1".into();
        let req = |label: &Label| serde_json::from_value::<RenderRequest>(serde_json::json!({ "label": label, "outline": true })).unwrap();
        let c = render(req(&label)).sms_r1.unwrap();
        assert_eq!((c.errors.len(), c.ribbons.len(), c.cut), (0, 2, false), "{c:?}");
        (label.width_mm, label.height_mm) = (120.0, 110.0);
        let r = render(req(&label));
        assert!(r.errors.is_empty() && r.warnings.iter().any(|w| w.contains("103 mm")), "{:?}", r.warnings);
        let printer = Printer { language: "driver".into(), model: "sms-r1".into(), connection: "queue".into(), dpi: 300, ..Default::default() };
        let run = RunRequest { label, quantity: 1, ..Default::default() };
        assert!(print_direct(&DirectRequest { run, printer }).unwrap_err().contains("103 mm"));
    }
}
