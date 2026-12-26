//! SQL databases. Every value is read as text.

use crate::{Connection, Table};
use labelforge_core::DataSource;

/// Build the SELECT for a source: its own query, or `SELECT * FROM table`.
/// Table names are checked so a label file cannot smuggle in other SQL.
pub fn select(src: &DataSource) -> Result<String, String> {
    let q = src.query.trim();
    if !q.is_empty() {
        let l = q.to_ascii_lowercase();
        if !(l.starts_with("select") || l.starts_with("with")) || q.trim_end_matches(';').contains(';') {
            return Err("Query must be a single SELECT statement".into());
        }
        return Ok(q.trim_end_matches(';').to_string());
    }
    let t = src.table.trim();
    if t.is_empty() {
        return Err("Choose a table or write a SELECT query".into());
    }
    if !t.chars().all(|c| c.is_alphanumeric() || "_.$ []\"`".contains(c)) {
        return Err(format!("'{t}' is not a valid table name"));
    }
    Ok(format!("SELECT * FROM {t}"))
}

pub fn sqlite(path: &str, q: &str, limit: usize) -> Result<Table, String> {
    use rusqlite::types::ValueRef;
    let c = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Cannot open {path}: {e}"))?;
    let mut st = c.prepare(q).map_err(|e| format!("SQLite: {e}"))?;
    let columns: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
    let n = columns.len();
    let mut rows = Vec::new();
    let mut rs = st.query([]).map_err(|e| format!("SQLite: {e}"))?;
    while let Some(r) = rs.next().map_err(|e| format!("SQLite: {e}"))? {
        if rows.len() >= limit {
            break;
        }
        let mut row = Vec::with_capacity(n);
        for i in 0..n {
            row.push(match r.get_ref(i).map_err(|e| e.to_string())? {
                ValueRef::Null => String::new(),
                ValueRef::Integer(v) => v.to_string(),
                ValueRef::Real(v) => v.to_string(),
                ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                ValueRef::Blob(_) => "(binary)".into(),
            });
        }
        rows.push(row);
    }
    Ok(Table { columns, rows })
}

pub fn postgres(c: &Connection, q: &str, limit: usize) -> Result<Table, String> {
    let mut cfg = postgres::Config::new();
    cfg.host(if c.host.is_empty() { "localhost" } else { &c.host })
        .port(if c.port == 0 { 5432 } else { c.port })
        .dbname(&c.database)
        .user(&c.user)
        .connect_timeout(std::time::Duration::from_secs(10));
    if !c.secret.is_empty() {
        cfg.password(&c.secret);
    }
    let mut cl = cfg.connect(postgres::NoTls).map_err(|e| format!("PostgreSQL: {e}"))?;
    // The simple query protocol returns every value as text.
    let msgs = cl.simple_query(&format!("SELECT * FROM ({q}) AS lf LIMIT {limit}")).map_err(|e| format!("PostgreSQL: {e}"))?;
    let mut t = Table::default();
    for m in msgs {
        match m {
            postgres::SimpleQueryMessage::RowDescription(cols) => {
                t.columns = cols.iter().map(|c| c.name().to_string()).collect();
            }
            postgres::SimpleQueryMessage::Row(r) => {
                if t.columns.is_empty() {
                    t.columns = r.columns().iter().map(|c| c.name().to_string()).collect();
                }
                t.rows.push((0..r.len()).map(|i| r.get(i).unwrap_or("").to_string()).collect());
            }
            _ => {}
        }
    }
    Ok(t)
}

pub fn mysql(c: &Connection, q: &str, limit: usize) -> Result<Table, String> {
    use mysql::prelude::Queryable;
    let mut opts = mysql::OptsBuilder::new()
        .ip_or_hostname(Some(if c.host.is_empty() { "localhost" } else { c.host.as_str() }))
        .tcp_port(if c.port == 0 { 3306 } else { c.port })
        .db_name(Some(c.database.as_str()))
        .user(Some(c.user.as_str()))
        .tcp_connect_timeout(Some(std::time::Duration::from_secs(10)));
    if !c.secret.is_empty() {
        opts = opts.pass(Some(c.secret.as_str()));
    }
    if c.tls {
        opts = opts.ssl_opts(Some(mysql::SslOpts::default()));
    }
    let mut conn = mysql::Conn::new(opts).map_err(|e| format!("MySQL: {e}"))?;
    // Text protocol (query_iter): values arrive as text bytes.
    let mut res = conn.query_iter(format!("SELECT * FROM ({q}) AS lf LIMIT {limit}")).map_err(|e| format!("MySQL: {e}"))?;
    let mut t = Table::default();
    if let Some(set) = res.iter() {
        t.columns = set.columns().as_ref().iter().map(|c| c.name_str().to_string()).collect();
        for row in set {
            let row = row.map_err(|e| format!("MySQL: {e}"))?;
            t.rows.push(
                row.unwrap()
                    .into_iter()
                    .map(|v| match v {
                        mysql::Value::NULL => String::new(),
                        mysql::Value::Bytes(b) => String::from_utf8_lossy(&b).into_owned(),
                        mysql::Value::Int(i) => i.to_string(),
                        mysql::Value::UInt(i) => i.to_string(),
                        mysql::Value::Float(f) => f.to_string(),
                        mysql::Value::Double(f) => f.to_string(),
                        other => other.as_sql(true).trim_matches('\'').to_string(),
                    })
                    .collect(),
            );
        }
    }
    Ok(t)
}

pub fn sqlserver(c: &Connection, q: &str, limit: usize) -> Result<Table, String> {
    use tiberius::{AuthMethod, Client, ColumnData, Config, EncryptionLevel};
    use tokio_util::compat::TokioAsyncWriteCompatExt;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let mut cfg = Config::new();
        cfg.host(if c.host.is_empty() { "localhost" } else { &c.host });
        cfg.port(if c.port == 0 { 1433 } else { c.port });
        if !c.database.is_empty() {
            cfg.database(&c.database);
        }
        cfg.authentication(AuthMethod::sql_server(&c.user, &c.secret));
        if c.tls {
            cfg.encryption(EncryptionLevel::Required);
        } else {
            cfg.encryption(EncryptionLevel::NotSupported);
        }
        cfg.trust_cert();
        let tcp = tokio::time::timeout(std::time::Duration::from_secs(10), tokio::net::TcpStream::connect(cfg.get_addr()))
            .await
            .map_err(|_| "SQL Server: connection timed out".to_string())?
            .map_err(|e| format!("SQL Server: {e}"))?;
        tcp.set_nodelay(true).ok();
        let mut client = Client::connect(cfg, tcp.compat_write()).await.map_err(|e| format!("SQL Server: {e}"))?;
        let stream = client.simple_query(format!("SELECT TOP ({limit}) * FROM ({q}) AS lf")).await.map_err(|e| format!("SQL Server: {e}"))?;
        let rows = stream.into_first_result().await.map_err(|e| format!("SQL Server: {e}"))?;
        let mut t = Table::default();
        if let Some(r) = rows.first() {
            t.columns = r.columns().iter().map(|c| c.name().to_string()).collect();
        }
        for r in rows {
            t.rows.push(
                r.into_iter()
                    .map(|d| match d {
                        ColumnData::String(s) => s.map(|s| s.into_owned()).unwrap_or_default(),
                        ColumnData::I32(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::I64(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::I16(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::U8(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::F32(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::F64(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::Bit(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::Guid(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        ColumnData::Numeric(v) => v.map(|v| v.to_string()).unwrap_or_default(),
                        other => format!("{other:?}"),
                    })
                    .collect(),
            );
        }
        Ok(t)
    })
}

#[cfg(any(windows, feature = "odbc-unix"))]
pub fn odbc(c: &Connection, q: &str, limit: usize) -> Result<Table, String> {
    use odbc_api::{buffers::TextRowSet, ConnectionOptions, Cursor, Environment, ResultSetMetadata};
    let env = Environment::new().map_err(|e| format!("ODBC: {e}"))?;
    let mut cs = c.odbc.clone();
    if !c.user.is_empty() && !cs.to_ascii_lowercase().contains("uid=") {
        cs.push_str(&format!("UID={};", c.user));
    }
    if !c.secret.is_empty() {
        cs.push_str(&format!("PWD={};", c.secret));
    }
    let conn = env.connect_with_connection_string(&cs, ConnectionOptions::default()).map_err(|e| format!("ODBC: {e}"))?;
    let mut t = Table::default();
    if let Some(mut cur) = conn.execute(q, (), None).map_err(|e| format!("ODBC: {e}"))? {
        t.columns = cur.column_names().map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        let buf = TextRowSet::for_cursor(500, &mut cur, Some(4096)).map_err(|e| format!("ODBC: {e}"))?;
        let mut bc = cur.bind_buffer(buf).map_err(|e| format!("ODBC: {e}"))?;
        while let Some(batch) = bc.fetch().map_err(|e| format!("ODBC: {e}"))? {
            for r in 0..batch.num_rows() {
                if t.rows.len() >= limit {
                    return Ok(t);
                }
                t.rows.push((0..batch.num_cols()).map(|c| batch.at_as_str(c, r).ok().flatten().unwrap_or("").to_string()).collect());
            }
        }
    }
    Ok(t)
}

#[cfg(not(any(windows, feature = "odbc-unix")))]
pub fn odbc(_c: &Connection, _q: &str, _limit: usize) -> Result<Table, String> {
    Err("ODBC (and Access databases) are available in the Windows version of LabelForge".into())
}

/// Live-server tests against local test servers (see docs/TESTING.md):
/// `LF_TEST_DB_USER=… LF_TEST_DB_PASSWORD=… cargo test -p labelforge-data -- --ignored`
/// with a database `lfdb` holding the `parts` table from docs/TESTING.md.
#[cfg(test)]
mod live {
    use super::*;

    fn env(k: &str) -> String {
        std::env::var(k).unwrap_or_else(|_| panic!("set {k} to run the live database tests"))
    }

    fn conn(kind: &str, port: u16) -> Connection {
        Connection { kind: kind.into(), host: "127.0.0.1".into(), port, database: "lfdb".into(), user: env("LF_TEST_DB_USER"), secret: env("LF_TEST_DB_PASSWORD"), ..Default::default() }
    }

    fn check(t: Table) {
        assert_eq!(t.columns, vec!["part", "qty", "weight", "made"]);
        assert_eq!(t.rows[0], vec!["10098101", "3", "1.25", "2026-11-20"]);
        assert_eq!(t.rows[1], vec!["10098102", "1", "", ""]);
    }

    #[test]
    #[ignore]
    fn postgres_live() {
        check(postgres(&conn("postgres", 5432), "select * from parts order by part", 100).unwrap());
        assert!(postgres(&Connection { secret: "wrong".into(), ..conn("postgres", 5432) }, "select 1", 1).is_err());
    }

    /// unixODBC with the SQLite and PostgreSQL ODBC drivers.
    #[test]
    #[ignore]
    #[cfg(feature = "odbc-unix")]
    fn odbc_live() {
        let dir = std::env::temp_dir().join(format!("lfodbc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("p.db");
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("create table parts(part text, qty integer, weight real, made text); insert into parts values('10098101',3,1.25,'2026-11-20'),('10098102',1,null,null);").unwrap();
        drop(c);
        let sq = Connection { kind: "odbc".into(), odbc: format!("Driver=SQLite3;Database={};", db.display()), ..Default::default() };
        check(odbc(&sq, "select * from parts order by part", 100).unwrap());
        let pg = Connection { odbc: "Driver={PostgreSQL Unicode};Server=127.0.0.1;Port=5432;Database=lfdb;".into(), user: env("LF_TEST_DB_USER"), secret: env("LF_TEST_DB_PASSWORD"), ..sq };
        check(odbc(&pg, "select * from parts order by part", 100).unwrap());
        assert_eq!(odbc(&pg, "select * from parts", 1).unwrap().rows.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn mysql_live() {
        check(mysql(&conn("mysql", 3306), "select * from parts order by part", 100).unwrap());
        assert_eq!(mysql(&conn("mysql", 3306), "select * from parts", 1).unwrap().rows.len(), 1);
    }
}
