//! Odoo reader. Uses the JSON-2 API (Odoo 19 and later:
//! `POST <url>/json/2/<model>/search_read` with `Authorization: bearer <key>`)
//! and falls back to the older JSON-RPC API (`<url>/jsonrpc`, Odoo 14-19),
//! which Odoo has announced for removal in Odoo 20. Both use an API key from
//! the user's Odoo preferences; LabelForge only reads (`search_read`).

use crate::{Connection, Table};
use labelforge_core::DataSource;
use serde_json::{json, Value};
use std::time::Duration;

/// Fields read when the label does not list any.
pub fn default_fields(model: &str) -> Vec<&'static str> {
    match model {
        "product.product" | "product.template" => vec!["default_code", "name", "barcode", "list_price"],
        "stock.lot" => vec!["name", "product_id", "ref"],
        "stock.location" => vec!["complete_name", "barcode"],
        "mrp.production" => vec!["name", "product_id", "product_qty", "origin"],
        "stock.picking" => vec!["name", "partner_id", "scheduled_date", "origin"],
        "res.partner" => vec!["name", "street", "zip", "city", "country_id"],
        _ => vec!["display_name"],
    }
}

pub fn read(conn: &Connection, src: &DataSource, limit: usize) -> Result<Table, String> {
    let base = base(conn)?;
    if src.model.trim().is_empty() {
        return Err("Odoo: choose a model, e.g. product.product".into());
    }
    let model = src.model.trim();
    let fields: Vec<String> = if src.fields.iter().any(|f| !f.trim().is_empty()) {
        src.fields.iter().map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect()
    } else {
        default_fields(model).into_iter().map(String::from).collect()
    };
    let domain: Value = if src.domain.trim().is_empty() {
        json!([])
    } else {
        serde_json::from_str(&src.domain).map_err(|e| format!("Odoo: domain is not valid JSON: {e}"))?
    };
    if !domain.is_array() {
        return Err("Odoo: domain must be a JSON list, e.g. [[\"default_code\",\"ilike\",\"ABC\"]]".into());
    }
    let agent = agent(60);
    let new = json2(&agent, base, conn, model, "search_read", &json!({ "domain": domain, "fields": fields, "limit": limit }))
        .and_then(|v| v.as_array().cloned().ok_or_else(|| "unexpected reply".into()));
    let records = match new {
        Ok(r) => r,
        Err(e2) => match jsonrpc(&agent, base, conn, model, &domain, &fields, limit) {
            Ok(r) => r,
            Err(e1) => return Err(format!("Odoo: {e2} (JSON-2 API); {e1} (JSON-RPC API)")),
        },
    };
    Ok(to_table(&fields, &records))
}

/// Checked address without the last slash.
fn base(conn: &Connection) -> Result<&str, String> {
    let base = conn.url.trim().trim_end_matches('/');
    if base.starts_with("https://") || base.starts_with("http://") { Ok(base) } else { Err("Odoo: the URL must start with https://".into()) }
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(seconds))).build().into()
}

/// Call a method on a model through the JSON-2 API.
pub fn call(conn: &Connection, model: &str, method: &str, args: &Value) -> Result<Value, String> {
    json2(&agent(60), base(conn)?, conn, model, method, args)
}

fn json2(agent: &ureq::Agent, base: &str, c: &Connection, model: &str, method: &str, args: &Value) -> Result<Value, String> {
    let mut req = agent
        .post(format!("{base}/json/2/{model}/{method}"))
        .header("Authorization", format!("bearer {}", c.secret))
        .header("User-Agent", "LabelForge");
    if !c.database.trim().is_empty() {
        req = req.header("X-Odoo-Database", c.database.trim());
    }
    let mut resp = req.send_json(args).map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    // A job list can be longer than the 10 MB that ureq reads by default.
    let v: Value = resp.body_mut().with_config().limit(200 * 1024 * 1024).read_json().map_err(|e| format!("HTTP {status}, not JSON ({e})"))?;
    if status != 200 {
        let msg = v.get("message").and_then(Value::as_str).unwrap_or("error");
        return Err(format!("HTTP {status}: {msg}"));
    }
    Ok(v)
}

fn rpc(agent: &ureq::Agent, base: &str, service: &str, method: &str, args: Value) -> Result<Value, String> {
    let body = json!({ "jsonrpc": "2.0", "method": "call", "id": 1,
        "params": { "service": service, "method": method, "args": args } });
    let mut resp = agent.post(format!("{base}/jsonrpc")).header("User-Agent", "LabelForge").send_json(body).map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let v: Value = resp.body_mut().read_json().map_err(|e| format!("HTTP {status}, not JSON ({e})"))?;
    if let Some(err) = v.get("error") {
        let msg = err.pointer("/data/message").or_else(|| err.get("message")).and_then(Value::as_str).unwrap_or("error");
        return Err(msg.to_string());
    }
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    Ok(v.get("result").cloned().unwrap_or(Value::Null))
}

fn jsonrpc(agent: &ureq::Agent, base: &str, c: &Connection, model: &str, domain: &Value, fields: &[String], limit: usize) -> Result<Vec<Value>, String> {
    if c.database.trim().is_empty() {
        return Err("database name is needed".into());
    }
    let uid = rpc(agent, base, "common", "authenticate", json!([c.database, c.user, c.secret, {}]))?;
    if !uid.is_i64() {
        return Err("login or API key refused".into());
    }
    let r = rpc(agent, base, "object", "execute_kw",
        json!([c.database, uid, c.secret, model, "search_read", [domain], { "fields": fields, "limit": limit }]))?;
    r.as_array().cloned().ok_or_else(|| "unexpected reply".into())
}

/// Odoo values as label text: `false` is empty, a many2one `[id, "name"]`
/// becomes the name, other lists are joined with commas.
fn text(v: &Value) -> String {
    match v {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "true".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Value::Array(a) if a.len() == 2 && a[0].is_i64() && a[1].is_string() => a[1].as_str().unwrap().to_string(),
        Value::Array(a) => a.iter().map(text).collect::<Vec<_>>().join(","),
        Value::Object(_) => v.to_string(),
    }
}

fn to_table(fields: &[String], records: &[Value]) -> Table {
    let rows = records.iter().map(|r| fields.iter().map(|f| r.get(f).map(text).unwrap_or_default()).collect()).collect();
    Table { columns: fields.to_vec(), rows }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// A tiny HTTP server: `answer(path, body) -> (status, json)`.
    pub(crate) fn mock(answer: impl Fn(&str, &Value) -> (u16, Value) + Send + 'static) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut rd = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                rd.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut len = 0;
                let mut auth = String::new();
                loop {
                    let mut h = String::new();
                    rd.read_line(&mut h).unwrap();
                    if h.trim().is_empty() { break; }
                    let lower = h.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") { len = v.trim().parse().unwrap(); }
                    if lower.starts_with("authorization:") { auth = h[14..].trim().to_string(); }
                }
                let mut body = vec![0; len];
                rd.read_exact(&mut body).unwrap();
                let mut b: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                if let Value::Object(m) = &mut b { m.insert("_auth".into(), Value::String(auth)); }
                let (code, v) = answer(&path, &b);
                let out = v.to_string();
                let mut s = s;
                let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
            }
        });
        format!("http://{addr}")
    }

    pub(crate) fn conn(url: String) -> Connection {
        Connection { kind: "odoo".into(), url, database: "shop".into(), user: "jacob".into(), secret: "KEY".into(), ..Default::default() }
    }

    fn src(model: &str) -> DataSource {
        DataSource { kind: "odoo".into(), model: model.into(), domain: r#"[["default_code","ilike","100"]]"#.into(), ..Default::default() }
    }

    #[test]
    fn json2_api() {
        let url = mock(|path, b| {
            assert_eq!(path, "/json/2/product.product/search_read");
            assert_eq!(b["_auth"], "bearer KEY");
            assert_eq!(b["domain"][0][1], "ilike");
            assert_eq!(b["limit"], 50);
            (200, json!([{"id": 7, "default_code": "10098101", "name": "Pin 4mm", "barcode": false, "list_price": 12.5}]))
        });
        let t = read(&conn(url), &src("product.product"), 50).unwrap();
        assert_eq!(t.columns, vec!["default_code", "name", "barcode", "list_price"]);
        assert_eq!(t.rows, vec![vec!["10098101", "Pin 4mm", "", "12.5"]]);
    }

    #[test]
    fn falls_back_to_jsonrpc() {
        let url = mock(|path, b| {
            if path.starts_with("/json/2/") {
                return (404, json!({"name": "werkzeug.exceptions.NotFound", "message": "Not Found"}));
            }
            assert_eq!(path, "/jsonrpc");
            let p = &b["params"];
            match p["method"].as_str().unwrap() {
                "authenticate" => (200, json!({"jsonrpc": "2.0", "id": 1, "result": 2})),
                "execute_kw" => {
                    assert_eq!(p["args"][3], "stock.lot");
                    (200, json!({"jsonrpc": "2.0", "id": 1, "result": [
                        {"id": 1, "name": "LOT-0042", "product_id": [7, "[10098101] Pin 4mm"], "expiration_date": false}]}))
                }
                m => panic!("{m}"),
            }
        });
        let t = read(&conn(url), &src("stock.lot"), 10).unwrap();
        assert_eq!(t.rows, vec![vec!["LOT-0042", "[10098101] Pin 4mm", ""]]);
    }

    #[test]
    fn reports_both_errors() {
        let url = mock(|path, _| {
            if path.starts_with("/json/2/") {
                (401, json!({"message": "Invalid apikey"}))
            } else {
                (200, json!({"jsonrpc": "2.0", "id": 1, "result": false}))
            }
        });
        let e = read(&conn(url), &src("product.product"), 10).unwrap_err();
        assert!(e.contains("Invalid apikey") && e.contains("refused"), "{e}");
        assert!(read(&conn("ftp://x".into()), &src("x"), 1).is_err());
        assert!(read(&conn("https://x".into()), &DataSource { domain: "{".into(), ..src("x") }, 1).is_err());
    }
}
