//! Print jobs from Odoo. The LabelForge app for Odoo (folder `odoo/` of this
//! project) keeps a list of labels to print; this side asks for them every
//! few seconds, prints them and tells Odoo how it went. Odoo never has to
//! reach this computer, so it works from any network.
//!
//! No label may print twice because of a lost connection or a crash. So a
//! job is written in a journal file before it starts, its result is kept
//! there until Odoo has it, and Odoo is told on every call which jobs are in
//! the journal. A job that Odoo thinks is printing but is not in the journal
//! never started, and Odoo hands it out again.

use crate::{odoo, Connection};
use labelforge_core::remote::{print_tracked, Offer, Ticket};
use labelforge_core::{api, library};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const MODEL: &str = "labelforge.job";
const EVERY: Duration = Duration::from_secs(3);
/// How often to look for new labels and printers, and to tell Odoo again
/// even if nothing changed.
const LOOK: Duration = Duration::from_secs(30);
const REPEAT: Duration = Duration::from_secs(600);

/// Where the jobs come from and who asks.
#[derive(Clone)]
pub struct Station {
    pub conn: Connection,
    /// Name of this computer, as shown in Odoo.
    pub name: String,
    /// Identifies this computer, also when its name changes.
    pub key: String,
    /// Folder for the journal.
    pub dir: PathBuf,
}

/// Shown in the settings.
#[derive(Clone, Default, Serialize)]
pub struct State {
    pub connected: bool,
    pub error: String,
}

/// Jobs that started here and that Odoo does not know the result of yet.
#[derive(Serialize, Deserialize, Default)]
struct Journal {
    /// The Odoo these job numbers belong to.
    server: String,
    /// Job number -> result; null while it prints.
    jobs: BTreeMap<i64, Value>,
}

impl Journal {
    fn read(path: &Path, server: &str) -> Result<Journal, String> {
        let mut j: Journal = match std::fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{} is damaged: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Journal::default(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if j.server != server {
            j = Journal { server: server.into(), ..Default::default() };
        }
        // Started, but LabelForge stopped before it had a result.
        for (id, r) in j.jobs.iter_mut().filter(|(_, r)| r.is_null()) {
            *r = json!({ "id": id, "ok": false, "message": "LabelForge stopped while it printed this. Look at the printer before you print it again." });
        }
        Ok(j)
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("tmp");
        let write = || {
            let f = File::create(&tmp)?;
            serde_json::to_writer(&f, self)?;
            f.sync_all()?;
            std::fs::rename(&tmp, path)
        };
        write().map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Reads the labels folder, and reads a file again only when it changed.
#[derive(Default)]
struct Labels(HashMap<PathBuf, (Option<SystemTime>, u64, Value)>);

impl Labels {
    fn list(&mut self, dir: Option<&PathBuf>) -> Result<Vec<Value>, String> {
        let dir = dir.ok_or("Choose the labels folder in Settings: Odoo prints the labels that are in it")?;
        let mut seen = HashMap::new();
        let mut out = Vec::new();
        for i in library::labels(dir)? {
            let path = PathBuf::from(&i.path);
            let Ok(meta) = path.metadata() else { continue };
            let stamp = (meta.modified().ok(), meta.len());
            let info = match self.0.remove(&path) {
                Some((t, n, v)) if (t, n) == stamp => v,
                _ => match library::read_label(&path) {
                    Ok(l) => {
                        let (values, outputs) = api::label_values(&l);
                        let name = if i.group.is_empty() { i.name } else { format!("{}/{}", i.group, i.name) };
                        json!({ "name": name, "values": values, "outputs": outputs })
                    }
                    Err(_) => Value::Null, // half written or not a label
                },
            };
            if !info.is_null() {
                out.push(info.clone());
            }
            seen.insert(path, (stamp.0, stamp.1, info));
        }
        self.0 = seen;
        Ok(out)
    }
}

/// What the Odoo app hands out.
#[derive(Deserialize)]
struct Job {
    id: i64,
    /// Name of the value to send back.
    #[serde(default)]
    track: String,
    #[serde(flatten)]
    ticket: Ticket,
}

/// One round after another with the same Odoo.
pub struct Worker {
    at: Station,
    path: PathBuf,
    journal: Journal,
    labels: Labels,
    looked: Option<Instant>,
    told: Option<(Instant, Value)>,
}

impl Worker {
    pub fn new(at: Station) -> Result<Worker, String> {
        let path = at.dir.join("odoo-jobs.json");
        let server = format!("{} {}", at.conn.url.trim().trim_end_matches('/'), at.conn.database.trim());
        std::fs::create_dir_all(&at.dir).map_err(|e| format!("{}: {e}", at.dir.display()))?;
        let journal = Journal::read(&path, &server)?;
        Ok(Worker { at, path, journal, labels: Labels::default(), looked: None, told: None })
    }

    fn call(&self, method: &str, args: Value) -> Result<Value, String> {
        odoo::call(&self.at.conn, MODEL, method, &args).map_err(|e| {
            if e.starts_with("HTTP 404") && e.contains(MODEL) { "The LabelForge app is not installed in this Odoo".into() } else { e }
        })
    }

    /// Tell Odoo which printers and labels are here, when that changed.
    fn register(&mut self, offer: &Offer) -> Result<(), String> {
        if self.looked.is_some_and(|t| t.elapsed() < LOOK) {
            return Ok(());
        }
        let printers: Vec<Value> = offer.printers.iter().filter(|p| p.connection != "remote").map(|p| json!({ "name": p.name, "model": p.model })).collect();
        let now = json!({ "station": self.at.name, "key": self.at.key, "printers": printers, "labels": self.labels.list(offer.labels_dir.as_ref())? });
        if self.told.as_ref().is_none_or(|(t, v)| t.elapsed() > REPEAT || *v != now) {
            self.call("register", now.clone())?;
            self.told = Some((Instant::now(), now));
        }
        self.looked = Some(Instant::now());
        Ok(())
    }

    /// Give Odoo the results it does not have yet.
    fn report(&mut self) -> Result<(), String> {
        let results: Vec<Value> = self.journal.jobs.values().filter(|r| !r.is_null()).cloned().collect();
        if results.is_empty() {
            return Ok(());
        }
        self.call("report", json!({ "key": self.at.key, "results": results }))?;
        self.journal.jobs.retain(|_, r| r.is_null());
        self.journal.write(&self.path)
    }

    /// Ask for jobs and print them. `log` gets a line for each job.
    /// `go_on` is asked before each job. Returns how many were handed out.
    pub fn round(&mut self, offer: &Offer, log: &dyn Fn(Result<String, String>), go_on: &dyn Fn() -> bool) -> Result<usize, String> {
        self.report()?;
        self.register(offer)?;
        let known: Vec<i64> = self.journal.jobs.keys().copied().collect();
        let jobs = self.call("take", json!({ "key": self.at.key, "known": known }))?;
        let jobs: Vec<Job> = serde_json::from_value(jobs).map_err(|e| format!("Unexpected answer from Odoo: {e}"))?;
        let count = jobs.len();
        for j in jobs {
            if !go_on() {
                break; // not in the journal, so Odoo hands it out again
            }
            self.journal.jobs.insert(j.id, Value::Null);
            self.journal.write(&self.path)?;
            let what = format!("Odoo: {} on {}", j.ticket.label, j.ticket.printer);
            let result = match print_tracked(offer, &Ticket { by: "Odoo".into(), ..j.ticket.clone() }, &j.track) {
                Ok((rec, numbers)) => {
                    log(Ok(format!("{what}: {}", labelforge_core::api::outcome(rec.count, !rec.waiting.is_empty()))));
                    if rec.waiting.is_empty() {
                        json!({ "id": j.id, "ok": true, "numbers": numbers })
                    } else {
                        // Accepted: it prints when the printer is back, with these numbers.
                        json!({ "id": j.id, "ok": true, "numbers": numbers, "message": format!("Waiting for the printer: {}", rec.waiting) })
                    }
                }
                Err(e) => {
                    log(Err(format!("{what}: {e}")));
                    json!({ "id": j.id, "ok": false, "message": e })
                }
            };
            self.journal.jobs.insert(j.id, result);
            self.journal.write(&self.path)?;
            self.report()?;
        }
        Ok(count)
    }
}

/// Prints jobs until dropped.
pub struct Poller {
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<State>>,
}

impl Drop for Poller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Poller {
    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Only one LabelForge on a computer may print the jobs. Waits for its turn:
/// the previous one may still be finishing a job.
fn my_turn(dir: &Path, stopped: &AtomicBool, set: &dyn Fn(State)) -> Option<File> {
    while !stopped.load(Ordering::Relaxed) {
        let lock = std::fs::create_dir_all(dir).and_then(|_| File::create(dir.join("odoo-jobs.lock")));
        match lock.map(|f| f.try_lock().map(|_| f)) {
            Ok(Ok(f)) => return Some(f),
            Ok(Err(_)) => set(State { connected: false, error: "Another LabelForge window on this computer prints the jobs from Odoo".into() }),
            Err(e) => set(State { connected: false, error: format!("{}: {e}", dir.display()) }),
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    None
}

pub fn start(at: Station, offer: impl Fn() -> Offer + Send + 'static, log: impl Fn(Result<String, String>) + Send + 'static) -> Poller {
    let p = Poller { stop: Default::default(), state: Default::default() };
    let (stopped, state) = (p.stop.clone(), p.state.clone());
    std::thread::spawn(move || {
        let set = |s| *state.lock().unwrap_or_else(|e| e.into_inner()) = s;
        let go_on = || !stopped.load(Ordering::Relaxed);
        let Some(_lock) = my_turn(&at.dir, &stopped, &set) else { return };
        let mut worker = None;
        let mut wait = EVERY;
        let mut last = String::new();
        while go_on() {
            let round = match &mut worker {
                Some(w) => Worker::round(w, &offer(), &log, &go_on),
                None => Worker::new(at.clone()).and_then(|w| worker.insert(w).round(&offer(), &log, &go_on)),
            };
            let error = round.as_ref().err().cloned().unwrap_or_default();
            // Keep going without a pause while there is more to print; when
            // Odoo is away, ask less and less often, up to once a minute.
            wait = match round {
                Ok(0) => EVERY,
                Ok(_) => Duration::ZERO,
                Err(_) => (wait.max(EVERY) * 2).min(Duration::from_secs(60)),
            };
            if !error.is_empty() && error != last {
                log(Err(format!("Odoo: {error}")));
            }
            set(State { connected: error.is_empty(), error: error.clone() });
            last = error;
            let from = Instant::now();
            while go_on() && from.elapsed() < wait {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    p
}

/// The name of this computer.
pub fn computer_name() -> String {
    let clean = |s: String| { let s = s.trim().trim_end_matches(".local").to_string(); (!s.is_empty()).then_some(s) };
    std::env::var("COMPUTERNAME").ok().and_then(clean)
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok().and_then(clean))
        .or_else(|| std::process::Command::new("hostname").output().ok().and_then(|o| clean(String::from_utf8_lossy(&o.stdout).into())))
        .unwrap_or_else(|| "LabelForge".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use labelforge_core::printer::Printer;
    use std::io::Read;

    /// Enough of the Odoo app to follow one job after another.
    #[derive(Default)]
    struct Odoo {
        jobs: Vec<Value>,
        results: Vec<Value>,
        registered: Vec<Value>,
        broken: bool,
    }

    #[test]
    fn prints_once_and_always_reports() {
        let dir = std::env::temp_dir().join(format!("lf-odoo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels/Shop")).unwrap();
        std::fs::copy("../../examples/part-tag.lfl", dir.join("labels/Shop/tag.lfl")).unwrap();
        std::fs::write(dir.join("labels/broken.lfl"), "{").unwrap();

        let server = Arc::new(Mutex::new(Odoo::default()));
        let s = server.clone();
        let url = odoo::tests::mock(move |path, b| {
            let mut o = s.lock().unwrap();
            assert_eq!((b["_auth"].as_str(), b["key"].as_str()), (Some("bearer KEY"), Some("me")));
            match path.rsplit('/').next().unwrap() {
                "register" => { o.registered.push(b.clone()); (200, json!(true)) }
                "take" => {
                    let known: Vec<i64> = serde_json::from_value(b["known"].clone()).unwrap();
                    let done: Vec<i64> = o.results.iter().map(|r| r["id"].as_i64().unwrap()).collect();
                    (200, o.jobs.iter().filter(|j| { let id = j["id"].as_i64().unwrap(); !known.contains(&id) && !done.contains(&id) }).cloned().collect())
                }
                "report" if o.broken => (500, json!({ "message": "restarting" })),
                "report" => { o.results.extend(b["results"].as_array().unwrap().iter().cloned()); (200, json!(true)) }
                m => panic!("{m}"),
            }
        });

        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let printer = Printer { name: "Godex".into(), host: "127.0.0.1".into(), port: l.local_addr().unwrap().port(), ..Default::default() };
        let printed = Arc::new(Mutex::new(0));
        let n = printed.clone();
        std::thread::spawn(move || for mut c in l.incoming().flatten() {
            let mut v = String::new();
            c.read_to_string(&mut v).unwrap();
            *n.lock().unwrap() += v.matches("^XA").count();
        });
        let far = Printer { name: "Far away".into(), connection: "remote".into(), ..Default::default() };
        let offer = Offer { printers: vec![printer, far], history_dir: dir.join("history"), counter_dir: dir.join("counters"), labels_dir: Some(dir.join("labels")), ..Default::default() };
        let at = Station { conn: odoo::tests::conn(url), name: "shop-pc".into(), key: "me".into(), dir: dir.clone() };
        let job = |id: i64, printer: &str| json!({ "id": id, "label": "Shop/tag", "printer": printer, "track": "sn", "records": [{ "values": { "part": "A1" }, "copies": 2 }, { "values": { "part": "B2" }, "copies": 1 }] });
        let log = |_: Result<String, String>| {};
        let go = || true;
        let settled = |want: usize| { for _ in 0..100 { if *printed.lock().unwrap() == want { break; } std::thread::sleep(Duration::from_millis(20)); } assert_eq!(*printed.lock().unwrap(), want); };

        // Labels and printers are announced once; a job prints, its numbers go back.
        let mut w = Worker::new(at.clone()).unwrap();
        server.lock().unwrap().jobs = vec![job(1, "Godex"), job(2, "Nowhere")];
        assert_eq!(w.round(&offer, &log, &go), Ok(2));
        assert_eq!(w.round(&offer, &log, &go), Ok(0));
        settled(3);
        {
            let o = server.lock().unwrap();
            assert_eq!(o.registered.len(), 1);
            let r = &o.registered[0];
            assert_eq!((r["station"].as_str(), r["printers"].as_array().unwrap().len(), r["labels"].as_array().unwrap().len()), (Some("shop-pc"), 1, 1));
            assert_eq!((&r["labels"][0]["name"], &r["labels"][0]["values"][0]["name"], &r["labels"][0]["outputs"]), (&json!("Shop/tag"), &json!("part"), &json!(["sn"])));
            let numbers: Vec<Vec<String>> = serde_json::from_value(o.results[0]["numbers"].clone()).unwrap();
            assert_eq!(numbers.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
            assert!(numbers[0][0].ends_with("0001") && numbers[1][0].ends_with("0003"), "{numbers:?}");
            assert_eq!(o.results[1]["ok"], false);
        }

        // Odoo is away when the job is done: the result waits, no second print.
        { let mut o = server.lock().unwrap(); o.broken = true; o.jobs.push(job(3, "Godex")); o.jobs.push(job(4, "Godex")); }
        assert!(w.round(&offer, &log, &go).unwrap_err().contains("restarting"));
        let mut w = Worker::new(at.clone()).unwrap(); // also after a restart
        assert!(w.round(&offer, &log, &go).is_err());
        settled(6);
        server.lock().unwrap().broken = false;
        assert_eq!(w.round(&offer, &log, &go), Ok(1));
        settled(9);
        assert_eq!(server.lock().unwrap().results.iter().map(|r| (r["id"].as_i64().unwrap(), r["ok"] == true)).collect::<Vec<_>>(), [(1, true), (2, false), (3, true), (4, true)]);

        // Stopped in the middle of a job: say so, do not print it again.
        w.journal.jobs.insert(5, Value::Null);
        w.journal.write(&w.path).unwrap();
        server.lock().unwrap().jobs.push(job(5, "Godex"));
        let mut w = Worker::new(at.clone()).unwrap();
        assert_eq!(w.round(&offer, &log, &go), Ok(0));
        settled(9);
        assert!(server.lock().unwrap().results[4]["message"].as_str().unwrap().contains("stopped"));

        // Another Odoo has its own job numbers.
        w.journal.jobs.insert(6, Value::Null);
        w.journal.write(&w.path).unwrap();
        let mut other = at;
        other.conn.database = "other".into();
        assert!(Worker::new(other).unwrap().journal.jobs.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
