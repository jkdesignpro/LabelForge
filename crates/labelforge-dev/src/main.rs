//! Development server: serves `ui/` and the render API on http://127.0.0.1:8765
//! so the designer can be tested in a browser. Not used by the desktop app.
//! Run with `cargo run -p labelforge-dev`.

use labelforge_core::api;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    let addr = std::env::var("LABELFORGE_DEV_ADDR").unwrap_or_else(|_| "127.0.0.1:8765".into());
    let listener = TcpListener::bind(&addr).expect("bind");
    println!("LabelForge dev server on http://{addr}/");
    for stream in listener.incoming().flatten() {
        let root = root.clone();
        std::thread::spawn(move || {
            let _ = handle(stream, &root);
        });
    }
}

fn handle(mut s: TcpStream, root: &Path) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/").to_string());
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        r.read_line(&mut h)?;
        if h.trim().is_empty() {
            break;
        }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;

    let (status, ctype, out): (&str, &str, Vec<u8>) = if method == "POST" && path.starts_with("/api/") {
        let req: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let res: Result<serde_json::Value, String> = match &path[5..] {
            "render" => serde_json::from_value(req).map_err(|e| e.to_string()).map(|r| serde_json::to_value(api::render(r)).unwrap()),
            "render_run" => serde_json::from_value(req)
                .map_err(|e| e.to_string())
                .and_then(api::render_run)
                .map(|r| serde_json::to_value(r).unwrap()),
            "render_pages" => serde_json::from_value(req)
                .map_err(|e| e.to_string())
                .and_then(api::render_pages)
                .map(|r| serde_json::to_value(r).unwrap()),
            "symbologies" => Ok(api::symbologies()),
            "peek_counters" | "reserve_counters" | "list_counters" | "set_counter" => counters_cmd(&path[5..], req),
            // Binary results come back base64-encoded in a JSON string.
            "png" => serde_json::from_value(req).map_err(|e| e.to_string()).and_then(api::png).map(|b| serde_json::Value::String(b64(&b))),
            "pdf" => serde_json::from_value(req).map_err(|e| e.to_string()).and_then(api::pdf).map(|b| serde_json::Value::String(b64(&b))),
            "load_data" | "data_sheets" | "save_connection" | "delete_connection" | "test_connection" | "get_settings" => data_cmd(&path[5..], req),
            "list_queues" | "save_printer" | "delete_printer" | "print_direct" | "test_printer" | "log_print" | "print_history" => print_cmd(&path[5..], req),
            "example_label" => Ok(serde_json::Value::String(include_str!("../../../examples/part-tag.lfl").into())),
            _ => Err("unknown command".into()),
        };
        match res {
            Ok(v) => ("200 OK", "application/json", v.to_string().into_bytes()),
            Err(e) => ("400 Bad Request", "text/plain", e.into_bytes()),
        }
    } else {
        let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
        let rel = rel.split('?').next().unwrap_or("");
        let file = root.join(rel);
        if rel.contains("..") || !file.is_file() {
            ("404 Not Found", "text/plain", b"not found".to_vec())
        } else {
            let ct = match file.extension().and_then(|e| e.to_str()) {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript",
                Some("css") => "text/css",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                _ => "application/octet-stream",
            };
            ("200 OK", ct, std::fs::read(file)?)
        }
    };
    write!(s, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len())?;
    s.write_all(&out)
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn counter_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/dev-counters")
}

fn counters_cmd(cmd: &str, req: serde_json::Value) -> Result<serde_json::Value, String> {
    let label = || serde_json::from_value::<labelforge_core::Label>(req["label"].clone()).map_err(|e| e.to_string());
    let d = counter_dir();
    match cmd {
        "peek_counters" => Ok(serde_json::to_value(api::peek_counters(&d, &label()?)?).unwrap()),
        "reserve_counters" => Ok(serde_json::to_value(api::reserve_counters(&d, &label()?, req["quantity"].as_u64().unwrap_or(1) as u32)?).unwrap()),
        "list_counters" => Ok(serde_json::to_value(labelforge_core::counters::list(&d)).unwrap()),
        _ => {
            labelforge_core::counters::set(&d, req["name"].as_str().unwrap_or(""), req["next"].as_i64().unwrap_or(1))?;
            Ok(serde_json::Value::Null)
        }
    }
}

/// Saved connections for the dev server only: kept in memory, secrets
/// included (the desktop app keeps secrets in the OS keychain).
fn connections() -> &'static std::sync::Mutex<Vec<labelforge_data::Connection>> {
    static C: std::sync::OnceLock<std::sync::Mutex<Vec<labelforge_data::Connection>>> = std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

fn data_cmd(cmd: &str, req: serde_json::Value) -> Result<serde_json::Value, String> {
    use labelforge_data::Connection;
    let conn = |v: &serde_json::Value| -> Result<Connection, String> {
        let mut c: Connection = serde_json::from_value(v["connection"].clone()).map_err(|e| e.to_string())?;
        c.secret = v["secret"].as_str().unwrap_or("").to_string();
        Ok(c)
    };
    let list = connections();
    match cmd {
        "load_data" => {
            let src: labelforge_core::DataSource = serde_json::from_value(req["source"].clone()).map_err(|e| e.to_string())?;
            let c = list.lock().unwrap().iter().find(|c| c.name == src.connection).cloned();
            Ok(serde_json::to_value(labelforge_data::load_filtered(&src, c.as_ref())?).unwrap())
        }
        "data_sheets" => Ok(serde_json::to_value(labelforge_data::sheets(req["path"].as_str().unwrap_or(""))?).unwrap()),
        "save_connection" => {
            let mut c = conn(&req)?;
            if c.name.trim().is_empty() {
                return Err("Give the connection a name".into());
            }
            let mut l = list.lock().unwrap();
            if c.secret.is_empty() {
                c.secret = l.iter().find(|o| o.name == c.name).map(|o| o.secret.clone()).unwrap_or_default();
            }
            l.retain(|o| o.name != c.name);
            l.push(c);
            l.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            Ok(serde_json::Value::Null)
        }
        "delete_connection" => {
            list.lock().unwrap().retain(|o| o.name != req["name"].as_str().unwrap_or(""));
            Ok(serde_json::Value::Null)
        }
        "test_connection" => {
            let mut c = conn(&req)?;
            if c.secret.is_empty() {
                c.secret = list.lock().unwrap().iter().find(|o| o.name == c.name).map(|o| o.secret.clone()).unwrap_or_default();
            }
            Ok(serde_json::Value::String(labelforge_data::test_connection(&c)?))
        }
        _ => Ok(serde_json::json!({ "connections": *list.lock().unwrap(), "printers": *printers().lock().unwrap() })),
    }
}

fn printers() -> &'static std::sync::Mutex<Vec<labelforge_core::printer::Printer>> {
    static P: std::sync::OnceLock<std::sync::Mutex<Vec<labelforge_core::printer::Printer>>> = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

fn print_cmd(cmd: &str, req: serde_json::Value) -> Result<serde_json::Value, String> {
    use labelforge_core::printer::{self, Printer};
    let hist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/dev-history");
    let printer = || serde_json::from_value::<Printer>(req["printer"].clone()).map_err(|e| e.to_string());
    match cmd {
        "list_queues" => Ok(serde_json::to_value(printer::list_queues()).unwrap()),
        "save_printer" => {
            let p = printer()?;
            if p.name.trim().is_empty() {
                return Err("Give the printer a name".into());
            }
            let old = req["old_name"].as_str().unwrap_or("").to_string();
            let mut l = printers().lock().unwrap();
            l.retain(|x| x.name != old && x.name != p.name);
            l.push(p);
            Ok(serde_json::Value::Null)
        }
        "delete_printer" => {
            printers().lock().unwrap().retain(|x| x.name != req["name"].as_str().unwrap_or(""));
            Ok(serde_json::Value::Null)
        }
        "print_direct" => {
            let r: api::DirectRequest = serde_json::from_value(req["req"].clone()).map_err(|e| e.to_string())?;
            let mut rec = api::print_direct(r)?;
            rec.file = req["file"].as_str().unwrap_or("").to_string();
            api::log_print(&hist, &rec)?;
            Ok(serde_json::to_value(rec).unwrap())
        }
        "test_printer" => {
            let p = printer()?;
            api::print_direct(api::DirectRequest { run: api::test_run(&p.name), printer: p })?;
            Ok(serde_json::Value::String("Test label sent".into()))
        }
        "log_print" => {
            let rec: api::PrintRecord = serde_json::from_value(req["record"].clone()).map_err(|e| e.to_string())?;
            api::log_print(&hist, &rec).map(|_| serde_json::Value::Null)
        }
        _ => Ok(serde_json::to_value(api::read_history(&hist, 500)).unwrap()),
    }
}
