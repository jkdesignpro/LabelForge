//! Forms: a print screen of your own for the people who print.
//!
//! A form asks for a few things (typed, picked from a list, pressed on big
//! buttons, weighed) and prints one or more labels from the labels folder
//! with the answers. An answer goes to the variable of the same name in each
//! label. A form is a file with the ending `.lff` in the labels folder, next
//! to the labels it prints. It is JSON, like a label.

use crate::api::{self, PrintRecord, RenderRequest};
use crate::remote::{self, Offer, Ticket};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Newest form file format this version reads.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Form {
    pub schema: u32,
    pub name: String,
    /// A line or two for the person who prints.
    pub note: String,
    /// The labels it prints, in this order.
    pub labels: Vec<Part>,
    pub fields: Vec<Field>,
    /// Fields side by side: 1 to 3.
    pub columns: u32,
    /// Ask how many labels to print.
    pub ask_quantity: bool,
    /// Always print on this printer; empty = the person chooses.
    pub printer: String,
}

/// One of the labels a form prints.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Part {
    /// Name of a label in the labels folder, with or without its sub-folder.
    pub label: String,
    /// How many: empty = the quantity that was asked, a number, or the name
    /// of a field that holds the number.
    pub copies: String,
    /// Print it only when this field has the value `is`. Empty = always.
    pub when: String,
    pub is: String,
    /// Print it on this printer instead of the form's.
    pub printer: String,
}

/// Something a form asks for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Field {
    /// The variable in the labels that gets the answer.
    pub name: String,
    /// What the person reads; empty = the name.
    pub caption: String,
    /// `text` (also when empty), `number`, `list`, `buttons`, `check`,
    /// `date`, `weight`, or `heading` (a line of text, no answer).
    pub kind: String,
    /// The choices of a list or of buttons.
    pub options: Vec<String>,
    pub default: String,
    pub required: bool,
    /// Keep the answer for the next print instead of starting afresh.
    pub keep: bool,
    /// Text: change to capital letters.
    pub upper: bool,
    /// Number and weight: the smallest and largest allowed.
    pub min: String,
    pub max: String,
    /// Weight: the scale (`*` or empty = the first one), the unit to turn
    /// the weight into and the digits after the point, as for a label.
    pub scale: String,
    pub unit: String,
    pub decimals: Option<u32>,
    /// Check: what the labels get when it is ticked (empty = `Yes`) and
    /// when it is not.
    pub yes: String,
    pub no: String,
    /// Date: how the labels get it, e.g. `{DD}/{MM}/{YYYY}`; empty =
    /// `2026-12-24`. The default `today` is the day of printing.
    pub format: String,
}

impl Field {
    pub fn caption(&self) -> &str {
        if self.caption.trim().is_empty() { &self.name } else { &self.caption }
    }
    fn asks(&self) -> bool {
        self.kind != "heading" && !self.name.trim().is_empty()
    }
}

/// A label of a form as it would print, for the screen.
#[derive(Serialize, Debug)]
pub struct Shown {
    pub label: String,
    pub copies: u32,
    pub svg: String,
    pub errors: Vec<String>,
}

/// What a form printed.
#[derive(Serialize, Debug)]
pub struct Done {
    pub records: Vec<PrintRecord>,
    /// For the person: `Printed 3 labels: 1 Box label, 2 Part tag`.
    pub text: String,
    /// Some of it waits for a printer.
    pub waiting: bool,
}

fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite())
}

impl Form {
    pub fn from_json(text: &str) -> Result<Form, String> {
        let f: Form = serde_json::from_str(text).map_err(|e| format!("Not a LabelForge form: {e}"))?;
        if f.schema > SCHEMA_VERSION {
            return Err(format!("This form was made with a newer LabelForge (file format {}). Update LabelForge to use it.", f.schema));
        }
        Ok(f)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&Form { schema: SCHEMA_VERSION, ..self.clone() }).unwrap_or_default()
    }

    /// What is wrong with the form itself.
    pub fn mistakes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.name.trim().is_empty() {
            out.push("Give the form a name".to_string());
        }
        if self.labels.iter().all(|p| p.label.trim().is_empty()) {
            out.push("Choose the label that the form prints".to_string());
        }
        let mut seen: Vec<&str> = Vec::new();
        for f in self.fields.iter().filter(|f| f.kind != "heading") {
            let n = f.name.trim();
            if n.is_empty() {
                out.push(format!("The field '{}' needs the name of the value it fills in", f.caption));
            } else if seen.contains(&n) {
                out.push(format!("Two fields fill in '{n}'"));
            }
            seen.push(n);
            if matches!(f.kind.as_str(), "list" | "buttons") && f.options.is_empty() {
                out.push(format!("'{}' has nothing to choose from", f.caption()));
            }
        }
        for p in &self.labels {
            for (what, name) in [("is printed when", &p.when), ("takes its number from", &p.copies)] {
                let n = name.trim();
                if !n.is_empty() && n.parse::<u32>().is_err() && !seen.contains(&n) {
                    out.push(format!("'{}' {what} '{n}', which is not a field of the form", p.label));
                }
            }
        }
        out
    }

    /// The answers as the labels get them, and what is wrong with them.
    /// `weighed`: a weight that is still empty is a problem (when printing)
    /// or stands for a sample (on the screen).
    pub fn answers(&self, given: &HashMap<String, String>, weighed: bool) -> (HashMap<String, String>, Vec<String>) {
        let (mut values, mut problems) = (HashMap::new(), Vec::new());
        for f in self.fields.iter().filter(|f| f.asks()) {
            let name = f.name.trim();
            // The default of a weight is a sample for the screen, never an answer.
            let raw = given.get(name).cloned().unwrap_or_else(|| if f.kind == "weight" { String::new() } else { f.default.clone() });
            let mut v = raw.trim().to_string();
            if f.kind == "date" && v.eq_ignore_ascii_case("today") {
                v = chrono::Local::now().date_naive().format("%Y-%m-%d").to_string();
            }
            let cap = f.caption();
            match f.kind.as_str() {
                "check" => {
                    let on = matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes");
                    v = if on { if f.yes.is_empty() { "Yes".into() } else { f.yes.clone() } } else { f.no.clone() };
                    if f.required && !on {
                        problems.push(format!("{cap} must be ticked"));
                    }
                    values.insert(name.to_string(), v);
                    continue;
                }
                "weight" if v.is_empty() && !weighed => v = if f.default.trim().is_empty() { "0".into() } else { f.default.trim().into() },
                _ => {}
            }
            if v.is_empty() {
                if f.required || f.kind == "weight" {
                    problems.push(if f.kind == "weight" { format!("{cap}: there is no weight from the scale yet") } else { format!("{cap} is required") });
                }
                values.insert(name.to_string(), v);
                continue;
            }
            match f.kind.as_str() {
                "number" | "weight" => match number(&v) {
                    None => problems.push(format!("{cap} must be a number")),
                    Some(n) => {
                        v = v.replace(',', ".");
                        if number(&f.min).is_some_and(|m| n < m) {
                            problems.push(format!("{cap} must be at least {}", f.min.trim()));
                        }
                        if number(&f.max).is_some_and(|m| n > m) {
                            problems.push(format!("{cap} must be at most {}", f.max.trim()));
                        }
                    }
                },
                "list" | "buttons" => {
                    if !f.options.iter().any(|o| o == &v) {
                        problems.push(format!("{cap}: '{v}' is not one of the choices"));
                    }
                }
                "date" => match chrono::NaiveDate::parse_from_str(&v, "%Y-%m-%d") {
                    Err(_) => problems.push(format!("{cap} is not a date")),
                    Ok(d) if !f.format.trim().is_empty() => {
                        let ctx = crate::pattern::Context { seq: 0, now: d.and_hms_opt(0, 0, 0).unwrap_or_default(), vars: &HashMap::new() };
                        match crate::pattern::expand(&f.format, &ctx) {
                            Ok(t) => v = t,
                            Err(e) => problems.push(format!("{cap}: {e}")),
                        }
                    }
                    Ok(_) => {}
                },
                _ => {
                    if f.upper {
                        v = v.to_uppercase();
                    }
                }
            }
            values.insert(name.to_string(), v);
        }
        (values, problems)
    }

    /// The labels that print for these answers, and how many of each.
    pub fn plan(&self, values: &HashMap<String, String>, quantity: u32) -> Result<Vec<(&Part, u32)>, String> {
        let mut out = Vec::new();
        for p in self.labels.iter().filter(|p| !p.label.trim().is_empty()) {
            let when = p.when.trim();
            if !when.is_empty() && values.get(when).map(String::as_str).unwrap_or("") != p.is.trim() {
                continue;
            }
            let c = p.copies.trim();
            let copies = if c.is_empty() {
                quantity.max(1) as f64
            } else if let Ok(n) = c.parse::<u32>() {
                n as f64
            } else {
                let v = values.get(c).map(String::as_str).unwrap_or("");
                let caption = self.fields.iter().find(|f| f.name.trim() == c).map_or(c, |f| f.caption());
                number(v).filter(|n| *n >= 0.0 && n.fract() == 0.0).ok_or_else(|| format!("{caption} must be a whole number: it is the number of '{}' labels", p.label))?
            };
            if copies > api::MAX_RUN as f64 {
                return Err(format!("{copies} labels is more than the {} per run limit", api::MAX_RUN));
            }
            if copies >= 1.0 {
                out.push((p, copies as u32));
            }
        }
        Ok(out)
    }

    /// Read the scale for each weight that is still empty.
    fn weigh(&self, given: &mut HashMap<String, String>, offer: &Offer) -> Result<(), String> {
        for f in self.fields.iter().filter(|f| f.kind == "weight" && f.asks()) {
            let name = f.name.trim();
            if given.get(name).is_some_and(|v| !v.trim().is_empty()) {
                continue;
            }
            let route = offer.route();
            let weigh = route.weigh.as_ref().ok_or("No scale is set up on this computer (Settings > Scales)")?;
            let text = weigh(&f.scale).and_then(|r| r.text(&f.unit, f.decimals.map_or(-1, |d| d as i32))).map_err(|e| format!("{}: {e}", f.caption()))?;
            given.insert(name.to_string(), text);
        }
        Ok(())
    }
}

/// The form files in the labels folder.
pub fn list(dir: &Path) -> Result<Vec<crate::library::Item>, String> {
    crate::library::list(dir, &["lff"])
}

/// The form with this name in the labels folder, with or without its
/// sub-folder.
pub fn named(offer: &Offer, name: &str) -> Result<Form, String> {
    let dir = offer.labels_dir.as_ref().ok_or("No labels folder is set in Settings")?;
    let want = name.trim().trim_end_matches(".lff");
    let full = |i: &crate::library::Item| if i.group.is_empty() { i.name.clone() } else { format!("{}/{}", i.group, i.name) };
    let items = list(dir)?;
    let hits: Vec<_> = items.iter().filter(|i| full(i).eq_ignore_ascii_case(want)).collect();
    let hits = if hits.is_empty() { items.iter().filter(|i| i.name.eq_ignore_ascii_case(want)).collect() } else { hits };
    match hits[..] {
        [i] => read(Path::new(&i.path)),
        [] => Err(format!("There is no form called '{want}' in the labels folder")),
        _ => Err(format!("Several forms are called '{want}'. Add the folder, for example '{}'", full(hits[0]))),
    }
}

/// A label on its own as a form: its questions, and how many. For screens
/// that only know forms (the page for phones and browsers).
pub fn of_label(offer: &Offer, name: &str) -> Result<Form, String> {
    let item = remote::label_file(offer, name)?;
    let (label, _) = crate::versions::for_print(offer.labels_dir.as_deref(), Path::new(&item.path), offer.approval)?;
    let fields = label
        .variables
        .iter()
        .filter_map(|v| match &v.source {
            crate::VarSource::Prompt { prompt, default, rules } => Some(Field {
                name: v.name.clone(),
                caption: prompt.clone(),
                kind: if !rules.scale.is_empty() { "weight" } else if !rules.options.is_empty() { "list" } else { "text" }.into(),
                options: rules.options.clone(),
                default: default.clone(),
                required: rules.required,
                keep: rules.remember,
                scale: rules.scale.clone(),
                unit: rules.scale_unit.clone(),
                decimals: rules.scale_decimals,
                ..Default::default()
            }),
            _ => None,
        })
        .collect();
    let full = if item.group.is_empty() { item.name.clone() } else { format!("{}/{}", item.group, item.name) };
    Ok(Form { schema: SCHEMA_VERSION, name: item.name.clone(), labels: vec![Part { label: full, ..Default::default() }], fields, columns: 1, ask_quantity: true, ..Default::default() })
}

/// The record of its data source that a label on its own prints.
#[derive(Debug, Clone, Default)]
pub struct Record {
    pub values: HashMap<String, String>,
    pub copies: u32,
}

/// The data source of a label of the labels folder, if it has one.
pub fn source_of(offer: &Offer, name: &str) -> Result<Option<crate::DataSource>, String> {
    let item = remote::label_file(offer, name)?;
    let (label, _) = crate::versions::for_print(offer.labels_dir.as_deref(), Path::new(&item.path), offer.approval)?;
    Ok(label.data_source.filter(|d| !d.kind.is_empty()))
}

pub fn read(path: &Path) -> Result<Form, String> {
    Form::from_json(&std::fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?)
}

/// A label of the labels folder as it prints, and its values for the screen
/// (weights of its own that are not read yet are samples).
fn label_of(offer: &Offer, name: &str, values: &HashMap<String, String>) -> Result<(crate::Label, HashMap<String, String>), String> {
    let item = remote::label_file(offer, name)?;
    let (label, _) = crate::versions::for_print(offer.labels_dir.as_deref(), Path::new(&item.path), offer.approval)?;
    let mut inputs = values.clone();
    for v in &label.variables {
        if let crate::VarSource::Prompt { default, rules, .. } = &v.source {
            if !rules.scale.is_empty() && inputs.get(&v.name).is_none_or(|w| w.trim().is_empty()) {
                inputs.insert(v.name.clone(), if default.trim().is_empty() { "0".into() } else { default.clone() });
            }
        }
    }
    Ok((label, inputs))
}

/// What the form would print with these answers: every label that applies,
/// drawn, with what is wrong. The first entry's errors include the problems
/// of the answers themselves. `record` is the record of the data source of
/// a label on its own, or why there is none.
pub fn preview(offer: &Offer, form: &Form, given: &HashMap<String, String>, quantity: u32, record: Result<Option<&Record>, String>) -> Vec<Shown> {
    let (values, mut problems) = form.answers(given, false);
    let record = record.unwrap_or_else(|e| {
        problems.push(e);
        None
    });
    let plan = match form.plan(&values, quantity) {
        Ok(p) => p,
        Err(e) => {
            problems.push(e);
            form.labels.iter().filter(|p| !p.label.trim().is_empty()).map(|p| (p, 0)).collect()
        }
    };
    let answers_wrong = !problems.is_empty();
    let mut out: Vec<Shown> = plan
        .into_iter()
        .map(|(part, copies)| {
            let file = part.label.trim();
            let copies = record.map_or(copies, |r| r.copies);
            // For the person: without the folder.
            let name = file.rsplit('/').next().unwrap_or(file).to_string();
            match label_of(offer, file, &values) {
                Err(e) => Shown { label: name, copies, svg: String::new(), errors: vec![e] },
                Ok((label, inputs)) => {
                    let counters = api::peek_counters(&offer.counter_dir, &label).unwrap_or_default();
                    let r = api::render(RenderRequest { label, inputs, counters, index: 0, outline: false, record: record.map(|r| r.values.clone()).unwrap_or_default(), at: None, cut_lines: false, part: String::new() });
                    // With an answer missing, the label would only say the same again.
                    Shown { label: name, copies, svg: r.svg, errors: if answers_wrong { Vec::new() } else { r.errors } }
                }
            }
        })
        .collect();
    if out.is_empty() && problems.is_empty() {
        problems.push("No label of this form is printed with these answers".into());
    }
    if out.is_empty() {
        out.push(Shown { label: String::new(), copies: 0, svg: String::new(), errors: Vec::new() });
    }
    out[0].errors.splice(0..0, problems);
    out
}

/// Print a form: weigh, check the answers, check every label, then print
/// them one after the other. `printer` is the one the person chose; the
/// form's own choice wins.
pub fn print(offer: &Offer, form: &Form, given: &HashMap<String, String>, quantity: u32, printer: &str, by: &str, record: Result<Option<&Record>, String>) -> Result<Done, String> {
    let records: Vec<api::RunRecord> = record?.iter().map(|r| api::RunRecord { values: r.values.clone(), copies: r.copies }).collect();
    let mut given = given.clone();
    form.weigh(&mut given, offer)?;
    let (values, problems) = form.answers(&given, true);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let plan = form.plan(&values, quantity)?;
    if plan.is_empty() {
        return Err("No label of this form is printed with these answers".into());
    }
    let tickets: Vec<Ticket> = plan
        .iter()
        .map(|(part, copies)| {
            let on = [part.printer.trim(), form.printer.trim(), printer.trim()].into_iter().find(|p| !p.is_empty()).unwrap_or("");
            Ticket { label: part.label.trim().into(), printer: on.into(), quantity: *copies, values: values.clone(), records: records.clone(), by: by.into() }
        })
        .collect();
    // Everything must be right before the first label comes out.
    let mut printers = Vec::new();
    for t in &tickets {
        printers.push(printer_for(offer, &t.printer)?);
        let (label, inputs) = label_of(offer, &t.label, &t.values)?;
        let counters = api::peek_counters(&offer.counter_dir, &label)?;
        api::render_run(&api::RunRequest { label, inputs, quantity: t.quantity, records: t.records.clone(), counters, ..Default::default() }).map_err(|e| format!("{}: {e}", t.label))?;
    }
    let mut records: Vec<PrintRecord> = Vec::new();
    for (t, printer) in tickets.iter().zip(printers) {
        match remote::print_on(offer, t, "", printer) {
            Ok((r, _)) => records.push(r),
            Err(e) if records.is_empty() => return Err(format!("{}: {e}", t.label)),
            Err(e) => {
                let out: Vec<String> = records.iter().map(|r| format!("{} {}", r.count, r.label)).collect();
                return Err(format!("{} went to the printer, but '{}' did not: {e}", out.join(", "), t.label));
            }
        }
    }
    let (waiting, text) = said(&records);
    Ok(Done { records, text, waiting })
}

/// The printer with this name. The person at the screen chose it, so a
/// printer that another computer shares is fine too.
fn printer_for(offer: &Offer, name: &str) -> Result<crate::printer::Printer, String> {
    let name = name.trim();
    if name.is_empty() {
        return match offer.printers.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err("No printer is set up on this computer".into()),
            _ => Err("Choose the printer".into()),
        };
    }
    offer.printers.iter().find(|p| p.name.eq_ignore_ascii_case(name)).cloned().ok_or_else(|| format!("There is no printer called '{name}' here"))
}

/// `Printed 3 labels: 1 Box label, 2 Part tag`.
fn said(records: &[PrintRecord]) -> (bool, String) {
    let total: u64 = records.iter().map(|r| r.count).sum();
    let waiting = records.iter().any(|r| !r.waiting.is_empty());
    let each: Vec<String> = records.iter().map(|r| format!("{} {}{}", r.count, r.label, if r.waiting.is_empty() { "" } else { " (waiting for the printer)" })).collect();
    let all = format!("{total} label{}", if total == 1 { "" } else { "s" });
    (waiting, if records.len() == 1 { format!("{} {all}", if waiting { "Waiting for the printer:" } else { "Printed" }) } else { format!("{} {all}: {}", if waiting { "Sent" } else { "Printed" }, each.join(", ")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, kind: &str) -> Field {
        Field { name: name.into(), kind: kind.into(), ..Default::default() }
    }

    fn given(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn goods_in() -> Form {
        Form {
            name: "Goods in".into(),
            labels: vec![
                Part { label: "Part tag".into(), ..Default::default() },
                Part { label: "Box label".into(), copies: "boxes".into(), ..Default::default() },
                Part { label: "Hold tag".into(), copies: "1".into(), when: "result".into(), is: "Hold".into(), ..Default::default() },
            ],
            fields: vec![
                Field { caption: "Part number".into(), required: true, upper: true, ..field("part", "text") },
                Field { caption: "Boxes".into(), default: "1".into(), min: "0".into(), max: "20".into(), ..field("boxes", "number") },
                Field { options: vec!["OK".into(), "Hold".into()], default: "OK".into(), ..field("result", "buttons") },
                Field { caption: "Checked".into(), no: "Not checked".into(), ..field("checked", "check") },
                Field { caption: "Received".into(), format: "{DD}.{MM}.{YY}".into(), ..field("received", "date") },
                Field { caption: "Section".into(), ..field("", "heading") },
                Field { caption: "Weight".into(), default: "1.5".into(), min: "0.1".into(), ..field("weight", "weight") },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn answers_are_checked_and_made_ready_for_the_labels() {
        let f = goods_in();
        assert_eq!(f.mistakes(), Vec::<String>::new());
        let (v, problems) = f.answers(&given(&[("part", " ab-12 "), ("boxes", "2,0"), ("result", "Hold"), ("checked", "1"), ("received", "2026-12-24"), ("weight", "3.20")]), true);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(v, given(&[("part", "AB-12"), ("boxes", "2.0"), ("result", "Hold"), ("checked", "Yes"), ("received", "24.12.26"), ("weight", "3.20")]));
        // What was not given is the default; what is missing or wrong is named.
        let (v, problems) = f.answers(&given(&[("boxes", "40"), ("result", "Maybe"), ("received", "24/12/2026")]), true);
        assert_eq!((v["checked"].as_str(), v["boxes"].as_str()), ("Not checked", "40"));
        assert_eq!(problems, ["Part number is required", "Boxes must be at most 20", "result: 'Maybe' is not one of the choices", "Received is not a date", "Weight: there is no weight from the scale yet"]);
        assert_eq!(f.answers(&given(&[("part", "A"), ("boxes", "two")]), false).1, ["Boxes must be a number"]);
        let mut today = goods_in();
        today.fields[4].default = "Today".into();
        today.fields[4].format.clear();
        assert_eq!(today.answers(&given(&[("part", "A")]), false).0["received"], chrono::Local::now().date_naive().to_string());
        // On the screen an empty weight is a sample; a weight is still checked.
        assert_eq!(f.answers(&given(&[("part", "A")]), false).0["weight"], "1.5");
        assert_eq!(f.answers(&given(&[("part", "A"), ("weight", "0.05")]), true).1, ["Weight must be at least 0.1"]);
    }

    #[test]
    fn the_answers_decide_which_labels_print_and_how_many() {
        let f = goods_in();
        let plan = |pairs: &[(&str, &str)], quantity| f.plan(&f.answers(&given(pairs), false).0, quantity).map(|p| p.into_iter().map(|(part, n)| (part.label.clone(), n)).collect::<Vec<_>>());
        assert_eq!(plan(&[("part", "A")], 3).unwrap(), [("Part tag".to_string(), 3), ("Box label".to_string(), 1)]);
        assert_eq!(plan(&[("boxes", "4"), ("result", "Hold")], 0).unwrap(), [("Part tag".to_string(), 1), ("Box label".to_string(), 4), ("Hold tag".to_string(), 1)]);
        // No boxes: no box label.
        assert_eq!(plan(&[("boxes", "0")], 2).unwrap(), [("Part tag".to_string(), 2)]);
        assert_eq!(plan(&[("boxes", "1.5")], 1).unwrap_err(), "Boxes must be a whole number: it is the number of 'Box label' labels");
    }

    #[test]
    fn mistakes_in_a_form_are_named_and_files_keep_their_format() {
        let mut f = goods_in();
        f.name.clear();
        f.fields.push(field("part", "text"));
        f.fields.push(Field { caption: "Colour".into(), ..field("colour", "list") });
        f.labels[2].when = "outcome".into();
        assert_eq!(f.mistakes(), ["Give the form a name", "Two fields fill in 'part'", "'Colour' has nothing to choose from", "'Hold tag' is printed when 'outcome', which is not a field of the form"]);
        assert_eq!(Form::default().mistakes(), ["Give the form a name", "Choose the label that the form prints"]);
        let g = goods_in();
        let text = g.to_json();
        assert_eq!(Form::from_json(&text).unwrap(), Form { schema: 1, ..g });
        assert!(Form::from_json(&text.replace("\"schema\": 1", "\"schema\": 2")).unwrap_err().contains("newer LabelForge"));
        assert!(Form::from_json("{").unwrap_err().starts_with("Not a LabelForge form"));
    }
}
