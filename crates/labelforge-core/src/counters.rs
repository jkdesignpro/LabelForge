//! Global counters shared between labels, print runs and computers.
//!
//! Each counter is a small text file `<name>.counter` in a counter folder,
//! holding the next free number. Put the folder on a network share and every
//! PC printing from it draws from the same sequence, so serials never repeat.
//! A lock file guards each update; a lock older than 30 s is treated as left
//! behind by a crashed program and removed.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

fn valid(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) || name.starts_with('.') {
        return Err(format!("Counter name '{name}' may only use letters, digits, - _ ."));
    }
    Ok(())
}

fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.counter"))
}

struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn lock(dir: &Path, name: &str) -> Result<Lock, String> {
    let p = dir.join(format!("{name}.lock"));
    let start = Instant::now();
    loop {
        match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => {
                let _ = write!(f, "{}", std::process::id());
                return Ok(Lock(p));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .map(|t| SystemTime::now().duration_since(t).unwrap_or_default() > Duration::from_secs(30))
                    .unwrap_or(false);
                if stale {
                    let _ = fs::remove_file(&p);
                    continue;
                }
                if start.elapsed() > Duration::from_secs(10) {
                    return Err(format!("Counter '{name}' is busy (locked by another print). Try again."));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            // Windows says "access denied" for a moment while another print
            // removes its lock. A folder that really cannot be written stays so.
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && start.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(format!("Cannot lock counter '{name}' in {}: {e}", dir.display())),
        }
    }
}

/// The next number and the period (second line, may be missing) it belongs to.
fn read(dir: &Path, name: &str) -> Result<(i64, String), String> {
    match fs::read_to_string(file(dir, name)) {
        Ok(s) => {
            let mut l = s.lines();
            let v = l.next().unwrap_or("").trim().parse().map_err(|_| format!("Counter file for '{name}' is damaged"))?;
            Ok((v, l.next().unwrap_or("").trim().to_string()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((1, String::new())),
        Err(e) => Err(format!("Cannot read counter '{name}': {e}")),
    }
}

fn write_value(dir: &Path, name: &str, v: i64, period: &str) -> Result<(), String> {
    // Write to a temp file then rename, so a crash never leaves half a number.
    let tmp = dir.join(format!("{name}.counter.tmp"));
    fs::write(&tmp, format!("{v}\n{period}\n")).map_err(|e| format!("Cannot write counter '{name}': {e}"))?;
    fs::rename(&tmp, file(dir, name)).map_err(|e| format!("Cannot write counter '{name}': {e}"))
}

/// The period a reset rule (`day`, `week`, `month`, `year`) is in at `now`,
/// e.g. `month 2026-12`. Empty for no reset.
pub fn period(reset: &str, now: chrono::NaiveDateTime) -> Result<String, String> {
    Ok(match reset {
        "" => String::new(),
        "day" => now.format("day %Y-%m-%d").to_string(),
        "week" => now.format("week %G-%V").to_string(),
        "month" => now.format("month %Y-%m").to_string(),
        "year" => now.format("year %Y").to_string(),
        r => return Err(format!("Unknown counter reset '{r}' (use day, week, month or year)")),
    })
}

/// The next number for `period`. A counter last used in an earlier period of
/// the same kind starts again at 1. A counter that never had a reset rule, or
/// had a different one, carries on so numbers are not repeated by surprise.
fn next_in((value, stored): (i64, String), period: &str) -> i64 {
    let kind = |p: &str| p.split(' ').next().unwrap_or("").to_string();
    if !period.is_empty() && stored != period && kind(&stored) == kind(period) {
        1
    } else {
        value
    }
}

/// The next number that will be handed out (1 for a new counter).
pub fn peek(dir: &Path, name: &str) -> Result<i64, String> {
    peek_in(dir, name, "")
}

/// [`peek`] for a counter with a reset rule; see [`period`].
pub fn peek_in(dir: &Path, name: &str, period: &str) -> Result<i64, String> {
    valid(name)?;
    Ok(next_in(read(dir, name)?, period))
}

/// Reserve `amount` numbers and return the first one.
pub fn reserve(dir: &Path, name: &str, amount: i64) -> Result<i64, String> {
    reserve_in(dir, name, amount, "")
}

/// [`reserve`] for a counter with a reset rule; see [`period`].
pub fn reserve_in(dir: &Path, name: &str, amount: i64, period: &str) -> Result<i64, String> {
    valid(name)?;
    if amount < 1 {
        return Err("Reserve at least one number".into());
    }
    fs::create_dir_all(dir).map_err(|e| format!("Cannot create counter folder {}: {e}", dir.display()))?;
    let _l = lock(dir, name)?;
    let old = read(dir, name)?;
    let keep = if period.is_empty() { old.1.clone() } else { period.to_string() };
    let start = next_in(old, period);
    write_value(dir, name, start + amount, &keep)?;
    Ok(start)
}

/// Set the next number (e.g. to start a new year at 1).
pub fn set(dir: &Path, name: &str, next: i64) -> Result<(), String> {
    valid(name)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let _l = lock(dir, name)?;
    let period = read(dir, name).map(|r| r.1).unwrap_or_default();
    write_value(dir, name, next, &period)
}

/// All counters in a folder with their next numbers.
pub fn list(dir: &Path) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(name) = n.strip_suffix(".counter") {
                if let Ok((v, _)) = read(dir, name) {
                    out.push((name.to_string(), v));
                }
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resets_with_the_period() {
        let dir = std::env::temp_dir().join(format!("lf-reset-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let at = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(9, 0, 0).unwrap();
        let month = |y, m, d| period("month", at(y, m, d)).unwrap();
        assert_eq!(reserve_in(&dir, "s", 5, &month(2026, 12, 1)).unwrap(), 1);
        assert_eq!(reserve_in(&dir, "s", 5, &month(2026, 12, 31)).unwrap(), 6);
        assert_eq!(peek_in(&dir, "s", &month(2027, 1, 1)).unwrap(), 1);
        assert_eq!(reserve_in(&dir, "s", 1, &month(2027, 1, 1)).unwrap(), 1);
        assert_eq!(reserve_in(&dir, "s", 1, &month(2027, 1, 2)).unwrap(), 2);
        // Another rule on the same counter must not repeat numbers.
        assert_eq!(reserve_in(&dir, "s", 1, &period("year", at(2027, 1, 2)).unwrap()).unwrap(), 3);
        // A 0.2 counter file (one line) carries on when a rule is added.
        fs::write(dir.join("old.counter"), "500\n").unwrap();
        assert_eq!(reserve_in(&dir, "old", 1, &month(2026, 12, 1)).unwrap(), 500);
        assert_eq!(reserve_in(&dir, "old", 1, &month(2027, 1, 1)).unwrap(), 1);
        // ISO week belongs to the ISO year.
        assert_eq!(period("week", at(2027, 1, 1)).unwrap(), "week 2026-53");
        assert!(period("hour", at(2027, 1, 1)).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reserve_is_unique_across_threads() {
        let dir = std::env::temp_dir().join(format!("lf-counters-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(peek(&dir, "serial").unwrap(), 1);
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let d = dir.clone();
                std::thread::spawn(move || (0..10).map(|_| reserve(&d, "serial", 3).unwrap()).collect::<Vec<_>>())
            })
            .collect();
        let mut all: Vec<i64> = handles.into_iter().flat_map(|h| h.join().unwrap()).collect();
        all.sort();
        let expect: Vec<i64> = (0..80).map(|i| 1 + i * 3).collect();
        assert_eq!(all, expect);
        assert_eq!(peek(&dir, "serial").unwrap(), 241);
        set(&dir, "serial", 1000).unwrap();
        assert_eq!(reserve(&dir, "serial", 1).unwrap(), 1000);
        assert_eq!(list(&dir), vec![("serial".to_string(), 1001)]);
        assert!(reserve(&dir, "../x", 1).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
