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
    /// The part of the label to draw: empty = the front, `back`, `header`
    /// or `tail`.
    #[serde(default)]
    pub part: String,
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
    /// In a run: the part of the label this is (empty = a label's front).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// In a run: the last piece of a batch.
    #[serde(skip)]
    pub ends_batch: bool,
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
    part: &'a str,
    /// Where the label is in its batch (see [`batch_values`]); `None` = a
    /// single label, which then counts as a batch of one.
    batch: Option<&'a HashMap<String, String>>,
}

/// Values every label gets from its place in the run: `batch_no`,
/// `batch_of` (number of batches), `batch_labels` (labels in this batch) and
/// `batch_pos` (this label's place in the batch).
fn batch_values(no: u64, of: u64, labels: u64, pos: u64) -> HashMap<String, String> {
    [("batch_no", no), ("batch_of", of), ("batch_labels", labels), ("batch_pos", pos)].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// For header and end labels: the values of the first and last label of
/// the batch, as `first.name` and `last.name`.
fn add_ends(to: &mut HashMap<String, String>, first: &HashMap<String, String>, last: &HashMap<String, String>) {
    for (pre, from) in [("first", first), ("last", last)] {
        for (k, v) in from {
            if !k.contains('.') {
                to.entry(format!("{pre}.{k}")).or_insert_with(|| v.clone());
            }
        }
    }
}

fn values_of(label: &Label, one: &One) -> Result<HashMap<String, String>, String> {
    let run = Run { index: one.index, inputs: Some(one.inputs), counters: Some(one.counters), check_rules: !one.outline, record: Some(one.record) };
    resolve(label, &run, one.now)
}

fn render_one(label: &Label, one: &One) -> RenderResponse {
    let mut errors = Vec::new();
    let mut values = values_of(label, one).unwrap_or_else(|e| {
        errors.push(e);
        one.inputs.clone()
    });
    let single = batch_values(1, 1, 1, 1);
    // The label's own variables win over these names.
    for (k, v) in one.batch.unwrap_or(&single) {
        values.entry(k.clone()).or_insert_with(|| v.clone());
    }
    if one.batch.is_none() && matches!(one.part, "header" | "tail") {
        let own = values.clone();
        add_ends(&mut values, &own, &own);
    }
    let r = render::render_full(label, &values, &render::RenderOptions { outline: one.outline, cut_lines: one.cut_lines, now: Some(one.now), part: one.part.into() });
    errors.extend(r.errors);
    RenderResponse { svg: r.svg, values, errors, warnings: r.warnings, boxes: r.boxes, sms_r1: None, part: one.part.into(), ends_batch: false }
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
        part: &req.part,
        batch: None,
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

/// Reads the scale with this name (`*` = the first one).
pub type Weigh = std::sync::Arc<dyn Fn(&str) -> Result<crate::scale::Reading, String> + Send + Sync>;

/// Read the scale for every value of the run that comes from a scale and
/// has no weight yet. A weight that was given (typed, weighed before, in the
/// request of another program, in every record) is kept: nothing is weighed
/// twice. One run has one weight.
pub fn fill_weights(run: &mut RunRequest, weigh: &Weigh) -> Result<(), String> {
    let has = |v: Option<&String>| v.is_some_and(|w| !w.trim().is_empty());
    for v in &run.label.variables {
        let VarSource::Prompt { rules, .. } = &v.source else { continue };
        if rules.scale.is_empty() || has(run.inputs.get(&v.name)) || (!run.records.is_empty() && run.records.iter().all(|r| has(r.values.get(&v.name)))) {
            continue;
        }
        let text = weigh(&rules.scale).and_then(|r| r.text(&rules.scale_unit, rules.scale_decimals.map_or(-1, |d| d as i32))).map_err(|e| format!("{}: {e}", v.name))?;
        run.inputs.insert(v.name.clone(), text);
    }
    Ok(())
}

/// Number of labels in the run (before `only`).
pub fn run_total(req: &RunRequest) -> u64 {
    if req.records.is_empty() {
        req.quantity as u64
    } else {
        req.records.iter().map(|r| r.copies as u64).sum()
    }
}

/// First label (counted from 0) of each batch of a run; see [`crate::Batch`].
fn batch_starts(req: &RunRequest, records: &[RunRecord], now: NaiveDateTime) -> Result<Vec<u64>, String> {
    let b = &req.label.batch;
    let total = run_total(req);
    match b.split.as_str() {
        "count" => Ok((0..total).step_by(b.count.max(1) as usize).collect()),
        "change" if !b.field.trim().is_empty() => {
            let name = b.field.trim();
            let (mut starts, mut last, mut i) = (Vec::new(), None, 0u64);
            for rec in records {
                for _ in 0..rec.copies {
                    let run = Run { index: req.index + i as i64, inputs: Some(&req.inputs), counters: Some(&req.counters), check_rules: true, record: Some(&rec.values) };
                    let v = resolve(&req.label, &run, now)
                        .map_err(|e| format!("Label {}: {e}", i + 1))?
                        .remove(name)
                        .ok_or_else(|| format!("Batches start when '{name}' changes, but the label has no value with that name"))?;
                    if last.as_ref() != Some(&v) {
                        starts.push(i);
                        last = Some(v);
                    }
                    i += 1;
                }
            }
            Ok(starts)
        }
        _ => Ok(vec![0]),
    }
}

/// Label `n` of a run (counted from 1) as it prints, with its place in its
/// batch. Mistakes on a header or end label that prints with it are found too.
pub fn run_label(req: &RunRequest, n: u64) -> Result<RenderResponse, String> {
    render_run(&RunRequest { only: Some((n, n)), ..req.clone() })?.into_iter().find(|r| r.part.is_empty()).ok_or_else(|| "No such label".to_string())
}

/// What a run prints besides its labels, for the print window.
#[derive(Serialize, Debug, PartialEq)]
pub struct Plan {
    pub labels: u64,
    /// Batches that the printed labels are in.
    pub batches: u64,
    pub headers: u64,
    pub tails: u64,
}

pub fn run_plan(req: &RunRequest) -> Result<Plan, String> {
    let total = run_total(req);
    let (first, last) = req.only.unwrap_or((1, total));
    if total == 0 || total > MAX_RUN || first < 1 || last < first || last > total {
        return Err(format!("Labels {first} to {last} are not in this run of {total}"));
    }
    let single = [RunRecord { values: HashMap::new(), copies: req.quantity }];
    let starts = batch_starts(req, if req.records.is_empty() { &single } else { &req.records }, parse_time(&req.at)?)?;
    let printed = first - 1..last;
    let b = &req.label.batch;
    let ends = starts.iter().skip(1).map(|s| s - 1).chain([total - 1]);
    Ok(Plan {
        labels: last + 1 - first,
        batches: (starts.partition_point(|&s| s < last) - (starts.partition_point(|&s| s < first) - 1)) as u64,
        headers: if b.header { starts.iter().filter(|s| printed.contains(s)).count() as u64 } else { 0 },
        tails: if b.tail { ends.filter(|e| printed.contains(e)).count() as u64 } else { 0 },
    })
}

/// The pieces of a run in the order they print: for each batch its header
/// label, then every label (and its back), then its end label. `only`
/// counts labels; a header or end label prints when the first or last label
/// of its batch does.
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
    let label = &req.label;
    let starts = batch_starts(req, records, now)?;
    // The record each label of the run prints from.
    let owner: Vec<u32> = records.iter().enumerate().flat_map(|(n, r)| std::iter::repeat_n(n as u32, r.copies as usize)).collect();
    fn one<'a>(req: &'a RunRequest, record: &'a HashMap<String, String>, now: NaiveDateTime, i: u64, part: &'a str, batch: Option<&'a HashMap<String, String>>) -> One<'a> {
        One { inputs: &req.inputs, counters: &req.counters, record, index: req.index + i as i64, now, outline: false, cut_lines: req.cut_lines, part, batch }
    }
    let record = |i: u64| &records[owner[i as usize] as usize].values;
    let which = |i: u64| if req.records.is_empty() { String::new() } else { format!(" (record {})", owner[i as usize] + 1) };
    let mut out = Vec::with_capacity((last - first + 1) as usize);
    let mut bi = starts.partition_point(|&s| s < first) - 1;
    for i in first - 1..last {
        if bi + 1 < starts.len() && starts[bi + 1] == i {
            bi += 1;
        }
        let (start, end) = (starts[bi], starts.get(bi + 1).copied().unwrap_or(total));
        let place = |at: u64| batch_values(bi as u64 + 1, starts.len() as u64, end - start, at - start + 1);
        // A header or end label shows the batch: the values of its first or
        // last label, and of both ends as `first.name` and `last.name`.
        let edge = |part: &'static str, at: u64, what: &str| -> Result<RenderResponse, String> {
            let fail = |e: String| format!("{what} label of batch {}: {e}", bi + 1);
            let mut place = place(at);
            let [a, z] = [start, end - 1].map(|n| values_of(label, &one(req, record(n), now, n, part, None)));
            add_ends(&mut place, &a.map_err(fail)?, &z.map_err(fail)?);
            let r = render_one(label, &one(req, record(at), now, at, part, Some(&place)));
            if r.errors.is_empty() { Ok(r) } else { Err(fail(r.errors.join("; "))) }
        };
        if label.batch.header && i == start {
            out.push(edge("header", start, "Header")?);
        }
        for part in ["", "back"] {
            if part.is_empty() || label.two_sided {
                let r = render_one(label, &one(req, record(i), now, i, part, Some(&place(i))));
                if !r.errors.is_empty() {
                    return Err(format!("Label {}{}{}: {}", i + 1, which(i), if part.is_empty() { "" } else { ", back" }, r.errors.join("; ")));
                }
                out.push(r);
            }
        }
        if i == end - 1 {
            if label.batch.tail {
                out.push(edge("tail", end - 1, "End")?);
            }
            out.last_mut().unwrap().ends_batch = true;
        }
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
    Ok(sides(req, &render_run(req)?, true).into_iter().map(|p| p.svg).collect())
}

/// One side of a page as it goes to the printer.
struct Side {
    svg: String,
    /// The piece of the run printed here, when the page is one label.
    piece: Option<usize>,
    ends_batch: bool,
}

/// Lay the pieces of a run out on page sides. For a printer that turns the
/// page (`turns`), two-sided labels give a front and a back side for every
/// page, also where the back stays empty, so that fronts stay on fronts. A
/// printer that prints one side at a time gets the back as the next label,
/// and nothing for a header or end label, which has no back.
fn sides(req: &RunRequest, rendered: &[RenderResponse], turns: bool) -> Vec<Side> {
    let label = &req.label;
    // Each piece with its back, if it has one.
    let mut faces: Vec<(usize, Option<usize>)> = Vec::new();
    for (n, r) in rendered.iter().enumerate() {
        match faces.last_mut() {
            Some(f) if r.part == "back" => f.1 = Some(n),
            _ => faces.push((n, None)),
        }
    }
    let sheet = label.sheet.as_ref().filter(|sh| sh.page_width_mm > 0.0 && sh.page_height_mm > 0.0);
    let side = |svg: String, piece, ends_batch| Side { svg, piece, ends_batch };
    match sheet {
        Some(sh) => {
            let fronts: Vec<Option<&str>> = faces.iter().map(|f| Some(rendered[f.0].svg.as_str())).collect();
            let front = sheet_pages(label, sh, &fronts, req.skip, None);
            if !label.two_sided {
                return front.into_iter().map(|p| side(p, None, false)).collect();
            }
            let backs: Vec<Option<&str>> = faces.iter().map(|f| f.1.map(|b| rendered[b].svg.as_str())).collect();
            let back = sheet_pages(label, sh, &backs, req.skip, Some(&label.flip));
            front.into_iter().zip(back).flat_map(|(f, b)| [side(f, None, false), side(b, None, false)]).collect()
        }
        None => {
            let mut out = Vec::new();
            for (f, b) in faces {
                let ends = rendered[b.unwrap_or(f)].ends_batch;
                out.push(side(rendered[f].svg.clone(), Some(f), false));
                match b {
                    Some(b) => out.push(side(rendered[b].svg.clone(), None, false)),
                    None if label.two_sided && turns => out.push(side(format!("{}</svg>", svg_open(label.width_mm, label.height_mm)), None, false)),
                    None => {}
                }
                out.last_mut().unwrap().ends_batch = ends;
            }
            out
        }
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

/// Place label SVGs on sheet pages; `None` leaves a position empty. For the
/// back of the sheet give how it is turned over ([`Label::flip`]): each
/// label then sits behind its own front.
pub fn sheet_pages(label: &Label, sh: &crate::Sheet, labels: &[Option<&str>], skip: u32, back: Option<&str>) -> Vec<String> {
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
        let (mut x, mut y) = sh.position(slot);
        match back {
            Some("up") => y = sh.page_height_mm - y - label.height_mm,
            Some(_) => x = sh.page_width_mm - x - label.width_mm,
            None => {}
        }
        if let Some(svg) = svg {
            page.push_str(&nest(svg, x, y, label.width_mm, label.height_mm));
        }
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
    /// Not printed yet: why the job waits for its printer (see
    /// [`crate::queue`]). Such a record is not in the history.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub waiting: String,
    /// What was unusual: printed by the backup printer, or after a wait.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// "3 labels printed", or "3 labels waiting for the printer" for a job in
/// the queue.
pub fn outcome(count: u64, waiting: bool) -> String {
    format!("{count} label{} {}", if count == 1 { "" } else { "s" }, if waiting { "waiting for the printer" } else { "printed" })
}

/// Why a run did not print.
#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    pub message: String,
    /// The printer could not take the job (off, not reachable, not ready).
    /// Otherwise the label or its data is wrong, and no printer can print it.
    pub printer: bool,
    /// Part of the run had already been sent.
    pub sent: bool,
}

impl From<String> for Failed {
    fn from(message: String) -> Failed {
        Failed { message, printer: false, sent: false }
    }
}

impl From<&str> for Failed {
    fn from(message: &str) -> Failed {
        message.to_string().into()
    }
}

fn printer_failed(sent: bool) -> impl Fn(String) -> Failed {
    move |message| Failed { message, printer: true, sent }
}

/// Bitmaps made and sent at a time, to keep long runs out of memory.
const BATCH: usize = 200;

/// Render the run at the printer's resolution, build the job and send it.
pub fn print_direct(req: &DirectRequest) -> Result<PrintRecord, String> {
    try_direct(req).map_err(|f| f.message)
}

/// The same, and say whether the printer or the label was the problem.
pub fn try_direct(req: &DirectRequest) -> Result<PrintRecord, Failed> {
    let p = &req.printer;
    if p.connection == "remote" {
        // The other LabelForge answers with what is wrong with the label; only silence is the printer's fault.
        return crate::remote::print(req).map_err(|m| Failed { printer: m.starts_with("Cannot reach "), sent: false, message: m });
    }
    let mut run = req.run.clone();
    // Barcode bars must be whole dots of this printer.
    run.label.dpi = p.dpi;
    let driver = p.language == "driver";
    run.cut_lines = driver && p.model == "sms-r1";
    let label = &run.label;
    let rendered = render_run(&run)?;
    let (mut w, mut h) = page_size(label);
    // The edge the page turns about: its sides for a book, top and bottom for a notepad.
    let (turns_on, other) = if label.flip == "up" { (w, h) } else { (h, w) };
    let duplex = if !label.two_sided { crate::driver::Duplex::Off } else if turns_on >= other { crate::driver::Duplex::LongEdge } else { crate::driver::Duplex::ShortEdge };
    let mut sides = sides(&run, &rendered, driver);
    if p.quarter_turn {
        for s in &mut sides {
            s.svg = quarter_turn(&s.svg, w, h);
        }
        (w, h) = (h, w);
    }
    if driver {
        let svgs: Vec<String> = sides.into_iter().map(|s| s.svg).collect();
        if p.model == "sms-r1" {
            check_sms_r1(&svgs)?;
        }
        let title = if label.name.trim().is_empty() { "LabelForge" } else { label.name.trim() };
        crate::driver::print(p, &crate::driver::Job { title, pages: &svgs, width_mm: w, height_mm: h, to_file: "", duplex }).map_err(printer_failed(false))?;
    } else {
        if !label.rfid_epc.trim().is_empty() && label.sheet.is_some() {
            return Err("RFID labels cannot be printed several to a page".into());
        }
        if p.check_first && p.connection == "tcp" {
            // A printer that gives no status is not held back: only a clear "not ready" is.
            match crate::status::query(p) {
                Ok(s) if !s.ok => return Err(printer_failed(false)(format!("{} is not ready: {}", if p.name.is_empty() { "The printer" } else { &p.name }, s.text))),
                Err(e) if e.starts_with("Cannot reach ") || e.starts_with("Printer ") => return Err(printer_failed(false)(e)),
                _ => {}
            }
        }
        // A printer set to cut at the end cuts after each batch.
        let by_batch = label.batch.active() && p.mode == "cut_end";
        let tear = crate::printer::Printer { mode: "tear".into(), ..p.clone() };
        let mut at = 0;
        while at < sides.len() {
            let mut end = (at + BATCH).min(sides.len());
            if by_batch {
                if let Some(k) = sides[at..end].iter().position(|s| s.ends_batch) {
                    end = at + k + 1;
                }
            }
            let cut = if by_batch { sides[end - 1].ends_batch } else { end == sides.len() };
            let mut labels: Vec<crate::printer::JobLabel> = Vec::with_capacity(end - at);
            for i in at..end {
                let s = &sides[i];
                let bitmap = match labels.last() {
                    Some(l) if sides[i - 1].svg == s.svg => l.bitmap.clone(),
                    _ => crate::raster::mono(&s.svg, p.dpi as f64, p.threshold)?,
                };
                // Only the labels themselves are written, not header or end labels.
                let rfid_epc = match s.piece.map(|n| &rendered[n]) {
                    Some(r) if r.part.is_empty() && !label.rfid_epc.trim().is_empty() => Some(rfid_epc(&label.rfid_epc, &r.values)?),
                    _ => None,
                };
                labels.push(crate::printer::JobLabel { bitmap, rfid_epc });
            }
            let p = if p.mode == "cut_end" && !cut { &tear } else { p };
            crate::printer::send(p, &crate::printer::job(&labels, p, w, h)?).map_err(printer_failed(at > 0))?;
            at = end;
        }
    }
    let mut mains = rendered.iter().filter(|r| r.part.is_empty());
    let first = mains.next();
    Ok(PrintRecord {
        time: time_now(),
        label: label.name.clone(),
        printer: p.name.clone(),
        count: 1 + mains.clone().count() as u64,
        first: first.map(|r| r.values.clone()).unwrap_or_default(),
        last: mains.last().or(first).map(|r| r.values.clone()).unwrap_or_default(),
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
    let ends = |n| render_run(&RunRequest { only: Some((n, n)), ..run.clone() }).map(|v| v.into_iter().find(|r| r.part.is_empty()).map(|r| r.values).unwrap_or_default());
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

pub(crate) fn finish(history: &Path, mut rec: PrintRecord, run: &RunRequest, reprint_of: &str) -> Result<PrintRecord, String> {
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
mod batch_tests {
    use super::*;
    use crate::{Kind, Object, Text, VarSource, Variable};

    /// A label with a front, a back, a header and an end label.
    fn boxes() -> Label {
        let text = |id: &str, part: &str, t: &str| Object { id: id.into(), part: part.into(), x_mm: 2.0, y_mm: 2.0, w_mm: 90.0, h_mm: 8.0, kind: Kind::Text(Text { text: t.into(), ..Default::default() }), ..Default::default() };
        let mut l = Label::default();
        l.objects = vec![
            text("f", "", "{pn} {sn} is {batch_pos} of {batch_labels}"),
            text("b", "back", "BACK {sn}"),
            text("h", "header", "HEAD {batch_no}/{batch_of} {pn}: {first.sn} to {last.sn}"),
            text("t", "tail", "END {batch_labels} labels"),
        ];
        l.variables = vec![
            Variable { name: "pn".into(), source: VarSource::Field { column: "part".into(), default: "none".into() } },
            Variable { name: "sn".into(), source: VarSource::Serial { pattern: "{SEQ:000}".into(), start: 1, step: 1 } },
        ];
        l
    }

    fn run(label: Label) -> RunRequest {
        let rec = |p: &str, n| RunRecord { values: [("part".to_string(), p.to_string())].into(), copies: n };
        RunRequest { label, quantity: 1, records: vec![rec("A", 3), rec("B", 2)], ..Default::default() }
    }

    fn parts(v: &[RenderResponse]) -> Vec<&str> {
        v.iter().map(|r| r.part.as_str()).collect()
    }

    #[test]
    fn a_plain_label_prints_only_its_front() {
        let out = render_run(&run(boxes())).unwrap();
        assert_eq!(parts(&out), ["", "", "", "", ""]);
        assert!(out[0].svg.contains("A 001 is 1 of 5") && !out[0].svg.contains("BACK") && !out[0].svg.contains("HEAD"), "{}", out[0].svg);
        assert!(out[4].ends_batch && !out[3].ends_batch);
    }

    #[test]
    fn batches_by_value_with_header_and_end_labels() {
        let mut l = boxes();
        l.batch = crate::Batch { header: true, tail: true, split: "change".into(), field: "pn".into(), ..Default::default() };
        let req = run(l.clone());
        let out = render_run(&req).unwrap();
        assert_eq!(parts(&out), ["header", "", "", "", "tail", "header", "", "", "tail"]);
        assert!(out[0].svg.contains("HEAD 1/2 A: 001 to 003"), "{}", out[0].svg);
        assert!(out[3].svg.contains("A 003 is 3 of 3"));
        assert!(out[4].svg.contains("END 3 labels") && out[4].ends_batch && !out[3].ends_batch);
        assert!(out[5].svg.contains("HEAD 2/2 B: 004 to 005"), "{}", out[5].svg);
        assert!(out[8].svg.contains("END 2 labels") && out[8].ends_batch);
        // Header and end labels use no serial numbers.
        assert_eq!(out[6].values["sn"], "004");
        assert!(run_label(&req, 5).unwrap().svg.contains("B 005 is 2 of 2"));
        assert_eq!(run_plan(&req).unwrap(), Plan { labels: 5, batches: 2, headers: 2, tails: 2 });
        assert_eq!(run_plan(&RunRequest { only: Some((2, 4)), ..req.clone() }).unwrap(), Plan { labels: 3, batches: 2, headers: 1, tails: 1 });
        assert_eq!(run_plan(&RunRequest { only: Some((2, 2)), ..req.clone() }).unwrap(), Plan { labels: 1, batches: 1, headers: 0, tails: 0 });
        // Part of the run: a header or end label comes with its batch's first or last label.
        let some = render_run(&RunRequest { only: Some((2, 4)), ..req.clone() }).unwrap();
        assert_eq!(parts(&some), ["", "", "tail", "header", ""]);
        assert!(some[3].svg.contains("HEAD 2/2 B: 004 to 005") && some[4].svg.contains("B 004 is 1 of 2"));
        // The history counts labels, not header and end labels.
        let dir = std::env::temp_dir().join(format!("lfbatch-{}", std::process::id()));
        let rec = log_dialog_print(&dir, &req, "", "").unwrap();
        assert_eq!((rec.count, rec.first["sn"].as_str(), rec.last["sn"].as_str()), (5, "001", "005"));
        let _ = std::fs::remove_dir_all(&dir);

        l.batch.field = "nothing".into();
        assert!(render_run(&run(l.clone())).err().unwrap().contains("no value with that name"));
        // A mistake on a header label names it.
        l.batch.field = "pn".into();
        l.objects[2].kind = Kind::Barcode(crate::Barcode { symbology: "ean13".into(), data: "{pn}".into(), ..Default::default() });
        assert!(render_run(&run(l)).err().unwrap().starts_with("Header label of batch 1: "));
    }

    #[test]
    fn batches_by_count() {
        let mut l = boxes();
        l.batch = crate::Batch { header: true, split: "count".into(), count: 2, ..Default::default() };
        let out = render_run(&run(l)).unwrap();
        assert_eq!(parts(&out), ["header", "", "", "header", "", "", "header", ""]);
        assert!(out[6].svg.contains("HEAD 3/3 B: 005 to 005"), "{}", out[6].svg);
        assert!(out[7].svg.contains("B 005 is 1 of 1"));
        assert_eq!(out.iter().filter(|r| r.ends_batch).count(), 3);
    }

    #[test]
    fn both_sides() {
        let mut l = boxes();
        l.two_sided = true;
        l.batch.header = true;
        let req = RunRequest { label: l.clone(), quantity: 2, ..Default::default() };
        let out = render_run(&req).unwrap();
        assert_eq!(parts(&out), ["header", "", "back", "", "back"]);
        assert!(out[2].svg.contains("BACK 001") && !out[2].svg.contains("none"));
        // On a roll every piece gets a back, so fronts stay on fronts.
        let pages = render_pages(&req).unwrap();
        assert_eq!(pages.len(), 6);
        assert!(pages[0].contains("HEAD") && !pages[1].contains("<text") && pages[3].contains("BACK 001") && pages[5].contains("BACK 002"));

        // On a sheet each back sits behind its own front.
        l.batch.header = false;
        l.sheet = Some(crate::Sheet { page_width_mm: 210.0, page_height_mm: 120.0, columns: 2, rows: 2, left_mm: 4.0, top_mm: 6.0, pitch_x_mm: 102.0, pitch_y_mm: 55.0, ..Default::default() });
        let at = |page: &str, text: &str| {
            let end = page.find(text).unwrap();
            let start = page[..end].rfind("<svg x=").unwrap();
            page[start..].split('>').next().unwrap().to_string()
        };
        let req = RunRequest { label: l.clone(), quantity: 3, ..Default::default() };
        let pages = render_pages(&req).unwrap();
        assert_eq!(pages.len(), 2);
        assert!(at(&pages[0], "none 001").starts_with(r#"<svg x="4" y="6" "#), "{}", at(&pages[0], "none 001"));
        assert!(at(&pages[1], "BACK 001").starts_with(r#"<svg x="106" y="6" "#), "{}", at(&pages[1], "BACK 001"));
        assert!(at(&pages[1], "BACK 002").starts_with(r#"<svg x="4" y="6" "#));
        assert!(at(&pages[1], "BACK 003").starts_with(r#"<svg x="106" y="61" "#));
        // Turned over like a notepad, top and bottom change places instead.
        l.flip = "up".into();
        let pages = render_pages(&RunRequest { label: l, ..req }).unwrap();
        assert!(at(&pages[1], "BACK 001").starts_with(r#"<svg x="4" y="64" "#), "{}", at(&pages[1], "BACK 001"));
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
    fn the_cutter_runs_after_each_batch() {
        let (port, h) = fake_printer(2);
        let mut label = part_tag();
        label.rfid_epc = "3034 257B F719 4E40 0000 1A85".into();
        label.batch = crate::Batch { header: true, split: "count".into(), count: 2, ..Default::default() };
        label.objects.push(crate::Object { id: "head".into(), part: "header".into(), kind: crate::Kind::Text(crate::Text { text: "Box {batch_no} of {batch_of}".into(), ..Default::default() }), ..Default::default() });
        let printer = Printer { host: "127.0.0.1".into(), port, dpi: 203, mode: "cut_end".into(), ..Default::default() };
        let rec = print_direct(&DirectRequest { run: RunRequest { label, quantity: 4, ..Default::default() }, printer }).unwrap();
        assert_eq!(rec.count, 4);
        assert!(rec.first["sn"].ends_with("-0001") && rec.last["sn"].ends_with("-0004"), "{:?}", rec.last);
        let sent: Vec<String> = h.join().unwrap().into_iter().map(|b| String::from_utf8(b).unwrap()).collect();
        for job in &sent {
            // A header label and two labels, then the cut; the header label's tag is not written.
            assert_eq!((job.matches("^XA").count(), job.matches("^MMC").count(), job.matches("^RFW").count()), (3, 1, 2));
        }
    }

    #[test]
    fn a_one_sided_printer_gets_the_back_as_the_next_label() {
        let (port, h) = fake_printer(2);
        let mut label = part_tag();
        label.two_sided = true;
        label.batch = crate::Batch { header: true, tail: true, split: "count".into(), count: 1, ..Default::default() };
        for part in ["header", "tail", "back"] {
            label.objects.push(crate::Object { id: part.into(), part: part.into(), kind: crate::Kind::Text(crate::Text { text: part.into(), ..Default::default() }), ..Default::default() });
        }
        let printer = Printer { host: "127.0.0.1".into(), port, dpi: 203, mode: "cut_end".into(), ..Default::default() };
        let rec = print_direct(&DirectRequest { run: RunRequest { label, quantity: 2, ..Default::default() }, printer }).unwrap();
        assert_eq!(rec.count, 2);
        let sent: Vec<String> = h.join().unwrap().into_iter().map(|b| String::from_utf8(b).unwrap()).collect();
        for job in &sent {
            // Header, front, back and end label: no empty labels, and the cut after the end label.
            assert_eq!((job.matches("^XA").count(), job.matches("^MMC").count()), (4, 1));
            assert!(job.rfind("^MMC").unwrap() > job.rfind("^XA").unwrap());
        }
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
