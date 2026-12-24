//! Email when printing needs a person: a print that nobody watches failed,
//! a job has waited too long for its printer, or the backup printer was used.
//!
//! Mail goes out through the SMTP server the user gives. The password is in
//! the system keychain. The same thing about the same printer is told at
//! most once in ten minutes, so a printer that is off does not fill a mailbox.

use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Certificate, Tls, TlsParameters};
use lettre::{Message, SmtpTransport, Transport};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The email settings.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Mail {
    pub on: bool,
    pub host: String,
    /// 0 = the usual port for `security`.
    pub port: u16,
    /// Empty = STARTTLS (port 587), `tls` = TLS from the start (465),
    /// `none` = no encryption (25; only inside a trusted network).
    pub security: String,
    /// Empty = no log-in.
    pub user: String,
    pub from: String,
    /// One or more addresses, with commas between them.
    pub to: String,
    /// Tell when a print asked for by Odoo, a watched folder or another
    /// program fails.
    pub failed: bool,
    /// Tell when a job has waited this many minutes for its printer (0 =
    /// do not tell).
    pub waiting_minutes: u32,
    /// Tell when a backup printer printed instead.
    pub backup: bool,
}

fn address(text: &str, what: &str) -> Result<Mailbox, String> {
    text.trim().parse().map_err(|_| format!("'{}' is not an email address ({what})", text.trim()))
}

/// Send one plain-text email.
pub fn send(m: &Mail, password: &str, subject: &str, body: &str) -> Result<(), String> {
    send_trusting(m, password, subject, body, None)
}

/// The same; `root` is one more certificate (PEM) to trust besides those the
/// computer trusts.
fn send_trusting(m: &Mail, password: &str, subject: &str, body: &str, root: Option<&[u8]>) -> Result<(), String> {
    let host = m.host.trim();
    if host.is_empty() {
        return Err("Give the mail server (SMTP) first".into());
    }
    let mut mail = Message::builder().from(address(&m.from, "from")?).subject(subject);
    let to: Vec<&str> = m.to.split([',', ';']).map(str::trim).filter(|t| !t.is_empty()).collect();
    if to.is_empty() {
        return Err("Give an address to send to".into());
    }
    for t in to {
        mail = mail.to(address(t, "to")?);
    }
    let mail = mail.body(body.to_string()).map_err(|e| format!("Email: {e}"))?;
    let failed = |e: lettre::transport::smtp::Error| format!("Mail server {host}: {}", chain(&e));
    let secure = || -> Result<TlsParameters, String> {
        let mut t = TlsParameters::builder(host.to_string());
        if let Some(pem) = root {
            t = t.add_root_certificate(Certificate::from_pem(pem).map_err(failed)?);
        }
        t.build().map_err(failed)
    };
    let (tls, port) = match m.security.as_str() {
        "tls" => (Tls::Wrapper(secure()?), 465),
        "none" => (Tls::None, 25),
        _ => (Tls::Required(secure()?), 587),
    };
    let mut builder = SmtpTransport::builder_dangerous(host).tls(tls).port(if m.port == 0 { port } else { m.port }).timeout(Some(Duration::from_secs(20)));
    if !m.user.trim().is_empty() {
        builder = builder.credentials(Credentials::new(m.user.trim().to_string(), password.to_string()));
    }
    builder.build().send(&mail).map(|_| ()).map_err(failed)
}

/// An error with what is behind it: "Connection error: certificate has
/// expired" says more than "Connection error".
fn chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut at = e.source();
    while let Some(s) = at {
        let more = s.to_string();
        if !text.contains(&more) {
            text = format!("{text}: {more}");
        }
        at = s.source();
    }
    text
}

/// Remembers what was told, so that it is not told again too soon.
#[derive(Default)]
pub struct Told(Mutex<HashMap<String, Instant>>);

impl Told {
    /// Whether to tell about `what` now.
    pub fn first_time(&self, what: &str, every: Duration) -> bool {
        let mut told = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        told.retain(|_, at| now.duration_since(*at) < every);
        if told.contains_key(what) {
            return false;
        }
        told.insert(what.to_string(), now);
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// One conversation with a mail client. Stops with `true` when the
    /// client asks for STARTTLS.
    fn talk<S: Read + Write>(s: &mut S, said: &mut String, starttls: bool) -> bool {
        let mut data = false;
        // A client that does not trust the certificate has left already.
        if s.write_all(b"220 test ESMTP\r\n").is_err() {
            return false;
        }
        loop {
            let mut line = Vec::new();
            let mut b = [0u8];
            while s.read(&mut b).unwrap_or(0) == 1 && b[0] != b'\n' {
                line.push(b[0]);
            }
            if line.is_empty() && b[0] != b'\n' {
                return false;
            }
            let line = String::from_utf8_lossy(&line).trim_end_matches('\r').to_string();
            said.push_str(&line);
            said.push('\n');
            let cmd = line.to_ascii_uppercase();
            let answer: &[u8] = if data {
                if line != "." {
                    continue;
                }
                data = false;
                b"250 kept\r\n"
            } else if cmd.starts_with("EHLO") {
                if starttls { b"250-test\r\n250 STARTTLS\r\n" } else { b"250-test\r\n250-AUTH PLAIN\r\n250 8BITMIME\r\n" }
            } else if cmd.starts_with("STARTTLS") {
                s.write_all(b"220 go on\r\n").unwrap();
                return true;
            } else if cmd.starts_with("AUTH") {
                b"235 welcome\r\n"
            } else if cmd.starts_with("DATA") {
                data = true;
                b"354 go on\r\n"
            } else if cmd.starts_with("QUIT") {
                let _ = s.write_all(b"221 bye\r\n");
                return false;
            } else {
                b"250 ok\r\n"
            };
            if s.write_all(answer).is_err() {
                return false;
            }
        }
    }

    /// A long header, such as a subject with a long computer name in it,
    /// comes over two lines: put it back on one.
    fn unfold(said: String) -> String {
        said.replace("\n ", " ")
    }

    /// A mail server that takes one message and keeps what the client said.
    pub(crate) fn server() -> (u16, std::thread::JoinHandle<String>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let mut said = String::new();
            talk(&mut l.accept().unwrap().0, &mut said, false);
            unfold(said)
        });
        (port, h)
    }

    /// The same with encryption, from the start or after STARTTLS, and the
    /// certificate it shows (PEM).
    fn secure_server(from_start: bool) -> (u16, String, std::thread::JoinHandle<String>) {
        let made = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
        let key = rustls::pki_types::PrivateKeyDer::try_from(made.key_pair.serialize_der()).unwrap();
        let config = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![made.cert.der().clone()], key)
            .unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let mut said = String::new();
            let mut plain = l.accept().unwrap().0;
            if from_start || talk(&mut plain, &mut said, true) {
                let mut s = rustls::StreamOwned::new(rustls::ServerConnection::new(std::sync::Arc::new(config)).unwrap(), plain);
                if !from_start {
                    // After STARTTLS the client starts again, without a greeting.
                    said.push_str("-- encrypted --\n");
                }
                talk_on(&mut s, &mut said, from_start);
            }
            unfold(said)
        });
        (port, made.cert.pem(), h)
    }

    /// `talk` on an encrypted connection: a greeting only when it was
    /// encrypted from the start.
    fn talk_on<S: Read + Write>(s: &mut S, said: &mut String, greet: bool) {
        struct Quiet<'a, S>(&'a mut S, bool);
        impl<S: Read> Read for Quiet<'_, S> {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                self.0.read(b)
            }
        }
        impl<S: Write> Write for Quiet<'_, S> {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                // Swallow the greeting once.
                if !self.1 {
                    self.1 = true;
                    return Ok(b.len());
                }
                self.0.write(b)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.0.flush()
            }
        }
        talk(&mut Quiet(s, greet), said, false);
    }

    #[test]
    fn mail_goes_out_and_mistakes_are_named() {
        let (port, got) = server();
        let m = Mail { host: "127.0.0.1".into(), port, security: "none".into(), from: "LabelForge <labels@shop.example>".into(), to: "dan@shop.example; eve@shop.example".into(), ..Default::default() };
        send(&m, "", "Printer Main is off", "2 jobs wait.\nSecond line.").unwrap();
        let said = got.join().unwrap();
        assert!(said.contains("MAIL FROM:<labels@shop.example>") && said.contains("RCPT TO:<dan@shop.example>") && said.contains("RCPT TO:<eve@shop.example>"), "{said}");
        assert!(said.contains("Subject: Printer Main is off") && said.contains("2 jobs wait.") && said.contains("Second line."), "{said}");

        assert_eq!(send(&Mail { to: "nobody".into(), ..m.clone() }, "", "s", "b").unwrap_err(), "'nobody' is not an email address (to)");
        assert_eq!(send(&Mail { to: " ".into(), ..m.clone() }, "", "s", "b").unwrap_err(), "Give an address to send to");
        assert_eq!(send(&Mail { host: String::new(), ..m.clone() }, "", "s", "b").unwrap_err(), "Give the mail server (SMTP) first");
        // Nothing listens there.
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(send(&Mail { port: dead, ..m }, "", "s", "b").unwrap_err().starts_with("Mail server 127.0.0.1: "));
    }

    #[test]
    fn mail_goes_out_encrypted_and_with_a_log_in() {
        for (security, from_start) in [("tls", true), ("", false)] {
            let (port, cert, got) = secure_server(from_start);
            let m = Mail { host: "127.0.0.1".into(), port, security: security.into(), user: "labels".into(), from: "labels@shop.example".into(), to: "dan@shop.example".into(), ..Default::default() };
            send_trusting(&m, "s3cret", "Printer Main is off", "2 jobs wait.", Some(cert.as_bytes())).unwrap();
            let said = got.join().unwrap();
            // The log-in and the message go over the encrypted connection only.
            let (before, after) = if from_start { ("", said.as_str()) } else { said.split_once("-- encrypted --").unwrap() };
            assert!(!before.contains("AUTH") && !before.contains("MAIL FROM"), "{said}");
            assert!(after.contains("AUTH PLAIN AGxhYmVscwBzM2NyZXQ=") && after.contains("Subject: Printer Main is off"), "{said}");
        }
        // A certificate that the computer does not trust is refused, and the message says why.
        let (port, _, got) = secure_server(true);
        let m = Mail { host: "127.0.0.1".into(), port, security: "tls".into(), from: "labels@shop.example".into(), to: "dan@shop.example".into(), ..Default::default() };
        let e = send(&m, "", "s", "b").unwrap_err();
        assert!(e.starts_with("Mail server 127.0.0.1: ") && e.to_lowercase().contains("certificate"), "{e}");
        assert!(!got.join().unwrap().contains("MAIL FROM"));
        // A server without STARTTLS gets nothing when encryption is asked for.
        let (port, got) = server();
        assert!(send(&Mail { port, security: String::new(), ..m }, "", "s", "b").is_err());
        assert!(!got.join().unwrap().contains("MAIL FROM"));
    }

    #[test]
    fn the_same_thing_is_told_once_in_a_while() {
        let t = Told::default();
        assert!(t.first_time("waiting Main", Duration::from_secs(600)));
        assert!(!t.first_time("waiting Main", Duration::from_secs(600)));
        assert!(t.first_time("waiting Spare", Duration::from_secs(600)));
        assert!(t.first_time("waiting Main", Duration::ZERO));
    }
}
