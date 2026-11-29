//! Direct printing: turn rendered labels into printer language jobs (ZPL,
//! TSPL) from a 1-bit bitmap at the printer's resolution, and send them over
//! the network (raw TCP, port 9100) or to a raw OS print queue.
//!
//! Every label is sent as one bitmap, so all printers show exactly what the
//! designer shows, with the same fonts and barcodes.
//!
//! NOT PROVEN on real printers yet: the TSPL job, the cutter / peeler / tear
//! modes, RFID writing and printing to Godex printers through their ZPL
//! emulation. The ZPL bitmap encoding is checked by decoding it again in the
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
    /// `zpl` (Zebra, and other makes with ZPL emulation) or `tspl` (TSC and
    /// many low-cost printers).
    pub language: String,
    /// `tcp` (network, raw port 9100) or `queue` (a print queue on this
    /// computer, sent raw: USB printers).
    pub connection: String,
    pub host: String,
    pub port: u16,
    pub queue: String,
    /// Print head resolution (dots per inch): 203, 300 or 600.
    pub dpi: u32,
    /// ZPL 0-30, TSPL 0-15. Negative = leave the printer's setting.
    pub darkness: i32,
    /// Inches per second. 0 = leave the printer's setting.
    pub speed: u32,
    /// Shift the whole label, mm (positive = right / down).
    pub offset_x_mm: f64,
    pub offset_y_mm: f64,
    /// `gap` (die-cut labels), `mark` (black mark) or `continuous`.
    pub media: String,
    /// Gap between labels for TSPL, mm.
    pub gap_mm: f64,
    /// `tear`, `peel`, `cut` (after every label) or `cut_end` (after the job).
    pub mode: String,
    /// Grey level (0-255) below which a pixel prints black.
    pub threshold: u8,
    /// Rotate the bitmap 180 degrees (labels coming out upside down).
    pub upside_down: bool,
}

impl Default for Printer {
    fn default() -> Self {
        Printer {
            name: String::new(),
            language: "zpl".into(),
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
        }
    }
}

/// One label to print: its bitmap and, for RFID labels, the EPC to write
/// (hex digits).
pub struct JobLabel {
    pub bitmap: Mono,
    pub rfid_epc: Option<String>,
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
    for (i, l) in labels.iter().enumerate() {
        let bm = if p.upside_down { rotate180(&l.bitmap) } else { Mono { width: l.bitmap.width, height: l.bitmap.height, bytes_per_row: l.bitmap.bytes_per_row, data: l.bitmap.data.clone() } };
        let last = i + 1 == labels.len();
        let mode = if p.mode == "cut_end" { if last { "C" } else { "T" } } else { mode };
        s.push_str("^XA\n");
        s.push_str(&format!("^PW{}\n^LL{}\n^LH0,0\n^MN{media}\n^MM{mode}\n", dots(label_w_mm, p.dpi), dots(label_h_mm, p.dpi)));
        if p.speed > 0 {
            s.push_str(&format!("^PR{}\n", p.speed));
        }
        if let Some(epc) = &l.rfid_epc {
            s.push_str(&format!("^RFW,H^FD{epc}^FS\n"));
        }
        s.push_str(&format!("^FO{},{}{}^FS\n", dots(p.offset_x_mm, p.dpi).max(0), dots(p.offset_y_mm, p.dpi).max(0), zpl_graphic(&bm)));
        s.push_str("^PQ1\n^XZ\n");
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
    line(&mut out, format!("DIRECTION {}", if p.upside_down { 1 } else { 0 }));
    line(&mut out, format!("REFERENCE {},{}", dots(p.offset_x_mm, p.dpi).max(0), dots(p.offset_y_mm, p.dpi).max(0)));
    line(&mut out, format!("SET PEEL {}", if p.mode == "peel" { "ON" } else { "OFF" }));
    line(&mut out, format!("SET CUTTER {}", match p.mode.as_str() { "cut" => "1", "cut_end" => "BATCH", _ => "OFF" }));
    for l in labels {
        line(&mut out, "CLS".into());
        let m = &l.bitmap;
        out.extend_from_slice(format!("BITMAP 0,0,{},{},0,", m.bytes_per_row, m.height).as_bytes());
        // TSPL bitmaps print a dot where the bit is 0.
        out.extend(m.data.iter().map(|b| !b));
        out.extend_from_slice(b"\r\n");
        line(&mut out, "PRINT 1,1".into());
    }
    out
}

/// Build the job for a printer's language.
pub fn job(labels: &[JobLabel], p: &Printer, label_w_mm: f64, label_h_mm: f64) -> Result<Vec<u8>, String> {
    match p.language.as_str() {
        "zpl" => Ok(zpl_job(labels, p, label_w_mm, label_h_mm)),
        "tspl" => Ok(tspl_job(labels, p, label_w_mm, label_h_mm)),
        l => Err(format!("Printer language '{l}' is not supported for direct printing")),
    }
}

/// Send a job to a network printer (raw TCP, usually port 9100).
pub fn send_tcp(host: &str, port: u16, data: &[u8]) -> Result<(), String> {
    use std::net::ToSocketAddrs;
    let port = if port == 0 { 9100 } else { port };
    let addr = (host.trim(), port).to_socket_addrs().map_err(|e| format!("Printer {host}: {e}"))?.next().ok_or_else(|| format!("Printer {host}: address not found"))?;
    let mut s = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|e| format!("Cannot reach printer {host}:{port}: {e}"))?;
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
mod winspool {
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
