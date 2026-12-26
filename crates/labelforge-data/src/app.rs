//! Everything the user interface can ask for, apart from windows and file
//! dialogs. The desktop app and the browser test server share this, so both
//! behave the same.

use crate::odoo_jobs::{self, Poller, Station};
use crate::odoo_watch::{self, Rule, Watch};
use crate::users::{self, Right, User};
use crate::watch::Watcher;
use crate::Connection;
use labelforge_core::api;
use labelforge_core::printer::Printer;
use labelforge_core::{counters, driver, form, library, queue, remote, status, vector, versions, DataSource, Label};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// App settings, saved as JSON in the user's config folder. Passwords and
/// keys are in the system keychain, never in this file.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Settings {
    /// Folder for global counters. Empty = the app's own data folder.
    /// Point several computers at one network folder to share counters.
    pub counter_dir: String,
    pub printers: Vec<Printer>,
    pub connections: Vec<Connection>,
    /// Folder for the print history. Empty = app data folder.
    pub history_dir: String,
    /// The user's own symbols and templates. Empty = app data folder.
    pub library_dir: String,
    /// More folders with symbols, e.g. a shared logo folder.
    pub symbol_dirs: Vec<String>,
    /// Labels for the print station, and for printing by name.
    pub labels_dir: String,
    /// Offer this computer's printers to others (see [`remote`]).
    pub share: bool,
    /// 0 = [`remote::PORT`].
    pub share_port: u16,
    /// Print files dropped in `watch_dir` (see [`crate::watch`]).
    pub watch: bool,
    pub watch_dir: String,
    /// Print jobs from Odoo (see [`odoo_jobs`]), with this saved connection.
    pub odoo_jobs: bool,
    pub odoo_connection: String,
    /// Print what is new in Odoo without the app there (see [`odoo_watch`]).
    pub odoo_rules: Vec<Rule>,
    /// Name of this computer in Odoo. Empty = the system's name for it.
    pub station: String,
    /// Made once; tells computers apart when they have the same name.
    pub station_key: String,
    /// Folder with `users.json` (see [`users`]). Empty = the settings folder.
    /// Point several computers at one network folder to share the users.
    pub users_dir: String,
    /// Log out after this many minutes without use (0 = never).
    pub lock_minutes: u32,
    /// The print station and other programs print only approved versions of
    /// the labels in the labels folder (see [`versions`]).
    pub require_approval: bool,
    /// A version cannot be approved by the person who saved it.
    pub approve_other: bool,
    /// Email when printing needs a person (see [`crate::alerts`]).
    pub mail: crate::alerts::Mail,
    /// Weighing scales of this computer (see [`crate::scales`]).
    pub scales: Vec<crate::scales::Scale>,
}

/// What the app needs from the system it runs on.
pub trait Host: Send + Sync + 'static {
    fn config_dir(&self) -> Result<PathBuf, String>;
    fn data_dir(&self) -> Result<PathBuf, String>;
    fn secret(&self, name: &str) -> Option<String>;
    /// Store a secret; an empty value deletes it.
    fn set_secret(&self, name: &str, value: &str) -> Result<(), String>;
}

#[derive(Default)]
struct Services {
    server: Option<remote::Server>,
    server_error: String,
    watcher: Option<Watcher>,
    /// The poller, what it was started with, and why it could not start.
    odoo: Option<(Poller, String)>,
    odoo_error: String,
    /// The watch for the rules, and what it was started with.
    rules: Option<(Watch, String)>,
    rules_error: String,
}

struct Inner {
    host: Box<dyn Host>,
    services: Mutex<Services>,
    /// Latest results of the watched folder and Odoo, newest first.
    log: Mutex<VecDeque<Value>>,
    settings_file: Mutex<()>,
    /// Who is logged in.
    session: Mutex<Option<User>>,
    /// Emails sent lately, so the same one is not sent again at once.
    told: crate::alerts::Told,
    /// The thread that prints waiting jobs is running.
    queue_worker: std::sync::atomic::AtomicBool,
    weighing: Mutex<()>,
}

/// How often waiting jobs are tried again.
const QUEUE_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Asked for by a program: nobody is looking at the screen when it fails.
fn unattended(by: &str) -> bool {
    ["Odoo", "Odoo rule", "Watched folder", "Another program"].contains(&by)
}

#[derive(Clone)]
pub struct App(Arc<Inner>);

fn get<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    T::deserialize(args.get(key).unwrap_or(&Value::Null)).map_err(|e| format!("{key}: {e}"))
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key].as_str().unwrap_or("")
}

fn out(v: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn plural(n: u64) -> String {
    format!("{n} label{}", if n == 1 { "" } else { "s" })
}

/// The folder set by the user, or `name` in the app's data folder.
fn folder(set: &str, data: &Path, name: &str) -> PathBuf {
    if set.trim().is_empty() { data.join(name) } else { PathBuf::from(set.trim()) }
}

impl App {
    pub fn new(host: impl Host) -> App {
        App(Arc::new(Inner {
            host: Box::new(host),
            services: Default::default(),
            log: Default::default(),
            settings_file: Default::default(),
            session: Default::default(),
            told: Default::default(),
            queue_worker: Default::default(),
            weighing: Default::default(),
        }))
    }

    fn settings_path(&self) -> Result<PathBuf, String> {
        let d = self.0.host.config_dir()?;
        std::fs::create_dir_all(&d).map_err(|e| format!("Settings folder: {e}"))?;
        Ok(d.join("settings.json"))
    }

    pub fn settings(&self) -> Settings {
        self.settings_path().ok().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn change_settings(&self, f: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let _one = self.0.settings_file.lock().unwrap_or_else(|e| e.into_inner());
        let p = self.settings_path()?;
        // Never replace settings that exist but cannot be read.
        let mut s = match std::fs::read_to_string(&p) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| format!("The settings file {} is damaged: {e}", p.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(format!("Settings: {e}")),
        };
        f(&mut s);
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&s).unwrap()).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| format!("Settings: {e}"))
    }

    fn dir(&self, set: &str, name: &str) -> Result<PathBuf, String> {
        Ok(folder(set, &self.0.host.data_dir()?, name))
    }

    fn history_dir(&self) -> Result<PathBuf, String> {
        self.dir(&self.settings().history_dir, "history")
    }

    fn counter_dir(&self) -> Result<PathBuf, String> {
        self.dir(&self.settings().counter_dir, "counters")
    }

    fn library_dir(&self) -> Result<PathBuf, String> {
        self.dir(&self.settings().library_dir, "library")
    }

    /// Where waiting jobs are kept: always on this computer, which prints them.
    fn queue_dir(&self) -> PathBuf {
        self.0.host.data_dir().map(|d| d.join("queue")).unwrap_or_default()
    }

    /// Backup printers and the queue, for every way of printing.
    fn route(&self) -> queue::Route {
        // The route lives in long-running services: it must not keep the app alive.
        let (a, b, c, d) = (Arc::downgrade(&self.0), Arc::downgrade(&self.0), Arc::downgrade(&self.0), Arc::downgrade(&self.0));
        queue::Route {
            history: self.history_dir().unwrap_or_default(),
            queue: self.queue_dir(),
            find: Arc::new(move |name| {
                let app = App(a.upgrade()?);
                app.settings().printers.into_iter().find(|p| p.name.eq_ignore_ascii_case(name.trim())).map(|p| app.with_key(p))
            }),
            notice: Arc::new(move |n| {
                if let Some(i) = b.upgrade() {
                    App(i).notice(n);
                }
            }),
            weigh: Some(Arc::new(move |name| App(c.upgrade().ok_or("LabelForge is closing")?).weigh(name))),
            records: Some(Arc::new(move |src| {
                let app = App(d.upgrade().ok_or("LabelForge is closing")?);
                let conn = if src.connection.is_empty() { None } else { app.connection(&src.connection) };
                let loaded = crate::load_filtered(src, conn.as_ref())?;
                Ok(labelforge_core::records::Rows { columns: loaded.columns, rows: loaded.rows })
            })),
        }
    }

    /// The scale with this name; `*` or nothing = the first one.
    fn scale(&self, name: &str) -> Result<crate::scales::Scale, String> {
        let all = self.settings().scales;
        let name = name.trim();
        let found = if name.is_empty() || name == "*" { all.into_iter().next() } else { all.into_iter().find(|s| s.name.eq_ignore_ascii_case(name)) };
        found.ok_or_else(|| if name.is_empty() || name == "*" { "No scale is set up on this computer (Settings > Scales)".to_string() } else { format!("There is no scale called '{name}' on this computer (Settings > Scales)") })
    }

    /// Read a scale of this computer. One reading at a time for each scale:
    /// a serial port opens only once.
    fn weigh(&self, name: &str) -> Result<labelforge_core::scale::Reading, String> {
        let scale = self.scale(name)?;
        let _one = self.0.weighing.lock().unwrap_or_else(|e| e.into_inner());
        crate::scales::read(&scale)
    }

    /// Something happened to a print that a person should know about.
    fn notice(&self, n: &queue::Notice) {
        let what = format!("{}{}", if n.label.is_empty() { "A label".to_string() } else { format!("'{}'", n.label) }, if n.printer.is_empty() { String::new() } else { format!(" for {}", n.printer) });
        let mail = self.settings().mail;
        match n.kind {
            "waiting" => self.log(Err(format!("{what}: {} waiting for the printer. {}", plural(n.count), n.text))),
            "late" => self.log(Ok(format!("{what}: {} printed. {}", plural(n.count), n.text))),
            "backup" => {
                self.log(Ok(format!("{what}: {}", n.text)));
                if mail.backup {
                    self.mail(&format!("backup {}", n.printer), &format!("{} could not print, its backup printer did", n.printer), &format!("{what}: {} printed.\n{}", plural(n.count), n.text));
                }
            }
            // A person at the screen has seen the message already.
            _ if unattended(&n.by) => {
                if mail.failed {
                    self.mail(&format!("failed {}", n.printer), &format!("A print for {} failed", if n.printer.is_empty() { "a printer" } else { &n.printer }), &format!("{what}, asked for by {}, was not printed.\n{}", n.by, n.text));
                }
            }
            _ => {}
        }
    }

    /// Send an alert, unless the same one went out in the last ten minutes.
    fn mail(&self, what: &str, subject: &str, body: &str) {
        let mail = self.settings().mail;
        if !mail.on || !self.0.told.first_time(what, std::time::Duration::from_secs(600)) {
            return;
        }
        let password = self.0.host.secret("mail").unwrap_or_default();
        let station = odoo_jobs::computer_name();
        let (subject, body, weak) = (format!("LabelForge on {station}: {subject}"), format!("{body}\n\nSent by LabelForge on {station}."), Arc::downgrade(&self.0));
        std::thread::spawn(move || {
            if let (Err(e), Some(i)) = (crate::alerts::send(&mail, &password, &subject, &body), weak.upgrade()) {
                App(i).log(Err(format!("The email alert could not be sent. {e}")));
            }
        });
    }

    /// Try the waiting jobs, and tell about those that have waited too long.
    fn work_queue(&self) {
        let dir = self.queue_dir();
        if queue::list(&dir).iter().any(|w| !w.failed) {
            queue::retry(&self.route(), None);
        }
        let mail = self.settings().mail;
        if !mail.on || mail.waiting_minutes == 0 {
            return;
        }
        let now = chrono::Local::now().naive_local();
        let long: Vec<queue::Waiting> = queue::list(&dir)
            .into_iter()
            .filter(|w| !w.told && chrono::NaiveDateTime::parse_from_str(&w.time, "%Y-%m-%d %H:%M:%S").is_ok_and(|t| (now - t).num_minutes() >= mail.waiting_minutes as i64))
            .collect();
        if long.is_empty() {
            return;
        }
        let lines: Vec<String> = long.iter().map(|w| format!("{}: {} for {}, since {}. {}", if w.label.is_empty() { "A label" } else { &w.label }, plural(w.count), w.printer, w.time, w.reason)).collect();
        // The rate limit is per alert, and these jobs are new ones each time.
        self.mail(&format!("long {}", long[0].id), &format!("{} waiting for a printer", if long.len() == 1 { "1 print job is".to_string() } else { format!("{} print jobs are", long.len()) }), &format!("Waiting for more than {} minutes:\n{}", mail.waiting_minutes, lines.join("\n")));
        queue::told(&dir, &long.iter().map(|w| w.id.clone()).collect::<Vec<_>>());
    }

    fn offer(&self) -> remote::Offer {
        let s = self.settings();
        let data = self.0.host.data_dir().unwrap_or_default();
        remote::Offer {
            key: self.0.host.secret("share").unwrap_or_default(),
            printers: s.printers,
            history_dir: folder(&s.history_dir, &data, "history"),
            counter_dir: folder(&s.counter_dir, &data, "counters"),
            labels_dir: (!s.labels_dir.trim().is_empty()).then(|| PathBuf::from(s.labels_dir.trim())),
            approval: s.require_approval,
            route: Some(self.route()),
        }
    }

    /// Start or stop sharing and folder watching to match the settings.
    pub fn apply_services(&self) {
        if !self.0.queue_worker.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let weak = Arc::downgrade(&self.0);
            std::thread::spawn(move || {
                let mut last = std::time::Instant::now();
                // Ends with the app. Short naps, so that it ends soon after.
                while let Some(i) = { std::thread::sleep(std::time::Duration::from_millis(500)); weak.upgrade() } {
                    if last.elapsed() >= QUEUE_EVERY {
                        App(i).work_queue();
                        last = std::time::Instant::now();
                    }
                }
            });
        }
        let s = self.settings();
        let mut v = self.0.services.lock().unwrap_or_else(|e| e.into_inner());
        let port = if s.share_port == 0 { remote::PORT } else { s.share_port };
        if !s.share || v.server.as_ref().is_some_and(|x| x.port != port) {
            v.server = None;
        }
        v.server_error.clear();
        if s.share && v.server.is_none() {
            let app = self.clone();
            match remote::serve(&format!("0.0.0.0:{port}"), move || app.offer()) {
                Ok(x) => v.server = Some(x),
                Err(e) => v.server_error = e,
            }
        }
        v.watcher = None;
        if s.watch && !s.watch_dir.trim().is_empty() {
            let (a, b) = (self.clone(), self.clone());
            v.watcher = Some(crate::watch::start(PathBuf::from(s.watch_dir.trim()), move || a.offer(), move |r| b.log(r)));
        }
        v.rules_error.clear();
        if s.odoo_rules.iter().any(|r| r.on) {
            match self.connection(&s.odoo_connection).filter(|c| c.kind == "odoo").ok_or_else(|| "Choose the Odoo connection".to_string()).and_then(|c| Ok((c, self.0.host.data_dir()?))) {
                Ok((conn, dir)) => {
                    let name = if s.station.trim().is_empty() { odoo_jobs::computer_name() } else { s.station.trim().into() };
                    // Changing another setting must not interrupt a print job.
                    let with = format!("{}\n{}\n{name}\n{}", json!(conn), conn.secret, json!(s.odoo_rules));
                    if v.rules.as_ref().is_none_or(|(_, w)| *w != with) {
                        v.rules = None;
                        let (a, b) = (self.clone(), self.clone());
                        v.rules = Some((odoo_watch::start(conn, name, dir, s.odoo_rules.clone(), move || a.offer(), move |r| b.log(r)), with));
                    }
                }
                Err(e) => {
                    v.rules = None;
                    v.rules_error = e;
                }
            }
        } else {
            v.rules = None;
        }
        v.odoo_error.clear();
        if !s.odoo_jobs {
            v.odoo = None;
            return;
        }
        match self.station(&s) {
            Ok(at) => {
                // Changing another setting must not interrupt a print job.
                let with = format!("{}\n{}\n{}\n{}", json!(at.conn), at.conn.secret, at.name, at.key);
                if v.odoo.as_ref().is_none_or(|(_, w)| *w != with) {
                    v.odoo = None;
                    let (a, b) = (self.clone(), self.clone());
                    v.odoo = Some((odoo_jobs::start(at, move || a.offer(), move |r| b.log(r)), with));
                }
            }
            Err(e) => {
                v.odoo = None;
                v.odoo_error = e;
            }
        }
    }

    fn log(&self, r: Result<String, String>) {
        let mut log = self.0.log.lock().unwrap_or_else(|e| e.into_inner());
        let (ok, text) = match r { Ok(t) => (true, t), Err(t) => (false, t) };
        log.push_front(json!({ "time": chrono::Local::now().format("%H:%M:%S").to_string(), "ok": ok, "text": text }));
        log.truncate(50);
    }

    /// Who this computer is to Odoo.
    fn station(&self, s: &Settings) -> Result<Station, String> {
        let conn = self.connection(&s.odoo_connection).filter(|c| c.kind == "odoo").ok_or("Choose the Odoo connection")?;
        let mut key = s.station_key.clone();
        if key.is_empty() {
            key = remote::new_key()?;
            self.change_settings(|s| s.station_key = key.clone())?;
        }
        let name = if s.station.trim().is_empty() { odoo_jobs::computer_name() } else { s.station.trim().into() };
        Ok(Station { conn, name, key, dir: self.0.host.data_dir()? })
    }

    /// Give a remote printer its access key.
    fn with_key(&self, mut p: Printer) -> Printer {
        if p.connection == "remote" && p.key.is_empty() {
            p.key = self.0.host.secret(&format!("printer:{}", p.name)).unwrap_or_default();
        }
        p
    }

    fn connection(&self, name: &str) -> Option<Connection> {
        let mut c = self.settings().connections.into_iter().find(|c| c.name == name)?;
        c.secret = self.0.host.secret(&format!("connection:{name}")).unwrap_or_default();
        Some(c)
    }

    fn symbol_dirs(&self) -> Result<Vec<PathBuf>, String> {
        let mut v = vec![self.library_dir()?.join("symbols")];
        v.extend(self.settings().symbol_dirs.iter().filter(|d| !d.trim().is_empty()).map(PathBuf::from));
        Ok(v)
    }

    fn users_dir(&self) -> Result<PathBuf, String> {
        let set = self.settings().users_dir;
        if set.trim().is_empty() { self.0.host.config_dir() } else { Ok(PathBuf::from(set.trim())) }
    }

    fn labels_dir(&self) -> Option<PathBuf> {
        let d = self.settings().labels_dir;
        (!d.trim().is_empty()).then(|| PathBuf::from(d.trim()))
    }

    /// A form file in the labels folder, and nothing else.
    fn form_file(&self, path: &str) -> Result<PathBuf, String> {
        let p = PathBuf::from(path);
        let ok = self.labels_dir().is_some_and(|d| inside(&d, &p)) && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lff"));
        if ok { Ok(p) } else { Err("That is not a form in the labels folder".into()) }
    }

    fn user(&self) -> Option<User> {
        self.0.session.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Name of the person at the computer, for the history. Empty without users.
    fn user_name(&self) -> String {
        self.user().map(|u| u.name).unwrap_or_default()
    }

    /// May the person at the computer do this? Without users, everything.
    fn allow(&self, need: Right) -> Result<(), String> {
        match self.user() {
            _ if need == Right::None => Ok(()),
            Some(u) if u.can(need) => Ok(()),
            Some(u) => Err(format!(
                "{} cannot do this. It needs {}.",
                u.name,
                match need {
                    Right::Admin => "an administrator",
                    Right::Approve => "an approver",
                    _ => "a designer",
                }
            )),
            None if users::load(&self.users_dir()?).is_empty() => Ok(()),
            None => Err("Log in first".into()),
        }
    }

    /// Run one command. Blocking; the desktop app calls it off the UI thread.
    pub fn run(&self, cmd: &str, args: Value) -> Result<Value, String> {
        self.allow(right(cmd))?;
        let a = &args;
        let host = &self.0.host;
        match cmd {
            // Users
            "session" => {
                let s = self.settings();
                let all = users::load(&self.users_dir()?);
                Ok(json!({
                    "users": all.iter().map(|u| &u.name).collect::<Vec<_>>(), "user": self.user().map(|u| json!({ "name": u.name, "role": u.role })),
                    "lock_minutes": s.lock_minutes, "approval": s.require_approval,
                }))
            }
            "login" => match users::check(&self.users_dir()?, text(a, "name"), text(a, "password")) {
                Ok(u) => {
                    let v = json!({ "name": u.name, "role": u.role });
                    *self.0.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(u);
                    Ok(v)
                }
                Err(e) => {
                    // Guessing passwords must be slow.
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    Err(e)
                }
            },
            "logout" => {
                *self.0.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
                Ok(Value::Null)
            }
            "list_users" => Ok(users::load(&self.users_dir()?).iter().map(|u| json!({ "name": u.name, "role": u.role })).collect()),
            "save_user" => {
                let dir = self.users_dir()?;
                users::put(&dir, text(a, "old"), text(a, "name"), text(a, "role"), text(a, "password"))?;
                let mut me = self.0.session.lock().unwrap_or_else(|e| e.into_inner());
                // The first user is the one at the computer; a changed user stays who they are.
                let name = match me.as_ref() {
                    None => text(a, "name").to_string(),
                    Some(u) if u.name == text(a, "old") => text(a, "name").to_string(),
                    Some(u) => u.name.clone(),
                };
                *me = users::load(&dir).into_iter().find(|u| u.name == name.trim());
                Ok(Value::Null)
            }
            "delete_user" => {
                let dir = self.users_dir()?;
                users::remove(&dir, text(a, "name"))?;
                let mut me = self.0.session.lock().unwrap_or_else(|e| e.into_inner());
                if users::load(&dir).is_empty() || me.as_ref().is_some_and(|u| u.name == text(a, "name")) {
                    *me = None;
                }
                Ok(Value::Null)
            }
            "change_password" => {
                users::change_password(&self.users_dir()?, &self.user_name(), text(a, "old"), text(a, "new"))?;
                Ok(Value::Null)
            }

            // Versions of the labels in the labels folder
            "label_versions" => {
                let p = Path::new(text(a, "path"));
                let required = self.settings().require_approval;
                match self.labels_dir() {
                    Some(d) if versions::kept(&d, p) => Ok(json!({ "kept": true, "required": required, "versions": versions::sync(&d, p, &self.user_name())? })),
                    _ => Ok(json!({ "kept": false, "required": required, "versions": [] })),
                }
            }
            "read_version" => out(versions::read(&self.labels_dir().ok_or("Choose the labels folder in Settings first")?, Path::new(text(a, "path")), get(a, "n")?)?),
            "note_version" => out(versions::note(&self.labels_dir().ok_or("Choose the labels folder in Settings first")?, Path::new(text(a, "path")), get(a, "n")?, text(a, "note"))?),
            "approve_version" => {
                let (dir, p, n) = (self.labels_dir().ok_or("Choose the labels folder in Settings first")?, Path::new(text(a, "path")), get::<u32>(a, "n")?);
                let (me, on) = (self.user_name(), get::<bool>(a, "on")?);
                if on && self.settings().approve_other && !me.is_empty() && versions::list(&dir, p).iter().any(|v| v.n == n && v.by == me) {
                    return Err("You saved this version yourself. Someone else must approve it.".into());
                }
                out(versions::approve(&dir, p, n, &me, on)?)
            }
            "label_for_print" => {
                let (label, version) = versions::for_print(self.labels_dir().as_deref(), Path::new(text(a, "path")), self.settings().require_approval)?;
                Ok(json!({ "label": label, "version": version }))
            }

            // Rendering
            "render" => out(api::render(get(a, "req")?)),
            "render_pages" => out(api::render_pages(&get(a, "req")?)?),
            "run_plan" => out(api::run_plan(&get(a, "req")?)?),
            "run_label" => out(api::run_label(&get(a, "req")?, get(a, "n")?)?),
            "png" => Ok(labelforge_core::render::base64(&api::png(get(a, "req")?)?).into()),
            "pdf" => Ok(labelforge_core::render::base64(&api::pdf(&get(a, "req")?)?).into()),
            "symbologies" => Ok(api::symbologies()),
            "fonts" => out(labelforge_core::text::families()),
            "sms_r1" => Ok(api::sms_r1_materials()),
            "example_label" => Ok(include_str!("../../../examples/part-tag.lfl").into()),
            "outline" => out(vector::outline(text(a, "svg"))?),
            "pdf_page" => {
                // The file as base64, with or without the `data:...;base64,` a browser puts in front.
                let data = text(a, "data");
                let data = data.split_once("base64,").map_or(data, |(_, d)| d);
                out(labelforge_core::pdf_in::page(labelforge_core::pdf_in::unbase64(data)?, a["page"].as_u64().unwrap_or(1) as usize)?)
            }
            "version" => Ok(env!("CARGO_PKG_VERSION").into()),

            // Counters
            "peek_counters" => out(api::peek_counters(&self.counter_dir()?, &get(a, "label")?)?),
            "reserve_counters" => out(api::reserve_counters(&self.counter_dir()?, &get(a, "label")?, get(a, "quantity")?)?),
            "list_counters" => out(counters::list(&self.counter_dir()?)),
            "set_counter" => out(counters::set(&self.counter_dir()?, text(a, "name"), get(a, "next")?)?),

            // Data sources
            "load_data" => {
                let src: DataSource = get(a, "source")?;
                let c = if src.connection.is_empty() { None } else { self.connection(&src.connection) };
                out(crate::load_filtered(&src, c.as_ref())?)
            }
            "data_sheets" => out(crate::sheets(text(a, "path"))?),
            "save_connection" => {
                let c: Connection = get(a, "connection")?;
                if c.name.trim().is_empty() {
                    return Err("Give the connection a name".into());
                }
                if !text(a, "secret").is_empty() {
                    host.set_secret(&format!("connection:{}", c.name), text(a, "secret"))?;
                }
                self.change_settings(|s| {
                    s.connections.retain(|x| x.name != c.name);
                    s.connections.push(c);
                    s.connections.sort_by_key(|x| x.name.to_lowercase());
                })?;
                self.apply_services();
                Ok(Value::Null)
            }
            "delete_connection" => {
                let _ = host.set_secret(&format!("connection:{}", text(a, "name")), "");
                self.change_settings(|s| s.connections.retain(|x| x.name != text(a, "name")))?;
                self.apply_services();
                Ok(Value::Null)
            }
            "test_connection" => {
                let mut c: Connection = get(a, "connection")?;
                c.secret = match text(a, "secret") {
                    "" => host.secret(&format!("connection:{}", c.name)).unwrap_or_default(),
                    s => s.into(),
                };
                out(crate::test_connection(&c)?)
            }

            // Settings
            "get_settings" => {
                let s = self.settings();
                let data = host.data_dir()?;
                let mut v = out(&s)?;
                v["defaults"] = json!({
                    "counter_dir": folder("", &data, "counters"), "history_dir": folder("", &data, "history"),
                    "library_dir": folder("", &data, "library"), "share_port": remote::PORT, "station": odoo_jobs::computer_name(),
                    "mail_password": host.secret("mail").is_some_and(|k| !k.is_empty()),
                });
                Ok(v)
            }
            "save_settings" => {
                let n: Settings = get(a, "settings")?;
                self.change_settings(|s| *s = Settings { printers: std::mem::take(&mut s.printers), connections: std::mem::take(&mut s.connections), station_key: std::mem::take(&mut s.station_key), scales: std::mem::take(&mut s.scales), ..n })?;
                if self.settings().share && host.secret("share").is_none_or(|k| k.is_empty()) {
                    host.set_secret("share", &remote::new_key()?)?;
                }
                self.apply_services();
                Ok(Value::Null)
            }
            "share_status" => {
                let v = self.0.services.lock().unwrap_or_else(|e| e.into_inner());
                Ok(json!({
                    "running": v.server.is_some(), "error": v.server_error, "port": v.server.as_ref().map(|s| s.port),
                    "address": own_address(), "key": if self.allow(Right::Admin).is_ok() { host.secret("share").unwrap_or_default() } else { String::new() },
                    "watching": v.watcher.is_some(), "odoo": v.odoo.as_ref().map(|(p, _)| p.state()), "odoo_error": v.odoo_error,
                    "rules": v.rules.as_ref().map(|(w, _)| w.state()), "rules_error": v.rules_error, "log": *self.0.log.lock().unwrap_or_else(|e| e.into_inner()),
                }))
            }
            "odoo_rule_check" => {
                let conn = self.connection(text(a, "connection")).filter(|c| c.kind == "odoo").ok_or("Choose the Odoo connection first")?;
                odoo_watch::check(&conn, &get(a, "rule")?, &self.offer())
            }
            "new_share_key" => {
                let k = remote::new_key()?;
                host.set_secret("share", &k)?;
                Ok(k.into())
            }

            // Printers
            "list_queues" => out(labelforge_core::printer::list_queues()),
            "save_printer" => {
                let mut p: Printer = get(a, "printer")?;
                p.name = p.name.trim().to_string();
                if p.name.is_empty() {
                    return Err("Give the printer a name".into());
                }
                let old = text(a, "old_name");
                // Keep the key when the printer is renamed.
                let secret = |n: &str| format!("printer:{n}");
                let key = if p.key.is_empty() && !old.is_empty() { host.secret(&secret(old)).unwrap_or_default() } else { std::mem::take(&mut p.key) };
                p.key.clear();
                if p.connection == "remote" {
                    host.set_secret(&secret(&p.name), &key)?;
                }
                if !old.is_empty() && old != p.name {
                    let _ = host.set_secret(&secret(old), "");
                }
                self.change_settings(|s| {
                    s.printers.retain(|x| x.name != old && x.name != p.name);
                    s.printers.push(p);
                    s.printers.sort_by_key(|x| x.name.to_lowercase());
                })?;
                Ok(Value::Null)
            }
            "delete_printer" => {
                let _ = host.set_secret(&format!("printer:{}", text(a, "name")), "");
                self.change_settings(|s| s.printers.retain(|x| x.name != text(a, "name")))?;
                Ok(Value::Null)
            }
            // Weighing scales
            "save_scale" => {
                let mut sc: crate::scales::Scale = get(a, "scale")?;
                sc.name = sc.name.trim().to_string();
                if sc.name.is_empty() || sc.name == "*" {
                    return Err("Give the scale a name".into());
                }
                let old = text(a, "old_name");
                self.change_settings(|s| {
                    // A changed scale keeps its place: the first one is the one labels use by default.
                    match s.scales.iter().position(|x| x.name == old) {
                        Some(i) if !old.is_empty() => s.scales[i] = sc.clone(),
                        _ => s.scales.push(sc.clone()),
                    }
                    let mut seen = 0;
                    s.scales.retain(|x| x.name != sc.name || { seen += 1; seen == 1 });
                })?;
                Ok(Value::Null)
            }
            "delete_scale" => {
                self.change_settings(|s| s.scales.retain(|x| x.name != text(a, "name")))?;
                Ok(Value::Null)
            }
            "serial_ports" => out(crate::scales::ports()),
            // A scale by its name (read_scale), or one that is being set up
            // (test_scale); the weight as a label would get it.
            "read_scale" | "test_scale" => {
                let r = if cmd == "test_scale" {
                    let scale: crate::scales::Scale = get(a, "scale")?;
                    let _one = self.0.weighing.lock().unwrap_or_else(|e| e.into_inner());
                    crate::scales::read(&scale)?
                } else {
                    self.weigh(text(a, "name"))?
                };
                let decimals = a.get("decimals").and_then(Value::as_i64).map_or(-1, |d| d as i32);
                let shown = r.text(text(a, "unit"), decimals)?;
                Ok(json!({ "text": shown, "unit": if text(a, "unit").is_empty() { r.unit.as_str() } else { text(a, "unit") }, "stable": r.stable, "raw": r.raw }))
            }
            "test_printer" => {
                let printer = self.with_key(get(a, "printer")?);
                let run = api::test_run(&printer.name);
                api::print_direct(&api::DirectRequest { run, printer })?;
                Ok("Test label sent".into())
            }
            "printer_status" => {
                let p = self.with_key(get(a, "printer")?);
                if p.connection == "remote" {
                    let names = remote::printers(&p)?;
                    let there = names.iter().any(|n| n["name"] == p.queue.as_str());
                    return Ok(json!({ "ok": there, "text": if there { format!("Connected. '{}' is shared there.", p.queue) } else { format!("Connected, but no printer called '{}' is shared there.", p.queue) } }));
                }
                out(status::query(&p)?)
            }
            "remote_printers" => out(remote::printers(&self.with_key(get(a, "printer")?))?),
            "driver_settings" => out(driver::settings_dialog(&get(a, "printer")?)?),

            // Printing and history
            "print_direct" => {
                let mut r: api::DirectRequest = get(a, "req")?;
                r.printer = self.with_key(r.printer);
                r.run.by = self.user_name();
                out(queue::print(&self.route(), &r, text(a, "file"), text(a, "reprint_of"))?)
            }
            // Jobs that wait for their printer
            "queue_list" => out(queue::list(&self.queue_dir())),
            "queue_retry" => {
                let id = text(a, "id");
                if !id.is_empty() {
                    queue::redirect(&self.queue_dir(), id, "")?;
                }
                let done = queue::retry(&self.route(), (!id.is_empty()).then_some(id));
                // Say why the one that was asked for did not print.
                if let Some((_, Err(e))) = done.iter().find(|(w, _)| w.id == id) {
                    return Err(e.clone());
                }
                out(queue::list(&self.queue_dir()))
            }
            "queue_move" => {
                let to = text(a, "printer");
                if !self.settings().printers.iter().any(|p| p.name == to) {
                    return Err(format!("There is no printer called '{to}'"));
                }
                queue::redirect(&self.queue_dir(), text(a, "id"), to)?;
                queue::retry(&self.route(), Some(text(a, "id")));
                out(queue::list(&self.queue_dir()))
            }
            "queue_remove" => {
                queue::remove(&self.queue_dir(), text(a, "id"))?;
                out(queue::list(&self.queue_dir()))
            }
            // Email alerts
            "mail_password" => {
                host.set_secret("mail", text(a, "password"))?;
                Ok(Value::Null)
            }
            "test_mail" => {
                let mail: crate::alerts::Mail = get(a, "mail")?;
                let given = text(a, "password");
                let password = if given.is_empty() { host.secret("mail").unwrap_or_default() } else { given.to_string() };
                let station = odoo_jobs::computer_name();
                crate::alerts::send(&mail, &password, &format!("LabelForge on {station}: test"), &format!("Email alerts from LabelForge on {station} work."))?;
                Ok(format!("Sent to {}", mail.to.trim()).into())
            }
            "log_print" => {
                let mut run: api::RunRequest = get(a, "run")?;
                run.by = self.user_name();
                out(api::log_dialog_print(&self.history_dir()?, &run, text(a, "file"), text(a, "reprint_of"))?)
            }
            "print_history" => out(api::read_history(&self.history_dir()?, 500)),
            "load_job" => out(api::load_job(&self.history_dir()?, text(a, "id"))?),

            // Files
            "read_label" => out(library::read_label(Path::new(text(a, "path")))?),
            "write_label" => {
                let l: Label = get(a, "label")?;
                let (p, json) = (Path::new(text(a, "path")), l.to_json());
                write_file(p, json.as_bytes())?;
                // In the labels folder, each save is a version.
                out(match self.labels_dir() {
                    Some(d) => versions::record(&d, p, &json, &self.user_name(), text(a, "note"))?,
                    None => None,
                })
            }
            "list_labels" => {
                let dir = self.labels_dir().ok_or("Choose the labels folder in Settings first")?;
                let required = self.settings().require_approval;
                let mut v = Vec::new();
                for i in library::labels(&dir)? {
                    let approved = !required || versions::approved(&dir, Path::new(&i.path)).is_some();
                    let mut j = out(&i)?;
                    j["approved"] = approved.into();
                    v.push(j);
                }
                Ok(v.into())
            }
            // Forms: print screens of the user's own, next to the labels
            "list_forms" => out(form::list(&self.labels_dir().ok_or("Choose the labels folder in Settings first")?)?),
            "read_form" => out(form::read(&self.form_file(text(a, "path"))?)?),
            "write_form" => {
                let f: form::Form = get(a, "form")?;
                if let Some(m) = f.mistakes().first() {
                    return Err(m.clone());
                }
                let dir = self.labels_dir().ok_or("Choose the labels folder in Settings first")?;
                let old = if text(a, "path").is_empty() { None } else { Some(self.form_file(text(a, "path"))?) };
                let file = format!("{}.lff", library::file_name(&f.name));
                let new = old.as_ref().and_then(|o| o.parent()).unwrap_or(&dir).join(file);
                let same = old.as_ref().is_some_and(|o| matches!((o.canonicalize(), new.canonicalize()), (Ok(a), Ok(b)) if a == b));
                if new.exists() && !same {
                    return Err(format!("There is already a form called '{}'", f.name.trim()));
                }
                write_file(&new, f.to_json().as_bytes())?;
                // A form that got another name leaves its old file.
                if let Some(o) = old.filter(|_| !same) {
                    let _ = std::fs::remove_file(o);
                }
                Ok(new.display().to_string().into())
            }
            "delete_form" => {
                let p = self.form_file(text(a, "path"))?;
                std::fs::remove_file(&p).map_err(|e| format!("Cannot delete {}: {e}", p.display()))?;
                Ok(Value::Null)
            }
            "form_preview" => {
                let f: form::Form = get(a, "form")?;
                out(form::preview(&self.offer(), &f, &get(a, "values")?, a.get("quantity").and_then(Value::as_u64).unwrap_or(1) as u32, Ok(None)))
            }
            "print_form" => {
                let f = form::read(&self.form_file(text(a, "path"))?)?;
                if let Some(m) = f.mistakes().first() {
                    return Err(format!("This form cannot be used yet. {m}"));
                }
                out(form::print(&self.offer(), &f, &get(a, "values")?, a.get("quantity").and_then(Value::as_u64).unwrap_or(1) as u32, text(a, "printer"), &self.user_name(), Ok(None))?)
            }
            "list_templates" => out(library::templates(&self.library_dir()?)?),
            "save_template" => out(library::save_template(&self.library_dir()?, text(a, "name"), &get::<Label>(a, "label")?)?),
            "list_symbols" => {
                let mut all = Vec::new();
                for (n, d) in self.symbol_dirs()?.iter().enumerate() {
                    let top = if n == 0 { "My symbols".to_string() } else { d.file_name().unwrap_or_default().to_string_lossy().to_string() };
                    // A network folder that is offline must not hide the others.
                    for mut i in library::list(d, library::PICTURES).unwrap_or_default() {
                        i.group = if i.group.is_empty() { top.clone() } else { format!("{top} / {}", i.group) };
                        all.push(i);
                    }
                }
                out(all)
            }
            "read_symbol" => {
                let p = Path::new(text(a, "path"));
                if !self.symbol_dirs()?.iter().any(|d| inside(d, p)) {
                    return Err("That file is not in a symbol folder".into());
                }
                Ok(labelforge_core::render::image_file(&p.display().to_string())?.into())
            }
            "add_symbol" => out(library::add_symbol(&self.library_dir()?, Path::new(text(a, "path")))?),

            // Work in progress, kept in case the app or computer stops.
            "autosave" => {
                let f = self.0.host.data_dir()?.join("autosave.json");
                match a.get("state") {
                    Some(v) if !v.is_null() => write_file(&f, v.to_string().as_bytes())?,
                    _ => drop(std::fs::remove_file(f)),
                }
                Ok(Value::Null)
            }
            "autosaved" => Ok(std::fs::read_to_string(self.0.host.data_dir()?.join("autosave.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)),
            _ => Err(format!("Unknown command '{cmd}'")),
        }
    }
}

/// What a command needs from the person at the computer.
fn right(cmd: &str) -> Right {
    match cmd {
        // What the window needs before anyone is logged in.
        "session" | "login" | "logout" | "version" | "symbologies" | "fonts" | "sms_r1" | "example_label" | "render" => Right::None,
        "write_label" | "save_template" | "add_symbol" | "note_version" | "queue_move" | "queue_remove" | "write_form" | "delete_form" => Right::Design,
        "approve_version" => Right::Approve,
        "save_settings" | "save_connection" | "delete_connection" | "test_connection" | "save_printer" | "delete_printer" | "test_printer" | "driver_settings" | "new_share_key"
        | "set_counter" | "odoo_rule_check" | "list_users" | "save_user" | "delete_user" | "mail_password" | "test_mail" | "save_scale" | "delete_scale" | "test_scale" => Right::Admin,
        _ => Right::Print,
    }
}

/// Write through a temporary file, so a crash never leaves half a file.
fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Cannot write {}: {e}", path.display());
    let mut name = path.file_name().ok_or("No file name")?.to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(err)?;
    }
    std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

fn inside(dir: &Path, file: &Path) -> bool {
    matches!((dir.canonicalize(), file.canonicalize()), (Ok(d), Ok(f)) if f.starts_with(&d))
}

/// This computer's address on the local network. Nothing is sent: connecting
/// a UDP socket only picks the network card.
fn own_address() -> String {
    let pick = || {
        let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.168.255.254:9").ok()?;
        Some(s.local_addr().ok()?.ip().to_string())
    };
    pick().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Test(PathBuf, Mutex<HashMap<String, String>>);

    impl Host for Test {
        fn config_dir(&self) -> Result<PathBuf, String> {
            Ok(self.0.join("config"))
        }
        fn data_dir(&self) -> Result<PathBuf, String> {
            Ok(self.0.join("data"))
        }
        fn secret(&self, name: &str) -> Option<String> {
            self.1.lock().unwrap().get(name).cloned()
        }
        fn set_secret(&self, name: &str, value: &str) -> Result<(), String> {
            let mut m = self.1.lock().unwrap();
            if value.is_empty() { m.remove(name); } else { m.insert(name.into(), value.into()); }
            Ok(())
        }
    }

    #[test]
    fn a_label_takes_its_weight_from_the_scale() {
        use labelforge_core::model::{InputRules, VarSource, Variable};
        use std::io::Read;
        let dir = std::env::temp_dir().join(format!("lf-app-scale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = App::new(Test(dir.clone(), Default::default()));
        let run = |cmd: &str, args: Value| app.run(cmd, args);
        // The weight is still moving when the scale is first asked.
        let scale = crate::scales::tests::answering("SI\r\n", &["S D      1.31 kg\r\n", "S S      1.25 kg\r\n"]);
        run("save_scale", json!({ "scale": scale, "old_name": "" })).unwrap();
        assert_eq!(run("read_scale", json!({ "name": "*", "unit": "g" })).unwrap(), json!({ "text": "1250", "unit": "g", "stable": true, "raw": "S S      1.25 kg" }));
        assert_eq!(run("test_scale", json!({ "scale": scale })).unwrap()["text"], "1.25");
        assert_eq!(run("read_scale", json!({ "name": "Floor" })).unwrap_err(), "There is no scale called 'Floor' on this computer (Settings > Scales)");

        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let printer = json!({ "name": "Godex", "host": "127.0.0.1", "port": l.local_addr().unwrap().port() });
        run("save_printer", json!({ "printer": printer, "old_name": "" })).unwrap();
        std::thread::spawn(move || l.incoming().flatten().for_each(|mut c| { let _ = c.read_to_end(&mut Vec::new()); }));
        let rules = InputRules { scale: "Bench".into(), scale_decimals: Some(1), min: "0.5".into(), ..Default::default() };
        let mut label = Label { name: "Box".into(), ..Default::default() };
        label.variables.push(Variable { name: "weight".into(), source: VarSource::Prompt { prompt: String::new(), default: "9.9".into(), rules } });
        let print = |inputs: Value| run("print_direct", json!({ "req": { "run": { "label": label, "quantity": 1, "inputs": inputs }, "printer": printer }, "file": "" }));
        // Weighed when it prints: never the sample of the designer.
        assert_eq!(print(json!({})).unwrap()["first"]["weight"], "1.3");
        assert_eq!(print(json!({ "weight": " " })).unwrap()["first"]["weight"], "1.3");
        // A weight that came with the request is kept.
        assert_eq!(print(json!({ "weight": "7.0" })).unwrap()["first"]["weight"], "7.0");
        assert_eq!(print(json!({ "weight": "0.2" })).unwrap_err(), "Label 1: weight must be at least 0.5");

        // Other programs (and Odoo, and the watched folder) print by name.
        std::fs::create_dir_all(dir.join("labels")).unwrap();
        std::fs::write(dir.join("labels/Box.lfl"), label.to_json()).unwrap();
        run("save_settings", json!({ "settings": { "labels_dir": dir.join("labels") } })).unwrap();
        assert_eq!(app.settings().scales.len(), 1, "saving the settings keeps the scales");
        let ticket = remote::Ticket { label: "Box".into(), printer: "Godex".into(), quantity: 2, ..Default::default() };
        let rec = remote::print_ticket(&app.offer(), &ticket).unwrap();
        assert_eq!((rec.count, rec.first["weight"].as_str(), rec.last["weight"].as_str()), (2, "1.3", "1.3"));

        // Without the scale nothing prints.
        run("delete_scale", json!({ "name": "Bench" })).unwrap();
        assert_eq!(print(json!({})).unwrap_err(), "weight: There is no scale called 'Bench' on this computer (Settings > Scales)");
        assert_eq!(api::print_direct(&api::DirectRequest { run: api::RunRequest { label: label.clone(), quantity: 1, ..Default::default() }, printer: serde_json::from_value(printer.clone()).unwrap() }).unwrap_err(), "Label 1: weight: there is no weight from the scale yet");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_form_prints_its_labels_with_the_answers() {
        use labelforge_core::model::{InputRules, VarSource, Variable};
        use std::io::Read;
        let dir = std::env::temp_dir().join(format!("lf-app-form-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = App::new(Test(dir.clone(), Default::default()));
        let run = |cmd: &str, args: Value| app.run(cmd, args);
        assert_eq!(run("list_forms", json!({})).unwrap_err(), "Choose the labels folder in Settings first");
        std::fs::create_dir_all(dir.join("labels/Stores")).unwrap();
        run("save_settings", json!({ "settings": { "labels_dir": dir.join("labels") } })).unwrap();
        let prompt = |name: &str, rules: InputRules| Variable { name: name.into(), source: VarSource::Prompt { prompt: String::new(), default: "1".into(), rules } };
        for (file, name, vars) in [("Part tag", "Part tag", vec!["part", "result"]), ("Stores/Box label", "Box label", vec!["part", "weight"])] {
            let mut label = Label { name: name.into(), ..Default::default() };
            label.variables = vars.into_iter().map(|v| prompt(v, InputRules { scale: if v == "weight" { "*".into() } else { String::new() }, ..Default::default() })).collect();
            std::fs::write(dir.join(format!("labels/{file}.lfl")), label.to_json()).unwrap();
        }
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        run("save_printer", json!({ "printer": { "name": "Godex", "host": "127.0.0.1", "port": l.local_addr().unwrap().port() }, "old_name": "" })).unwrap();
        std::thread::spawn(move || l.incoming().flatten().for_each(|mut c| { let _ = c.read_to_end(&mut Vec::new()); }));
        let scale = crate::scales::tests::answering("SI\r\n", &["S S      2.50 kg\r\n"]);
        run("save_scale", json!({ "scale": scale, "old_name": "" })).unwrap();

        let form = json!({
            "name": "Goods in",
            "ask_quantity": true,
            "labels": [{ "label": "Part tag" }, { "label": "Box label", "copies": "boxes" }, { "label": "Missing", "copies": "1", "when": "result", "is": "Hold" }],
            "fields": [
                { "name": "part", "caption": "Part number", "required": true, "upper": true },
                { "name": "boxes", "caption": "Boxes", "kind": "number", "default": "2" },
                { "name": "result", "kind": "buttons", "options": ["OK", "Hold"], "default": "OK" },
                { "name": "weight", "caption": "Weight", "kind": "weight", "unit": "g" },
            ],
        });
        // A form with a mistake is not saved.
        assert_eq!(run("write_form", json!({ "form": { "name": "Goods in" }, "path": "" })).unwrap_err(), "Choose the label that the form prints");
        let path = run("write_form", json!({ "form": form, "path": "" })).unwrap();
        assert!(path.as_str().unwrap().ends_with("Goods in.lff"), "{path}");
        assert_eq!(run("write_form", json!({ "form": form, "path": "" })).unwrap_err(), "There is already a form called 'Goods in'");
        run("write_form", json!({ "form": form, "path": path })).unwrap();
        let list = run("list_forms", json!({})).unwrap();
        assert_eq!((list.as_array().unwrap().len(), list[0]["name"].as_str()), (1, Some("Goods in")));
        assert_eq!(run("read_form", json!({ "path": path })).unwrap()["fields"][0]["caption"], "Part number");
        // Only form files in the labels folder.
        assert_eq!(run("read_form", json!({ "path": dir.join("labels/Part tag.lfl") })).unwrap_err(), "That is not a form in the labels folder");
        assert_eq!(run("delete_form", json!({ "path": dir.join("settings.lff") })).unwrap_err(), "That is not a form in the labels folder");

        // On the screen: both labels, with a sample for the weight.
        let shown = run("form_preview", json!({ "form": form, "values": { "part": "ab-1" }, "quantity": 3 })).unwrap();
        assert_eq!(shown.as_array().unwrap().iter().map(|s| (s["label"].as_str().unwrap(), s["copies"].as_u64().unwrap(), s["errors"].as_array().unwrap().len())).collect::<Vec<_>>(), [("Part tag", 3, 0), ("Box label", 2, 0)]);
        assert!(shown[0]["svg"].as_str().unwrap().starts_with("<svg"));
        let shown = run("form_preview", json!({ "form": form, "values": { "result": "Hold" }, "quantity": 1 })).unwrap();
        assert_eq!(shown[0]["errors"], json!(["Part number is required"]));
        assert!(shown[2]["errors"][0].as_str().unwrap().contains("Missing"), "{shown}");

        // Printing: the weight is read, and each label gets what it asks for.
        let done = run("print_form", json!({ "path": path, "values": { "part": "ab-1" }, "quantity": 3, "printer": "Godex" })).unwrap();
        assert_eq!(done["text"], "Printed 5 labels: 3 Part tag, 2 Box label");
        assert_eq!((done["records"][0]["first"]["part"].as_str(), done["records"][1]["first"]["weight"].as_str()), (Some("AB-1"), Some("2500")));
        assert_eq!(run("print_history", json!({})).unwrap().as_array().unwrap().len(), 2);
        // Nothing comes out when one of the labels cannot print.
        let err = run("print_form", json!({ "path": path, "values": { "part": "A", "result": "Hold" }, "quantity": 1, "printer": "Godex" })).unwrap_err();
        assert!(err.contains("Missing"), "{err}");
        assert_eq!(run("print_form", json!({ "path": path, "values": {}, "quantity": 1, "printer": "Godex" })).unwrap_err(), "Part number is required");
        assert_eq!(run("print_form", json!({ "path": path, "values": { "part": "A" }, "quantity": 1, "printer": "Zebra" })).unwrap_err(), "There is no printer called 'Zebra' here");
        assert_eq!(run("print_history", json!({})).unwrap().as_array().unwrap().len(), 2);

        // Another name: the old file goes.
        let mut renamed = form.clone();
        renamed["name"] = json!("Goods inwards");
        let new = run("write_form", json!({ "form": renamed, "path": path })).unwrap();
        assert!(new.as_str().unwrap().ends_with("Goods inwards.lff") && !Path::new(path.as_str().unwrap()).exists());
        run("delete_form", json!({ "path": new })).unwrap();
        assert_eq!(run("list_forms", json!({})).unwrap(), json!([]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn jobs_wait_for_their_printer_and_alerts_go_out() {
        use std::io::Read;
        let dir = std::env::temp_dir().join(format!("lf-app-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = App::new(Test(dir.clone(), Default::default()));
        let run = |cmd: &str, args: Value| app.run(cmd, args);
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let spare = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let main = json!({ "name": "Main", "host": "127.0.0.1", "port": dead, "hold": true });
        run("save_printer", json!({ "printer": main, "old_name": "" })).unwrap();
        run("save_printer", json!({ "printer": { "name": "Spare", "host": "127.0.0.1", "port": spare.local_addr().unwrap().port() }, "old_name": "" })).unwrap();
        let req = json!({ "run": { "label": Label { name: "Tag".into(), ..Default::default() }, "quantity": 2 }, "printer": main });

        // The printer is off: the job waits, and is not in the history.
        let rec = run("print_direct", json!({ "req": req, "file": "tag.lfl" })).unwrap();
        assert!(rec["waiting"].as_str().unwrap().starts_with("Cannot reach printer"), "{rec}");
        let list = run("queue_list", json!({})).unwrap();
        assert_eq!((list.as_array().unwrap().len(), &list[0]["label"], &list[0]["count"], &list[0]["printer"]), (1, &json!("Tag"), &json!(2), &json!("Main")));
        assert_eq!(run("print_history", json!({})).unwrap(), json!([]));
        let id = list[0]["id"].as_str().unwrap().to_string();
        // Trying again while it is still off changes nothing.
        assert_eq!(run("queue_retry", json!({ "id": id })).unwrap()[0]["tries"], 1);
        assert_eq!(app.0.log.lock().unwrap()[0]["text"].as_str().unwrap().split(". ").next(), Some("'Tag' for Main: 2 labels waiting for the printer"));

        // An email after it has waited too long, once.
        let (port, got) = crate::alerts::tests::server();
        run("save_settings", json!({ "settings": { "mail": { "on": true, "host": "127.0.0.1", "port": port, "security": "none", "from": "labels@shop.example", "to": "dan@shop.example", "waiting_minutes": 5 } } })).unwrap();
        app.work_queue();
        let info = dir.join("data/queue").join(format!("{id}.json"));
        std::fs::write(&info, std::fs::read_to_string(&info).unwrap().replace(&chrono::Local::now().format("%Y-").to_string(), "2020-")).unwrap();
        app.work_queue();
        let said = got.join().unwrap();
        assert!(said.contains("1 print job is waiting for a printer") && said.contains("Tag: 2 labels for Main, since 2020-") && said.contains("Waiting for more than 5 minutes"), "{said}");
        assert_eq!(run("queue_list", json!({})).unwrap()[0]["told"], true);
        app.work_queue();

        // Someone sends it to another printer.
        assert!(run("queue_move", json!({ "id": id, "printer": "Nowhere" })).is_err());
        let printed = std::thread::spawn(move || { let mut v = String::new(); spare.accept().unwrap().0.read_to_string(&mut v).unwrap(); v });
        assert_eq!(run("queue_move", json!({ "id": id, "printer": "Spare" })).unwrap(), json!([]));
        assert!(printed.join().unwrap().contains("^PQ2"), "two labels came out");
        let hist = run("print_history", json!({})).unwrap();
        assert_eq!((&hist[0]["printer"], &hist[0]["count"], &hist[0]["file"]), (&json!("Spare"), &json!(2), &json!("tag.lfl")));
        assert!(hist[0]["note"].as_str().unwrap().starts_with("Waited for the printer since 2020-"));
        assert!(run("queue_remove", json!({ "id": id })).is_err());

        // A print that nobody watches fails: an email, when that is asked for.
        let (port, got) = crate::alerts::tests::server();
        let mail = json!({ "on": true, "host": "127.0.0.1", "port": port, "security": "none", "from": "labels@shop.example", "to": "dan@shop.example", "failed": true });
        run("save_settings", json!({ "settings": { "mail": mail } })).unwrap();
        let notice = |by: &str| app.notice(&queue::Notice { kind: "failed", printer: "Main".into(), label: "Tag".into(), count: 0, by: by.into(), text: "Cannot reach printer".into() });
        notice("Dan"); // at the screen: no email
        notice("Odoo");
        notice("Odoo"); // the same again: not twice
        let said = got.join().unwrap();
        assert!(said.contains("A print for Main failed") && said.contains("'Tag' for Main, asked for by Odoo, was not printed."), "{said}");
        assert_eq!(said.matches("Subject:").count(), 1);

        // The password is in the keychain, and the test email says what is wrong.
        run("mail_password", json!({ "password": "s3cret" })).unwrap();
        assert_eq!(app.0.host.secret("mail").as_deref(), Some("s3cret"));
        assert!(!std::fs::read_to_string(dir.join("config/settings.json")).unwrap().contains("s3cret"));
        let (port, got) = crate::alerts::tests::server();
        assert_eq!(run("test_mail", json!({ "mail": { "host": "127.0.0.1", "port": port, "security": "none", "from": "labels@shop.example", "to": "dan@shop.example" } })).unwrap(), "Sent to dan@shop.example");
        assert!(got.join().unwrap().contains("Email alerts from LabelForge on "));
        assert!(run("test_mail", json!({ "mail": { "host": "127.0.0.1", "port": dead, "security": "none", "from": "a@b.example", "to": "c@d.example" } })).unwrap_err().starts_with("Mail server 127.0.0.1: "));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_secrets_and_files() {
        let dir = std::env::temp_dir().join(format!("lf-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = App::new(Test(dir.clone(), Default::default()));
        let file = || std::fs::read_to_string(dir.join("config/settings.json")).unwrap();

        // Keys go to the keychain, follow a rename and are never in the file.
        let far = json!({ "name": "Rebo", "connection": "remote", "host": "10.0.0.5", "queue": "SMS-R1", "key": "top-secret" });
        app.run("save_printer", json!({ "printer": far, "old_name": "" })).unwrap();
        app.run("save_connection", json!({ "connection": { "name": "erp", "kind": "postgres" }, "secret": "hunter2" })).unwrap();
        assert!(!file().contains("top-secret") && !file().contains("hunter2"));
        let mut p = app.settings().printers[0].clone();
        assert_eq!(app.with_key(p.clone()).key, "top-secret");
        p.name = "Rebo shop".into();
        app.run("save_printer", json!({ "printer": p, "old_name": "Rebo" })).unwrap();
        assert_eq!(app.with_key(app.settings().printers[0].clone()).key, "top-secret");
        assert_eq!((app.settings().printers.len(), app.0.host.secret("printer:Rebo")), (1, None));
        assert_eq!(app.connection("erp").unwrap().secret, "hunter2");

        // Saving general settings keeps printers and connections.
        let symbols = dir.join("logos");
        std::fs::create_dir_all(symbols.join("Customers")).unwrap();
        std::fs::write(symbols.join("Customers/acme.svg"), "<svg/>").unwrap();
        std::fs::write(dir.join("private.svg"), "<svg/>").unwrap();
        app.run("save_settings", json!({ "settings": { "symbol_dirs": [symbols], "labels_dir": dir.join("labels") } })).unwrap();
        assert_eq!((app.settings().printers.len(), app.settings().connections.len()), (1, 1));
        let list = app.run("list_symbols", Value::Null).unwrap();
        assert_eq!(list[0]["group"], "logos / Customers");
        assert!(app.run("read_symbol", json!({ "path": list[0]["path"] })).unwrap().as_str().unwrap().starts_with("data:image/svg+xml"));
        for p in [dir.join("private.svg"), symbols.join("../private.svg")] {
            assert!(app.run("read_symbol", json!({ "path": p })).is_err());
        }

        // Labels, autosave.
        let label = Label { name: "A".into(), ..Default::default() };
        app.run("write_label", json!({ "path": dir.join("labels/a.lfl"), "label": label })).unwrap();
        assert_eq!(app.run("list_labels", Value::Null).unwrap()[0]["name"], "a");
        assert_eq!(app.run("read_label", json!({ "path": dir.join("labels/a.lfl") })).unwrap()["name"], "A");
        app.run("autosave", json!({ "state": { "path": "x" } })).unwrap();
        assert_eq!(app.run("autosaved", Value::Null).unwrap()["path"], "x");
        app.run("autosave", json!({})).unwrap();
        assert!(app.run("autosaved", Value::Null).unwrap().is_null());

        // A damaged settings file is reported, not replaced.
        std::fs::write(dir.join("config/settings.json"), "{oops").unwrap();
        assert!(app.run("delete_printer", json!({ "name": "Rebo shop" })).unwrap_err().contains("damaged"));
        assert_eq!(file(), "{oops");
        assert!(app.run("nope", Value::Null).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn users_limit_what_can_be_done_and_saves_become_versions() {
        let dir = std::env::temp_dir().join(format!("lf-app-users-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels")).unwrap();
        let app = App::new(Test(dir.clone(), Default::default()));
        let run = |cmd: &str, args: Value| app.run(cmd, args);
        let login = |name: &str, password: &str| run("login", json!({ "name": name, "password": password }));
        let file = dir.join("labels/tag.lfl").display().to_string();
        let save = |name: &str| run("write_label", json!({ "path": file, "label": Label { name: name.into(), ..Default::default() } }));

        // Without users everything is open, and nobody is named.
        run("save_settings", json!({ "settings": { "labels_dir": dir.join("labels"), "require_approval": true, "approve_other": true } })).unwrap();
        assert_eq!(save("one").unwrap()["n"], 1);
        assert_eq!(run("session", json!({})).unwrap(), json!({ "users": [], "user": null, "lock_minutes": 0, "approval": true }));

        // The first user is an administrator and is logged in at once.
        assert!(run("save_user", json!({ "name": "Olly", "role": "operator", "password": "1234" })).is_err());
        run("save_user", json!({ "name": "Ada", "role": "admin", "password": "s3cret" })).unwrap();
        assert_eq!(run("session", json!({})).unwrap()["user"]["name"], "Ada");
        for (n, r) in [("Olly", "operator"), ("Dan", "designer"), ("Cid", "approver")] {
            run("save_user", json!({ "name": n, "role": r, "password": "1234" })).unwrap();
        }
        assert_eq!(run("session", json!({})).unwrap()["user"]["name"], "Ada", "adding others does not change who is logged in");

        // Logged out: only what the window needs to start.
        run("logout", json!({})).unwrap();
        assert_eq!(save("two").unwrap_err(), "Log in first");
        assert_eq!(run("get_settings", json!({})).unwrap_err(), "Log in first");
        assert!(run("version", json!({})).is_ok() && run("session", json!({})).unwrap()["users"].as_array().unwrap().len() == 4);
        assert_eq!(login("Olly", "wrong").unwrap_err(), "Wrong name or password");

        // An operator prints, and changes nothing.
        login("olly", "1234").unwrap();
        assert_eq!(save("two").unwrap_err(), "Olly cannot do this. It needs a designer.");
        assert!(run("save_settings", json!({ "settings": {} })).unwrap_err().contains("needs an administrator"));
        assert!(run("list_labels", json!({})).is_ok() && run("share_status", json!({})).unwrap()["key"] == "");
        assert!(run("label_for_print", json!({ "path": file })).unwrap_err().contains("not approved"));
        assert_eq!(run("list_labels", json!({})).unwrap()[0]["approved"], false);

        // A designer saves versions under their name, and cannot approve.
        login("Dan", "1234").unwrap();
        assert_eq!(save("two").unwrap()["by"], "Dan");
        assert!(run("approve_version", json!({ "path": file, "n": 2, "on": true })).unwrap_err().contains("needs an approver"));
        run("change_password", json!({ "old": "1234", "new": "pencil" })).unwrap();
        assert!(login("Dan", "1234").is_err() && login("Dan", "pencil").is_ok());

        // An approver approves what someone else saved, and that is what prints.
        login("Cid", "1234").unwrap();
        assert_eq!(save("three").unwrap()["n"], 3);
        assert!(run("approve_version", json!({ "path": file, "n": 3, "on": true })).unwrap_err().contains("Someone else must approve"));
        let all = run("approve_version", json!({ "path": file, "n": 2, "on": true })).unwrap();
        assert_eq!((all[1]["approved_by"].as_str(), all[1]["by"].as_str()), (Some("Cid"), Some("Dan")));
        let got = run("label_for_print", json!({ "path": file })).unwrap();
        assert_eq!((got["label"]["name"].as_str(), got["version"].as_str()), (Some("two"), Some("2")));
        assert_eq!(run("list_labels", json!({})).unwrap()[0]["approved"], true);
        assert_eq!(run("read_version", json!({ "path": file, "n": 1 })).unwrap()["name"], "one");
        let state = run("label_versions", json!({ "path": file })).unwrap();
        assert_eq!((state["kept"].as_bool(), state["versions"].as_array().map(|v| v.len())), (Some(true), Some(3)));
        assert_eq!(run("label_versions", json!({ "path": dir.join("elsewhere.lfl") })).unwrap()["kept"], false);

        // When the last user goes, everything is open again.
        login("Ada", "s3cret").unwrap();
        for n in ["Olly", "Dan", "Cid", "Ada"] {
            run("delete_user", json!({ "name": n })).unwrap();
        }
        assert!(run("session", json!({})).unwrap()["user"].is_null() && save("four").is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
