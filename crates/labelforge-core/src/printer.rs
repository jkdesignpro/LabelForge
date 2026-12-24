//! Direct printing: turn rendered labels into printer language jobs (ZPL,
//! TSPL, EZPL) from a 1-bit bitmap at the printer's resolution, and send them
//! over the network (raw TCP, port 9100) or to a raw OS print queue.
//!
//! Every label is sent as one bitmap, so all printers show exactly what the
//! designer shows, with the same fonts and barcodes.
//!
//! Printers with their own driver (colour printers, the Rebo SMS-R1, office
//! printers) use the language `driver`; see [`crate::driver`].
//!
//! NOT PROVEN on real printers yet: the TSPL and EZPL jobs, the cutter /
//! peeler / tear modes, RFID writing and printing to Godex printers through
//! their ZPL emulation. The ZPL bitmap encoding is checked by decoding it again in the
//! tests below.

use crate::raster::Mono;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::time::Duration;

/// A printer set up for direct printing (saved in the app settings).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Printer {
    pub name: String,
    /// `zpl` (Zebra, and other makes with ZPL emulation), `tspl` (TSC and
    /// many low-cost printers), `ezpl` (Godex) or `driver` (through the
    /// printer's own driver on this computer, any printer).
    pub language: String,
    /// Known model with extra checks: `sms-r1` or empty.
    pub model: String,
    /// `tcp` (network, raw port 9100), `queue` (a print queue on this
    /// computer; sent raw unless the language is `driver`) or `remote` (a
    /// printer shared by LabelForge on another computer: `host`, `port`, and
    /// its name there in `queue`).
    pub connection: String,
    pub host: String,
    pub port: u16,
    pub queue: String,
    /// Print head resolution (dots per inch): 203, 300 or 600.
    pub dpi: u32,
    /// ZPL 0-30, TSPL 0-15, EZPL 0-19. Negative = leave the printer's setting.
    pub darkness: i32,
    /// Inches per second. 0 = leave the printer's setting.
    pub speed: u32,
    /// Shift the whole label, mm (positive = right / down).
    pub offset_x_mm: f64,
    pub offset_y_mm: f64,
    /// `gap` (die-cut labels), `mark` (black mark) or `continuous`.
    pub media: String,
    /// Gap between labels (or black mark height) for TSPL and EZPL, mm.
    pub gap_mm: f64,
    /// `tear`, `peel`, `cut` (after every label) or `cut_end` (after the job).
    pub mode: String,
    /// Grey level (0-255) below which a pixel prints black.
    pub threshold: u8,
    /// Rotate the bitmap 180 degrees (labels coming out upside down).
    pub upside_down: bool,
    /// Turn every label 90 degrees clockwise (wide labels on narrow stock).
    pub quarter_turn: bool,
    /// `transfer` (with ribbon), `direct` (heat-sensitive labels) or empty =
    /// leave the printer's setting.
    pub ribbon: String,
    /// Choices made in the driver's own settings window (Windows, language
    /// `driver`), as hex; empty = the driver's defaults.
    pub driver_settings: String,
    /// Access key of the other LabelForge (connection `remote`). The app
    /// keeps it in the system keychain, not in its settings file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Name of the printer that prints instead when this one cannot.
    pub backup: String,
    /// Keep a job that cannot print, and print it when the printer is back
    /// (see [`crate::queue`]).
    pub hold: bool,
    /// Ask the printer whether it is ready before each job (network printers
    /// that can say so, see [`crate::status`]).
    pub check_first: bool,
}

impl Default for Printer {
    fn default() -> Self {
        Printer {
            name: String::new(),
            language: "zpl".into(),
            model: String::new(),
            connection: "tcp".into(),
            host: String::new(),
            port: 9100,
            queue: String::new(),
            dpi: 203,
            darkness: -1,
            speed: 0,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            media: "gap".into(),
            gap_mm: 3.0,
            mode: "tear".into(),
            threshold: 160,
            upside_down: false,
            quarter_turn: false,
            ribbon: String::new(),
            driver_settings: String::new(),
            key: String::new(),
            backup: String::new(),
            hold: false,
            check_first: false,
        }
    }
}

/// One label to print: its bitmap and, for RFID labels, the EPC to write
/// (hex digits).
#[derive(Clone, PartialEq)]
pub struct JobLabel {
    pub bitmap: Mono,
    pub rfid_epc: Option<String>,
}

/// Runs of identical labels as (label, copies), so the printer repeats them
/// itself. RFID labels and jobs that cut are sent one by one.
fn runs<'a>(labels: &'a [JobLabel], p: &Printer) -> Vec<(&'a JobLabel, u32)> {
    let mut out: Vec<(&JobLabel, u32)> = Vec::new();
    let merge = !p.mode.starts_with("cut");
    for l in labels {
        match out.last_mut() {
            Some((prev, n)) if merge && l.rfid_epc.is_none() && *n < 9999 && *prev == l => *n += 1,
            _ => out.push((l, 1)),
        }
    }
    out
}

/// Apply the printer's upside-down and shift settings to a bitmap. Shifting
/// the dots (rather than the print origin) also works to the left and up.
fn adjust(m: &Mono, p: &Printer) -> Mono {
    let m = if p.upside_down { rotate180(m) } else { m.clone() };
    let (dx, dy) = (dots(p.offset_x_mm, p.dpi), dots(p.offset_y_mm, p.dpi));
    if dx == 0 && dy == 0 {
        return m;
    }
    let mut out = Mono { data: vec![0; m.data.len()], ..m };
    for y in 0..m.height as i64 {
        for x in 0..m.width as i64 {
            let (nx, ny) = (x + dx, y + dy);
            if nx >= 0 && ny >= 0 && nx < m.width as i64 && ny < m.height as i64 && m.get(x as u32, y as u32) {
                out.data[(ny * m.bytes_per_row as i64 + nx / 8) as usize] |= 0x80 >> (nx % 8);
            }
        }
    }
    out
}

fn rotate180(m: &Mono) -> Mono {
    let mut out = Mono { width: m.width, height: m.height, bytes_per_row: m.bytes_per_row, data: vec![0; m.data.len()] };
    for y in 0..m.height {
        for x in 0..m.width {
            if m.get(x, y) {
                let (nx, ny) = (m.width - 1 - x, m.height - 1 - y);
                out.data[(ny * out.bytes_per_row + nx / 8) as usize] |= 0x80 >> (nx % 8);
            }
        }
    }
    out
}

fn dots(mm: f64, dpi: u32) -> i64 {
    (mm / 25.4 * dpi as f64).round() as i64
}

/// ZPL "ASCII compression" of one bitmap row given as upper-case hex.
fn zpl_compress_row(hex: &str) -> String {
    let mut body = hex.trim_end_matches('0');
    let mut tail = ",";
    if body.len() == hex.len() {
        body = hex.trim_end_matches('F');
        tail = if body.len() == hex.len() { "" } else { "!" };
    }
    let mut out = String::new();
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let mut n = 1;
        while i + n < b.len() && b[i + n] == c {
            n += 1;
        }
        i += n;
        let mut left = n;
        while left > 0 {
            // Counts: g..z = 20..400 in steps of 20, G..Y = 1..19.
            let chunk = left.min(419);
            if chunk > 1 {
                if chunk >= 20 {
                    out.push((b'f' + (chunk / 20) as u8) as char);
                }
                if chunk % 20 > 0 {
                    out.push((b'F' + (chunk % 20) as u8) as char);
                }
            }
            out.push(c as char);
            left -= chunk;
        }
    }
    out.push_str(tail);
    out
}

/// `^GFA` field data for a bitmap, compressed.
pub fn zpl_graphic(m: &Mono) -> String {
    let bpr = m.bytes_per_row as usize;
    let mut out = String::new();
    let mut prev: Option<&[u8]> = None;
    for row in m.data.chunks(bpr) {
        if prev == Some(row) {
            out.push(':');
            continue;
        }
        let hex: String = row.iter().map(|b| format!("{b:02X}")).collect();
        out.push_str(&zpl_compress_row(&hex));
        prev = Some(row);
    }
    let total = m.data.len();
    format!("^GFA,{total},{total},{bpr},{out}")
}

/// Build a ZPL job. `label_w_mm` / `label_h_mm` set the print width and length.
pub fn zpl_job(labels: &[JobLabel], p: &Printer, label_w_mm: f64, label_h_mm: f64) -> Vec<u8> {
    let mut s = String::new();
    if p.darkness >= 0 {
        s.push_str(&format!("~SD{:02}\n", p.darkness.min(30)));
    }
    let mode = match p.mode.as_str() {
        "peel" => "P",
        "cut" => "C",
        _ => "T",
    };
    let media = match p.media.as_str() {
        "mark" => "M",
        "continuous" => "N",
        _ => "Y",
    };
    let runs = runs(labels, p);
    for (i, (l, copies)) in runs.iter().enumerate() {
        let bm = adjust(&l.bitmap, p);
        let last = i + 1 == runs.len();
        let mode = if p.mode == "cut_end" { if last { "C" } else { "T" } } else { mode };
        s.push_str("^XA\n");
        s.push_str(&format!("^PW{}\n^LL{}\n^LH0,0\n^MN{media}\n^MM{mode}\n", dots(label_w_mm, p.dpi), dots(label_h_mm, p.dpi)));
        if p.speed > 0 {
            s.push_str(&format!("^PR{}\n", p.speed));
        }
        match p.ribbon.as_str() {
            "transfer" => s.push_str("^MTT\n"),
            "direct" => s.push_str("^MTD\n"),
            _ => {}
        }
        if let Some(epc) = &l.rfid_epc {
            s.push_str(&format!("^RFW,H^FD{epc}^FS\n"));
        }
        s.push_str(&format!("^FO0,0{}^FS\n^PQ{copies}\n^XZ\n", zpl_graphic(&bm)));
    }
    s.into_bytes()
}

/// Build a TSPL job (TSC and compatible printers). NOT PROVEN.
pub fn tspl_job(labels: &[JobLabel], p: &Printer, label_w_mm: f64, label_h_mm: f64) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let line = |out: &mut Vec<u8>, s: String| {
        out.extend_from_slice(s.as_bytes());
        out.extend_from_slice(b"\r\n");
    };
    line(&mut out, format!("SIZE {} mm,{} mm", crate::render::num(label_w_mm), crate::render::num(label_h_mm)));
    match p.media.as_str() {
        "mark" => line(&mut out, format!("BLINE {} mm,0 mm", crate::render::num(p.gap_mm))),
        "continuous" => line(&mut out, "GAP 0 mm,0 mm".into()),
        _ => line(&mut out, format!("GAP {} mm,0 mm", crate::render::num(p.gap_mm))),
    }
    if p.speed > 0 {
        line(&mut out, format!("SPEED {}", p.speed));
    }
    if p.darkness >= 0 {
        line(&mut out, format!("DENSITY {}", p.darkness.min(15)));
    }
    match p.ribbon.as_str() {
        "transfer" => line(&mut out, "SET RIBBON ON".into()),
        "direct" => line(&mut out, "SET RIBBON OFF".into()),
        _ => {}
    }
    line(&mut out, "DIRECTION 0".into());
    line(&mut out, "REFERENCE 0,0".into());
    line(&mut out, format!("SET PEEL {}", if p.mode == "peel" { "ON" } else { "OFF" }));
    line(&mut out, format!("SET CUTTER {}", match p.mode.as_str() { "cut" => "1", "cut_end" => "BATCH", _ => "OFF" }));
    for (l, copies) in runs(labels, p) {
        line(&mut out, "CLS".into());
        let m = adjust(&l.bitmap, p);
        out.extend_from_slice(format!("BITMAP 0,0,{},{},0,", m.bytes_per_row, m.height).as_bytes());
        // TSPL bitmaps print a dot where the bit is 0.
        out.extend(m.data.iter().map(|b| !b));
        out.extend_from_slice(b"\r\n");
        line(&mut out, format!("PRINT 1,{copies}"));
    }
    out
}

/// Rows per EZPL `Q` graphic: small strips let blank paper be skipped.
const EZPL_STRIP: u32 = 8;

/// Build an EZPL job (Godex). NOT PROVEN on a Godex printer yet.
///
/// Commands and ranges are from the Godex EZPL Programmer's Manual (rev. J):
/// `^Q` length and gap, `^W` width, `^H` darkness 0-19, `^S` speed, `^AT`/`^AD`
/// ribbon or direct, `^D` cutter, `^O` dispenser, `^C` copies, `^P` quantity,
/// `^L` … `E` one label, and `Qx,y,width,height` + data for the bitmap (x and
/// y in dots, width in bytes, a 1 bit prints). Lines end in CR.
pub fn ezpl_job(labels: &[JobLabel], p: &Printer, label_w_mm: f64, label_h_mm: f64) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    fn line(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
        out.push(b'\r');
    }
    let whole = |mm: f64| mm.round().max(1.0) as i64;
    line(&mut out, &match p.media.as_str() {
        "mark" => format!("^Q{},{},3+", whole(label_h_mm), whole(p.gap_mm)),
        "continuous" => format!("^Q{},0,0", whole(label_h_mm)),
        _ => format!("^Q{},{}", whole(label_h_mm), whole(p.gap_mm)),
    });
    line(&mut out, &format!("^W{}", label_w_mm.ceil() as i64));
    match p.ribbon.as_str() {
        "transfer" => line(&mut out, "^AT"),
        "direct" => line(&mut out, "^AD"),
        _ => {}
    }
    if p.speed > 0 {
        line(&mut out, &format!("^S{}", p.speed.min(7)));
    }
    if p.darkness >= 0 {
        line(&mut out, &format!("^H{:02}", p.darkness.min(19)));
    }
    line(&mut out, if p.mode == "peel" { "^O1" } else { "^O0" });
    line(&mut out, &match p.mode.as_str() {
        "cut" => "^D1".to_string(),
        "cut_end" => format!("^D{}", labels.len().clamp(1, 32767)),
        _ => "^D0".to_string(),
    });
    // The printer remembers ^C, so a count left by another program would
    // multiply every label.
    line(&mut out, "^C1");
    for (l, copies) in runs(labels, p) {
        let m = adjust(&l.bitmap, p);
        line(&mut out, &format!("^P{copies}"));
        line(&mut out, "^L");
        let bpr = m.bytes_per_row as usize;
        for y in (0..m.height).step_by(EZPL_STRIP as usize) {
            let h = EZPL_STRIP.min(m.height - y);
            let strip = &m.data[y as usize * bpr..(y + h) as usize * bpr];
            // Only the byte columns with ink in them.
            let used = |c: usize| strip.iter().skip(c).step_by(bpr).any(|b| *b != 0);
            let Some(first) = (0..bpr).find(|c| used(*c)) else { continue };
            let last = (first..bpr).rev().find(|c| used(*c)).unwrap_or(first);
            line(&mut out, &format!("Q{},{y},{},{h}", first * 8, last - first + 1));
            for row in strip.chunks(bpr) {
                out.extend_from_slice(&row[first..=last]);
            }
            out.push(b'\r');
        }
        line(&mut out, "E");
    }
    out
}

/// Build an SBPL job (SATO). NOT PROVEN on a SATO printer yet.
///
/// Commands are from SATO's CL4NX/CL6NX Programming Reference, each after
/// ESC (1B hex): `A` starts and `Z` ends an item; `A1` + height and width in
/// dots (4 digits each, or `V`height`H`width) is the media size; `V` and `H`
/// are the print position in dots, counted from 1; `GB` + 3 digits bytes
/// across + 3 digits rows of 8 dots + data is a picture in binary (a 1 bit
/// prints; the manual's own example of a frame only gives a frame with the
/// highest bit on the left); `Q` + number is the quantity, up to 999999.
/// The picture is the part of the label that has something on it.
/// Darkness, speed, sensor and cutter are left as set on the printer.
pub fn sbpl_job(labels: &[JobLabel], p: &Printer) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    fn cmd(out: &mut Vec<u8>, s: &str) {
        out.push(0x1b);
        out.extend_from_slice(s.as_bytes());
    }
    for (l, copies) in runs(labels, p) {
        let m = adjust(&l.bitmap, p);
        cmd(&mut out, "A");
        cmd(&mut out, &if m.height < 9999 && m.width < 9999 { format!("A1{:04}{:04}", m.height, m.width) } else { format!("A1V{}H{}", m.height, m.width) });
        let bpr = m.bytes_per_row as usize;
        let rows: Vec<&[u8]> = m.data.chunks(bpr).collect();
        let inked = |r: &&[u8]| r.iter().any(|b| *b != 0);
        // Only the part of the label that has something on it is sent.
        if let (Some(top), Some(bottom)) = (rows.iter().position(inked), rows.iter().rposition(inked)) {
            let used = |c: usize| rows[top..=bottom].iter().any(|r| r[c] != 0);
            let first = (0..bpr).find(|c| used(*c)).unwrap_or(0);
            let last = (first..bpr).rev().find(|c| used(*c)).unwrap_or(first);
            // One picture is at most 999 bytes across and 999 times 8 rows down.
            for y in (top..=bottom).step_by(999 * 8) {
                let units = (bottom + 1 - y).div_ceil(8).min(999);
                for from in (first..=last).step_by(999) {
                    let to = (from + 998).min(last);
                    cmd(&mut out, &format!("V{}", y + 1));
                    cmd(&mut out, &format!("H{}", from * 8 + 1));
                    cmd(&mut out, &format!("GB{:03}{:03}", to - from + 1, units));
                    for r in y..y + units * 8 {
                        // Rows are sent in eights: the last ones may lie below the label.
                        match rows.get(r) {
                            Some(row) => out.extend_from_slice(&row[from..=to]),
                            None => out.extend(std::iter::repeat_n(0u8, to - from + 1)),
                        }
                    }
                }
            }
        }
        cmd(&mut out, &format!("Q{copies}"));
        cmd(&mut out, "Z");
    }
    out
}

/// Build the job for a printer's language.
pub fn job(labels: &[JobLabel], p: &Printer, label_w_mm: f64, label_h_mm: f64) -> Result<Vec<u8>, String> {
    match p.language.as_str() {
        "zpl" => Ok(zpl_job(labels, p, label_w_mm, label_h_mm)),
        "tspl" => Ok(tspl_job(labels, p, label_w_mm, label_h_mm)),
        "ezpl" if labels.iter().any(|l| l.rfid_epc.is_some()) => Err("RFID writing is only available for ZPL printers".into()),
        "ezpl" => Ok(ezpl_job(labels, p, label_w_mm, label_h_mm)),
        "sbpl" if labels.iter().any(|l| l.rfid_epc.is_some()) => Err("RFID writing is only available for ZPL printers".into()),
        "sbpl" => Ok(sbpl_job(labels, p)),
        l => Err(format!("Printer language '{l}' is not supported for direct printing")),
    }
}

/// Open a connection to a network printer.
pub fn connect(host: &str, port: u16, timeout: Duration) -> Result<std::net::TcpStream, String> {
    use std::net::ToSocketAddrs;
    let port = if port == 0 { 9100 } else { port };
    let addr = (host.trim(), port).to_socket_addrs().map_err(|e| format!("Printer {host}: {e}"))?.next().ok_or_else(|| format!("Printer {host}: address not found"))?;
    std::net::TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("Cannot reach printer {host}:{port}: {e}"))
}

/// Send a job to a network printer (raw TCP, usually port 9100).
pub fn send_tcp(host: &str, port: u16, data: &[u8]) -> Result<(), String> {
    let mut s = connect(host, port, Duration::from_secs(5))?;
    s.set_write_timeout(Some(Duration::from_secs(60))).ok();
    s.write_all(data).map_err(|e| format!("Sending to {host}:{port}: {e}"))?;
    s.flush().map_err(|e| e.to_string())
}

/// Send a job raw to a print queue on this computer.
#[cfg(not(windows))]
pub fn send_queue(queue: &str, data: &[u8]) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut child = Command::new("lp")
        .args(["-d", queue, "-o", "raw", "-t", "LabelForge"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot run lp (CUPS): {e}"))?;
    child.stdin.take().unwrap().write_all(data).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("Print queue '{queue}': {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Print queues on this computer (CUPS).
#[cfg(not(windows))]
pub fn list_queues() -> Vec<String> {
    std::process::Command::new("lpstat")
        .arg("-e")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

#[cfg(windows)]
pub(crate) mod winspool {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct DocInfo1 {
        pub doc_name: *mut u16,
        pub output_file: *mut u16,
        pub datatype: *mut u16,
    }

    #[repr(C)]
    pub struct PrinterInfo4 {
        pub printer_name: *mut u16,
        pub server_name: *mut u16,
        pub attributes: u32,
    }

    #[link(name = "winspool")]
    extern "system" {
        pub fn OpenPrinterW(name: *const u16, handle: *mut *mut c_void, defaults: *const c_void) -> i32;
        pub fn ClosePrinter(handle: *mut c_void) -> i32;
        pub fn StartDocPrinterW(handle: *mut c_void, level: u32, info: *const DocInfo1) -> u32;
        pub fn EndDocPrinter(handle: *mut c_void) -> i32;
        pub fn StartPagePrinter(handle: *mut c_void) -> i32;
        pub fn EndPagePrinter(handle: *mut c_void) -> i32;
        pub fn WritePrinter(handle: *mut c_void, buf: *const c_void, len: u32, written: *mut u32) -> i32;
        pub fn DocumentPropertiesW(hwnd: *mut c_void, printer: *mut c_void, device: *const u16, out: *mut u8, input: *const u8, mode: u32) -> i32;
        pub fn DeviceCapabilitiesW(device: *const u16, port: *const u16, capability: u16, out: *mut u16, devmode: *const c_void) -> i32;
        pub fn EnumPrintersW(flags: u32, name: *const u16, level: u32, buf: *mut u8, len: u32, needed: *mut u32, returned: *mut u32) -> i32;
    }

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

/// Send a job raw (datatype RAW) to a Windows printer.
#[cfg(windows)]
pub fn send_queue(queue: &str, data: &[u8]) -> Result<(), String> {
    use winspool::*;
    let name = wide(queue);
    let mut doc = wide("LabelForge");
    let mut dtype = wide("RAW");
    unsafe {
        let mut h: *mut std::ffi::c_void = std::ptr::null_mut();
        if OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) == 0 {
            return Err(format!("Cannot open printer '{queue}': {}", std::io::Error::last_os_error()));
        }
        let info = DocInfo1 { doc_name: doc.as_mut_ptr(), output_file: std::ptr::null_mut(), datatype: dtype.as_mut_ptr() };
        let mut result = Ok(());
        if StartDocPrinterW(h, 1, &info) == 0 {
            result = Err(format!("Printer '{queue}': {}", std::io::Error::last_os_error()));
        } else {
            StartPagePrinter(h);
            let mut written = 0u32;
            if WritePrinter(h, data.as_ptr() as *const _, data.len() as u32, &mut written) == 0 || written as usize != data.len() {
                result = Err(format!("Printer '{queue}': {}", std::io::Error::last_os_error()));
            }
            EndPagePrinter(h);
            EndDocPrinter(h);
        }
        ClosePrinter(h);
        result
    }
}

/// Printers installed on this Windows computer.
#[cfg(windows)]
pub fn list_queues() -> Vec<String> {
    use winspool::*;
    const LOCAL: u32 = 2;
    const CONNECTIONS: u32 = 4;
    unsafe {
        let (mut needed, mut count) = (0u32, 0u32);
        EnumPrintersW(LOCAL | CONNECTIONS, std::ptr::null(), 4, std::ptr::null_mut(), 0, &mut needed, &mut count);
        if needed == 0 {
            return vec![];
        }
        // u64 storage keeps the PRINTER_INFO_4 records aligned.
        let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
        if EnumPrintersW(LOCAL | CONNECTIONS, std::ptr::null(), 4, buf.as_mut_ptr() as *mut u8, needed, &mut needed, &mut count) == 0 {
            return vec![];
        }
        let infos = std::slice::from_raw_parts(buf.as_ptr() as *const PrinterInfo4, count as usize);
        infos
            .iter()
            .filter(|i| !i.printer_name.is_null())
            .map(|i| {
                let mut n = 0;
                while *i.printer_name.add(n) != 0 {
                    n += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(i.printer_name, n))
            })
            .collect()
    }
}

/// Send a job using the printer's connection setting.
pub fn send(p: &Printer, data: &[u8]) -> Result<(), String> {
    match p.connection.as_str() {
        "tcp" => send_tcp(&p.host, p.port, data),
        "queue" => send_queue(&p.queue, data),
        c => Err(format!("Unknown printer connection '{c}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decode ZPL ASCII-compressed ^GFA data back to bytes (test helper).
    fn decode(gfa: &str, bpr: usize) -> Vec<u8> {
        let data = gfa.splitn(5, ',').nth(4).unwrap();
        let mut rows: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut count = 0usize;
        let finish = |cur: &mut String, rows: &mut Vec<String>, fill: char| {
            while cur.len() < bpr * 2 {
                cur.push(fill);
            }
            rows.push(std::mem::take(cur));
        };
        for c in data.chars() {
            match c {
                'G'..='Y' => count += (c as u8 - b'F') as usize,
                'g'..='z' => count += (c as u8 - b'f') as usize * 20,
                ',' => finish(&mut cur, &mut rows, '0'),
                '!' => finish(&mut cur, &mut rows, 'F'),
                ':' => rows.push(rows.last().unwrap().clone()),
                _ => {
                    for _ in 0..count.max(1) {
                        cur.push(c);
                    }
                    count = 0;
                    if cur.len() == bpr * 2 {
                        rows.push(std::mem::take(&mut cur));
                    }
                }
            }
        }
        rows.concat().as_bytes().chunks(2).map(|h| u8::from_str_radix(std::str::from_utf8(h).unwrap(), 16).unwrap()).collect()
    }

    fn sample() -> Mono {
        let (w, h) = (500u32, 40u32);
        let bpr = w.div_ceil(8);
        let mut data = vec![0u8; (bpr * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let on = (y < 10 && x < 300) || (y >= 20 && y < 25) || (y >= 30 && (x / 7) % 3 == 0) || (y == 12 && x > 450);
                if on {
                    data[(y * bpr + x / 8) as usize] |= 0x80 >> (x % 8);
                }
            }
        }
        Mono { width: w, height: h, bytes_per_row: bpr, data }
    }

    #[test]
    fn zpl_compression_roundtrip() {
        let m = sample();
        let g = zpl_graphic(&m);
        assert!(g.len() < m.data.len(), "compressed {} vs {}", g.len(), m.data.len() * 2);
        assert_eq!(decode(&g, m.bytes_per_row as usize), m.data);
        assert_eq!(zpl_compress_row("0000"), ",");
        assert_eq!(zpl_compress_row("FFFF"), "!");
        assert_eq!(zpl_compress_row("A0B0"), "A0B,");
        let long: String = std::iter::repeat_n('A', 45).collect();
        assert_eq!(zpl_compress_row(&long), "hKA");
        let huge: String = std::iter::repeat_n('3', 840).collect();
        let c = zpl_compress_row(&huge);
        let mut back = String::new();
        let mut n = 0;
        for ch in c.chars() {
            match ch {
                'G'..='Y' => n += (ch as u8 - b'F') as usize,
                'g'..='z' => n += (ch as u8 - b'f') as usize * 20,
                _ => { back.push_str(&ch.to_string().repeat(n.max(1))); n = 0; }
            }
        }
        assert_eq!(back, huge);
    }

    #[test]
    fn zpl_and_tspl_jobs() {
        let p = Printer { dpi: 600, darkness: 20, speed: 3, mode: "cut_end".into(), ..Default::default() };
        let labels = vec![JobLabel { bitmap: sample(), rfid_epc: None }, JobLabel { bitmap: sample(), rfid_epc: Some("3034257BF7194E4000001A85".into()) }];
        let z = String::from_utf8(zpl_job(&labels, &p, 100.0, 50.0)).unwrap();
        assert!(z.starts_with("~SD20\n^XA\n^PW2362\n^LL1181\n"), "{}", &z[..60]);
        assert_eq!(z.matches("^XA").count(), 2);
        assert_eq!(z.matches("^MMT").count(), 1);
        assert_eq!(z.matches("^MMC").count(), 1);
        assert!(z.contains("^RFW,H^FD3034257BF7194E4000001A85^FS"));
        assert!(z.contains("^PR3"));
        let t = tspl_job(&labels, &Printer { language: "tspl".into(), ..p }, 100.0, 50.0);
        let head = String::from_utf8_lossy(&t[..120]);
        assert!(head.starts_with("SIZE 100 mm,50 mm\r\nGAP 3 mm,0 mm\r\nSPEED 3\r\nDENSITY 15\r\n"), "{head}");
        assert_eq!(t.windows(9).filter(|w| w == b"PRINT 1,1").count(), 2);
        let upside = rotate180(&sample());
        assert_eq!(upside.get(499, 39), sample().get(0, 0));
    }

    /// Read an EZPL job back into bitmaps the way the manual describes it.
    fn read_ezpl(job: &[u8], w: u32, h: u32) -> Vec<(u32, Mono)> {
        let mut out = Vec::new();
        let (mut i, mut copies) = (0, 1);
        let blank = || Mono { width: w, height: h, bytes_per_row: w.div_ceil(8), data: vec![0; (w.div_ceil(8) * h) as usize] };
        let mut cur = blank();
        while i < job.len() {
            let end = i + job[i..].iter().position(|b| *b == b'\r').unwrap();
            let l = std::str::from_utf8(&job[i..end]).unwrap();
            i = end + 1;
            if let Some(n) = l.strip_prefix("^P") {
                copies = n.parse().unwrap();
            } else if l == "E" {
                out.push((copies, std::mem::replace(&mut cur, blank())));
            } else if let Some(q) = l.strip_prefix('Q') {
                let v: Vec<u32> = q.split(',').map(|x| x.parse().unwrap()).collect();
                assert_eq!(v[0] % 8, 0);
                for row in 0..v[3] {
                    for c in 0..v[2] {
                        cur.data[((v[1] + row) * cur.bytes_per_row + v[0] / 8 + c) as usize] = job[i + (row * v[2] + c) as usize];
                    }
                }
                i += (v[2] * v[3]) as usize;
                assert_eq!(job[i], b'\r');
                i += 1;
            }
        }
        out
    }

    #[test]
    fn ezpl_jobs() {
        let mut other = sample();
        other.data[3] ^= 0xff;
        let l = |b: &Mono| JobLabel { bitmap: b.clone(), rfid_epc: None };
        let labels = vec![l(&sample()), l(&sample()), l(&sample()), l(&other)];
        let p = Printer { language: "ezpl".into(), dpi: 600, darkness: 25, speed: 3, ribbon: "transfer".into(), ..Default::default() };
        let j = job(&labels, &p, 100.4, 50.0).unwrap();
        assert!(j.starts_with(b"^Q50,3\r^W101\r^AT\r^S3\r^H19\r^O0\r^D0\r^C1\r^P3\r^L\r"), "{}", String::from_utf8_lossy(&j[..60]));
        let back = read_ezpl(&j, 500, 40);
        assert_eq!(back, vec![(3, sample()), (1, other)]);
        // Cutting: every label on its own so the cutter sees each one.
        let j = ezpl_job(&labels, &Printer { mode: "cut".into(), media: "continuous".into(), ..p.clone() }, 100.0, 50.0);
        assert_eq!(read_ezpl(&j, 500, 40).len(), 4);
        assert!(j.starts_with(b"^Q50,0,0\r"));
        let rfid = [JobLabel { bitmap: sample(), rfid_epc: Some("3034".into()) }];
        assert!(job(&rfid, &p, 100.0, 50.0).is_err());
    }

    /// What an SBPL job prints: (copies, bitmap) for each item.
    fn read_sbpl(job: &[u8]) -> Vec<(u32, Mono)> {
        let (mut out, mut i, mut m, mut at) = (Vec::new(), 0, None::<Mono>, (0usize, 0usize));
        let number = |i: &mut usize| { let from = *i; while job[*i].is_ascii_digit() { *i += 1; } std::str::from_utf8(&job[from..*i]).unwrap().parse::<usize>().unwrap() };
        while i < job.len() {
            assert_eq!(job[i], 0x1b, "a command starts with ESC at {i}");
            i += 1;
            match job[i] {
                b'A' if job.get(i + 1) == Some(&b'1') => {
                    let (h, w) = (std::str::from_utf8(&job[i + 2..i + 6]).unwrap().parse::<u32>().unwrap(), std::str::from_utf8(&job[i + 6..i + 10]).unwrap().parse::<u32>().unwrap());
                    m = Some(Mono { width: w, height: h, bytes_per_row: w.div_ceil(8), data: vec![0; (w.div_ceil(8) * h) as usize] });
                    i += 10;
                }
                b'A' => i += 1,
                b'V' => { i += 1; at.1 = number(&mut i) - 1; }
                b'H' => { i += 1; at.0 = number(&mut i) - 1; }
                b'G' => {
                    assert_eq!(job[i + 1], b'B');
                    let (across, down) = (std::str::from_utf8(&job[i + 2..i + 5]).unwrap().parse::<usize>().unwrap(), std::str::from_utf8(&job[i + 5..i + 8]).unwrap().parse::<usize>().unwrap());
                    i += 8;
                    let m = m.as_mut().unwrap();
                    assert_eq!(at.0 % 8, 0);
                    for (r, row) in job[i..i + across * down * 8].chunks(across).enumerate() {
                        // Rows below the label are padding and must be empty.
                        if at.1 + r >= m.height as usize { assert!(row.iter().all(|b| *b == 0)); continue; }
                        let start = (at.1 + r) * m.bytes_per_row as usize + at.0 / 8;
                        m.data[start..start + across].copy_from_slice(row);
                    }
                    i += across * down * 8;
                }
                b'Q' => { i += 1; out.push((number(&mut i) as u32, m.take().unwrap())); }
                b'Z' => i += 1,
                other => panic!("unknown command {}", other as char),
            }
        }
        out
    }

    #[test]
    fn sbpl_jobs() {
        let mut other = sample();
        other.data[3] ^= 0xff;
        let l = |b: &Mono| JobLabel { bitmap: b.clone(), rfid_epc: None };
        let labels = vec![l(&sample()), l(&sample()), l(&sample()), l(&other)];
        let p = Printer { language: "sbpl".into(), dpi: 203, ..Default::default() };
        let j = job(&labels, &p, 62.5, 5.0).unwrap();
        // Start, then the media size: height before width, in dots.
        assert!(j.starts_with(b"\x1bA\x1bA100400500\x1bV"), "{}", String::from_utf8_lossy(&j[..40]));
        assert_eq!(j.iter().filter(|b| **b == 0x1b).count() >= 12, true);
        assert!(j.ends_with(b"\x1bQ1\x1bZ"));
        // The same picture comes back, three copies of the first.
        assert_eq!(read_sbpl(&j), vec![(3, sample()), (1, other)]);
        // A height that is not a multiple of 8: the last rows are filled up with white.
        let mut odd = sample();
        odd.height = 37;
        odd.data.truncate(37 * odd.bytes_per_row as usize);
        odd.data[36 * odd.bytes_per_row as usize] = 0x80;
        assert_eq!(read_sbpl(&sbpl_job(&[l(&odd)], &p)), vec![(1, odd)]);
        // One dot: the picture is one byte across and 8 rows down, placed at its byte.
        let mut dot = Mono { width: 64, height: 40, bytes_per_row: 8, data: vec![0; 320] };
        dot.data[20 * 8 + 3] = 0x01;
        assert_eq!(sbpl_job(&[l(&dot), l(&dot)], &p), [&b"\x1bA\x1bA100400064\x1bV21\x1bH25\x1bGB001001\x01"[..], &[0u8; 7], b"\x1bQ2\x1bZ"].concat());
        // A long label goes in pictures of at most 999 times 8 rows.
        let mut long = Mono { width: 8, height: 8000, bytes_per_row: 1, data: vec![0; 8000] };
        (long.data[0], long.data[7999]) = (0xff, 0xff);
        let j = sbpl_job(&[l(&long)], &p);
        assert!(j.starts_with(b"\x1bA\x1bA180000008\x1bV1\x1bH1\x1bGB001999\xff"));
        assert_eq!(&j[28 + 7992..28 + 7992 + 18], b"\x1bV7993\x1bH1\x1bGB001001");
        assert_eq!(read_sbpl(&j), vec![(1, long)]);
        // An empty label still feeds.
        let blank = Mono { width: 16, height: 8, bytes_per_row: 2, data: vec![0; 16] };
        assert_eq!(sbpl_job(&[l(&blank)], &p), b"\x1bA\x1bA100080016\x1bQ1\x1bZ");
        let rfid = [JobLabel { bitmap: sample(), rfid_epc: Some("3034".into()) }];
        assert!(job(&rfid, &p, 100.0, 50.0).is_err());
    }

    #[test]
    fn copies_and_shifts() {
        let labels = vec![JobLabel { bitmap: sample(), rfid_epc: None }; 5];
        let z = String::from_utf8(zpl_job(&labels, &Printer::default(), 60.0, 5.0)).unwrap();
        assert_eq!(z.matches("^XA").count(), 1);
        assert!(z.contains("^PQ5\n"));
        assert!(String::from_utf8_lossy(&tspl_job(&labels, &Printer::default(), 60.0, 5.0)).contains("PRINT 1,5"));
        // 1 mm left and up at 203 dpi is 8 dots.
        let p = Printer { offset_x_mm: -1.0, offset_y_mm: -1.0, ..Default::default() };
        let (m, a) = (sample(), adjust(&sample(), &p));
        assert_eq!((a.width, a.height), (m.width, m.height));
        for (x, y) in [(0, 0), (292, 1), (470, 4), (491, 31)] {
            assert_eq!(a.get(x, y), m.get(x + 8, y + 8), "{x},{y}");
        }
        assert!(!a.get(499, 0) && !a.get(0, 39));
    }

    #[test]
    fn tcp_send() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut v = Vec::new();
            std::io::Read::read_to_end(&mut s, &mut v).unwrap();
            v
        });
        send_tcp("127.0.0.1", port, b"^XA^XZ").unwrap();
        assert_eq!(h.join().unwrap(), b"^XA^XZ");
        assert!(send_tcp("127.0.0.1", 1, b"x").is_err());
    }
}
