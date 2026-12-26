//! Printing from a watched folder: other software drops a file, LabelForge
//! prints it.
//!
//! * `*.json`: one print request, the same as `POST /api/print`
//!   (see [`labelforge_core::remote::Ticket`]).
//! * `*.csv`: one label per row. The columns `label`, `printer` and `copies`
//!   say what to print (`label` may be left out if the file is named after
//!   it, e.g. `part-tag.csv`); all other columns are values for the label.
//!
//! A file is moved to `printing` while it is worked on, then to `done` or
//! `failed` (with the reason in a `.txt` next to it), so nothing prints twice.

use labelforge_core::api::RunRecord;
use labelforge_core::remote::{print_ticket, Offer, Ticket};
use labelforge_core::DataSource;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The print requests in a CSV file: neighbouring rows for the same label and
/// printer are printed as one run.
fn csv_tickets(path: &Path) -> Result<Vec<Ticket>, String> {
    let src = DataSource { kind: "csv".into(), path: path.display().to_string(), limit: 100_000, ..Default::default() };
    let t = crate::load(&src, None)?;
    let col = |names: &[&str]| t.columns.iter().position(|c| names.iter().any(|n| c.eq_ignore_ascii_case(n)));
    let (label, printer, copies) = (col(&["label"]), col(&["printer"]), col(&["copies", "quantity", "qty"]));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut out: Vec<Ticket> = Vec::new();
    for (n, row) in t.rows.iter().enumerate() {
        let get = |i: Option<usize>| i.map(|i| row[i].trim()).unwrap_or("");
        let name = if get(label).is_empty() { &stem } else { get(label) };
        let count = match copies {
            Some(_) => crate::copies(&t.columns, row, &t.columns[copies.unwrap()], 1).map_err(|e| format!("Row {}: {e}", n + 2))?,
            None => 1,
        };
        let values: HashMap<String, String> = t.columns.iter().cloned().zip(row.iter().cloned()).enumerate().filter(|(i, _)| ![label, printer].contains(&Some(*i))).map(|(_, v)| v).collect();
        match out.last_mut() {
            Some(l) if l.label == name && l.printer == get(printer) => l.records.push(RunRecord { values, copies: count }),
            _ => out.push(Ticket { label: name.into(), printer: get(printer).into(), records: vec![RunRecord { values, copies: count }], ..Default::default() }),
        }
    }
    if out.is_empty() { Err("The file has no rows".into()) } else { Ok(out) }
}

/// Labels printed or put in the queue, and whether any wait there.
fn print_file(offer: &Offer, path: &Path) -> Result<(u64, bool), String> {
    let json = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let tickets = if json {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        vec![serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("Not a print request: {e}"))?]
    } else {
        csv_tickets(path)?
    };
    let (mut n, mut waiting) = (0, false);
    for t in &tickets {
        let rec = print_ticket(offer, &Ticket { by: "Watched folder".into(), ..t.clone() }).map_err(|e| if n > 0 { format!("{e}\r\n{n} labels were printed before this.") } else { e })?;
        n += rec.count;
        waiting |= !rec.waiting.is_empty();
    }
    Ok((n, waiting))
}

/// Move into a sub-folder without replacing a file already there.
fn move_to(dir: &Path, sub: &str, path: &Path) -> Result<PathBuf, String> {
    let to = dir.join(sub);
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let (stem, ext) = (path.file_stem().unwrap_or_default().to_string_lossy(), path.extension().unwrap_or_default().to_string_lossy());
    let mut target = to.join(path.file_name().unwrap_or_default());
    let mut n = 2;
    while target.exists() {
        target = to.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    std::fs::rename(path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Look at the folder once. `sizes` remembers files seen last time: only a
/// file that has stopped growing is taken. Returns a line per finished file.
pub fn scan(dir: &Path, offer: &Offer, sizes: &mut HashMap<PathBuf, u64>) -> Vec<Result<String, String>> {
    let mut log = Vec::new();
    let mut now = HashMap::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    for p in files {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if !p.is_file() || name.starts_with('.') || !["json", "csv"].contains(&ext.as_str()) {
            continue;
        }
        let size = p.metadata().map(|m| m.len()).unwrap_or(0);
        if size == 0 || sizes.get(&p) != Some(&size) {
            now.insert(p, size);
            continue;
        }
        // Whoever moves the file first prints it.
        let Ok(work) = move_to(dir, "printing", &p) else { continue };
        let result = print_file(offer, &work);
        let kept = move_to(dir, if result.is_ok() { "done" } else { "failed" }, &work).unwrap_or(work);
        log.push(match result {
            Ok((n, waiting)) => Ok(format!("{name}: {}", labelforge_core::api::outcome(n, waiting))),
            Err(e) => {
                let _ = std::fs::write(kept.with_extension(format!("{ext}.txt")), &e);
                Err(format!("{name}: {e}"))
            }
        });
    }
    *sizes = now;
    log
}

/// Watches until dropped.
pub struct Watcher(Arc<AtomicBool>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn start(dir: PathBuf, offer: impl Fn() -> Offer + Send + 'static, report: impl Fn(Result<String, String>) + Send + 'static) -> Watcher {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        let mut sizes = HashMap::new();
        while !stopped.load(Ordering::Relaxed) {
            scan(&dir, &offer(), &mut sizes).into_iter().for_each(&report);
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    Watcher(stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use labelforge_core::printer::Printer;
    use std::io::Read;

    #[test]
    fn prints_dropped_files_once() {
        let dir = std::env::temp_dir().join(format!("lf-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("labels")).unwrap();
        std::fs::copy("../../examples/part-tag.lfl", dir.join("labels/part-tag.lfl")).unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let printer = Printer { name: "Godex".into(), host: "127.0.0.1".into(), port: l.local_addr().unwrap().port(), ..Default::default() };
        let printed = std::thread::spawn(move || (0..2).map(|_| { let mut v = String::new(); l.accept().unwrap().0.read_to_string(&mut v).unwrap(); v.matches("^XA").count() }).collect::<Vec<_>>());
        let offer = Offer { printers: vec![printer], history_dir: dir.join("history"), counter_dir: dir.join("counters"), labels_dir: Some(dir.join("labels")), ..Default::default() };
        let inbox = dir.join("in");
        std::fs::create_dir_all(&inbox).unwrap();
        std::fs::write(inbox.join("part-tag.csv"), "part,copies\n100,2\n200,1\n").unwrap();
        std::fs::write(inbox.join("order.json"), r#"{"label":"part-tag","printer":"godex","quantity":1,"values":{"part":"300"}}"#).unwrap();
        std::fs::write(inbox.join("bad.json"), r#"{"label":"nope"}"#).unwrap();
        std::fs::write(inbox.join("notes.txt"), "left alone").unwrap();
        let mut sizes = HashMap::new();
        assert!(scan(&inbox, &offer, &mut sizes).is_empty(), "files may still be growing");
        let log = scan(&inbox, &offer, &mut sizes);
        assert_eq!(log.len(), 3);
        assert!(log[0].as_ref().unwrap_err().contains("no label called 'nope'"));
        assert_eq!(log[1], Ok("order.json: 1 label printed".into()));
        assert_eq!(log[2], Ok("part-tag.csv: 3 labels printed".into()));
        assert_eq!(printed.join().unwrap(), [1, 3]);
        assert!(scan(&inbox, &offer, &mut sizes).is_empty());
        assert!(inbox.join("done/order.json").exists() && inbox.join("failed/bad.json").exists() && inbox.join("notes.txt").exists());
        assert!(std::fs::read_to_string(inbox.join("failed/bad.json.txt")).unwrap().contains("nope"));
        let hist = labelforge_core::api::read_history(&offer.history_dir, 9);
        assert_eq!((hist.len(), hist[0].last["part"].as_str()), (2, "200"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
