//! LabelForge data sources. Every source is read into a [`Table`] of text
//! values; the print run then maps columns to `Field` variables.
//!
//! Supported: CSV, Excel/ODS (xlsx, xlsm, xlsb, xls, ods), SQLite,
//! PostgreSQL, MySQL/MariaDB, Microsoft SQL Server, ODBC (Windows; covers
//! Access and any installed ODBC driver) and Odoo (JSON-RPC with API key).

pub mod alerts;
pub mod app;
pub mod odoo;
pub mod odoo_jobs;
pub mod odoo_watch;
pub mod scales;
mod sql;
pub mod users;
pub mod watch;

use labelforge_core::DataSource;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// One record as `column -> value`.
    pub fn record(&self, i: usize) -> HashMap<String, String> {
        self.columns.iter().cloned().zip(self.rows[i].iter().cloned()).collect()
    }
}

/// A saved database or Odoo connection. The secret (password / API key) is
/// supplied by the app from the OS keychain and never written to disk here.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Connection {
    pub name: String,
    /// `postgres`, `mysql`, `sqlserver`, `odbc` or `odoo`.
    pub kind: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    /// ODBC: full connection string (without password), e.g.
    /// `Driver={Microsoft Access Driver (*.mdb, *.accdb)};Dbq=C:\\parts.accdb;`
    pub odbc: String,
    /// Odoo: base URL, e.g. `https://mycompany.odoo.com`.
    pub url: String,
    /// Use TLS (SQL Server, MySQL). PostgreSQL connections are plain for now.
    pub tls: bool,
    #[serde(skip_serializing)]
    pub secret: String,
}

pub const DEFAULT_LIMIT: usize = 10_000;

/// What the app shows after loading a source: the records that pass the
/// source's record filter, and how many were read in total.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Loaded {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total: usize,
}

/// Load a source and apply its record filter.
pub fn load_filtered(src: &DataSource, conn: Option<&Connection>) -> Result<Loaded, String> {
    let t = load(src, conn)?;
    let total = t.rows.len();
    let keep = filter(&t, &src.filter)?;
    let rows = if keep.len() == total { t.rows } else { keep.into_iter().map(|i| t.rows[i].clone()).collect() };
    Ok(Loaded { columns: t.columns, rows, total })
}

/// Check that a saved connection works (reads one row).
pub fn test_connection(conn: &Connection) -> Result<String, String> {
    let src = match conn.kind.as_str() {
        "odoo" => DataSource { kind: "odoo".into(), model: "res.partner".into(), fields: vec!["name".into()], limit: 1, ..Default::default() },
        k => DataSource { kind: k.into(), query: "select 1 as ok".into(), limit: 1, ..Default::default() },
    };
    load(&src, Some(conn)).map(|_| format!("Connected to {}", if conn.name.is_empty() { &conn.kind } else { &conn.name }))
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

/// Read a data source. `conn` is required for database and Odoo kinds.
pub fn load(src: &DataSource, conn: Option<&Connection>) -> Result<Table, String> {
    let limit = if src.limit == 0 { DEFAULT_LIMIT } else { src.limit as usize };
    let need_conn = || conn.ok_or_else(|| format!("Data source needs a saved connection ('{}' not found)", src.connection));
    let mut t = match src.kind.as_str() {
        "list" => csv_text(&src.query, &src.delimiter, limit)?,
        "csv" => csv_file(&src.path, &src.delimiter, limit)?,
        "excel" => excel(&src.path, &src.sheet, limit)?,
        "sqlite" => sql::sqlite(&src.path, &sql::select(src)?, limit)?,
        "postgres" => sql::postgres(need_conn()?, &sql::select(src)?, limit)?,
        "mysql" => sql::mysql(need_conn()?, &sql::select(src)?, limit)?,
        "sqlserver" => sql::sqlserver(need_conn()?, &sql::select(src)?, limit)?,
        "odbc" => sql::odbc(need_conn()?, &sql::select(src)?, limit)?,
        "odoo" => odoo::read(need_conn()?, src, limit)?,
        "" => return Err("Choose a data source type".into()),
        k => return Err(format!("Unknown data source type '{k}'")),
    };
    // Unique, non-empty column names so every column can be used as {name}.
    let mut seen = HashMap::new();
    for (i, c) in t.columns.iter_mut().enumerate() {
        let base = if c.trim().is_empty() { format!("column{}", i + 1) } else { c.trim().to_string() };
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        *c = if *n == 1 { base } else { format!("{base}_{n}") };
    }
    let w = t.columns.len();
    for r in &mut t.rows {
        r.resize(w, String::new());
    }
    Ok(t)
}

/// Keep rows where `filter` (a LabelForge formula over the columns) is true.
pub fn filter(t: &Table, filter: &str) -> Result<Vec<usize>, String> {
    let now = chrono_now();
    let mut keep = Vec::new();
    for i in 0..t.rows.len() {
        let rec = t.record(i);
        if labelforge_core::expr::condition(filter, &labelforge_core::expr::Env { vars: &rec, now })
            .map_err(|e| format!("Record filter: {e}"))?
        {
            keep.push(i);
        }
    }
    Ok(keep)
}

fn chrono_now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

fn csv_file(path: &str, delim: &str, limit: usize) -> Result<Table, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {path}: {e}"))?;
    // Strip a UTF-8 byte order mark (Excel writes one).
    let text = String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).into_owned();
    csv_text(&text, delim, limit)
}

pub fn csv_text(text: &str, delim: &str, limit: usize) -> Result<Table, String> {
    let d = match delim {
        "\\t" | "tab" => b'\t',
        s if s.len() == 1 => s.as_bytes()[0],
        _ => {
            // Detect from the first line: the most common of , ; tab |
            let first = text.lines().next().unwrap_or("");
            *[b',', b';', b'\t', b'|'].iter().max_by_key(|c| first.bytes().filter(|b| b == *c).count()).unwrap()
        }
    };
    let mut rd = csv::ReaderBuilder::new().delimiter(d).flexible(true).from_reader(text.as_bytes());
    let columns = rd.headers().map_err(|e| format!("CSV: {e}"))?.iter().map(|s| s.to_string()).collect();
    let mut rows = Vec::new();
    for r in rd.records() {
        let row: Vec<String> = r.map_err(|e| format!("CSV: {e}"))?.iter().map(|s| s.to_string()).collect();
        // A line of only separators, as spreadsheets leave at the end.
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        rows.push(row);
        if rows.len() >= limit {
            break;
        }
    }
    Ok(Table { columns, rows })
}

fn excel(path: &str, sheet: &str, limit: usize) -> Result<Table, String> {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut wb = open_workbook_auto(path).map_err(|e| format!("Cannot open {path}: {e}"))?;
    let name = if sheet.is_empty() {
        wb.sheet_names().first().cloned().ok_or("Workbook has no sheets")?
    } else {
        sheet.to_string()
    };
    let range = wb.worksheet_range(&name).map_err(|e| format!("Sheet '{name}': {e}"))?;
    let cell = |c: &Data| -> String {
        match c {
            Data::Empty => String::new(),
            Data::String(s) => s.clone(),
            Data::Float(f) => {
                if f.fract() == 0.0 && f.abs() < 1e15 {
                    format!("{}", *f as i64)
                } else {
                    f.to_string()
                }
            }
            Data::Int(i) => i.to_string(),
            Data::Bool(b) => b.to_string(),
            Data::DateTime(d) => d.as_datetime().map(fmt_datetime).unwrap_or_else(|| d.to_string()),
            Data::DateTimeIso(s) => chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
                .map(fmt_datetime)
                .unwrap_or_else(|_| s.clone()),
            Data::DurationIso(s) => s.clone(),
            Data::Error(e) => format!("#{e:?}"),
        }
    };
    let mut it = range.rows();
    let columns: Vec<String> = it.next().map(|r| r.iter().map(cell).collect()).unwrap_or_default();
    let rows = it.take(limit).map(|r| r.iter().map(cell).collect::<Vec<_>>()).filter(|r: &Vec<String>| r.iter().any(|c| !c.is_empty())).collect();
    Ok(Table { columns, rows })
}

/// Spreadsheet dates as label text: `2026-11-20`, `2026-11-20 14:30` or
/// `2026-11-20 14:30:15`. Formulas can reformat them with DATE().
fn fmt_datetime(t: chrono::NaiveDateTime) -> String {
    use chrono::Timelike;
    if t.time() == chrono::NaiveTime::MIN {
        t.format("%Y-%m-%d").to_string()
    } else if t.second() == 0 {
        t.format("%Y-%m-%d %H:%M").to_string()
    } else {
        t.format("%Y-%m-%d %H:%M:%S").to_string()
    }
}

/// Sheet names of a workbook (for the UI).
pub fn sheets(path: &str) -> Result<Vec<String>, String> {
    use calamine::Reader;
    Ok(calamine::open_workbook_auto(path).map_err(|e| format!("Cannot open {path}: {e}"))?.sheet_names())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_list() {
        let src = DataSource { kind: "list".into(), query: "id,copies\nW1,2\n,\n\nW2,2\n , \n".into(), quantity_column: "copies".into(), ..Default::default() };
        assert_eq!(load(&src, None).unwrap(), Table { columns: vec!["id".into(), "copies".into()], rows: vec![vec!["W1".into(), "2".into()], vec!["W2".into(), "2".into()]] });
    }

    #[test]
    fn csv_detects_delimiter() {
        let t = csv_text("part;qty;material\n10098101;3;303\n10098102;1;\"316, L\"\n", "", 100).unwrap();
        assert_eq!(t.columns, vec!["part", "qty", "material"]);
        assert_eq!(t.rows[1], vec!["10098102", "1", "316, L"]);
        let t = csv_text("a,b\n1,2\n", "", 100).unwrap();
        assert_eq!(t.rows, vec![vec!["1", "2"]]);
        let t = csv_text("a\tb\n1\t2\n", "", 100).unwrap();
        assert_eq!(t.columns, vec!["a", "b"]);
    }

    #[test]
    fn excel_and_ods() {
        for f in ["parts.xlsx", "parts.ods"] {
            let path = format!("{}/tests/fixtures/{f}", env!("CARGO_MANIFEST_DIR"));
            assert_eq!(sheets(&path).unwrap(), vec!["Parts", "Other"], "{f}");
            let src = DataSource { kind: "excel".into(), path: path.clone(), ..Default::default() };
            let t = load(&src, None).unwrap();
            assert_eq!(t.columns, vec!["part", "qty", "weight", "made", "made_at", "column6"], "{f}");
            assert_eq!(t.rows.len(), 2, "{f}: blank rows are skipped");
            assert_eq!(t.rows[0], vec!["10098101", "3", "1.25", "2026-11-20", "2026-11-20 14:30", "x"], "{f}");
            assert_eq!(t.rows[1], vec!["10098102", "1", "", "", "", ""], "{f}");
            let src = DataSource { sheet: "Other".into(), ..src };
            assert_eq!(load(&src, None).unwrap().rows, vec![vec!["b"]]);
        }
    }

    #[test]
    fn quantity_column() {
        let cols = vec!["part".to_string(), "qty".to_string()];
        let row = |q: &str| vec!["A".to_string(), q.to_string()];
        assert_eq!(copies(&cols, &row("3"), "qty", 2).unwrap(), 6);
        assert_eq!(copies(&cols, &row("2,0"), "qty", 1).unwrap(), 2);
        assert_eq!(copies(&cols, &row(""), "qty", 1).unwrap(), 0);
        assert_eq!(copies(&cols, &row("x"), "", 4).unwrap(), 4);
        assert!(copies(&cols, &row("x"), "qty", 1).is_err());
        assert!(copies(&cols, &row("1"), "nope", 1).is_err());
    }

    #[test]
    fn filter_rows() {
        let t = csv_text("part,qty\nA,3\nB,0\nC,12\n", ",", 100).unwrap();
        assert_eq!(filter(&t, "qty > 0").unwrap(), vec![0, 2]);
        assert_eq!(filter(&t, "").unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn sqlite_and_load() {
        let dir = std::env::temp_dir().join(format!("lfdata-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("parts.db");
        let _ = std::fs::remove_file(&db);
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("create table parts(part text, qty integer, weight real, note text); insert into parts values('10098101', 3, 1.25, null),('10098102', 1, 2.0, 'x');").unwrap();
        drop(c);
        let src = DataSource { kind: "sqlite".into(), path: db.display().to_string(), table: "parts".into(), ..Default::default() };
        let t = load(&src, None).unwrap();
        assert_eq!(t.columns, vec!["part", "qty", "weight", "note"]);
        assert_eq!(t.rows[0], vec!["10098101", "3", "1.25", ""]);
        let src = DataSource { query: "select part as p from parts where qty > 2".into(), ..src };
        assert_eq!(load(&src, None).unwrap().rows, vec![vec!["10098101"]]);
        let bad = DataSource { kind: "sqlite".into(), path: db.display().to_string(), table: "x; drop table parts".into(), ..Default::default() };
        assert!(load(&bad, None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
