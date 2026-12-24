//! Ask a network label printer how it is: ready, out of labels, head open…
//!
//! Sources: ZPL `~HS` (Zebra ZPL II Programming Guide), TSPL `<ESC>!?`
//! (TSC TSPL/TSPL2 manual), EZPL `~S,STATUS` and its code list (Godex EZPL
//! Programmer's Manual, `~S,CHECK`). NOT PROVEN on real printers yet; the
//! replies are parsed from the documented formats.

use crate::printer::Printer;
use serde::Serialize;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Status {
    /// Ready to print (or already printing).
    pub ok: bool,
    pub text: String,
}

fn status(problems: Vec<&str>, waiting: u32) -> Status {
    let mut text = if problems.is_empty() { "Ready".to_string() } else { problems.join(", ") };
    if waiting > 0 {
        text.push_str(&format!(" ({waiting} labels waiting)"));
    }
    Status { ok: problems.is_empty(), text }
}

/// `~HS` reply: three lines, each `<STX>…<ETX><CR><LF>`.
fn parse_zpl(reply: &str) -> Option<Status> {
    let lines: Vec<Vec<&str>> = reply.split('\u{2}').skip(1).map(|l| l.split('\u{3}').next().unwrap_or("").split(',').map(str::trim).collect()).collect();
    let (a, b) = (lines.first()?, lines.get(1)?);
    if a.len() < 12 || b.len() < 4 {
        return None;
    }
    let mut p = Vec::new();
    for (set, text) in [
        (b[2] == "1", "Print head open"),
        (a[1] == "1", "Out of labels"),
        (b[3] == "1", "Out of ribbon"),
        (a[2] == "1", "Paused"),
        (a[10] == "1", "Head too cold"),
        (a[11] == "1", "Head too hot"),
        (a[5] == "1", "Buffer full"),
    ] {
        if set {
            p.push(text);
        }
    }
    Some(status(p, b.get(8).and_then(|n| n.parse().ok()).unwrap_or(0)))
}

fn parse_tspl(b: u8) -> Status {
    let mut p = Vec::new();
    for (bit, text) in [(0x01, "Print head open"), (0x02, "Label jam"), (0x04, "Out of labels"), (0x08, "Out of ribbon"), (0x10, "Paused"), (0x80, "Printer error")] {
        if b & bit != 0 {
            p.push(text);
        }
    }
    status(p, 0)
}

/// `~S,STATUS` reply: `aa,nnnnn` (code, labels left).
fn parse_ezpl(reply: &str) -> Option<Status> {
    let line = reply.trim();
    let (code, left) = line.split_once(',').unwrap_or((line, "0"));
    let text = match code.trim() {
        "00" | "50" | "60" => "",
        "01" | "02" => "Out of labels or label jam",
        "03" => "Out of ribbon",
        "04" => "Print head open",
        "05" => "Rewinder full",
        "06" => "Printer memory full",
        "07" => "File not found in the printer",
        "08" => "Duplicate name in the printer",
        "09" => "The printer did not understand the job",
        "10" => "Cutter jam",
        "11" => "No extended memory",
        "20" => "Paused",
        "21" => "In setting mode",
        "22" => "In keyboard mode",
        _ => return None,
    };
    Some(status(if text.is_empty() { vec![] } else { vec![text] }, left.trim().parse().unwrap_or(0)))
}

/// Ask the printer. Only network printers can answer: a print queue is one-way.
pub fn query(p: &Printer) -> Result<Status, String> {
    if p.connection != "tcp" {
        return Err("Only network printers can report their status".into());
    }
    let ask: &[u8] = match p.language.as_str() {
        "zpl" => b"~HS\r\n",
        "tspl" => b"\x1b!?\r\n",
        "ezpl" => b"^XSET,IMMEDIATE,1\r~S,STATUS\r",
        l => return Err(format!("No status query for '{l}' printers")),
    };
    let mut s = crate::printer::connect(&p.host, p.port, Duration::from_secs(3))?;
    s.set_read_timeout(Some(Duration::from_millis(400))).ok();
    s.write_all(ask).map_err(|e| format!("Printer {}: {e}", p.host))?;
    let mut buf = Vec::new();
    let start = Instant::now();
    let parsed = loop {
        let mut b = [0u8; 512];
        let end = match s.read(&mut b) {
            Ok(0) => true,
            Ok(n) => {
                buf.extend_from_slice(&b[..n]);
                false
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => false,
            Err(_) => true,
        };
        let text = String::from_utf8_lossy(&buf);
        let r = match p.language.as_str() {
            "zpl" => parse_zpl(&text),
            "tspl" => buf.first().map(|b| parse_tspl(*b)),
            _ => text.contains('\n').then(|| parse_ezpl(&text)).flatten(),
        };
        if r.is_some() || end || start.elapsed() > Duration::from_secs(3) {
            break r;
        }
    };
    parsed.ok_or_else(|| "Connected, but the printer did not report a status. Check that the language setting matches the printer.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zebra_replies() {
        let ok = "\u{2}030,0,0,1245,000,0,0,0,000,0,0,0\u{3}\r\n\u{2}000,0,0,0,0,2,4,0,00000000,1,000\u{3}\r\n\u{2}1234,0\u{3}\r\n";
        assert_eq!(parse_zpl(ok), Some(Status { ok: true, text: "Ready".into() }));
        let bad = "\u{2}030,1,1,1245,000,0,0,0,000,0,0,0\u{3}\r\n\u{2}000,0,1,1,0,2,4,0,00000012,1,000\u{3}\r\n";
        assert_eq!(parse_zpl(bad).unwrap(), Status { ok: false, text: "Print head open, Out of labels, Out of ribbon, Paused (12 labels waiting)".into() });
        assert_eq!(parse_zpl("hello"), None);
    }

    #[test]
    fn tsc_and_godex_replies() {
        assert!(parse_tspl(0x00).ok && parse_tspl(0x20).ok);
        assert_eq!(parse_tspl(0x05).text, "Print head open, Out of labels");
        assert_eq!(parse_ezpl("04,00100\r\n").unwrap(), Status { ok: false, text: "Print head open (100 labels waiting)".into() });
        assert_eq!(parse_ezpl("00,00000\r\n").unwrap().text, "Ready");
        assert_eq!(parse_ezpl("junk"), None);
    }

    #[test]
    fn asks_over_the_network() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut b = [0u8; 64];
            let n = s.read(&mut b).unwrap();
            // Reply in two pieces, as a slow printer does.
            s.write_all(b"20,0").unwrap();
            std::thread::sleep(Duration::from_millis(50));
            s.write_all(b"0007\r\n").unwrap();
            b[..n].to_vec()
        });
        let p = Printer { language: "ezpl".into(), host: "127.0.0.1".into(), port, ..Default::default() };
        assert_eq!(query(&p).unwrap(), Status { ok: false, text: "Paused (7 labels waiting)".into() });
        assert!(h.join().unwrap().ends_with(b"~S,STATUS\r"));
    }
}
