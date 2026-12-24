//! What a weighing scale sends, read into a weight.
//!
//! Scales send a line of text for each weight. This module understands the
//! common layouts without being told the make:
//!
//! - Mettler Toledo MT-SICS: `S S     100.00 g` (stable), `S D     129.07 g`
//!   (moving), `S I` (cannot weigh now), `S +` and `S -` (out of range).
//! - A&D and the many scales that follow its layout: `ST,+00123.45  g`
//!   (stable), `US,…` (moving), `OL,…` (out of range), also with more
//!   headers such as `ST,GS,+  1.234kg`.
//! - Ohaus: `    12.34 kg   ? G`, where `?` means moving.
//! - Any other line with a number and a unit, such as `Gross 12.34 kg`.
//!
//! Sources: the makers' own interface manuals, listed in docs/SCALES.md.
//! Opening the serial port or network connection is the app's job (see
//! `labelforge-data`); this module only reads the text.

use serde::{Deserialize, Serialize};

/// One weight from a scale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Reading {
    pub value: f64,
    /// Digits after the decimal point, as the scale sent them.
    pub decimals: u32,
    /// `g`, `kg`, …; empty when the scale does not say.
    pub unit: String,
    /// `Some(false)`: the scale says the weight is still moving.
    /// `Some(true)`: it says the weight is stable. `None`: it does not say.
    pub stable: Option<bool>,
    /// The line as it came.
    pub raw: String,
}

/// Units a scale may name, longest first so that `kg` is not read as `g`.
const UNITS: [(&str, &str); 17] = [
    ("ozt", "ozt"), ("pcs", "pcs"), ("dwt", "dwt"), ("lbs", "lb"), ("kg", "kg"), ("mg", "mg"), ("lb", "lb"), ("oz", "oz"), ("ct", "ct"), ("gn", "gn"), ("pc", "pcs"), ("g", "g"), ("t", "t"), ("n", "N"), ("%", "%"),
    ("gr", "gn"), ("tl", "tl"),
];

/// Grams in one of the units that can be turned into each other.
fn grams(unit: &str) -> Option<f64> {
    Some(match unit {
        "mg" => 0.001,
        "g" => 1.0,
        "kg" => 1000.0,
        "t" => 1_000_000.0,
        "oz" => 28.349523125,
        "lb" => 453.59237,
        _ => return None,
    })
}

/// The unit at the start of `text` (after spaces), in our spelling.
fn unit_at(text: &str) -> Option<&'static str> {
    let t = text.trim_start();
    let lower = t.to_ascii_lowercase();
    UNITS.iter().find_map(|(spelt, unit)| {
        let rest = lower.strip_prefix(spelt)?;
        // "g" in "gross" is not a unit.
        (!rest.starts_with(|c: char| c.is_alphanumeric())).then_some(*unit)
    })
}

/// A number in a line: where it starts and ends, its value and decimals.
struct Number {
    start: usize,
    end: usize,
    value: f64,
    decimals: u32,
}

fn numbers(line: &str) -> Vec<Number> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let mut decimals = 0;
        // A decimal point or comma counts only with digits after it.
        if i + 1 < b.len() && (b[i] == b'.' || b[i] == b',') && b[i + 1].is_ascii_digit() {
            i += 1;
            let frac = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            decimals = (i - frac) as u32;
        }
        // The sign may stand apart from the digits: "-   0.5".
        let before = line[..from].trim_end();
        let negative = before.ends_with('-');
        let start = if negative || before.ends_with('+') { before.len() - 1 } else { from };
        let Ok(value) = line[from..i].replace(',', ".").parse::<f64>() else { continue };
        out.push(Number { start, end: i, value: if negative { -value } else { value }, decimals });
    }
    out
}

/// Read one line from a scale. `Ok(None)`: the line is not a weight (a
/// heading, a date, an empty line). `Err`: the scale says it cannot weigh.
pub fn parse(line: &str) -> Result<Option<Reading>, String> {
    let raw: String = line.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    if raw.is_empty() {
        return Ok(None);
    }
    let upper = raw.to_ascii_uppercase();
    // Answers without a weight.
    match upper.as_str() {
        "S I" | "I" => return Err("The scale cannot weigh now (busy, or the weight is still moving)".into()),
        "S +" => return Err("Too much weight on the scale".into()),
        "S -" => return Err("The scale shows less than it can weigh (is the pan on?)".into()),
        "ES" | "ET" | "EL" | "?" => return Err("The scale did not understand the request. Check \"Ask with\" for this scale".into()),
        _ => {}
    }
    let found = numbers(&raw);
    // The weight is the number with a unit behind it; a line that is one
    // number and nothing else is a weight without a unit.
    let with_unit = found.iter().find_map(|n| unit_at(&raw[n.end..]).map(|u| (n, u)));
    let (n, unit) = match with_unit {
        Some((n, u)) => (n, u),
        None => match found.as_slice() {
            [n] if head_only(&raw[..n.start]) && raw[n.end..].trim().trim_matches('?').trim().is_empty() => (n, ""),
            _ => return Ok(None),
        },
    };
    let head = upper[..n.start].trim();
    let heads: Vec<&str> = head.split([',', ' ']).filter(|h| !h.is_empty()).collect();
    if heads.contains(&"OL") {
        return Err("The weight is outside what the scale can weigh".into());
    }
    let stable = if head == "S S" || heads.contains(&"ST") || heads.contains(&"QT") {
        Some(true)
    } else if head == "S D" || heads.contains(&"US") || raw[n.end..].contains('?') {
        Some(false)
    } else {
        None
    };
    Ok(Some(Reading { value: n.value, decimals: n.decimals, unit: unit.into(), stable, raw }))
}

/// Whether what stands before a number without a unit is only headers such
/// as `ST,` or `S S`, and not a sentence.
fn head_only(head: &str) -> bool {
    head.split([',', ' ', ':']).all(|h| h.len() <= 2)
}

impl Reading {
    /// The weight as text for a label, in `unit` (empty = the scale's own)
    /// and with `decimals` digits after the point (negative = as the scale
    /// sent it, kept as fine as the scale reads after a change of unit).
    pub fn text(&self, unit: &str, decimals: i32) -> Result<String, String> {
        let (mut value, mut places) = (self.value, self.decimals as i32);
        if !unit.is_empty() && unit != self.unit {
            if self.unit.is_empty() {
                return Err(format!("The scale does not say its unit, so its weight cannot be turned into {unit}"));
            }
            let (from, to) = (grams(&self.unit), grams(unit));
            let (Some(from), Some(to)) = (from, to) else {
                return Err(format!("A weight in {} cannot be turned into {unit}", self.unit));
            };
            value = value * from / to;
            places += (-(from / to).log10()).ceil() as i32;
        }
        let places = if decimals >= 0 { decimals } else { places.clamp(0, 6) } as usize;
        // A half rounds up, as on the display of a scale: 1.25 is 1.3, and
        // 1.005, which a computer holds as 1.00499…, is 1.01.
        let shift = 10f64.powi(places as i32);
        let rounded = ((value.abs() * shift) + 0.5 + 1e-9).floor() / shift;
        let text = format!("{:.places$}", rounded.copysign(value));
        // No "-0.00".
        Ok(if text.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { text.trim_start_matches('-').to_string() } else { text })
    }
}

/// Turn `\r`, `\n`, `\t` and `\x05` in the text of a request into the bytes
/// they stand for.
pub fn unescape(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.extend(c.to_string().as_bytes());
            continue;
        }
        match chars.next() {
            Some('r') => out.push(b'\r'),
            Some('n') => out.push(b'\n'),
            Some('t') => out.push(b'\t'),
            Some('x') => {
                let hex: String = [chars.next(), chars.next()].into_iter().flatten().collect();
                match u8::from_str_radix(&hex, 16) {
                    Ok(b) if hex.len() == 2 => out.push(b),
                    _ => out.extend(format!("\\x{hex}").as_bytes()),
                }
            }
            Some(other) => out.extend(other.to_string().as_bytes()),
            None => out.push(b'\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Reading {
        parse(line).unwrap().unwrap_or_else(|| panic!("no weight in {line:?}"))
    }

    #[test]
    fn reads_the_layouts_of_the_makers() {
        // Mettler Toledo MT-SICS.
        let r = read("S S     100.00 g\r\n");
        assert_eq!((r.value, r.decimals, r.unit.as_str(), r.stable), (100.0, 2, "g", Some(true)));
        assert_eq!(read("S D     129.07 g").stable, Some(false));
        assert_eq!(read("S S     -12.5 kg").value, -12.5);
        assert!(parse("S I").unwrap_err().contains("cannot weigh now"));
        assert!(parse("S +").unwrap_err().contains("Too much"));
        assert!(parse("ES").unwrap_err().contains("did not understand"));
        // A&D, and scales that follow it.
        let r = read("ST,+00123.45  g");
        assert_eq!((r.value, r.decimals, r.unit.as_str(), r.stable), (123.45, 2, "g", Some(true)));
        assert_eq!(read("US,-00000.50 kg").value, -0.5);
        assert_eq!(read("US,+00000.50 kg").stable, Some(false));
        let r = read("ST,GS,+  1.234kg");
        assert_eq!((r.value, r.decimals, r.unit.as_str(), r.stable), (1.234, 3, "kg", Some(true)));
        assert_eq!(read("US,NT,-  0.020kg").stable, Some(false));
        assert!(parse("OL,+9999.999 kg").unwrap_err().contains("outside"));
        assert_eq!(read("QT,+00001234 PC").unit, "pcs");
        // Ohaus: "?" means the weight is moving.
        let r = read("    12.34 kg     G");
        assert_eq!((r.value, r.unit.as_str(), r.stable), (12.34, "kg", None));
        assert_eq!(read("    12.36 kg   ? G").stable, Some(false));
        assert_eq!(read("    11.11 kg NET").value, 11.11);
        // Others.
        assert_eq!(read("Gross    2,5 lb").value, 2.5);
        assert_eq!(read("  0.0000 g").decimals, 4);
        let r = read("   17.250");
        assert_eq!((r.value, r.unit.as_str()), (17.25, ""));
        assert_eq!(read("ST,+0001234").value, 1234.0);
    }

    #[test]
    fn other_lines_are_not_a_weight() {
        for line in ["", "\r\n", "MODE: WEIGH", "Date: 24/12/2026", "Time 18:30:15", "ID 000012 batch 7", "--------", "Gross"] {
            assert_eq!(parse(line).unwrap(), None, "{line}");
        }
        // The weight is the number with the unit, not the one before it.
        assert_eq!(read("No. 12   3.50 kg").value, 3.5);
        // "g" at the start of a word is not a unit.
        assert_eq!(parse("12 gross items").unwrap(), None);
    }

    #[test]
    fn the_weight_as_text() {
        let r = read("S S    1250.0 g");
        assert_eq!(r.text("", -1).unwrap(), "1250.0");
        assert_eq!(r.text("g", -1).unwrap(), "1250.0");
        assert_eq!(r.text("kg", -1).unwrap(), "1.2500");
        assert_eq!(r.text("kg", 2).unwrap(), "1.25");
        assert_eq!(r.text("", 0).unwrap(), "1250");
        assert_eq!(read("    12.34 kg").text("g", -1).unwrap(), "12340");
        assert_eq!(read("    12.34 kg").text("lb", -1).unwrap(), "27.21");
        assert_eq!(read("    10.00 lb").text("kg", -1).unwrap(), "4.536");
        assert_eq!(read("ST,-00000.00 kg").text("", -1).unwrap(), "0.00");
        assert_eq!(read("ST,-00000.04 kg").text("", 1).unwrap(), "0.0");
        // A half rounds up.
        assert_eq!(read("S S      1.25 kg").text("", 1).unwrap(), "1.3");
        assert_eq!(read("S S     1.005 kg").text("", 2).unwrap(), "1.01");
        assert_eq!(read("S S     -1.25 kg").text("", 1).unwrap(), "-1.3");
        assert_eq!(read("S S     2.5 kg").text("", 0).unwrap(), "3");
        assert_eq!(read("S S     1.249 kg").text("", 1).unwrap(), "1.2");
        assert!(read("  5.00 ct").text("g", -1).unwrap_err().contains("cannot be turned into g"));
        assert!(read("  5.00").text("g", -1).unwrap_err().contains("does not say its unit"));
    }

    #[test]
    fn requests_with_control_characters() {
        assert_eq!(unescape("SI\\r\\n"), b"SI\r\n");
        assert_eq!(unescape("\\x05"), [5]);
        assert_eq!(unescape("Q\\r"), b"Q\r");
        assert_eq!(unescape("a\\\\b\\xZZ"), b"a\\b\\xZZ");
    }
}
