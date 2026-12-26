//! A local HTTPS server for download tests. Each path answers as its [`Answer`] says, and every
//! request is recorded with the offset its `Range` asked for. The certificate is issued for
//! `127.0.0.1` by a test authority, [`authority`], that the client under test trusts.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

/// How a path answers.
#[derive(Clone)]
pub enum Answer {
    /// The file, from the offset a `Range: bytes=N-` asks for (206), else whole (200).
    File(Arc<Vec<u8>>),
    /// As [`Answer::File`], but only its first `n` bytes of the answer arrive, then nothing more.
    StallAfter(Arc<Vec<u8>>, usize),
    /// As [`Answer::File`], but sends only `n` bytes and immediately closes the connection (mid-stream disconnect).
    DropAfter(Arc<Vec<u8>>, usize),
    /// This status without a body.
    Status(u16),
    /// The request is read and never answered.
    Silent,
    /// A `302 Found` to this address.
    Redirect(String),
    /// A `200 OK` ignoring `Range` completely, with a custom `Content-Type` and body.
    Raw200 { content_type: String, body: Arc<Vec<u8>> },
    /// Ignore the range and close after the headers, before the first promised byte.
    Drop200(usize),
    /// A `206 Partial Content` with an explicit `Content-Range` header and body (for abnormal-range tests).
    Bad206 { content_range: Option<String>, body: Arc<Vec<u8>> },
}

/// A request: its path and the offset of its `Range` header.
pub type Request = (String, Option<u64>);

/// The server listens until it is dropped, at the end of the test that started it.
pub struct Server {
    port: u16,
    requests: Arc<Mutex<Vec<Request>>>,
    stop: Arc<AtomicBool>,
    listener: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// Serves `routes` (path, answer) until the server is dropped; any other path is 404.
    pub fn start(routes: Vec<(&str, Answer)>) -> Self {
        let routes: Arc<Vec<(String, Answer)>> = Arc::new(routes.into_iter().map(|(p, a)| (p.to_string(), a)).collect());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let config = Arc::new(server_config());
        let seen = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let listener = thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if stopped.load(Ordering::Acquire) {
                    break;
                }
                let (config, routes, seen) = (config.clone(), routes.clone(), seen.clone());
                thread::spawn(move || serve(stream, config, &routes, &seen));
            }
        });
        Server { port, requests, stop, listener: Some(listener) }
    }

    /// The address of `path` on this server.
    pub fn url(&self, path: &str) -> String {
        format!("https://127.0.0.1:{}{path}", self.port)
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Server {
    /// Closes the listening port: the listener, woken by one last connection, sees the stop.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if TcpStream::connect(("127.0.0.1", self.port)).is_ok() {
            if let Some(listener) = self.listener.take() {
                let _ = listener.join();
            }
        }
    }
}

/// The test authority that issued the server's certificate.
pub fn authority() -> reqwest::Certificate {
    reqwest::Certificate::from_der(include_bytes!("test_https/ca.der")).unwrap()
}

/// An address on this computer where nothing listens.
pub fn closed_port_url(path: &str) -> String {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    format!("https://127.0.0.1:{port}{path}")
}

/// How long a connection to a port on this computer where nothing listens (such as
/// [`closed_port_url`]) can take to be refused: Windows tries a refused connection twice more
/// before it reports it, about 2 s; elsewhere the refusal comes at once. A client that gives an
/// address up sooner sees no answer rather than a refusal.
pub const REFUSAL: Duration = Duration::from_secs(if cfg!(windows) { 3 } else { 0 });

/// How long a client under test waits for an answer or for data before it gives an address up:
/// longer than a busy computer keeps an address that does answer waiting, and than [`REFUSAL`].
pub const PATIENCE: Duration = Duration::from_millis(3400);

fn server_config() -> rustls::ServerConfig {
    let certificate = CertificateDer::from(include_bytes!("test_https/server.der").to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(include_bytes!("test_https/server.key.der").to_vec()));
    rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap()
}

fn serve(stream: TcpStream, config: Arc<rustls::ServerConfig>, routes: &[(String, Answer)], seen: &Mutex<Vec<Request>>) {
    let connection = rustls::ServerConnection::new(config).unwrap();
    let mut tls = rustls::StreamOwned::new(connection, stream);
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        match tls.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
    let range = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.eq_ignore_ascii_case("range") {
            return None;
        }
        let spec = value.trim().strip_prefix("bytes=")?;
        let (start, end) = spec.split_once('-')?;
        let start = start.parse::<u64>().ok()?;
        let end = if end.is_empty() { None } else { Some(end.parse::<u64>().ok()?) };
        Some((start, end))
    });
    let offset = range.map(|(start, _)| start);
    seen.lock().unwrap().push((path.clone(), offset));
    let answer = routes.iter().find(|(p, _)| *p == path).map(|(_, a)| a.clone());
    let (data, limit, drop_conn) = match answer {
        Some(Answer::File(data)) => (data, usize::MAX, false),
        Some(Answer::StallAfter(data, n)) => (data, n, false),
        Some(Answer::DropAfter(data, n)) => (data, n, true),
        Some(Answer::Status(status)) => {
            let _ = write!(tls, "HTTP/1.1 {status} Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = tls.flush();
            return;
        }
        Some(Answer::Silent) => return hold(tls),
        Some(Answer::Redirect(location)) => {
            let _ = write!(tls, "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = tls.flush();
            return;
        }
        Some(Answer::Drop200(length)) => {
            let _ = write!(tls, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
            let _ = tls.flush();
            return;
        }
        Some(Answer::Raw200 { content_type, body }) => {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            if tls.write_all(header.as_bytes()).is_ok() {
                for chunk in body.chunks(16 * 1024) {
                    if tls.write_all(chunk).is_err() {
                        break;
                    }
                }
                let _ = tls.flush();
            }
            return;
        }
        Some(Answer::Bad206 { content_range, body }) => {
            let mut header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n",
                body.len()
            );
            if let Some(cr) = content_range {
                header.push_str(&format!("Content-Range: {cr}\r\n"));
            }
            header.push_str("Connection: close\r\n\r\n");
            if tls.write_all(header.as_bytes()).is_ok() {
                let _ = tls.write_all(&body);
                let _ = tls.flush();
            }
            return;
        }
        None => {
            let _ = tls.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
    };
    let total = data.len();
    let start = offset.map_or(0, |o| o as usize).min(total);
    let end = match range {
        Some((_, Some(e))) => (e as usize).min(total.saturating_sub(1)),
        _ => total.saturating_sub(1),
    };
    let body = if start <= end && start < total { &data[start..=end] } else { &[] };
    let header = match range {
        Some(_) => format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nConnection: close\r\n\r\n",
            body.len()
        ),
        None => format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
        ),
    };
    if tls.write_all(header.as_bytes()).is_err() {
        return;
    }
    let sent = body.len().min(limit);
    if tls.write_all(&body[..sent]).is_err() || tls.flush().is_err() {
        return;
    }
    if sent < body.len() && !drop_conn {
        hold(tls);
    }
}

/// Keeps the connection open without sending anything until the client gives it up.
fn hold(mut tls: rustls::StreamOwned<rustls::ServerConnection, TcpStream>) {
    let _ = tls.flush();
    let _ = tls.sock.set_read_timeout(Some(Duration::from_millis(50)));
    let mut buffer = [0; 256];
    for _ in 0..200 {
        match tls.sock.read(&mut buffer) {
            Ok(0) => return,
            Ok(_) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
    }
}
