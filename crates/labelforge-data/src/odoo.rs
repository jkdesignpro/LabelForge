//! Odoo reader. Uses the JSON-2 API (Odoo 19 and later:
//! `POST <url>/json/2/<model>/search_read` with `Authorization: bearer <key>`)
//! and falls back to the older JSON-RPC API (`<url>/jsonrpc`, Odoo 14-19),
//! which Odoo has announced for removal in Odoo 20. Both use an API key from
//! the user's Odoo preferences; LabelForge only reads (`search_read`).

use crate::{Connection, Table};
use labelforge_core::DataSource;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;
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
    base(conn)?;
    if src.model.trim().is_empty() {
        return Err("Odoo: choose a model, e.g. product.product".into());
    }
    let model = src.model.trim();
    let fields: Vec<String> = if src.fields.iter().any(|f| !f.trim().is_empty()) {
        src.fields.iter().map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect()
    } else {
        default_fields(model).into_iter().map(String::from).collect()
    };
    let rows = fetch(conn, model, &domain(&src.domain)?, &fields, limit, "").map_err(|e| format!("Odoo: {e}"))?;
    Ok(Table { columns: fields.clone(), rows: rows.into_iter().map(|mut r| fields.iter().map(|f| r.values.remove(f).unwrap_or_default()).collect()).collect() })
}

/// A filter as typed: empty, or a JSON list such as `[["state","=","done"]]`.
pub fn domain(typed: &str) -> Result<Value, String> {
    if typed.trim().is_empty() {
        return Ok(json!([]));
    }
    let d: Value = serde_json::from_str(typed).map_err(|e| format!("Odoo: the filter is not valid JSON: {e}"))?;
    if d.is_array() { Ok(d) } else { Err("Odoo: the filter must be a JSON list, e.g. [[\"default_code\",\"ilike\",\"ABC\"]]".into()) }
}

/// One record: its number and its values as label text.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub values: HashMap<String, String>,
}

/// Read records. A field can follow links to other records with dots, such
/// as `product_id.default_code`; over a list of links the values are joined.
pub fn fetch(conn: &Connection, model: &str, domain: &Value, fields: &[String], limit: usize, order: &str) -> Result<Vec<Row>, String> {
    let heads: BTreeSet<&str> = fields.iter().map(|f| f.split('.').next().unwrap_or("")).collect();
    let mut args = json!({ "domain": domain, "fields": heads });
    if limit > 0 {
        args["limit"] = json!(limit);
    }
    if !order.is_empty() {
        args["order"] = json!(order);
    }
    let found = kw(conn, model, "search_read", None, args)?;
    let records = found.as_array().ok_or("unexpected reply")?;
    let mut rows: Vec<Row> = records.iter().map(|r| Row {
        id: r["id"].as_i64().unwrap_or(0),
        values: fields.iter().filter(|f| !f.contains('.')).map(|f| (f.clone(), r.get(f).map(text).unwrap_or_default())).collect(),
    }).collect();
    // Fields of linked records, one more request for each link.
    let mut linked: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for f in fields {
        if let Some((head, rest)) = f.split_once('.') {
            linked.entry(head).or_default().push(rest.to_string());
        }
    }
    if linked.is_empty() || rows.is_empty() {
        return Ok(rows);
    }
    let info = kw(conn, model, "fields_get", None, json!({ "allfields": linked.keys().collect::<Vec<_>>(), "attributes": ["relation"] }))?;
    for (head, rests) in linked {
        let other = info[head]["relation"].as_str().ok_or_else(|| format!("'{head}' is not a link to another record, so '{head}.{}' cannot be read", rests[0]))?;
        let ids_of = |r: &Value| -> Vec<i64> {
            match &r[head] {
                Value::Array(a) if a.len() == 2 && a[1].is_string() => a[0].as_i64().into_iter().collect(),
                Value::Array(a) => a.iter().filter_map(Value::as_i64).collect(),
                v => v.as_i64().into_iter().collect(),
            }
        };
        let all: BTreeSet<i64> = records.iter().flat_map(ids_of).collect();
        let there: HashMap<i64, Row> = if all.is_empty() { HashMap::new() } else { fetch(conn, other, &json!([["id", "in", all]]), &rests, 0, "")?.into_iter().map(|r| (r.id, r)).collect() };
        for (row, r) in rows.iter_mut().zip(records) {
            for rest in &rests {
                let parts: Vec<&str> = ids_of(r).iter().filter_map(|id| there.get(id)).filter_map(|o| o.values.get(rest)).map(String::as_str).filter(|v| !v.is_empty()).collect();
                row.values.insert(format!("{head}.{rest}"), parts.join(", "));
            }
        }
    }
    Ok(rows)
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

/// Odoos that only have the older API, so that it is not tried twice each time.
static OLDER: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Call a method with named arguments, on the records `ids` if given. Uses
/// the JSON-2 API, and the older JSON-RPC API where that does not exist.
pub fn kw(conn: &Connection, model: &str, method: &str, ids: Option<&[i64]>, named: Value) -> Result<Value, String> {
    let base = base(conn)?;
    let agent = agent(60);
    let older = |set: bool| { let mut o = OLDER.lock().unwrap_or_else(|e| e.into_inner()); if set { o.insert(base.to_string()) } else { o.contains(base) } };
    let first = if older(false) {
        "HTTP 404".to_string()
    } else {
        let mut all = named.clone();
        if let Some(ids) = ids {
            all["ids"] = json!(ids);
        }
        match json2(&agent, base, conn, model, method, &all) {
            // No such address: an Odoo from before the JSON-2 API.
            Err(e) if e.starts_with("HTTP 404") => e,
            r => return r,
        }
    };
    if conn.database.trim().is_empty() {
        return Err(format!("{first} (JSON-2 API); the database name is needed for the older API"));
    }
    let rpc_call = || -> Result<Value, String> {
        let uid = rpc(&agent, base, "common", "authenticate", json!([conn.database, conn.user, conn.secret, {}]))?;
        if !uid.is_i64() {
            return Err("login or API key refused".into());
        }
        let args: Vec<Value> = ids.map(|i| json!(i)).into_iter().collect();
        rpc(&agent, base, "object", "execute_kw", json!([conn.database, uid, conn.secret, model, method, args, named]))
    };
    match rpc_call() {
        Ok(v) => {
            older(true);
            Ok(v)
        }
        Err(e) if e == "HTTP 404" => Err(first),
        Err(e) => Err(format!("{first} (JSON-2 API); {e} (JSON-RPC API)")),
    }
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
                    assert_eq!((&p["args"][3], &p["args"][4], &p["args"][5], &p["args"][6]["limit"]), (&json!("stock.lot"), &json!("search_read"), &json!([]), &json!(10)));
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
    fn follows_links() {
        let url = mock(|path, b| match path {
            "/json/2/stock.lot/search_read" => {
                assert!(b["fields"] == json!(["name", "product_id", "quant_ids"]) || b["fields"] == json!(["name"]));
                (200, json!([{"id": 1, "name": "L1", "product_id": [7, "Pin"], "quant_ids": [3, 4]}, {"id": 2, "name": "L2", "product_id": false, "quant_ids": []}]))
            }
            "/json/2/stock.lot/fields_get" => (200, json!({"product_id": {"relation": "product.product"}, "quant_ids": {"relation": "stock.quant"}})),
            "/json/2/product.product/search_read" => {
                assert_eq!((&b["domain"], &b["fields"]), (&json!([["id", "in", [7]]]), &json!(["categ_id", "default_code"])));
                (200, json!([{"id": 7, "default_code": "10098101", "categ_id": [5, "All"]}]))
            }
            "/json/2/product.product/fields_get" => (200, json!({"categ_id": {"relation": "product.category"}})),
            "/json/2/product.category/search_read" => (200, json!([{"id": 5, "name": "Pins"}])),
            "/json/2/stock.quant/search_read" => (200, json!([{"id": 3, "quantity": 2.0}, {"id": 4, "quantity": 5.5}])),
            p => panic!("{p}"),
        });
        let fields: Vec<String> = ["name", "product_id.default_code", "product_id.categ_id.name", "quant_ids.quantity"].map(String::from).into();
        let t = read(&conn(url.clone()), &DataSource { fields: fields.clone(), ..src("stock.lot") }, 10).unwrap();
        assert_eq!(t.columns, fields);
        assert_eq!(t.rows, vec![vec!["L1", "10098101", "Pins", "2, 5.5"], vec!["L2", "", "", ""]]);
        let e = read(&conn(url), &DataSource { fields: vec!["name.x".into()], ..src("stock.lot") }, 10).unwrap_err();
        assert!(e.contains("'name' is not a link"), "{e}");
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
        assert_eq!(e, "Odoo: HTTP 401: Invalid apikey");
        assert!(read(&conn("ftp://x".into()), &src("x"), 1).is_err());
        assert!(read(&conn("https://x".into()), &DataSource { domain: "{".into(), ..src("x") }, 1).is_err());
    }
}
