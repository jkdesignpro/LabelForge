//! Weighing scales on the network or a serial port.
//!
//! A scale either sends its weight by itself (all the time, or when its
//! print key is pressed), or answers when it is asked. What it sends is read
//! by [`labelforge_core::scale`]. With "stable only", LabelForge waits until
//! the scale says the weight has come to rest, or, for a scale that does not
//! say, until two readings in a row are the same.

use labelforge_core::scale::{self, Reading};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// A scale, as set up in the settings.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Scale {
    pub name: String,
    /// `tcp` (network) or `serial`.
    pub connection: String,
    pub host: String,
    pub port: u16,
    /// The serial port: `COM3`, `/dev/ttyUSB0`, `/dev/cu.usbserial-1420`.
    pub device: String,
    pub baud: u32,
    /// 7 or 8.
    pub data_bits: u8,
    /// Empty = none, `even` or `odd`.
    pub parity: String,
    /// 1 or 2.
    pub stop_bits: u8,
    /// Empty = none, `xonxoff` or `rtscts`.
    pub flow: String,
    /// What to send to ask for the weight, with `\r` and `\n` written out
    /// (`SI\r\n`). Empty = the scale sends by itself.
    pub ask: String,
    /// Take a weight only when it has come to rest.
    pub stable_only: bool,
    /// How long to wait for a (stable) weight.
    pub timeout_s: u32,
}

impl Default for Scale {
    fn default() -> Self {
        Scale { name: String::new(), connection: "tcp".into(), host: String::new(), port: 0, device: String::new(), baud: 9600, data_bits: 8, parity: String::new(), stop_bits: 1, flow: String::new(), ask: String::new(), stable_only: true, timeout_s: 5 }
    }
}

trait Port: Read + Write {}
impl Port for std::net::TcpStream {}
impl Port for Box<dyn serialport::SerialPort> {}

/// How long one read waits before the loop looks at the clock again.
const TICK: Duration = Duration::from_millis(100);
/// A line that began this soon after the connection opened may be the rest
/// of a line: "00.00 g" of "100.00 g".
const HALF_LINE: Duration = Duration::from_millis(150);
/// A scale that sends all the time sends again within this time.
const NEXT_LINE: Duration = Duration::from_millis(600);
/// Ask again this often while the weight is not stable.
const ASK_AGAIN: Duration = Duration::from_millis(400);

fn open(s: &Scale) -> Result<Box<dyn Port>, String> {
    let name = if s.name.is_empty() { "The scale" } else { &s.name };
    if s.connection == "serial" {
        let device = s.device.trim();
        if device.is_empty() {
            return Err(format!("{name}: choose its serial port"));
        }
        let port = serialport::new(device, if s.baud == 0 { 9600 } else { s.baud })
            .data_bits(if s.data_bits == 7 { serialport::DataBits::Seven } else { serialport::DataBits::Eight })
            .parity(match s.parity.as_str() {
                "even" => serialport::Parity::Even,
                "odd" => serialport::Parity::Odd,
                _ => serialport::Parity::None,
            })
            .stop_bits(if s.stop_bits == 2 { serialport::StopBits::Two } else { serialport::StopBits::One })
            .flow_control(match s.flow.as_str() {
                "xonxoff" => serialport::FlowControl::Software,
                "rtscts" => serialport::FlowControl::Hardware,
                _ => serialport::FlowControl::None,
            })
            .timeout(TICK)
            .open()
            .map_err(|e| format!("{name}: cannot open {device}: {e}"))?;
        // What the port kept from before is old.
        let _ = port.clear(serialport::ClearBuffer::All);
        return Ok(Box::new(port));
    }
    let host = s.host.trim();
    if host.is_empty() || s.port == 0 {
        return Err(format!("{name}: give its address and port"));
    }
    use std::net::ToSocketAddrs;
    let addr = (host, s.port).to_socket_addrs().ok().and_then(|mut a| a.next()).ok_or_else(|| format!("{name}: the address {host} is not known"))?;
    let t = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| format!("Cannot reach {name} at {host}:{}: {e}", s.port))?;
    t.set_read_timeout(Some(TICK)).map_err(|e| e.to_string())?;
    let _ = t.set_nodelay(true);
    Ok(Box::new(t))
}

/// Read one weight from the scale.
pub fn read(s: &Scale) -> Result<Reading, String> {
    let name = if s.name.is_empty() { "The scale" } else { &s.name };
    let mut port = open(s)?;
    let opened = Instant::now();
    let wait = Duration::from_secs(s.timeout_s.clamp(1, 60) as u64);
    let ask = scale::unescape(&s.ask);
    let asks = !ask.is_empty();
    let mut line: Vec<u8> = Vec::new();
    let mut began = opened;
    let mut asked: Option<Instant> = None;
    // What was learnt on the way, for the message when no weight comes.
    let (mut heard, mut moving, mut refused, mut other) = (false, None::<Reading>, None::<String>, String::new());
    // A weight from a scale that does not say whether it is stable.
    let mut held: Option<(Reading, Instant)> = None;
    while opened.elapsed() < wait {
        if let Some((r, at)) = &held {
            // Nothing more came: the scale sent once, at its print key.
            if at.elapsed() >= NEXT_LINE {
                return Ok(r.clone());
            }
        }
        if asks && line.is_empty() && asked.is_none_or(|t| t.elapsed() >= ASK_AGAIN) {
            port.write_all(&ask).and_then(|_| port.flush()).map_err(|e| format!("{name}: {e}"))?;
            asked = Some(Instant::now());
        }
        let mut chunk = [0u8; 256];
        let n = match port.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) => continue,
            Err(e) => return Err(format!("{name}: {e}")),
        };
        for &b in &chunk[..n] {
            if b != b'\r' && b != b'\n' {
                if line.is_empty() {
                    began = Instant::now();
                }
                if line.len() < 512 {
                    line.push(b);
                }
                continue;
            }
            if line.is_empty() {
                continue;
            }
            let text = String::from_utf8_lossy(&std::mem::take(&mut line)).to_string();
            heard = true;
            if !asks && began.duration_since(opened) < HALF_LINE {
                continue;
            }
            match scale::parse(&text) {
                Err(e) => refused = Some(e),
                Ok(None) => other = text.trim().to_string(),
                Ok(Some(r)) => {
                    if s.stable_only && r.stable == Some(false) {
                        held = None;
                        moving = Some(r);
                    } else if asks || !s.stable_only || r.stable == Some(true) {
                        return Ok(r);
                    } else if held.as_ref().is_some_and(|(h, _)| h.value == r.value && h.unit == r.unit) {
                        return Ok(r);
                    } else {
                        held = Some((r, Instant::now()));
                    }
                }
            }
        }
    }
    let secs = wait.as_secs();
    Err(if let Some(r) = moving.or(held.map(|(r, _)| r)) {
        format!("The weight on {name} did not come to rest in {secs} seconds (last: {} {})", r.text("", -1).unwrap_or_default(), r.unit)
    } else if let Some(e) = refused {
        format!("{name}: {e}")
    } else if !heard {
        let hint = if asks { "Check the cable, the speed and what the scale is asked with" } else { "Press the print key of the scale, or set it to send all the time" };
        format!("{name} sent nothing in {secs} seconds. {hint}")
    } else if other.is_empty() {
        format!("{name} sent no whole line in {secs} seconds. Check the speed, data bits and parity")
    } else {
        format!("{name} sent something that is not a weight: {other}")
    })
}

/// The serial ports of this computer.
pub fn ports() -> Vec<String> {
    let mut names: Vec<String> = serialport::available_ports().unwrap_or_default().into_iter().map(|p| p.port_name).collect();
    names.sort();
    names
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A scale on the network: `talk` gets each connection.
    pub(crate) fn pretend(talk: impl Fn(std::net::TcpStream) + Send + 'static) -> Scale {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || l.incoming().flatten().for_each(talk));
        Scale { name: "Bench".into(), host: "127.0.0.1".into(), port, timeout_s: 2, ..Default::default() }
    }

    /// A scale that answers each request with the next of `answers`, and
    /// with the last one from then on.
    pub(crate) fn answering(request: &'static str, answers: &'static [&'static str]) -> Scale {
        let s = pretend(move |mut c| {
            let mut got = Vec::new();
            let mut at = 0;
            let mut b = [0u8; 64];
            while let Ok(n) = c.read(&mut b) {
                if n == 0 {
                    break;
                }
                got.extend(&b[..n]);
                while got.starts_with(request.as_bytes()) {
                    got.drain(..request.len());
                    let _ = c.write_all(answers[at.min(answers.len() - 1)].as_bytes());
                    at += 1;
                }
            }
        });
        Scale { ask: request.replace('\r', "\\r").replace('\n', "\\n"), ..s }
    }

    #[test]
    fn asks_until_the_weight_is_stable() {
        let s = answering("SI\r\n", &["S D     129.07 g\r\n", "S D     101.30 g\r\n", "S S     100.00 g\r\n"]);
        let r = read(&s).unwrap();
        assert_eq!((r.value, r.unit.as_str(), r.stable), (100.0, "g", Some(true)));
        // Without "stable only" the first answer is taken.
        let s = answering("SI\r\n", &["S D     129.07 g\r\n", "S S     100.00 g\r\n"]);
        assert_eq!(read(&Scale { stable_only: false, ..s }).unwrap().value, 129.07);
        // It never comes to rest.
        let s = answering("Q\r\n", &["US,+00012.30 kg\r\n", "US,+00012.40 kg\r\n"]);
        let e = read(&Scale { timeout_s: 1, ..s }).unwrap_err();
        assert_eq!(e, "The weight on Bench did not come to rest in 1 seconds (last: 12.40 kg)");
        // What the scale says is passed on.
        let s = answering("S\r\n", &["S I\r\n"]);
        assert!(read(&Scale { timeout_s: 1, ..s }).unwrap_err().starts_with("Bench: The scale cannot weigh now"));
        let s = answering("X\r\n", &["ES\r\n"]);
        assert!(read(&Scale { timeout_s: 1, ..s }).unwrap_err().contains("did not understand the request"));
    }

    #[test]
    fn listens_to_a_scale_that_sends_by_itself() {
        // All the time: the connection opens in the middle of a line.
        let s = pretend(|mut c| {
            let _ = c.write_all(b"00.00  g\r\n");
            for line in ["US,+00123.10  g\r\n", "US,+00123.40  g\r\n", "ST,+00123.45  g\r\n", "ST,+00123.45  g\r\n"] {
                std::thread::sleep(Duration::from_millis(200));
                let _ = c.write_all(line.as_bytes());
            }
        });
        assert_eq!(read(&s).unwrap().value, 123.45);
        // All the time, without saying whether it is stable: two the same.
        let s = pretend(|mut c| {
            for line in ["   12.10 kg\r", "   12.30 kg\r", "   12.34 kg\r", "   12.34 kg\r", "   12.34 kg\r"] {
                std::thread::sleep(Duration::from_millis(200));
                let _ = c.write_all(line.as_bytes());
            }
        });
        assert_eq!(read(&s).unwrap().value, 12.34);
        // Once, when its print key is pressed, with other lines around it.
        let s = pretend(|mut c| {
            std::thread::sleep(Duration::from_millis(400));
            let _ = c.write_all(b"Date: 24/12/2026\r\n    12.34 kg     G\r\n\r\n");
            std::thread::sleep(Duration::from_secs(3));
        });
        let r = read(&s).unwrap();
        assert_eq!((r.value, r.unit.as_str()), (12.34, "kg"));
        // Nothing, or nothing that is a weight.
        let s = pretend(|c| { std::thread::sleep(Duration::from_secs(2)); drop(c); });
        assert_eq!(read(&Scale { timeout_s: 1, ..s }).unwrap_err(), "Bench sent nothing in 1 seconds. Press the print key of the scale, or set it to send all the time");
        let s = pretend(|mut c| { std::thread::sleep(Duration::from_millis(300)); let _ = c.write_all(b"MODE: WEIGH\r\n"); std::thread::sleep(Duration::from_secs(2)); });
        assert_eq!(read(&Scale { timeout_s: 1, ..s }).unwrap_err(), "Bench sent something that is not a weight: MODE: WEIGH");
        // Not set up, or not there.
        assert_eq!(read(&Scale { name: "Bench".into(), ..Default::default() }).unwrap_err(), "Bench: give its address and port");
        assert_eq!(read(&Scale { name: "Bench".into(), connection: "serial".into(), ..Default::default() }).unwrap_err(), "Bench: choose its serial port");
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(read(&Scale { name: "Bench".into(), host: "127.0.0.1".into(), port: dead, ..Default::default() }).unwrap_err().starts_with("Cannot reach Bench at 127.0.0.1:"));
    }

    /// A serial port made of two ends, as a cable would be.
    #[cfg(unix)]
    #[test]
    fn reads_a_serial_port() {
        use serialport::SerialPort;
        let (mut scale_end, computer_end) = serialport::TTYPort::pair().unwrap();
        let device = computer_end.name().unwrap();
        scale_end.set_timeout(Duration::from_secs(3)).unwrap();
        let scale = std::thread::spawn(move || {
            let mut asked = [0u8; 3];
            scale_end.read_exact(&mut asked).unwrap();
            scale_end.write_all(b"ST,+00002.50 kg\r\n").unwrap();
            // Stay until the answer was read.
            std::thread::sleep(Duration::from_millis(500));
            asked
        });
        let s = Scale { name: "Bench".into(), connection: "serial".into(), device, data_bits: 7, parity: "even".into(), ask: "Q\\r\\n".into(), timeout_s: 3, ..Default::default() };
        let r = read(&s).unwrap();
        assert_eq!((r.value, r.unit.as_str()), (2.5, "kg"));
        assert_eq!(&scale.join().unwrap(), b"Q\r\n");
        drop(computer_end);
        assert!(read(&Scale { device: "/dev/does-not-exist".into(), ..s }).unwrap_err().starts_with("Bench: cannot open /dev/does-not-exist"));
    }
}
