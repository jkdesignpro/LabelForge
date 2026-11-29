//! Direct printing to label printers, and the print history.

use crate::settings;
use labelforge_core::api::{self, DirectRequest, PrintRecord};
use labelforge_core::printer::{self, Printer};

/// Print queues installed on this computer (for USB printers).
#[tauri::command]
pub async fn list_queues() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(printer::list_queues).await.unwrap_or_default()
}

/// Add or replace a printer in the settings.
#[tauri::command]
pub fn save_printer(app: tauri::AppHandle, printer: Printer, old_name: String) -> Result<(), String> {
    if printer.name.trim().is_empty() {
        return Err("Give the printer a name".into());
    }
    let mut s = settings::load(&app);
    s.printers.retain(|p| p.name != old_name && p.name != printer.name);
    s.printers.push(printer);
    s.printers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    settings::save(&app, &s)
}

#[tauri::command]
pub fn delete_printer(app: tauri::AppHandle, name: String) -> Result<(), String> {
    let mut s = settings::load(&app);
    s.printers.retain(|p| p.name != name);
    settings::save(&app, &s)
}

/// Print a run straight to a label printer and log it.
#[tauri::command]
pub async fn print_direct(app: tauri::AppHandle, req: serde_json::Value, file: String) -> Result<PrintRecord, String> {
    let req: DirectRequest = serde_json::from_value(req).map_err(|e| e.to_string())?;
    let mut rec = tauri::async_runtime::spawn_blocking(move || api::print_direct(req)).await.map_err(|e| e.to_string())??;
    rec.file = file;
    api::log_print(&settings::history_dir(&app)?, &rec)?;
    Ok(rec)
}

/// Send a small test label (a frame and the printer's name).
#[tauri::command]
pub async fn test_printer(printer: Printer) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        api::print_direct(DirectRequest { run: api::test_run(&printer.name), printer })
            .map(|_| "Test label sent".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Log a run printed through the system print dialog.
#[tauri::command]
pub fn log_print(app: tauri::AppHandle, record: PrintRecord) -> Result<(), String> {
    api::log_print(&settings::history_dir(&app)?, &record)
}

#[tauri::command]
pub fn print_history(app: tauri::AppHandle) -> Result<Vec<PrintRecord>, String> {
    Ok(api::read_history(&settings::history_dir(&app)?, 500))
}
