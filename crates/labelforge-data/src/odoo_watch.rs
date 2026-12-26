//! Printing from Odoo without anything installed in Odoo. A rule says: when
//! a record of this kind matches this filter, print this label. LabelForge
//! asks Odoo every few seconds which records are new or changed, and prints
//! each record once. It works with every Odoo that lets an API key in
//! (Odoo.sh, your own server, and Odoo Online on a plan with API access),
//! from Odoo 14 on.
//!
//! No label may print twice because of a lost connection or a crash, so the
//! records that were printed, and the one that is printing, are kept in a
//! file. A record that was printing when LabelForge stopped is reported and
//! not printed again.

use crate::{odoo, Connection};
use labelforge_core::api::{self, RunRecord};
use labelforge_core::remote::{label_file, print_ticket, Offer, Ticket};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(10);
/// Records printed in one round of one rule.
const BATCH: usize = 50;
/// A change can reach Odoo's database a while after its time stamp.
const LATE_MINUTES: i64 = 10;
const TIME: &str = "%Y-%m-%d %H:%M:%S";

/// When to print what.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub name: String,
    pub on: bool,
    /// Kind of record, e.g. `stock.picking`.
    pub model: String,
    /// Filter as a JSON list, e.g. `[["state","=","done"]]`.
    pub domain: String,
    pub label: String,
    pub printer: String,
    /// A number, or the field that holds it. Empty = 1.
    pub copies: String,
    /// Lines `name = field` for label values that are not called like their
    /// field, e.g. `part = product_id.default_code`.
    pub fill: String,
    /// Write a note in the record's history when it is printed.
    pub note: bool,
    /// After printing, set this field to this value (`{now}` = the time).
    pub set_field: String,
    pub set_value: String,
    /// Also print the records that matched before the rule was made.
    pub old: bool,
}

impl Rule {
    fn key(&self) -> String {
        format!("{}\n{}", self.name.trim(), self.model.trim())
    }
}

/// What a rule has printed.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Seen {
    /// Latest change that was looked at.
    since: String,
    done: BTreeSet<i64>,
    doing: BTreeSet<i64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Book {
    /// The Odoo these record numbers belong to.
    server: String,
    rules: BTreeMap<String, Seen>,
}

/// The fields a label needs from a record.
struct Plan {
    /// Label value -> field path.
    values: Vec<(String, String)>,
    /// Field with the number of labels.
    copies_field: Option<String>,
    copies: u32,
    /// Values the label asks for that no field gives.
    missing: Vec<String>,
    /// The same, for values that then print as the label has them: name and value.
    usual: Vec<(String, String)>,
}

fn fill_lines(fill: &str) -> Result<HashMap<String, String>, String> {
    let mut out = HashMap::new();
    for line in fill.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (name, path) = line.split_once('=').ok_or_else(|| format!("'{line}' must look like: name = field"))?;
        out.insert(name.trim().to_string(), path.trim().to_string());
    }
    Ok(out)
}

/// Odoo's field names for a model.
fn field_names(conn: &Connection, model: &str) -> Result<BTreeSet<String>, String> {
    let info = odoo::kw(conn, model, "fields_get", None, json!({ "attributes": ["type"] }))?;
    Ok(info.as_object().ok_or("unexpected reply")?.keys().cloned().collect())
}

fn plan(rule: &Rule, offer: &Offer, fields: &BTreeSet<String>) -> Result<Plan, String> {
    let item = label_file(offer, &rule.label)?;
    let label = labelforge_core::versions::for_print(offer.labels_dir.as_deref(), Path::new(&item.path), offer.approval)?.0;
    let fill = fill_lines(&rule.fill)?;
    let mut p = Plan { values: vec![("id".into(), "id".into())], copies_field: None, copies: 1, missing: vec![], usual: vec![] };
    for need in api::label_values(&label).0 {
        let head = need.name.split('.').next().unwrap_or("");
        if let Some(path) = fill.get(&need.name) {
            p.values.push((need.name, path.clone()));
        } else if fields.contains(head) {
            p.values.push((need.name.clone(), need.name));
        } else if need.default.is_empty() {
            p.missing.push(need.name);
        } else {
            p.usual.push((need.name, need.default));
        }
    }
    let copies = rule.copies.trim();
    match copies.parse::<u32>() {
        Ok(n) => p.copies = n,
        Err(_) if copies.is_empty() => {}
        Err(_) if fields.contains(copies.split('.').next().unwrap_or("")) => p.copies_field = Some(copies.into()),
        Err(_) => return Err(format!("Copies: '{copies}' is not a number and not a field of {}", rule.model.trim())),
    }
    Ok(p)
}

impl Plan {
    fn paths(&self) -> Vec<String> {
        let all: BTreeSet<&String> = self.values.iter().map(|(_, p)| p).chain(&self.copies_field).collect();
        all.into_iter().cloned().collect()
    }

    fn record(&self, row: &odoo::Row) -> Result<RunRecord, String> {
        let get = |path: &str| if path == "id" { row.id.to_string() } else { row.values.get(path).cloned().unwrap_or_default() };
        let copies = match &self.copies_field {
            None => self.copies,
            Some(f) => {
                let v = get(f);
                let n: f64 = if v.is_empty() { 0.0 } else { v.parse().map_err(|_| format!("the number of labels '{v}' in {f} is not a number"))? };
                if !(0.0..=100_000.0).contains(&n) {
                    return Err(format!("the number of labels {v} in {f} is out of range"));
                }
                n.round() as u32
            }
        };
        Ok(RunRecord { values: self.values.iter().map(|(name, path)| (name.clone(), get(path))).collect(), copies })
    }
}

/// How many records match a rule now, what the first one gives the label,
/// and what the label still misses.
pub fn check(conn: &Connection, rule: &Rule, offer: &Offer) -> Result<Value, String> {
    let model = rule.model.trim();
    if model.is_empty() {
        return Err("Choose what kind of record to watch".into());
    }
    let domain = odoo::domain(&rule.domain)?;
    let count = odoo::kw(conn, model, "search_count", None, json!({ "domain": domain }))?;
    let p = plan(rule, offer, &field_names(conn, model)?)?;
    let first = odoo::fetch(conn, model, &domain, &p.paths(), 1, "write_date desc, id desc")?;
    let sample = match first.first() {
        Some(row) => { let r = p.record(row)?; json!({ "values": r.values, "copies": r.copies }) }
        None => Value::Null,
    };
    Ok(json!({ "count": count, "sample": sample, "missing": p.missing, "usual": p.usual }))
}

/// A value typed in the settings as Odoo wants it.
fn typed(v: &str) -> Value {
    let v = v.trim();
    match v {
        "true" | "True" => json!(true),
        "false" | "False" | "" => json!(false),
        "{now}" => json!(chrono::Utc::now().format(TIME).to_string()),
        _ => v.parse::<i64>().map(|n| json!(n)).or_else(|_| v.parse::<f64>().map(|n| json!(n))).unwrap_or_else(|_| json!(v)),
    }
}

/// One round after another with the same Odoo.
pub struct Worker {
    conn: Connection,
    /// Name of this computer, for the note in Odoo.
    station: String,
    path: PathBuf,
    book: Book,
    fields: HashMap<String, BTreeSet<String>>,
    /// Last problem that was logged for each rule, so it is said once.
    said: HashMap<String, String>,
}

impl Worker {
    pub fn new(conn: Connection, station: String, dir: &Path) -> Result<Worker, String> {
        let path = dir.join("odoo-rules.json");
        let server = format!("{} {}", conn.url.trim().trim_end_matches('/'), conn.database.trim());
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut book: Book = match std::fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if book.server != server {
            book = Book { server, rules: BTreeMap::new() };
        }
        Ok(Worker { conn, station, path, book, fields: HashMap::new(), said: HashMap::new() })
    }

    fn save(&self) -> Result<(), String> {
        let tmp = self.path.with_extension("tmp");
        let text = serde_json::to_string(&self.book).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &self.path)).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Forget what belongs to rules that no longer exist.
    pub fn keep(&mut self, rules: &[Rule]) -> Result<(), String> {
        let keys: BTreeSet<String> = rules.iter().map(Rule::key).collect();
        let before = self.book.rules.len();
        self.book.rules.retain(|k, _| keys.contains(k));
        if self.book.rules.len() != before { self.save() } else { Ok(()) }
    }

    /// Look for new records of one rule and print them. Returns how many
    /// labels were printed.
    pub fn round(&mut self, rule: &Rule, offer: &Offer, log: &dyn Fn(Result<String, String>), go_on: &dyn Fn() -> bool) -> Result<u64, String> {
        let (key, model, name) = (rule.key(), rule.model.trim(), rule.name.trim());
        if model.is_empty() {
            return Err("no kind of record chosen".into());
        }
        let domain = odoo::domain(&rule.domain)?;
        if !self.book.rules.contains_key(&key) {
            let mut seen = Seen::default();
            if !rule.old {
                let ids = odoo::kw(&self.conn, model, "search", None, json!({ "domain": domain }))?;
                seen.done = ids.as_array().ok_or("unexpected reply")?.iter().filter_map(Value::as_i64).collect();
                if !seen.done.is_empty() {
                    log(Ok(format!("Odoo, {name}: {} records that were already there are not printed", seen.done.len())));
                }
            }
            self.book.rules.insert(key.clone(), seen);
            self.save()?;
        }
        let stopped: Vec<i64> = self.book.rules[&key].doing.iter().copied().collect();
        if !stopped.is_empty() {
            let seen = self.book.rules.get_mut(&key).unwrap();
            for id in stopped {
                log(Err(format!("Odoo, {name}: LabelForge stopped while record {id} was printing. Check if its label came out; it is not printed again.")));
                seen.doing.remove(&id);
                seen.done.insert(id);
            }
            self.save()?;
        }

        // Records that are new or changed since the last look.
        let since = self.book.rules[&key].since.clone();
        let mut d = domain.as_array().cloned().unwrap_or_default();
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(&since, TIME) {
            d.push(json!(["write_date", ">=", (t - chrono::Duration::minutes(LATE_MINUTES)).format(TIME).to_string()]));
        }
        let found = odoo::fetch(&self.conn, model, &Value::Array(d), &["write_date".to_string()], 0, "write_date, id")?;
        let latest = found.iter().filter_map(|r| r.values.get("write_date")).filter(|t| !t.is_empty()).max().cloned().unwrap_or_default();
        let new: Vec<i64> = found.iter().map(|r| r.id).filter(|id| !self.book.rules[&key].done.contains(id)).collect();
        let mut all = true;
        let mut printed = 0;
        if !new.is_empty() {
            if !self.fields.contains_key(model) {
                let names = field_names(&self.conn, model)?;
                self.fields.insert(model.to_string(), names);
            }
            let p = plan(rule, offer, &self.fields[model])?;
            let batch = &new[..new.len().min(BATCH)];
            all = batch.len() == new.len();
            let mut rows: HashMap<i64, odoo::Row> = odoo::fetch(&self.conn, model, &json!([["id", "in", batch]]), &p.paths(), 0, "")?.into_iter().map(|r| (r.id, r)).collect();
            let mut failed = String::new();
            for id in batch {
                if !go_on() {
                    all = false;
                    break;
                }
                // Gone since the first look.
                let Some(row) = rows.remove(id) else { self.book.rules.get_mut(&key).unwrap().done.insert(*id); continue };
                let what = row.values.get("display_name").or_else(|| row.values.get("name")).filter(|v| !v.is_empty()).cloned().unwrap_or_else(|| format!("record {id}"));
                let result = p.record(&row).and_then(|record| {
                    if record.copies == 0 {
                        return Ok((0, false));
                    }
                    let seen = self.book.rules.get_mut(&key).unwrap();
                    seen.doing.insert(*id);
                    self.save()?;
                    print_ticket(offer, &Ticket { label: rule.label.clone(), printer: rule.printer.clone(), records: vec![record], by: "Odoo rule".into(), ..Default::default() }).map(|r| (r.count, !r.waiting.is_empty()))
                });
                let seen = self.book.rules.get_mut(&key).unwrap();
                seen.doing.remove(id);
                match result {
                    Ok((n, waiting)) => {
                        seen.done.insert(*id);
                        self.save()?;
                        printed += n;
                        if n > 0 {
                            failed.clear();
                            self.said.remove(&key);
                            log(Ok(format!("Odoo, {name}: {what}, {}", api::outcome(n, waiting))));
                            self.after(rule, *id, n, waiting, log);
                        }
                    }
                    Err(e) => {
                        self.save()?;
                        all = false;
                        if self.said.get(&key) != Some(&e) {
                            log(Err(format!("Odoo, {name}: {what}: {}. LabelForge keeps trying.", e.trim_end_matches('.'))));
                            self.said.insert(key.clone(), e.clone());
                        }
                        // The same problem twice in a row is not about one record: wait.
                        if failed == e {
                            break;
                        }
                        failed = e;
                    }
                }
            }
        }
        if all && !latest.is_empty() && latest != since {
            self.book.rules.get_mut(&key).unwrap().since = latest;
            self.save()?;
        }
        Ok(printed)
    }

    /// Tell Odoo that the record was printed, if the rule asks for it.
    fn after(&self, rule: &Rule, id: i64, n: u64, waiting: bool, log: &dyn Fn(Result<String, String>)) {
        let (model, name) = (rule.model.trim(), rule.name.trim());
        if rule.note {
            let s = if n == 1 { "" } else { "s" };
            let body = if waiting {
                format!("LabelForge has {n} label{s} '{}' waiting for the printer on {}.", rule.label.trim(), self.station)
            } else {
                format!("LabelForge printed {n} label{s} '{}' on {}.", rule.label.trim(), self.station)
            };
            if let Err(e) = odoo::kw(&self.conn, model, "message_post", Some(&[id]), json!({ "body": body })) {
                log(Err(format!("Odoo, {name}: the note on record {id} could not be written: {e}")));
            }
        }
        if !rule.set_field.trim().is_empty() {
            let vals = json!({ rule.set_field.trim(): typed(&rule.set_value) });
            if let Err(e) = odoo::kw(&self.conn, model, "write", Some(&[id]), json!({ "vals": vals })) {
                log(Err(format!("Odoo, {name}: {} of record {id} could not be set: {e}", rule.set_field.trim())));
            }
        }
    }
}

/// Shown in the settings.
#[derive(Clone, Default, Serialize)]
pub struct State {
    pub connected: bool,
    pub error: String,
}

/// Watches Odoo until dropped.
pub struct Watch {
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<State>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Watch {
    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub fn start(conn: Connection, station: String, dir: PathBuf, rules: Vec<Rule>, offer: impl Fn() -> Offer + Send + 'static, log: impl Fn(Result<String, String>) + Send + 'static) -> Watch {
    let w = Watch { stop: Default::default(), state: Default::default() };
    let (stopped, state) = (w.stop.clone(), w.state.clone());
    std::thread::spawn(move || {
        let set = |s| *state.lock().unwrap_or_else(|e| e.into_inner()) = s;
        let go_on = || !stopped.load(Ordering::Relaxed);
        // Only one LabelForge window on a computer may print for the rules.
        let _lock = loop {
            if !go_on() {
                return;
            }
            match std::fs::create_dir_all(&dir).and_then(|_| File::create(dir.join("odoo-rules.lock"))).map(|f| f.try_lock().map(|_| f)) {
                Ok(Ok(f)) => break f,
                Ok(Err(_)) => set(State { connected: false, error: "Another LabelForge window on this computer watches Odoo".into() }),
                Err(e) => set(State { connected: false, error: format!("{}: {e}", dir.display()) }),
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        let mut worker = None;
        let mut wait = EVERY;
        let mut last = String::new();
        while go_on() {
            let mut busy = false;
            let mut round = || -> Result<(), String> {
                if worker.is_none() {
                    let mut w = Worker::new(conn.clone(), station.clone(), &dir)?;
                    w.keep(&rules)?;
                    worker = Some(w);
                }
                let w = worker.as_mut().unwrap();
                let offer = offer();
                let mut first = Ok(());
                for rule in rules.iter().filter(|r| r.on) {
                    match w.round(rule, &offer, &log, &go_on) {
                        Ok(n) => busy |= n > 0,
                        Err(e) if first.is_ok() => first = Err(format!("{}: {e}", rule.name.trim())),
                        Err(_) => {}
                    }
                }
                first
            };
            let error = round().err().unwrap_or_default();
            wait = if !error.is_empty() { (wait.max(EVERY) * 2).min(Duration::from_secs(60)) } else if busy { Duration::from_secs(1) } else { EVERY };
            if !error.is_empty() && error != last {
                log(Err(format!("Odoo, {error}")));
            }
            set(State { connected: error.is_empty(), error: error.clone() });
            last = error;
            let from = Instant::now();
            while go_on() && from.elapsed() < wait {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use labelforge_core::printer::Printer;
    use std::io::Read;

    #[test]
    fn prints_each_record_once() {
        let dir = std::env::temp_dir().join(format!("lf-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels")).unwrap();
        std::fs::copy("../../examples/part-tag.lfl", dir.join("labels/tag.lfl")).unwrap();

        // A pretend Odoo with lots; the test adds and changes them.
        let lots = Arc::new(Mutex::new(vec![json!({"id": 1, "name": "OLD", "write_date": "2026-12-01 08:00:00", "product_id": [7, "Pin"], "product_qty": 1.0})]));
        let calls = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
        let (l, c) = (lots.clone(), calls.clone());
        let url = odoo::tests::mock(move |path, b| {
            let lots = l.lock().unwrap();
            match path {
                "/json/2/stock.lot/search" => (200, lots.iter().map(|x| x["id"].clone()).collect()),
                "/json/2/stock.lot/search_count" => (200, json!(lots.len())),
                "/json/2/stock.lot/fields_get" if b.get("allfields").is_some() => (200, json!({"product_id": {"relation": "product.product"}})),
                "/json/2/stock.lot/fields_get" => (200, json!({"name": {}, "write_date": {}, "product_id": {}, "product_qty": {}})),
                "/json/2/stock.lot/search_read" => {
                    let d = b["domain"].as_array().unwrap();
                    let since = d.iter().find(|c| c[0] == "write_date").map(|c| c[2].as_str().unwrap().to_string()).unwrap_or_default();
                    let ids: Option<Vec<i64>> = d.iter().find(|c| c[0] == "id").map(|c| serde_json::from_value(c[2].clone()).unwrap());
                    (200, lots.iter().filter(|x| x["write_date"].as_str().unwrap() >= since.as_str() && ids.as_ref().is_none_or(|i| i.contains(&x["id"].as_i64().unwrap()))).cloned().collect())
                }
                "/json/2/product.product/search_read" => (200, json!([{"id": 7, "default_code": "10098101"}])),
                "/json/2/stock.lot/message_post" | "/json/2/stock.lot/write" => { c.lock().unwrap().push((path.rsplit('/').next().unwrap().to_string(), b.clone())); (200, json!(true)) }
                p => panic!("{p}"),
            }
        });

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut printer = Printer { name: "Godex".into(), host: "127.0.0.1".into(), port: listener.local_addr().unwrap().port(), ..Default::default() };
        let printed = Arc::new(Mutex::new(String::new()));
        let n = printed.clone();
        std::thread::spawn(move || for mut c in listener.incoming().flatten() {
            let mut v = Vec::new();
            c.read_to_end(&mut v).unwrap();
            n.lock().unwrap().push_str(&String::from_utf8_lossy(&v));
        });
        let offer = |printer: &Printer| Offer { printers: vec![printer.clone()], history_dir: dir.join("history"), counter_dir: dir.join("counters"), labels_dir: Some(dir.join("labels")), ..Default::default() };
        let count = |want: usize| { for _ in 0..100 { if printed.lock().unwrap().matches("^XA").count() == want { break; } std::thread::sleep(Duration::from_millis(20)); } assert_eq!(printed.lock().unwrap().matches("^XA").count(), want); };
        let rule = Rule { name: "Lots".into(), on: true, model: "stock.lot".into(), label: "tag".into(), printer: "Godex".into(), copies: "product_qty".into(),
            fill: "part = product_id.default_code\nmaterial = name".into(), note: true, set_field: "x_printed".into(), set_value: "true".into(), ..Default::default() };
        let lines = Arc::new(Mutex::new(Vec::new()));
        let li = lines.clone();
        let log = move |r: Result<String, String>| li.lock().unwrap().push(r);
        let go = || true;
        let conn = odoo::tests::conn(url);

        // What the settings show before the rule is saved.
        let c = check(&conn, &rule, &offer(&printer)).unwrap();
        assert_eq!((&c["count"], &c["sample"]["values"]["part"], &c["sample"]["values"]["material"], &c["sample"]["copies"], &c["missing"]), (&json!(1), &json!("10098101"), &json!("OLD"), &json!(1), &json!([])));
        assert_eq!(check(&conn, &Rule { fill: String::new(), ..rule.clone() }, &offer(&printer)).unwrap()["usual"][0], json!(["part", "10098101"]));
        assert!(check(&conn, &Rule { copies: "nothing".into(), ..rule.clone() }, &offer(&printer)).unwrap_err().contains("not a field"));
        assert!(check(&conn, &Rule { fill: "part".into(), ..rule.clone() }, &offer(&printer)).unwrap_err().contains("name = field"));

        // The record that was there before the rule is not printed.
        let mut w = Worker::new(conn.clone(), "shop-pc".into(), &dir).unwrap();
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(0));
        // A new record prints once, with its own number of labels, and Odoo is told.
        lots.lock().unwrap().push(json!({"id": 2, "name": "L2", "write_date": "2026-12-24 10:00:00", "product_id": [7, "Pin"], "product_qty": 2.0}));
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(2));
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(0));
        count(2);
        let history = api::read_history(&dir.join("history"), 10);
        assert_eq!((history[0].first["part"].as_str(), history[0].first["material"].as_str(), history[0].count), ("10098101", "L2", 2));
        {
            let c = calls.lock().unwrap();
            assert_eq!(c.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(), ["message_post", "write"]);
            assert_eq!((&c[0].1["ids"], &c[1].1["vals"]), (&json!([2]), &json!({"x_printed": true})));
            assert!(c[0].1["body"].as_str().unwrap().contains("2 labels 'tag' on shop-pc"));
        }
        // A change to a printed record does not print it again, also after a restart.
        lots.lock().unwrap()[1]["write_date"] = json!("2026-12-24 10:05:00");
        let mut w = Worker::new(conn.clone(), "shop-pc".into(), &dir).unwrap();
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(0));

        // The printer is off: nothing is lost, and it is said once.
        let port = printer.port;
        printer.port = 1;
        lots.lock().unwrap().push(json!({"id": 3, "name": "L3", "write_date": "2026-12-24 10:06:00", "product_id": false, "product_qty": 1.0}));
        lots.lock().unwrap().push(json!({"id": 4, "name": "L4", "write_date": "2026-12-24 10:07:00", "product_id": false, "product_qty": 0.0}));
        let before = lines.lock().unwrap().len();
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(0));
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(0));
        let said: Vec<_> = lines.lock().unwrap()[before..].to_vec();
        assert!(said.len() == 1 && said[0].as_ref().unwrap_err().contains("L3"), "{said:?}");
        printer.port = port;
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(1));
        count(3);

        // Stopped in the middle of a record: say so, do not print it again.
        lots.lock().unwrap().push(json!({"id": 5, "name": "L5", "write_date": "2026-12-24 10:08:00", "product_id": false, "product_qty": 1.0}));
        w.book.rules.get_mut(&rule.key()).unwrap().doing.insert(5);
        w.save().unwrap();
        let mut w = Worker::new(conn.clone(), "shop-pc".into(), &dir).unwrap();
        assert_eq!(w.round(&rule, &offer(&printer), &log, &go), Ok(0));
        assert!(lines.lock().unwrap().last().unwrap().as_ref().unwrap_err().contains("record 5"));
        count(3);

        // A rule that is taken away is forgotten; with "old" everything prints.
        w.keep(&[]).unwrap();
        let all = Rule { old: true, note: false, set_field: String::new(), copies: "1".into(), ..rule.clone() };
        assert_eq!(w.round(&all, &offer(&printer), &log, &go), Ok(5));
        count(8);
        assert_eq!(typed("12"), json!(12));
        assert_eq!(typed("done"), json!("done"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
