//! Data source commands: load records, list sheets, saved connections.
//! Secrets live in the OS keychain (macOS Keychain, Windows Credential
//! Manager, Secret Service on Linux) under the service "LabelForge".

use crate::settings;
use labelforge_core::DataSource;
use labelforge_data::{Connection, Loaded};
use tauri_plugin_dialog::DialogExt;

const SERVICE: &str = "LabelForge";

fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, &format!("connection:{name}")).map_err(|e| format!("Keychain: {e}"))
}

fn secret(name: &str) -> String {
    entry(name).and_then(|e| e.get_password().map_err(|e| e.to_string())).unwrap_or_default()
}

fn saved(app: &tauri::AppHandle, name: &str) -> Option<Connection> {
    settings::load(app).connections.into_iter().find(|c| c.name == name).map(|mut c| {
        c.secret = secret(&c.name);
        c
    })
}

/// Read a data source (blocking work runs off the UI thread).
#[tauri::command]
pub async fn load_data(app: tauri::AppHandle, source: DataSource) -> Result<Loaded, String> {
    let conn = if source.connection.is_empty() { None } else { saved(&app, &source.connection) };
    tauri::async_runtime::spawn_blocking(move || labelforge_data::load_filtered(&source, conn.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn data_sheets(path: String) -> Result<Vec<String>, String> {
    labelforge_data::sheets(&path)
}

/// Pick a data file. `kind` is csv, excel or sqlite.
#[tauri::command]
pub async fn pick_data_file(app: tauri::AppHandle, kind: String) -> Option<String> {
    let (name, ext): (&str, &[&str]) = match kind.as_str() {
        "csv" => ("CSV / text", &["csv", "txt", "tsv"]),
        "excel" => ("Spreadsheet", &["xlsx", "xlsm", "xlsb", "xls", "ods"]),
        "sqlite" => ("SQLite database", &["db", "sqlite", "sqlite3"]),
        _ => ("All files", &["*"]),
    };
    app.dialog().file().add_filter(name, ext).blocking_pick_file().and_then(|p| p.into_path().ok()).map(|p| p.display().to_string())
}

/// Add or replace a saved connection. A non-empty `secret` is stored in the
/// keychain; an empty one keeps the stored secret.
#[tauri::command]
pub fn save_connection(app: tauri::AppHandle, connection: Connection, secret: String) -> Result<(), String> {
    if connection.name.trim().is_empty() {
        return Err("Give the connection a name".into());
    }
    if !secret.is_empty() {
        entry(&connection.name)?.set_password(&secret).map_err(|e| format!("Keychain: {e}"))?;
    }
    let mut s = settings::load(&app);
    s.connections.retain(|c| c.name != connection.name);
    s.connections.push(Connection { secret: String::new(), ..connection });
    s.connections.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    settings::save(&app, &s)
}

#[tauri::command]
pub fn delete_connection(app: tauri::AppHandle, name: String) -> Result<(), String> {
    if let Ok(e) = entry(&name) {
        let _ = e.delete_credential();
    }
    let mut s = settings::load(&app);
    s.connections.retain(|c| c.name != name);
    settings::save(&app, &s)
}

#[tauri::command]
pub async fn test_connection(connection: Connection, secret: String) -> Result<String, String> {
    let mut c = connection;
    c.secret = if secret.is_empty() { self::secret(&c.name) } else { secret };
    tauri::async_runtime::spawn_blocking(move || labelforge_data::test_connection(&c)).await.map_err(|e| e.to_string())?
}
