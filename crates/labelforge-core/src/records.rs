//! The records of a label's data source, for screens that cannot read data
//! themselves (the page for phones and browsers): read on this computer,
//! kept for a short while, and searched here.
//!
//! Reading itself (files, databases, Odoo) is in `labelforge-data`; it comes
//! in through [`Read`].

use crate::DataSource;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The records that pass the source's own filter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Rows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Rows {
    /// One record as `column -> value`.
    pub fn record(&self, row: &[String]) -> HashMap<String, String> {
        self.columns.iter().cloned().zip(row.iter().cloned()).collect()
    }
}

/// Reads a data source with the connections of this computer.
pub type Read = Arc<dyn Fn(&DataSource) -> Result<Rows, String> + Send + Sync>;

/// How long records are used before they are read again.
pub const FRESH: Duration = Duration::from_secs(120);

struct Kept {
    source: String,
    at: Instant,
    rows: Arc<Rows>,
}
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// The records of a source: the ones read less than `max_age` ago, or read
/// now. The last 8 sources are kept.
pub fn rows(read: &Read, src: &DataSource, max_age: Duration) -> Result<Arc<Rows>, String> {
    let source = serde_json::to_string(src).map_err(|e| e.to_string())?;
    if let Some(k) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|k| k.source == source && k.at.elapsed() < max_age) {
        return Ok(k.rows.clone());
    }
    // Not under the lock: a database may take its time.
    let rows = Arc::new(read(src)?);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|k| k.source != source);
    if kept.len() >= 8 {
        kept.remove(0);
    }
    kept.push(Kept { source, at: Instant::now(), rows: rows.clone() });
    Ok(rows)
}

/// What a search found.
#[derive(Debug, Serialize, PartialEq, Default)]
pub struct Found {
    pub columns: Vec<String>,
    /// The first records that match.
    pub hits: Vec<Vec<String>>,
    /// How many match in all.
    pub total: usize,
    /// The text is exactly the value of one record: a scan. Take it.
    pub one: bool,
}

/// Find records as a scanner or a person types: a value that is exactly the
/// text wins, in the first column that has one; else every record with the
/// text somewhere. Upper and lower case are the same.
pub fn find(rows: &Rows, text: &str, limit: usize) -> Found {
    let q = text.trim().to_lowercase();
    let mut out = Found { columns: rows.columns.clone(), ..Default::default() };
    if q.is_empty() {
        return out;
    }
    let mut hits: Vec<&Vec<String>> = Vec::new();
    for c in 0..rows.columns.len() {
        hits = rows.rows.iter().filter(|r| r.get(c).is_some_and(|v| v.trim().to_lowercase() == q)).collect();
        if !hits.is_empty() {
            break;
        }
    }
    out.one = hits.len() == 1;
    if hits.is_empty() {
        hits = rows.rows.iter().filter(|r| r.iter().any(|v| v.to_lowercase().contains(&q))).collect();
    }
    out.total = hits.len();
    out.hits = hits.into_iter().take(limit).cloned().collect();
    out
}

/// Labels per record: the quantity column's value (when set) times `copies`.
pub fn copies(columns: &[String], row: &[String], quantity_column: &str, copies: u32) -> Result<u32, String> {
    if quantity_column.trim().is_empty() {
        return Ok(copies);
    }
    let i = columns.iter().position(|c| c == quantity_column.trim()).ok_or_else(|| format!("Quantity column '{quantity_column}' not found"))?;
    let v = row.get(i).map(|s| s.trim()).unwrap_or("");
    if v.is_empty() {
        return Ok(0);
    }
    let n: f64 = v.replace(',', ".").parse().map_err(|_| format!("Quantity '{v}' is not a number"))?;
    if !(0.0..=100_000.0).contains(&n) {
        return Err(format!("Quantity {v} is out of range"));
    }
    Ok((n.round() as u32).saturating_mul(copies))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn parts() -> Rows {
        let row = |a: &str, b: &str, c: &str| vec![a.to_string(), b.to_string(), c.to_string()];
        Rows { columns: vec!["part".into(), "name".into(), "bin".into()], rows: vec![row("A-100", "Bracket", "B1"), row("A-1000", "Bracket, long", "B2"), row("B1", "Shaft", "C7"), row("C-7", "Cover", "B1")] }
    }

    #[test]
    fn finds_as_a_scan_or_as_typed() {
        let t = parts();
        // A scan: exactly one value, though other records contain it.
        let f = find(&t, " a-100 ", 8);
        assert_eq!((f.one, f.total, f.hits[0][1].as_str()), (true, 1, "Bracket"));
        // The first column that has the value wins: part B1, not the bins B1.
        let f = find(&t, "b1", 8);
        assert_eq!((f.one, f.hits[0][1].as_str()), (true, "Shaft"));
        // Typed: every record with the text somewhere, the first ones shown.
        let f = find(&t, "brack", 1);
        assert_eq!((f.one, f.total, f.hits.len()), (false, 2, 1));
        // Two records with the same value: a choice, not a scan.
        let mut twice = parts();
        twice.rows.push(twice.rows[0].clone());
        assert_eq!((find(&twice, "A-100", 8).one, find(&twice, "A-100", 8).total), (false, 2));
        assert_eq!(find(&t, "nothing", 8).total, 0);
        assert_eq!(find(&t, "  ", 8), Found { columns: t.columns.clone(), ..Default::default() });
        assert_eq!(t.record(&t.rows[2])["name"], "Shaft");
    }

    #[test]
    fn records_are_kept_for_a_while() {
        let n = Arc::new(AtomicUsize::new(0));
        let m = n.clone();
        let read: Read = Arc::new(move |_| {
            m.fetch_add(1, Ordering::SeqCst);
            Ok(parts())
        });
        let src = DataSource { kind: "csv".into(), path: "kept-for-a-while.csv".into(), ..Default::default() };
        assert_eq!(rows(&read, &src, FRESH).unwrap().rows.len(), 4);
        rows(&read, &src, FRESH).unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 1);
        // Another source, and "now": read again.
        rows(&read, &DataSource { path: "kept-other.csv".into(), ..src.clone() }, FRESH).unwrap();
        rows(&read, &src, Duration::ZERO).unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 3);
        let fails: Read = Arc::new(|_| Err("no such file".into()));
        assert_eq!(rows(&fails, &DataSource { path: "kept-missing.csv".into(), ..src }, FRESH).unwrap_err(), "no such file");
    }

    #[test]
    fn quantity_from_a_column() {
        let cols = vec!["part".to_string(), "qty".to_string()];
        let row = |q: &str| vec!["A".to_string(), q.to_string()];
        assert_eq!(copies(&cols, &row("3"), "qty", 2).unwrap(), 6);
        assert_eq!(copies(&cols, &row(""), "qty", 1).unwrap(), 0);
        assert_eq!(copies(&cols, &row("x"), "", 4).unwrap(), 4);
        assert!(copies(&cols, &row("x"), "qty", 1).is_err());
    }
}
