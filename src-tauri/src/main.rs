// LabelForge desktop app. Free software under the GNU AGPL v3 or later.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use labelforge_core::api;
use labelforge_core::Label;
use labelforge_data::app::{App, Host};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// The system side of the app: folders and the keychain (macOS Keychain,
/// Windows Credential Manager, Secret Service on Linux).
struct Desktop {
    config: PathBuf,
    data: PathBuf,
}

fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new("LabelForge", name).map_err(|e| format!("Keychain: {e}"))
}

impl Host for Desktop {
    fn config_dir(&self) -> Result<PathBuf, String> {
        Ok(self.config.clone())
    }
    fn data_dir(&self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.data).map_err(|e| format!("Data folder: {e}"))?;
        Ok(self.data.clone())
    }
    fn secret(&self, name: &str) -> Option<String> {
        entry(name).ok()?.get_password().ok()
    }
    fn set_secret(&self, name: &str, value: &str) -> Result<(), String> {
        let e = entry(name)?;
        if value.is_empty() {
            return match e.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(format!("Keychain: {e}")),
            };
        }
        e.set_password(value).map_err(|e| format!("Keychain: {e}"))
    }
}

/// Every command that needs no window: see `labelforge_data::app`.
#[tauri::command]
async fn api(app: tauri::State<'_, App>, cmd: String, args: serde_json::Value) -> Result<serde_json::Value, String> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || app.run(&cmd, args)).await.map_err(|e| e.to_string())?
}

fn picked(p: Option<tauri_plugin_dialog::FilePath>) -> Option<PathBuf> {
    p.and_then(|p| p.into_path().ok())
}

/// Show an Open dialog and load a label. Returns `null` if cancelled.
#[tauri::command]
async fn open_label(app: tauri::AppHandle) -> Result<Option<(String, Label)>, String> {
    let Some(path) = picked(app.dialog().file().add_filter("LabelForge label", &["lfl"]).blocking_pick_file()) else {
        return Ok(None);
    };
    Ok(Some((path.display().to_string(), labelforge_core::library::read_label(&path)?)))
}

/// Ask where to save. Returns `null` if cancelled.
#[tauri::command]
async fn pick_save(app: tauri::AppHandle, name: String) -> Option<String> {
    let name = labelforge_core::library::file_name(&name);
    picked(app.dialog().file().add_filter("LabelForge label", &["lfl"]).set_file_name(format!("{name}.lfl")).blocking_save_file()).map(|p| p.display().to_string())
}

fn save_as(app: &tauri::AppHandle, name: &str, ext: &str, data: &[u8]) -> Result<Option<String>, String> {
    let Some(p) = picked(app.dialog().file().add_filter(ext.to_uppercase(), &[ext]).set_file_name(labelforge_core::library::file_name(name)).blocking_save_file()) else {
        return Ok(None);
    };
    std::fs::write(&p, data).map_err(|e| format!("Cannot write {}: {e}", p.display()))?;
    Ok(Some(p.display().to_string()))
}

/// Save text (SVG, CSV) where the user chooses.
#[tauri::command]
async fn export_file(app: tauri::AppHandle, name: String, ext: String, contents: String) -> Result<Option<String>, String> {
    save_as(&app, &name, &ext, contents.as_bytes())
}

/// Export PNG (one label) or PDF (the whole run).
#[tauri::command]
async fn export_binary(app: tauri::AppHandle, format: String, name: String, req: serde_json::Value) -> Result<Option<String>, String> {
    let bytes = match format.as_str() {
        "png" => api::png(serde_json::from_value(req).map_err(|e| e.to_string())?)?,
        "pdf" => api::pdf(&serde_json::from_value(req).map_err(|e| e.to_string())?)?,
        _ => return Err(format!("Unknown export format {format}")),
    };
    save_as(&app, &name, &format, &bytes)
}

/// Pick a file of a kind: `csv`, `excel`, `sqlite` or `picture`.
#[tauri::command]
async fn pick_file(app: tauri::AppHandle, kind: String) -> Option<String> {
    let (name, ext): (&str, &[&str]) = match kind.as_str() {
        "csv" => ("CSV / text", &["csv", "txt", "tsv"]),
        "excel" => ("Spreadsheet", &["xlsx", "xlsm", "xlsb", "xls", "ods"]),
        "sqlite" => ("SQLite database", &["db", "sqlite", "sqlite3"]),
        "picture" => ("Picture", labelforge_core::library::PICTURES),
        _ => ("All files", &["*"]),
    };
    picked(app.dialog().file().add_filter(name, ext).blocking_pick_file()).map(|p| p.display().to_string())
}

#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    picked(app.dialog().file().blocking_pick_folder()).map(|p| p.display().to_string())
}

/// Open the system print dialog for the current page (print view).
#[tauri::command]
fn print_page(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

/// Label files the system asked us to open (double-clicked), until the user
/// interface collects them.
#[derive(Default)]
struct ToOpen(Mutex<Vec<String>>);

#[tauri::command]
fn files_to_open(files: tauri::State<'_, ToOpen>) -> Vec<String> {
    std::mem::take(&mut files.0.lock().unwrap_or_else(|e| e.into_inner()))
}

fn ask_to_open(app: &tauri::AppHandle, files: impl Iterator<Item = PathBuf>) {
    let files: Vec<String> = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lfl"))).map(|p| p.display().to_string()).collect();
    if !files.is_empty() {
        app.state::<ToOpen>().0.lock().unwrap_or_else(|e| e.into_inner()).extend(files);
        let _ = app.emit("open-files", ());
    }
}

fn main() {
    tauri::Builder::default()
        // Two copies would both try to share printers and watch the folder.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            ask_to_open(app, args.iter().skip(1).map(|a| Path::new(&cwd).join(a)));
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(ToOpen::default())
        .setup(|app| {
            let host = Desktop { config: app.path().app_config_dir()?, data: app.path().app_data_dir()? };
            let core = App::new(host);
            core.apply_services();
            app.manage(core);
            let cwd = std::env::current_dir().unwrap_or_default();
            ask_to_open(app.handle(), std::env::args().skip(1).map(|a| cwd.join(a)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![api, open_label, pick_save, export_file, export_binary, pick_file, pick_folder, print_page, files_to_open])
        .build(tauri::generate_context!())
        .expect("error while starting LabelForge")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                ask_to_open(_app, urls.into_iter().filter_map(|u| u.to_file_path().ok()));
            }
        });
}
