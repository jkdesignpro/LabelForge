//! Development server: serves `ui/` and the app's commands on
//! http://127.0.0.1:8765 so the designer can be tested in a browser. Not used
//! by the desktop app. Run with `cargo run -p labelforge-dev`.

use labelforge_data::app::{App, Host};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Keeps settings in `target/dev` and secrets in memory only.
struct Dev {
    dir: PathBuf,
    secrets: Mutex<HashMap<String, String>>,
}

impl Host for Dev {
    fn config_dir(&self) -> Result<PathBuf, String> {
        Ok(self.dir.join("config"))
    }
    fn data_dir(&self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(self.dir.join("data")).map_err(|e| e.to_string())?;
        Ok(self.dir.join("data"))
    }
    fn secret(&self, name: &str) -> Option<String> {
        self.secrets.lock().unwrap().get(name).cloned()
    }
    fn set_secret(&self, name: &str, value: &str) -> Result<(), String> {
        self.secrets.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
}

fn main() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = repo.join("ui");
    let dir = std::env::var("LABELFORGE_DEV_DIR").map(PathBuf::from).unwrap_or_else(|_| repo.join("target/dev"));
    let app = App::new(Dev { dir, secrets: Default::default() });
    app.apply_services();
    let addr = std::env::var("LABELFORGE_DEV_ADDR").unwrap_or_else(|_| "127.0.0.1:8765".into());
    let listener = TcpListener::bind(&addr).expect("bind");
    println!("LabelForge dev server on http://{addr}/");
    for stream in listener.incoming().flatten() {
        let (root, app) = (root.clone(), app.clone());
        std::thread::spawn(move || {
            let _ = handle(stream, &root, &app);
        });
    }
}

fn handle(mut s: TcpStream, root: &Path, app: &App) -> std::io::Result<()> {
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
        match app.run(&path[5..], serde_json::from_slice(&body).unwrap_or_default()) {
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
                Some("json") => "application/json",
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
