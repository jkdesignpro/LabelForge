//! Sharing printers between computers, and printing from other software.
//!
//! One LabelForge can offer its printers on the network. Another LabelForge
//! prints on them as if they were its own (for example a Mac printing on an
//! SMS-R1 whose driver only exists for Windows), and any program can ask it
//! to print a label with a small HTTP request. Off by default; every request
//! needs the access key.
//!
//! The connection is plain HTTP: for a trusted shop network, not the internet.

use crate::api::{self, DirectRequest, PrintRecord, RunRecord, RunRequest};
use crate::printer::Printer;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Port LabelForge shares its printers on, unless changed.
pub const PORT: u16 = 9180;
const MAX_BODY: usize = 64 * 1024 * 1024;

/// What this computer offers to other computers and programs.
#[derive(Clone, Default)]
pub struct Offer {
    pub key: String,
    pub printers: Vec<Printer>,
    pub history_dir: PathBuf,
    pub counter_dir: PathBuf,
    /// Folder with the labels that programs may print by name.
    pub labels_dir: Option<PathBuf>,
    /// Print only approved versions of the labels (see [`crate::versions`]).
    pub approval: bool,
    /// Backup printers and the queue for jobs that cannot print now (see
    /// [`crate::queue`]). `None` = print or fail.
    pub route: Option<crate::queue::Route>,
}

impl Offer {
    pub(crate) fn route(&self) -> crate::queue::Route {
        self.route.clone().unwrap_or_else(|| crate::queue::Route::plain(&self.history_dir))
    }
}

/// A request to print a label file by name.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Ticket {
    /// Name of a label in the labels folder, with or without its sub-folder.
    pub label: String,
    /// Name of a printer set up here; may be left out if there is only one.
    pub printer: String,
    /// Labels to print when there are no records (0 = 1).
    pub quantity: u32,
    /// Values for the label's prompts and variables.
    pub values: HashMap<String, String>,
    /// Data records, each printed `copies` times.
    pub records: Vec<RunRecord>,
    /// What asked for this, for the print history. Set here, not by the sender.
    #[serde(skip)]
    pub by: String,
}

pub(crate) fn find_printer<'a>(offer: &'a Offer, name: &str) -> Result<&'a Printer, String> {
    let mut local = offer.printers.iter().filter(|p| p.connection != "remote");
    if name.trim().is_empty() {
        return match (local.next(), local.next()) {
            (Some(p), None) => Ok(p),
            (None, _) => Err("No printer is set up on this computer".into()),
            _ => Err("Say which printer to use".into()),
        };
    }
    local.find(|p| p.name.eq_ignore_ascii_case(name.trim())).ok_or_else(|| format!("There is no printer called '{}' here", name.trim()))
}

/// The label file with this name in the labels folder.
pub fn label_file(offer: &Offer, name: &str) -> Result<crate::library::Item, String> {
    let dir = offer.labels_dir.as_ref().ok_or("No labels folder is set in Settings")?;
    let want = name.trim().trim_end_matches(".lfl");
    if want.is_empty() {
        return Err("Say which label to print".into());
    }
    let full = |i: &crate::library::Item| if i.group.is_empty() { i.name.clone() } else { format!("{}/{}", i.group, i.name) };
    let items = crate::library::labels(dir)?;
    let hits: Vec<_> = items.iter().filter(|i| full(i).eq_ignore_ascii_case(want)).collect();
    let hits = if hits.is_empty() { items.iter().filter(|i| i.name.eq_ignore_ascii_case(want)).collect() } else { hits };
    match hits[..] {
        [i] => Ok(i.clone()),
        [] => Err(format!("There is no label called '{want}' in the labels folder")),
        _ => Err(format!("Several labels are called '{want}'. Add the folder, for example '{}'", full(hits[0]))),
    }
}

/// Only one job at a time, so jobs from two places do not mix.
static PRINTING: Mutex<()> = Mutex::new(());

/// Print a label file by name.
pub fn print_ticket(offer: &Offer, t: &Ticket) -> Result<PrintRecord, String> {
    print_tracked(offer, t, "").map(|(r, _)| r)
}

/// The same, and return the value called `track` (empty = none) of every
/// label, one list per record.
pub fn print_tracked(offer: &Offer, t: &Ticket, track: &str) -> Result<(PrintRecord, Vec<Vec<String>>), String> {
    let printer = find_printer(offer, &t.printer)?.clone();
    print_on(offer, t, track, printer)
}

/// The same on a printer that the caller chose; `t.printer` is not used.
pub(crate) fn print_on(offer: &Offer, t: &Ticket, track: &str, printer: Printer) -> Result<(PrintRecord, Vec<Vec<String>>), String> {
    let item = label_file(offer, &t.label)?;
    let (label, version) = crate::versions::for_print(offer.labels_dir.as_deref(), std::path::Path::new(&item.path), offer.approval)?;
    let mut run = RunRequest { label, version, by: t.by.clone(), inputs: t.values.clone(), quantity: t.quantity.max(1), records: t.records.clone(), ..Default::default() };
    let total = api::run_total(&run);
    if total == 0 || total > api::MAX_RUN {
        return Err(format!("A print run must have between 1 and {} labels", api::MAX_RUN));
    }
    if let Some(weigh) = &offer.route().weigh {
        api::fill_weights(&mut run, weigh)?;
    }
    // Find mistakes in the data before counter numbers are used up.
    run.counters = api::peek_counters(&offer.counter_dir, &run.label)?;
    api::render_run(&run)?;
    let _one = PRINTING.lock().unwrap_or_else(|e| e.into_inner());
    run.at = Some(api::time_now());
    if !track.is_empty() {
        api::run_numbers(&run, track)?;
    }
    run.counters = api::reserve_counters(&offer.counter_dir, &run.label, total as u32)?;
    let numbers = if track.is_empty() { Vec::new() } else { api::run_numbers(&run, track)? };
    let rec = crate::queue::print(&offer.route(), &DirectRequest { run, printer }, &item.path, "")?;
    Ok((rec, numbers))
}

// ---------- server ----------

/// A running share; stops when dropped.
pub struct Server {
    stop: Arc<AtomicBool>,
    pub port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake the accept call.
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_millis(300));
    }
}

/// Start sharing. `offer` is asked again for every request, so changed
/// settings apply at once.
pub fn serve(addr: &str, offer: impl Fn() -> Offer + Send + Sync + 'static) -> Result<Server, String> {
    let l = TcpListener::bind(addr).map_err(|e| format!("Cannot share printers on {addr}: {e}"))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let (stopped, offer) = (stop.clone(), Arc::new(offer));
    std::thread::spawn(move || {
        for s in l.incoming() {
            if stopped.load(Ordering::Relaxed) {
                break;
            }
            let (Ok(s), offer) = (s, offer.clone()) else { continue };
            std::thread::spawn(move || {
                let _ = answer(s, &*offer);
            });
        }
    });
    Ok(Server { stop, port })
}

fn answer(mut s: TcpStream, offer: &dyn Fn() -> Offer) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut r = BufReader::new(s.try_clone()?);
    let (status, kind, body) = match read_request(&mut r, offer) {
        Ok(Reply::Page) => ("200 OK", PAGE_HEAD, PAGE.to_string()),
        Ok(Reply::Json(v)) => ("200 OK", "application/json", v.to_string()),
        Err((status, e)) => (status, "application/json", json!({ "error": e }).to_string()),
    };
    write!(s, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}", body.len())?;
    s.flush()
}

type Refusal = (&'static str, String);

enum Reply {
    Json(Value),
    /// The page for phones and browsers.
    Page,
}

/// The page that prints from a phone or a browser. It holds no secrets: it
/// asks for the access key and sends it with every request, like any other
/// program.
const PAGE: &str = include_str!("phone.html");
/// The page may run its own script and nothing from elsewhere, and no other
/// site may show it in a frame.
const PAGE_HEAD: &str = "text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer";

/// What the page asks for: a form by name, or a label on its own.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Screen {
    form: String,
    label: String,
    values: HashMap<String, String>,
    quantity: u32,
    printer: String,
    /// The name the person gave, for the print history.
    by: String,
    /// A label with a data source: the record to print, as it was found.
    record: Option<Vec<String>>,
    /// What to find among the records.
    text: String,
}

impl Screen {
    fn read(body: &[u8]) -> Result<Screen, Refusal> {
        serde_json::from_slice(body).map_err(|e| ("400 Bad Request", format!("Not a request for a label or a form: {e}")))
    }
    fn form(&self, offer: &Offer) -> Result<crate::form::Form, Refusal> {
        let f = if self.form.trim().is_empty() { crate::form::of_label(offer, &self.label) } else { crate::form::named(offer, &self.form) };
        let f = f.map_err(|e| ("422 Unprocessable Content", e))?;
        match f.mistakes().first() {
            Some(m) => Err(("422 Unprocessable Content", format!("This form cannot be used yet. {m}"))),
            None => Ok(f),
        }
    }
    /// The records of the data source of a label on its own, if it has one,
    /// read not longer than `max_age` ago.
    fn rows(&self, offer: &Offer, max_age: Duration) -> Result<Option<(crate::DataSource, Arc<crate::records::Rows>)>, Refusal> {
        let failed = |e: String| ("422 Unprocessable Content", e);
        if !self.form.trim().is_empty() {
            return Ok(None);
        }
        let Some(src) = crate::form::source_of(offer, &self.label).map_err(failed)? else { return Ok(None) };
        let route = offer.route();
        let read = route.records.as_ref().ok_or_else(|| failed("This computer cannot read data sources".into()))?;
        let rows = crate::records::rows(read, &src, max_age).map_err(|e| failed(format!("The data of this label cannot be read: {e}")))?;
        Ok(Some((src, rows)))
    }
    /// The record to print: none for a label without a data source, or why
    /// the one that was asked for cannot be printed.
    fn pick(&self, offer: &Offer, max_age: Duration) -> Result<Result<Option<crate::form::Record>, String>, Refusal> {
        let Some((src, rows)) = self.rows(offer, max_age)? else { return Ok(Ok(None)) };
        let Some(row) = &self.record else { return Ok(Err("Find the record first".into())) };
        // Only a record that is in the data now: not what the page remembers.
        if !rows.rows.contains(row) {
            return Ok(Err("This record has changed or is gone. Find it again".into()));
        }
        Ok(match crate::records::copies(&rows.columns, row, &src.quantity_column, self.quantity.max(1)) {
            Ok(0) => Err("The quantity of this record is 0".into()),
            Ok(copies) => Ok(Some(crate::form::Record { values: rows.record(row), copies })),
            Err(e) => Err(e),
        })
    }
    fn by(&self) -> String {
        let who: String = self.by.chars().filter(|c| !c.is_control()).take(40).collect();
        if who.trim().is_empty() { "Phone or browser".into() } else { format!("{} (phone or browser)", who.trim()) }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WeighNow {
    scale: String,
    unit: String,
    decimals: Option<u32>,
}

fn read_request(r: &mut impl BufRead, offer: &dyn Fn() -> Offer) -> Result<Reply, Refusal> {
    let bad = |e: &str| ("400 Bad Request", e.to_string());
    let mut head = r.take(32 * 1024);
    let mut line = String::new();
    head.read_line(&mut line).map_err(|e| bad(&e.to_string()))?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").split('?').next().unwrap_or("").to_string());
    let (mut len, mut key) = (0usize, String::new());
    loop {
        let mut h = String::new();
        if head.read_line(&mut h).map_err(|e| bad(&e.to_string()))? == 0 {
            return Err(bad("Incomplete request"));
        }
        if h.trim().is_empty() {
            break;
        }
        if let Some((name, v)) = h.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => len = v.trim().parse().map_err(|_| bad("Bad length"))?,
                "authorization" => key = v.trim().strip_prefix("Bearer ").unwrap_or("").trim().to_string(),
                _ => {}
            }
        }
    }
    if method == "GET" && matches!(path.as_str(), "/" | "/index.html") {
        return Ok(Reply::Page);
    }
    let offer = offer();
    // The key comes first: nothing else is answered, or read, without it.
    if offer.key.is_empty() || !same(&key, &offer.key) {
        // Slows down guessing.
        std::thread::sleep(Duration::from_millis(500));
        return Err(("401 Unauthorized", "Wrong or missing access key".into()));
    }
    if len > MAX_BODY {
        return Err(("413 Content Too Large", "The print job is too large to send".into()));
    }
    let mut body = Vec::new();
    r.take(len as u64).read_to_end(&mut body).map_err(|e| bad(&e.to_string()))?;
    if body.len() != len {
        return Err(bad("Incomplete request"));
    }
    fn out(v: impl Serialize) -> Result<Value, Refusal> {
        serde_json::to_value(v).map_err(|e| ("500 Internal Server Error", e.to_string()))
    }
    let failed = |e: String| ("422 Unprocessable Content", e);
    let answer: Result<Value, Refusal> = match (method.as_str(), path.as_str()) {
        ("GET", "/api/status") => Ok(json!({ "app": "LabelForge", "version": env!("CARGO_PKG_VERSION") })),
        ("GET", "/api/printers") => Ok(offer.printers.iter().filter(|p| p.connection != "remote").map(|p| json!({ "name": p.name, "dpi": p.dpi, "model": p.model, "language": p.language })).collect()),
        ("GET", "/api/labels") => {
            let items = offer.labels_dir.as_ref().map(|d| crate::library::labels(d)).transpose().map_err(failed)?.unwrap_or_default();
            Ok(items.iter().map(|i| json!({ "name": i.name, "folder": i.group })).collect())
        }
        ("POST", "/api/print") => {
            let mut t: Ticket = serde_json::from_slice(&body).map_err(|e| bad(&format!("Not a print request: {e}")))?;
            t.by = "Another program".into();
            out(print_ticket(&offer, &t).map_err(failed)?)
        }
        ("POST", "/api/run") => {
            let j: SharedRun = serde_json::from_slice(&body).map_err(|e| bad(&format!("Not a print run: {e}")))?;
            let printer = find_printer(&offer, &j.printer).map_err(failed)?.clone();
            // Pictures on disk belong to the computer that asked; it sends them inside the run.
            if j.run.label.objects.iter().any(|o| matches!(&o.kind, crate::Kind::Image { path, .. } if !path.is_empty())) {
                return Err(failed("Labels with picture files cannot be printed on a shared printer yet".into()));
            }
            let _one = PRINTING.lock().unwrap_or_else(|e| e.into_inner());
            out(crate::queue::print(&offer.route(), &DirectRequest { run: j.run, printer }, "", "").map_err(failed)?)
        }
        // For the page: a form, or a label on its own, as a screen to fill in.
        ("GET", "/api/forms") => {
            let items = offer.labels_dir.as_ref().map(|d| crate::form::list(d)).transpose().map_err(failed)?.unwrap_or_default();
            Ok(items.iter().map(|i| json!({ "name": i.name, "folder": i.group })).collect())
        }
        ("POST", "/api/screen") => {
            let q = Screen::read(&body)?;
            let mut screen = out(q.form(&offer)?)?;
            // A label with a data source: read it now, so that the screen starts with today's records.
            if let Some((_, rows)) = q.rows(&offer, Duration::ZERO)? {
                screen["find"] = json!({ "columns": rows.columns, "records": rows.rows.len() });
            }
            Ok(screen)
        }
        ("POST", "/api/screen/find") => {
            let q = Screen::read(&body)?;
            let (_, rows) = q.rows(&offer, crate::records::FRESH)?.ok_or_else(|| failed("There are no records to find: this is not a label with a data source".into()))?;
            out(crate::records::find(&rows, &q.text, 8))
        }
        ("POST", "/api/screen/preview") => {
            let q = Screen::read(&body)?;
            let record = q.pick(&offer, Duration::MAX)?;
            out(crate::form::preview(&offer, &q.form(&offer)?, &q.values, q.quantity, record.as_ref().map(Option::as_ref).map_err(Clone::clone)))
        }
        ("POST", "/api/screen/print") => {
            let q = Screen::read(&body)?;
            let record = q.pick(&offer, crate::records::FRESH)?;
            out(crate::form::print(&offer, &q.form(&offer)?, &q.values, q.quantity, &q.printer, &q.by(), record.as_ref().map(Option::as_ref).map_err(Clone::clone)).map_err(failed)?)
        }
        ("POST", "/api/weigh") => {
            let w: WeighNow = serde_json::from_slice(&body).map_err(|e| bad(&format!("Not a request to weigh: {e}")))?;
            let route = offer.route();
            let weigh = route.weigh.as_ref().ok_or_else(|| failed("No scale is set up on this computer (Settings > Scales)".into()))?;
            let text = weigh(&w.scale).and_then(|r| r.text(&w.unit, w.decimals.map_or(-1, |d| d as i32))).map_err(failed)?;
            Ok(json!({ "text": text }))
        }
        _ => Err(("404 Not Found", "Unknown request".into())),
    };
    answer.map(Reply::Json)
}

/// Compare without giving away how much of the key was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// A new access key.
pub fn new_key() -> Result<String, String> {
    let mut b = [0u8; 20];
    getrandom::fill(&mut b).map_err(|e| format!("No random numbers: {e}"))?;
    // Letters and digits that are not mistaken for each other.
    const SET: &[u8; 32] = b"abcdefghjkmnpqrstuvwxyz23456789A";
    let s: String = b.iter().map(|v| SET[(v % 32) as usize] as char).collect();
    Ok(s.as_bytes().chunks(5).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-"))
}

// ---------- client ----------

#[derive(Serialize, Deserialize)]
struct SharedRun {
    printer: String,
    run: RunRequest,
}

/// Ask another LabelForge. `p` holds its address and access key.
pub fn request(p: &Printer, method: &str, path: &str, body: Option<&[u8]>) -> Result<Value, String> {
    let port = if p.port == 0 { PORT } else { p.port };
    let who = format!("LabelForge on {}:{port}", p.host.trim());
    let mut s = crate::printer::connect(&p.host, port, Duration::from_secs(5)).map_err(|_| format!("Cannot reach {who}. Check that it is running and shares its printers."))?;
    // Long runs take a while to print on the other side.
    s.set_read_timeout(Some(Duration::from_secs(600))).ok();
    s.set_write_timeout(Some(Duration::from_secs(60))).ok();
    let body = body.unwrap_or(&[]);
    let head = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", p.host.trim(), p.key.trim(), body.len());
    if head.matches("\r\n").count() != 7 {
        return Err("The address or access key has a line break in it".into());
    }
    // A refusal can arrive before everything is sent, so read the answer anyway.
    let sent = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).and_then(|_| s.flush());
    let mut reply = Vec::new();
    let got = s.take(MAX_BODY as u64).read_to_end(&mut reply);
    let text = String::from_utf8_lossy(&reply);
    let Some((top, json)) = text.split_once("\r\n\r\n") else {
        return Err(format!("{who} did not answer: {}", sent.err().or(got.err()).map_or("connection closed".into(), |e| e.to_string())));
    };
    let v: Value = serde_json::from_str(json).map_err(|_| format!("{who} gave an answer LabelForge does not understand"))?;
    if top.split_whitespace().nth(1) == Some("200") {
        Ok(v)
    } else {
        Err(format!("{who}: {}", v["error"].as_str().unwrap_or("refused")))
    }
}

/// Names of the printers another LabelForge shares.
pub fn printers(p: &Printer) -> Result<Vec<Value>, String> {
    serde_json::from_value(request(p, "GET", "/api/printers", None)?).map_err(|e| e.to_string())
}

/// Print a run on another LabelForge's printer (named in `queue`).
pub fn print(req: &DirectRequest) -> Result<PrintRecord, String> {
    let body = serde_json::to_vec(&SharedRun { printer: req.printer.queue.clone(), run: req.run.clone() }).map_err(|e| e.to_string())?;
    let rec: PrintRecord = serde_json::from_value(request(&req.printer, "POST", "/api/run", Some(&body))?).map_err(|e| e.to_string())?;
    // The stored run and file name belong to the other computer.
    Ok(PrintRecord { printer: req.printer.name.clone(), job: String::new(), file: String::new(), ..rec })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_printers_and_prints_tickets() {
        let dir = std::env::temp_dir().join(format!("lf-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels/Stores")).unwrap();
        let mut label = crate::Label::from_json(include_str!("../../../examples/part-tag.lfl")).unwrap();
        label.variables.push(crate::Variable { name: "bin".into(), source: crate::VarSource::Global { counter: "bin".into(), pattern: "B{SEQ:000}".into(), step: 1, reset: String::new() } });
        std::fs::write(dir.join("labels/Stores/Part tag.lfl"), label.to_json()).unwrap();

        // The printer behind the sharing computer.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let raw = Printer { name: "Godex".into(), host: "127.0.0.1".into(), port: l.local_addr().unwrap().port(), dpi: 203, ..Default::default() };
        let printed = std::thread::spawn(move || {
            (0..2).map(|_| { let mut v = String::new(); l.accept().unwrap().0.read_to_string(&mut v).unwrap(); v }).collect::<Vec<_>>()
        });
        let key = new_key().unwrap();
        assert_eq!((key.len(), key == new_key().unwrap()), (23, false));
        let hop = Printer { name: "Elsewhere".into(), connection: "remote".into(), ..Default::default() };
        let offer = Offer { key: key.clone(), printers: vec![raw, hop], history_dir: dir.join("there"), counter_dir: dir.join("counters"), labels_dir: Some(dir.join("labels")), ..Default::default() };
        let server = serve("127.0.0.1:0", move || offer.clone()).unwrap();

        let far = Printer { name: "Godex (shop)".into(), connection: "remote".into(), host: "127.0.0.1".into(), port: server.port, queue: "Godex".into(), key, ..Default::default() };
        let names: Vec<_> = printers(&far).unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["Godex"], "printers of a third computer are not passed on");
        for wrong in ["", "nope"] {
            assert!(printers(&Printer { key: wrong.into(), ..far.clone() }).unwrap_err().contains("access key"));
        }

        // Another LabelForge.
        let run = RunRequest { label: label.clone(), quantity: 3, counters: [("bin".to_string(), 7)].into(), ..Default::default() };
        let rec = api::print_and_log(&dir.join("here"), &DirectRequest { run: run.clone(), printer: far.clone() }, "mine.lfl", "").unwrap();
        assert_eq!((rec.count, rec.printer.as_str(), rec.file.as_str()), (3, "Godex (shop)", "mine.lfl"));
        assert_eq!(rec.last["bin"], "B009");
        assert!(api::load_job(&dir.join("here"), &rec.job).is_ok());

        // Another program.
        let post = |t: Value| request(&far, "POST", "/api/print", Some(t.to_string().as_bytes()));
        let r = post(json!({ "label": "part tag", "quantity": 2 })).unwrap();
        assert_eq!((r["count"].as_u64(), r["last"]["bin"].as_str()), (Some(2), Some("B002")));
        assert_eq!(crate::counters::peek(&dir.join("counters"), "bin").unwrap(), 3);
        for (t, why) in [(json!({ "label": "../x" }), "no label called"), (json!({ "label": "part tag", "printer": "Elsewhere" }), "no printer called"), (json!([1]), "Not a print request")] {
            assert!(post(t).unwrap_err().contains(why));
        }
        assert!(request(&far, "GET", "/api/nothing", None).is_err());
        assert_eq!(crate::counters::peek(&dir.join("counters"), "bin").unwrap(), 3, "failed requests use no numbers");
        let printed = printed.join().unwrap();
        assert_eq!((printed[0].matches("^XA").count(), printed[1].matches("^XA").count()), (3, 2));

        let port = server.port;
        drop(server);
        std::thread::sleep(Duration::from_millis(100));
        assert!(printers(&Printer { port, ..far }).unwrap_err().contains("Cannot reach"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A browser: the status line, the headers and the body of the answer.
    fn browse(port: u16, method: &str, path: &str, key: &str, body: &str) -> (String, String, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {key}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut all = String::new();
        s.read_to_string(&mut all).unwrap();
        let (head, body) = all.split_once("\r\n\r\n").unwrap();
        let (status, headers) = head.split_once("\r\n").unwrap();
        (status.to_string(), headers.to_string(), body.to_string())
    }

    #[test]
    fn a_phone_or_browser_prints_labels_and_forms() {
        use crate::form::{Field, Form, Part};
        let dir = std::env::temp_dir().join(format!("lf-phone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels/Stores")).unwrap();
        let prompt = |name: &str, required| crate::Variable { name: name.into(), source: crate::VarSource::Prompt { prompt: "Part number".into(), default: String::new(), rules: crate::model::InputRules { required, options: if required { vec![] } else { vec!["OK".into(), "Hold".into()] }, ..Default::default() } } };
        let tag = crate::Label { name: "Part tag".into(), variables: vec![prompt("part", true), prompt("result", false)], ..Default::default() };
        std::fs::write(dir.join("labels/Stores/Part tag.lfl"), tag.to_json()).unwrap();
        let listed = crate::Label { name: "From a list".into(), data_source: Some(crate::DataSource { kind: "csv".into(), ..Default::default() }), ..Default::default() };
        std::fs::write(dir.join("labels/From a list.lfl"), listed.to_json()).unwrap();
        let form = Form {
            name: "Goods in".into(),
            labels: vec![Part { label: "Part tag".into(), copies: "2".into(), ..Default::default() }],
            fields: vec![Field { name: "part".into(), caption: "Part".into(), upper: true, required: true, ..Default::default() }],
            ..Default::default()
        };
        std::fs::write(dir.join("labels/Goods in.lff"), form.to_json()).unwrap();
        std::fs::write(dir.join("labels/Unfinished.lff"), Form { name: "Unfinished".into(), ..Default::default() }.to_json()).unwrap();

        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let raw = Printer { name: "Godex".into(), host: "127.0.0.1".into(), port: l.local_addr().unwrap().port(), dpi: 203, ..Default::default() };
        std::thread::spawn(move || l.incoming().flatten().for_each(|mut c| { let _ = c.read_to_end(&mut Vec::new()); }));
        let key = new_key().unwrap();
        let offer = Offer { key: key.clone(), printers: vec![raw], history_dir: dir.join("history"), counter_dir: dir.join("counters"), labels_dir: Some(dir.join("labels")), ..Default::default() };
        let server = serve("127.0.0.1:0", move || offer.clone()).unwrap();
        let get = |path: &str| browse(server.port, "GET", path, &key, "");
        let post = |path: &str, body: Value| { let (status, _, text) = browse(server.port, "POST", path, &key, &body.to_string()); (status, serde_json::from_str::<Value>(&text).unwrap()) };

        // The page itself needs no key and has none in it; everything else does.
        let (status, headers, page) = browse(server.port, "GET", "/", "", "");
        assert_eq!(status, "HTTP/1.1 200 OK");
        assert!(headers.contains("text/html") && headers.contains("frame-ancestors 'none'") && headers.contains("no-store"), "{headers}");
        assert!(page.starts_with("<!doctype html>") && page.contains("<title>LabelForge</title>") && !page.contains(&key));
        for path in ["/api/forms", "/api/labels", "/phone.html", "/../labels/Goods%20in.lff"] {
            assert_eq!(browse(server.port, "GET", path, "", "").0, "HTTP/1.1 401 Unauthorized", "{path}");
        }
        assert_eq!(browse(server.port, "POST", "/api/screen/print", "wrong", "{}").0, "HTTP/1.1 401 Unauthorized");

        // What there is to print.
        assert_eq!(serde_json::from_str::<Value>(&get("/api/forms").2).unwrap(), json!([{ "name": "Goods in", "folder": "" }, { "name": "Unfinished", "folder": "" }]));
        // A label on its own comes as a form of its questions.
        let (status, screen) = post("/api/screen", json!({ "label": "part tag" }));
        assert_eq!(status, "HTTP/1.1 200 OK", "{screen}");
        assert_eq!((screen["name"].as_str(), screen["labels"][0]["label"].as_str(), screen["ask_quantity"].as_bool()), (Some("Part tag"), Some("Stores/Part tag"), Some(true)));
        assert_eq!(screen["fields"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap(), f["kind"].as_str().unwrap(), f["required"].as_bool().unwrap())).collect::<Vec<_>>(), [("part", "text", true), ("result", "list", false)]);
        assert_eq!(post("/api/screen", json!({ "form": "goods in" })).1["fields"][0]["caption"], "Part");
        for (ask, why) in [(json!({ "label": "From a list" }), "cannot read data sources"), (json!({ "form": "Unfinished" }), "cannot be used yet"), (json!({ "form": "../Goods in" }), "no form called"), (json!({}), "Say which label")] {
            let (status, answer) = post("/api/screen", ask);
            assert!(status.contains("422") && answer["error"].as_str().unwrap().contains(why), "{answer}");
        }

        // The picture, and what is wrong, before anything prints.
        let (_, shown) = post("/api/screen/preview", json!({ "form": "Goods in", "values": { "part": "ab-1" } }));
        assert_eq!((shown[0]["label"].as_str(), shown[0]["copies"].as_u64(), shown[0]["errors"].as_array().map(Vec::len)), (Some("Part tag"), Some(2), Some(0)));
        assert!(shown[0]["svg"].as_str().unwrap().starts_with("<svg"));
        assert_eq!(post("/api/screen/preview", json!({ "label": "Part tag", "quantity": 3 })).1[0]["errors"], json!(["Part number is required"]));

        // Printing, with the name the person gave in the history.
        let (status, done) = post("/api/screen/print", json!({ "form": "Goods in", "values": { "part": "ab-1" }, "printer": "Godex", "by": " Jacob\n" }));
        assert_eq!(status, "HTTP/1.1 200 OK", "{done}");
        assert_eq!((done["text"].as_str(), done["records"][0]["first"]["part"].as_str(), done["records"][0]["by"].as_str()), (Some("Printed 2 labels"), Some("AB-1"), Some("Jacob (phone or browser)")));
        let (_, done) = post("/api/screen/print", json!({ "label": "Stores/Part tag", "values": { "part": "x", "result": "Hold" }, "quantity": 3 }));
        assert_eq!((done["text"].as_str(), done["records"][0]["last"]["result"].as_str(), done["records"][0]["by"].as_str()), (Some("Printed 3 labels"), Some("Hold"), Some("Phone or browser")));
        for (ask, why) in [(json!({ "label": "Part tag" }), "Part number is required"), (json!({ "label": "Part tag", "values": { "part": "x", "result": "Maybe" } }), "not one of the choices"), (json!({ "label": "Part tag", "values": { "part": "x" }, "printer": "Zebra" }), "no printer called")] {
            let (status, answer) = post("/api/screen/print", ask);
            assert!(status.contains("422") && answer["error"].as_str().unwrap().contains(why), "{answer}");
        }
        assert_eq!(api::read_history(&dir.join("history"), 10).len(), 2);
        // No scale on this computer.
        assert_eq!(post("/api/weigh", json!({ "scale": "*" })).1["error"], "No scale is set up on this computer (Settings > Scales)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_phone_finds_a_record_and_prints_it() {
        let dir = std::env::temp_dir().join(format!("lf-phone-records-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels")).unwrap();
        let field = |name: &str, column: &str| crate::Variable { name: name.into(), source: crate::VarSource::Field { column: column.into(), default: String::new() } };
        let ask = crate::Variable { name: "lot".into(), source: crate::VarSource::Prompt { prompt: "Lot".into(), default: String::new(), rules: Default::default() } };
        let source = crate::DataSource { kind: "csv".into(), path: "phone-records-parts.csv".into(), quantity_column: "qty".into(), ..Default::default() };
        let bin = crate::Label { name: "Bin label".into(), variables: vec![field("pn", "part"), field("what", "name"), ask], data_source: Some(source), ..Default::default() };
        std::fs::write(dir.join("labels/Bin label.lfl"), bin.to_json()).unwrap();

        // The data of this computer; it changes while the phone is in use.
        let row = |a: &str, b: &str, c: &str| vec![a.to_string(), b.to_string(), c.to_string()];
        let table = Arc::new(Mutex::new(vec![row("A-100", "Bracket", "2"), row("A-1000", "Bracket, long", "1"), row("B-7", "Shaft", "0")]));
        let (data, reads) = (table.clone(), Arc::new(Mutex::new(0)));
        let count = reads.clone();
        let read: crate::records::Read = Arc::new(move |src| {
            assert_eq!(src.path, "phone-records-parts.csv");
            *count.lock().unwrap() += 1;
            Ok(crate::records::Rows { columns: vec!["part".into(), "name".into(), "qty".into()], rows: data.lock().unwrap().clone() })
        });
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let raw = Printer { name: "Godex".into(), host: "127.0.0.1".into(), port: l.local_addr().unwrap().port(), dpi: 203, ..Default::default() };
        std::thread::spawn(move || l.incoming().flatten().for_each(|mut c| { let _ = c.read_to_end(&mut Vec::new()); }));
        let key = new_key().unwrap();
        let route = crate::queue::Route { records: Some(read), ..crate::queue::Route::plain(&dir.join("history")) };
        let offer = Offer { key: key.clone(), printers: vec![raw], history_dir: dir.join("history"), counter_dir: dir.join("counters"), labels_dir: Some(dir.join("labels")), route: Some(route), ..Default::default() };
        let server = serve("127.0.0.1:0", move || offer.clone()).unwrap();
        let post = |path: &str, body: Value| { let (status, _, text) = browse(server.port, "POST", path, &key, &body.to_string()); (status, serde_json::from_str::<Value>(&text).unwrap()) };

        // The screen says that a record is found first, and reads the data.
        let (status, screen) = post("/api/screen", json!({ "label": "Bin label" }));
        assert_eq!(status, "HTTP/1.1 200 OK", "{screen}");
        assert_eq!(screen["find"], json!({ "columns": ["part", "name", "qty"], "records": 3 }));
        assert_eq!(screen["fields"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect::<Vec<_>>(), ["lot"]);
        // A scan is one record; typing gives a choice. The data is not read again for it.
        let (_, found) = post("/api/screen/find", json!({ "label": "Bin label", "text": "a-100" }));
        assert_eq!((found["one"].as_bool(), found["hits"].clone()), (Some(true), json!([["A-100", "Bracket", "2"]])));
        let (_, found) = post("/api/screen/find", json!({ "label": "Bin label", "text": "brack" }));
        assert_eq!((found["one"].as_bool(), found["total"].as_u64(), found["hits"].as_array().map(Vec::len)), (Some(false), Some(2), Some(2)));
        assert_eq!(*reads.lock().unwrap(), 1);

        // The picture: nothing without a record, then the record's values and its quantity.
        let (_, shown) = post("/api/screen/preview", json!({ "label": "Bin label", "values": { "lot": "L1" }, "quantity": 3 }));
        assert_eq!(shown[0]["errors"], json!(["Find the record first"]));
        let (_, shown) = post("/api/screen/preview", json!({ "label": "Bin label", "values": { "lot": "L1" }, "quantity": 3, "record": ["A-100", "Bracket", "2"] }));
        assert_eq!((shown[0]["copies"].as_u64(), shown[0]["errors"].as_array().map(Vec::len)), (Some(6), Some(0)), "{shown}");

        // Printing: the quantity of the record times how many, with the record and the answer.
        let (status, done) = post("/api/screen/print", json!({ "label": "Bin label", "values": { "lot": "L1" }, "quantity": 3, "record": ["A-100", "Bracket", "2"], "by": "Jacob" }));
        assert_eq!(status, "HTTP/1.1 200 OK", "{done}");
        let first = &done["records"][0]["first"];
        assert_eq!((done["text"].as_str(), first["pn"].as_str(), first["what"].as_str(), first["lot"].as_str()), (Some("Printed 6 labels"), Some("A-100"), Some("Bracket"), Some("L1")));
        // Not printed: no record, a quantity of 0, a record that the page made up or that is gone.
        for (ask, why) in [
            (json!({ "label": "Bin label" }), "Find the record first"),
            (json!({ "label": "Bin label", "record": ["B-7", "Shaft", "0"] }), "The quantity of this record is 0"),
            (json!({ "label": "Bin label", "record": ["Z-1", "Made up", "500"] }), "This record has changed or is gone. Find it again"),
        ] {
            let (status, answer) = post("/api/screen/print", ask);
            assert!(status.contains("422") && answer["error"] == why, "{answer}");
        }
        // Opening the screen again reads the data again: a record that was changed is not printed as it was.
        table.lock().unwrap()[0] = row("A-100", "Bracket", "9");
        assert_eq!(post("/api/screen", json!({ "label": "Bin label" })).0, "HTTP/1.1 200 OK");
        assert_eq!(*reads.lock().unwrap(), 2);
        assert_eq!(post("/api/screen/print", json!({ "label": "Bin label", "record": ["A-100", "Bracket", "2"] })).1["error"], "This record has changed or is gone. Find it again");
        // A label without a data source has nothing to find.
        std::fs::write(dir.join("labels/Plain.lfl"), crate::Label { name: "Plain".into(), ..Default::default() }.to_json()).unwrap();
        assert!(post("/api/screen/find", json!({ "label": "Plain", "text": "x" })).1["error"].as_str().unwrap().contains("not a label with a data source"));
        assert_eq!(post("/api/screen", json!({ "label": "Plain" })).1.get("find"), None);
        assert_eq!(api::read_history(&dir.join("history"), 10).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
