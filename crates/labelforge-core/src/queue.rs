//! What happens when a printer cannot print: its backup printer prints
//! instead, or the job waits here and prints when the printer is back.
//!
//! Only a printer that cannot take the job counts (off, not reachable, not
//! ready). A mistake in the label or its data fails at once, because no
//! printer could print it. A job that stopped half way is never printed
//! again by itself, so that no label comes out twice.
//!
//! Waiting jobs are two files each in the queue folder: `<id>.json` (what
//! waits and why) and `<id>.run.json` (the run, with its numbers and time, so
//! that it prints later exactly as it would have). Printers are kept by name:
//! access keys stay in the keychain.

use crate::api::{self, DirectRequest, Failed, PrintRecord, RunRequest};
use crate::printer::Printer;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A job in the queue.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Waiting {
    pub id: String,
    /// When it was put in the queue.
    pub time: String,
    pub label: String,
    pub file: String,
    /// Name of the printer it waits for.
    pub printer: String,
    /// Labels in the run.
    pub count: u64,
    pub by: String,
    /// Why it did not print, the last time it was tried.
    pub reason: String,
    pub tries: u32,
    /// It cannot print as it is (a mistake in the label, or it stopped half
    /// way) and is not tried again until someone says so.
    pub failed: bool,
    /// Someone was told by email that it waits.
    pub told: bool,
    pub reprint_of: String,
}

/// Something worth telling a person about.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// `failed` (nothing printed and nothing waits), `waiting` (in the
    /// queue), `backup` (the backup printer printed) or `late` (printed
    /// after waiting).
    pub kind: &'static str,
    pub printer: String,
    pub label: String,
    pub count: u64,
    /// Who asked for the print: a user, or the program.
    pub by: String,
    pub text: String,
}

type Find = Arc<dyn Fn(&str) -> Option<Printer> + Send + Sync>;
type Tell = Arc<dyn Fn(&Notice) + Send + Sync>;

/// Where runs go on this computer.
#[derive(Clone)]
pub struct Route {
    pub history: PathBuf,
    /// Folder for waiting jobs; empty = jobs never wait.
    pub queue: PathBuf,
    /// A printer of this computer by its name, ready to print on.
    pub find: Find,
    pub notice: Tell,
    /// Reads a scale of this computer; `None` = it has none.
    pub weigh: Option<api::Weigh>,
    /// Reads the data source of a label with the connections of this
    /// computer; `None` = it cannot.
    pub records: Option<crate::records::Read>,
}

impl Route {
    /// Prints, and nothing else: no backup printers, no queue.
    pub fn plain(history: &Path) -> Route {
        Route { history: history.into(), queue: PathBuf::new(), find: Arc::new(|_| None), notice: Arc::new(|_| {}), weigh: None, records: None }
    }
}

/// One at a time, so that no waiting job prints twice.
static QUEUE: Mutex<()> = Mutex::new(());

fn info_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn run_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.run.json"))
}

fn valid(id: &str) -> Result<(), String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Err("No such job in the queue".into());
    }
    Ok(())
}

fn write(dir: &Path, w: &Waiting) -> Result<(), String> {
    let tmp = dir.join(format!("{}.tmp", w.id));
    std::fs::write(&tmp, serde_json::to_vec_pretty(w).unwrap()).and_then(|_| std::fs::rename(&tmp, info_path(dir, &w.id))).map_err(|e| format!("Print queue: {e}"))
}

/// Put a run in the queue.
fn add(dir: &Path, mut w: Waiting, run: &RunRequest) -> Result<Waiting, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Print queue: {e}"))?;
    let json = serde_json::to_vec(run).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    for n in 0..100 {
        w.id = format!("{stamp}-{n:02}");
        match std::fs::OpenOptions::new().write(true).create_new(true).open(run_path(dir, &w.id)) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, &json).map_err(|e| format!("Print queue: {e}"))?;
                write(dir, &w)?;
                return Ok(w);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Print queue: {e}")),
        }
    }
    Err("The print queue is busy".into())
}

/// The waiting jobs, oldest first.
pub fn list(dir: &Path) -> Vec<Waiting> {
    if dir.as_os_str().is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Waiting> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && !p.to_string_lossy().ends_with(".run.json"))
        .filter_map(|p| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok())
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn load_run(dir: &Path, id: &str) -> Result<RunRequest, String> {
    let text = std::fs::read_to_string(run_path(dir, id)).map_err(|_| "The waiting job's data is gone".to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("The waiting job is damaged: {e}"))
}

fn forget(dir: &Path, id: &str) {
    let _ = std::fs::remove_file(info_path(dir, id));
    let _ = std::fs::remove_file(run_path(dir, id));
}

/// Take a job out of the queue without printing it.
pub fn remove(dir: &Path, id: &str) -> Result<(), String> {
    valid(id)?;
    let _one = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if !info_path(dir, id).exists() {
        return Err("That job is no longer in the queue".into());
    }
    forget(dir, id);
    Ok(())
}

/// Note that someone was told about these waiting jobs.
pub fn told(dir: &Path, ids: &[String]) {
    let _one = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    for mut w in list(dir).into_iter().filter(|w| ids.contains(&w.id)) {
        w.told = true;
        let _ = write(dir, &w);
    }
}

/// Let a job wait for another printer, or try a failed one again.
pub fn redirect(dir: &Path, id: &str, printer: &str) -> Result<(), String> {
    valid(id)?;
    let _one = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = list(dir).into_iter().find(|w| w.id == id).ok_or("That job is no longer in the queue")?;
    if !printer.is_empty() {
        w.printer = printer.into();
    }
    w.failed = false;
    write(dir, &w)
}

fn name(p: &Printer) -> &str {
    if p.name.is_empty() { "The printer" } else { &p.name }
}

/// Print on the printer or, when it cannot take the job, on its backup.
fn attempt(route: &Route, req: &DirectRequest) -> Result<PrintRecord, Failed> {
    let first = match api::try_direct(req) {
        Err(f) if f.printer && !f.sent => f,
        other => return other,
    };
    let p = &req.printer;
    let backup = Some(p.backup.trim()).filter(|b| !b.is_empty() && !b.eq_ignore_ascii_case(&p.name)).and_then(|b| (route.find)(b));
    let Some(backup) = backup else { return Err(first) };
    match api::try_direct(&DirectRequest { run: req.run.clone(), printer: backup.clone() }) {
        Ok(mut rec) => {
            rec.note = format!("{} could not print, so {} did. {}", name(p), name(&backup), first.message);
            (route.notice)(&Notice { kind: "backup", printer: p.name.clone(), label: rec.label.clone(), count: rec.count, by: req.run.by.clone(), text: rec.note.clone() });
            Ok(rec)
        }
        // The backup printer is off as well: the job waits for its own printer.
        Err(f) if f.printer && !f.sent => Err(Failed { message: format!("{} Its backup printer {}: {}", first.message, name(&backup), f.message), ..first }),
        Err(f) => Err(f),
    }
}

fn notice_of(kind: &'static str, w: &Waiting, text: String) -> Notice {
    Notice { kind, printer: w.printer.clone(), label: w.label.clone(), count: w.count, by: w.by.clone(), text }
}

/// A shared printer's own computer may have kept the job waiting. Here the
/// job is then done: the history says where it is, and the answer still says
/// that it waits.
fn handed_on(rec: &mut PrintRecord) -> String {
    let there = std::mem::take(&mut rec.waiting);
    if !there.is_empty() {
        let said = format!("Sent to the computer that shares the printer, where it waits for the printer. {there}");
        rec.note = if rec.note.is_empty() { said } else { format!("{} {said}", rec.note) };
    }
    there
}

/// Print a run and put it in the history. When the printer cannot take it,
/// its backup printer prints, or the job waits (the record then says why in
/// [`PrintRecord::waiting`]), or this fails.
pub fn print(route: &Route, req: &DirectRequest, file: &str, reprint_of: &str) -> Result<PrintRecord, String> {
    let mut req = req.clone();
    if req.run.at.is_none() {
        req.run.at = Some(api::time_now());
    }
    if let Some(weigh) = &route.weigh {
        api::fill_weights(&mut req.run, weigh)?;
    }
    let p = &req.printer;
    let holds = p.hold && !route.queue.as_os_str().is_empty();
    let waiting = |reason: String| Waiting {
        time: api::time_now(),
        label: req.run.label.name.clone(),
        file: file.into(),
        printer: p.name.clone(),
        count: req.run.only.map_or(api::run_total(&req.run), |(a, b)| b + 1 - a),
        by: req.run.by.clone(),
        reason,
        reprint_of: reprint_of.into(),
        ..Default::default()
    };
    let queued = |w: Waiting| PrintRecord { time: w.time, label: w.label, file: w.file, printer: w.printer, count: w.count, by: w.by, version: req.run.version.clone(), waiting: w.reason, ..Default::default() };
    // Jobs already waiting for this printer go first.
    if holds && list(&route.queue).iter().any(|w| w.printer == p.name && !w.failed) {
        let w = add(&route.queue, waiting("Other jobs for this printer are waiting".into()), &req.run)?;
        let done = retry(route, None).into_iter().find(|(x, _)| x.id == w.id);
        return match done {
            Some((_, Ok(rec))) => Ok(rec),
            Some((_, Err(e))) => Err(e),
            None => {
                let w = list(&route.queue).into_iter().find(|x| x.id == w.id).unwrap_or(w);
                Ok(queued(w))
            }
        };
    }
    match attempt(route, &req) {
        Ok(mut rec) => {
            rec.file = file.into();
            let there = handed_on(&mut rec);
            let mut rec = api::finish(&route.history, rec, &req.run, reprint_of)?;
            rec.waiting = there;
            Ok(rec)
        }
        Err(f) if f.printer && !f.sent && holds => {
            let w = add(&route.queue, waiting(f.message), &req.run)?;
            (route.notice)(&notice_of("waiting", &w, w.reason.clone()));
            Ok(queued(w))
        }
        Err(f) => {
            let message = if f.sent { format!("{} Part of the run had already been sent to the printer: print the rest with \"Only labels\".", f.message) } else { f.message };
            (route.notice)(&Notice { kind: "failed", printer: p.name.clone(), label: req.run.label.name.clone(), count: 0, by: req.run.by.clone(), text: message.clone() });
            Err(message)
        }
    }
}

/// Try the waiting jobs once, oldest first, and say what became of each one
/// that printed or failed for good. Jobs of one printer keep their order:
/// behind a job that still waits, the later ones wait too. With `only`, that
/// job is tried even if it had failed.
pub fn retry(route: &Route, only: Option<&str>) -> Vec<(Waiting, Result<PrintRecord, String>)> {
    let _one = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    let mut blocked: Vec<String> = Vec::new();
    for mut w in list(&route.queue) {
        if (w.failed && only != Some(&w.id)) || blocked.contains(&w.printer) {
            continue;
        }
        let wait = |w: &mut Waiting, reason: String| {
            w.reason = reason;
            w.tries += 1;
            let _ = write(&route.queue, w);
        };
        let Some(printer) = (route.find)(&w.printer) else {
            blocked.push(w.printer.clone());
            let gone = format!("The printer '{}' is no longer set up", w.printer);
            wait(&mut w, gone);
            continue;
        };
        let run = match load_run(&route.queue, &w.id) {
            Ok(r) => r,
            Err(e) => {
                w.failed = true;
                wait(&mut w, e.clone());
                out.push((w, Err(e)));
                continue;
            }
        };
        match attempt(route, &DirectRequest { run: run.clone(), printer }) {
            Ok(mut rec) => {
                rec.file = w.file.clone();
                let late = format!("Waited for the printer since {}.", w.time);
                rec.note = if rec.note.is_empty() { late } else { format!("{late} {}", rec.note) };
                forget(&route.queue, &w.id);
                if handed_on(&mut rec).is_empty() {
                    (route.notice)(&notice_of("late", &w, rec.note.clone()));
                }
                out.push((w.clone(), api::finish(&route.history, rec, &run, &w.reprint_of)));
            }
            Err(f) if f.printer && !f.sent => {
                blocked.push(w.printer.clone());
                wait(&mut w, f.message);
            }
            Err(f) => {
                // Not the printer's fault, or half printed: a person has to look.
                w.failed = true;
                let message = if f.sent { format!("{} Part of the run had already been sent to the printer.", f.message) } else { f.message };
                wait(&mut w, message.clone());
                (route.notice)(&notice_of("failed", &w, message.clone()));
                out.push((w, Err(message)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Label;
    use std::io::Read;
    use std::net::TcpListener;

    fn part_tag() -> Label {
        Label::from_json(include_str!("../../../examples/part-tag.lfl")).unwrap()
    }

    /// A port where nothing listens.
    fn dead_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    /// A printer that keeps the jobs it gets.
    fn printer(jobs: usize) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        (port, std::thread::spawn(move || (0..jobs).map(|_| { let mut v = String::new(); l.accept().unwrap().0.read_to_string(&mut v).unwrap(); v }).collect()))
    }

    fn zpl(name: &str, port: u16) -> Printer {
        Printer { name: name.into(), host: "127.0.0.1".into(), port, dpi: 203, ..Default::default() }
    }

    struct Shop {
        dir: PathBuf,
        printers: Arc<Mutex<Vec<Printer>>>,
        notices: Arc<Mutex<Vec<Notice>>>,
    }

    impl Shop {
        fn new(name: &str, printers: Vec<Printer>) -> Shop {
            let dir = std::env::temp_dir().join(format!("lf-queue-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Shop { dir, printers: Arc::new(Mutex::new(printers)), notices: Default::default() }
        }

        fn route(&self) -> Route {
            let (printers, notices) = (self.printers.clone(), self.notices.clone());
            Route {
                history: self.dir.join("history"),
                queue: self.dir.join("queue"),
                find: Arc::new(move |n| printers.lock().unwrap().iter().find(|p| p.name == n).cloned()),
                notice: Arc::new(move |n| notices.lock().unwrap().push(n.clone())),
                weigh: None,
                records: None,
            }
        }

        fn print(&self, printer: &str, quantity: u32) -> Result<PrintRecord, String> {
            let printer = self.printers.lock().unwrap().iter().find(|p| p.name == printer).cloned().unwrap();
            print(&self.route(), &DirectRequest { run: RunRequest { label: part_tag(), quantity, by: "Dan".into(), ..Default::default() }, printer }, "tag.lfl", "")
        }

        fn kinds(&self) -> Vec<&'static str> {
            self.notices.lock().unwrap().iter().map(|n| n.kind).collect()
        }
    }

    impl Drop for Shop {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn the_backup_printer_prints_instead() {
        let (port, got) = printer(1);
        let shop = Shop::new("backup", vec![Printer { backup: "Spare".into(), ..zpl("Main", dead_port()) }, zpl("Spare", port)]);
        let rec = shop.print("Main", 2).unwrap();
        assert_eq!((rec.printer.as_str(), rec.count, rec.waiting.as_str()), ("Spare", 2, ""));
        assert!(rec.note.starts_with("Main could not print, so Spare did. Cannot reach printer"), "{}", rec.note);
        assert_eq!(got.join().unwrap()[0].matches("^XA").count(), 2);
        assert_eq!(api::read_history(&shop.dir.join("history"), 5), vec![rec]);
        assert_eq!(shop.kinds(), ["backup"]);
    }

    #[test]
    fn a_shared_printer_keeps_the_job_on_its_own_computer() {
        let there = Shop::new("there", vec![Printer { hold: true, ..zpl("Main", dead_port()) }]);
        let key = crate::remote::new_key().unwrap();
        let offer = crate::remote::Offer { key: key.clone(), printers: there.printers.lock().unwrap().clone(), history_dir: there.dir.join("history"), route: Some(there.route()), ..Default::default() };
        let server = crate::remote::serve("127.0.0.1:0", move || offer.clone()).unwrap();
        let far = Printer { name: "Main (shop)".into(), connection: "remote".into(), host: "127.0.0.1".into(), port: server.port, queue: "Main".into(), key, hold: true, ..Default::default() };
        let here = Shop::new("here", vec![far]);
        let rec = here.print("Main (shop)", 2).unwrap();
        assert!(rec.waiting.starts_with("Cannot reach printer"), "{}", rec.waiting);
        // It waits there, not here, and the history here says so.
        assert_eq!((list(&there.dir.join("queue")).len(), list(&here.dir.join("queue")).len()), (1, 0));
        let hist = api::read_history(&here.dir.join("history"), 5);
        assert_eq!((hist.len(), hist[0].count, hist[0].waiting.as_str()), (1, 2, ""));
        assert!(hist[0].note.starts_with("Sent to the computer that shares the printer, where it waits for the printer. Cannot reach"), "{}", hist[0].note);
        assert!(api::read_history(&there.dir.join("history"), 5).is_empty());
    }

    #[test]
    fn a_mistake_in_the_label_fails_at_once() {
        let shop = Shop::new("mistake", vec![Printer { backup: "Spare".into(), hold: true, ..zpl("Main", dead_port()) }, zpl("Spare", dead_port())]);
        let mut label = part_tag();
        label.objects.push(crate::Object { id: "bad".into(), kind: crate::Kind::Barcode(crate::Barcode { symbology: "ean13".into(), data: "abc".into(), ..Default::default() }), ..Default::default() });
        let printer = shop.printers.lock().unwrap()[0].clone();
        let e = print(&shop.route(), &DirectRequest { run: RunRequest { label, quantity: 1, ..Default::default() }, printer }, "", "").unwrap_err();
        assert!(e.contains("bad"), "{e}");
        assert!(list(&shop.dir.join("queue")).is_empty());
        assert_eq!(shop.kinds(), ["failed"]);
    }

    #[test]
    fn jobs_wait_and_print_in_order_when_the_printer_is_back() {
        let dead = dead_port();
        let shop = Shop::new("wait", vec![Printer { hold: true, backup: "Spare".into(), ..zpl("Main", dead) }, zpl("Spare", dead_port()), zpl("Other", dead_port())]);
        let queue = shop.dir.join("queue");
        // Without "hold" a printer that is off is an error, as before.
        assert!(shop.print("Other", 1).unwrap_err().starts_with("Cannot reach printer"));
        let a = shop.print("Main", 2).unwrap();
        assert!(a.waiting.starts_with("Cannot reach printer") && a.waiting.contains("Its backup printer Spare: Cannot reach"), "{}", a.waiting);
        assert_eq!((a.count, a.by.as_str()), (2, "Dan"));
        let b = shop.print("Main", 1).unwrap();
        assert_eq!(b.waiting, "Other jobs for this printer are waiting");
        assert!(api::read_history(&shop.dir.join("history"), 5).is_empty(), "nothing is in the history before it prints");
        let waiting = list(&queue);
        // The second job made the first one try again; it waits behind it, untried.
        assert_eq!(waiting.iter().map(|w| (w.count, w.tries)).collect::<Vec<_>>(), [(2, 1), (1, 0)]);
        assert_eq!(shop.kinds(), ["failed", "waiting"]);

        // Still off: both stay, in their order.
        assert!(retry(&shop.route(), None).is_empty());
        assert_eq!(list(&queue).iter().map(|w| w.tries).collect::<Vec<_>>(), [2, 0]);

        // The printer is back: a new job goes behind the two that wait, and all three print.
        let (port, got) = printer(3);
        shop.printers.lock().unwrap()[0].port = port;
        let c = shop.print("Main", 3).unwrap();
        assert_eq!((c.waiting.as_str(), c.count), ("", 3));
        assert!(c.note.starts_with("Waited for the printer since "));
        let sent = got.join().unwrap();
        assert_eq!(sent.iter().map(|j| j.matches("^XA").count()).collect::<Vec<_>>(), [2, 1, 3]);
        assert!(list(&queue).is_empty());
        let hist = api::read_history(&shop.dir.join("history"), 5);
        assert_eq!(hist.iter().map(|r| (r.count, r.by.as_str(), r.file.as_str())).collect::<Vec<_>>(), [(3, "Dan", "tag.lfl"), (1, "Dan", "tag.lfl"), (2, "Dan", "tag.lfl")]);
        // The numbers are the ones taken when the job was made.
        assert!(hist[2].first["sn"].ends_with("-0001") && hist[2].last["sn"].ends_with("-0002"));
        assert_eq!(shop.kinds(), ["failed", "waiting", "late", "late", "late"]);
    }

    #[test]
    fn a_waiting_job_can_go_to_another_printer_or_be_removed() {
        let (port, got) = printer(1);
        let shop = Shop::new("move", vec![Printer { hold: true, ..zpl("Main", dead_port()) }, zpl("Other", port)]);
        let queue = shop.dir.join("queue");
        shop.print("Main", 1).unwrap();
        shop.print("Main", 4).unwrap();
        let ids: Vec<String> = list(&queue).into_iter().map(|w| w.id).collect();
        redirect(&queue, &ids[1], "Other").unwrap();
        let done = retry(&shop.route(), None);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].1.as_ref().unwrap().printer, "Other");
        assert_eq!(got.join().unwrap()[0].matches("^XA").count(), 4);
        remove(&queue, &ids[0]).unwrap();
        assert!(list(&queue).is_empty() && std::fs::read_dir(&queue).unwrap().count() == 0);
        assert!(remove(&queue, &ids[0]).is_err() && remove(&queue, "../x").is_err());
        // A printer that was taken away keeps its jobs waiting.
        shop.print("Main", 1).unwrap();
        shop.printers.lock().unwrap().remove(0);
        assert!(retry(&shop.route(), None).is_empty());
        assert_eq!(list(&queue)[0].reason, "The printer 'Main' is no longer set up");
    }
}
