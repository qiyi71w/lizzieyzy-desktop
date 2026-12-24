use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use lizzie_core::commentary::{chatgpt::failure, CommentaryFailure};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use super::sessions::{self, SignInContext, AUTH, RESOURCE};
use crate::commentary::{http::Http, Adapter};

pub struct SignIn {
    listener: TcpListener,
    context: SignInContext,
    state: String,
    nonce: String,
    verifier: String,
    callback: String,
    pub authorization: String,
    cancel: Arc<AtomicBool>,
    deadline: Instant,
}
impl SignIn {
    pub fn new(context: SignInContext, cancel: Arc<AtomicBool>) -> Result<Self, CommentaryFailure> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| failure("network"))?;
        listener.set_nonblocking(true).map_err(|_| failure("network"))?;
        let callback = format!(
            "http://127.0.0.1:{}/auth/callback",
            listener.local_addr().map_err(|_| failure("network"))?.port()
        );
        let state = sessions::random()?;
        let nonce = sessions::random()?;
        let verifier = sessions::random()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url =
            reqwest::Url::parse(&format!("{AUTH}/api/accounts/authorize")).map_err(|_| failure("protocol"))?;
        {
            let mut params = url.query_pairs_mut();
            params
                .append_pair("client_id", &context.client)
                .append_pair("ext_agent_host_id", &context.host);
            if context.client == "dynamic_agent_client" {
                params.append_pair("agent_name_hint", "LizzieYzy Next");
            }
            params
                .append_pair("response_type", "code")
                .append_pair("redirect_uri", &callback)
                .append_pair(
                    "scope",
                    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
                )
                .append_pair("resource", RESOURCE)
                .append_pair("state", &state)
                .append_pair("nonce", &nonce)
                .append_pair("code_challenge_method", "S256")
                .append_pair("code_challenge", &challenge);
            if context.reconsent {
                params.append_pair("prompt", "consent");
            }
        }
        Ok(Self {
            listener,
            context,
            state,
            nonce,
            verifier,
            callback,
            authorization: url.into(),
            cancel,
            deadline: Instant::now() + Duration::from_secs(300),
        })
    }
    pub fn open_browser(&self, app: &AppHandle) -> Result<(), CommentaryFailure> {
        app.opener()
            .open_url(&self.authorization, None::<&str>)
            .map_err(|_| failure("browser"))
    }
    pub fn run(&self, app: &AppHandle, http: &mut Http) -> Result<(), CommentaryFailure> {
        self.serve(|values| self.complete(app, http, values))
    }
    /// Waits for the browser's callback on the loopback listener and answers it; `complete` then
    /// finishes the sign-in with the callback's values while later callbacks are answered 409
    /// (valid) or 400 (invalid). Cancelled, before or while `complete` runs, it answers the
    /// callbacks still waiting 400 before it returns.
    fn serve(
        &self,
        complete: impl FnOnce(BTreeMap<String, String>) -> Result<(), CommentaryFailure>,
    ) -> Result<(), CommentaryFailure> {
        loop {
            if let Err(cancelled) = sessions::cancelled(&self.cancel) {
                self.refuse_waiting();
                return Err(cancelled);
            }
            if Instant::now() >= self.deadline {
                self.cancel.store(true, Ordering::Release);
                return Err(failure("timeout"));
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let values = match self.validate(&mut stream) {
                        Ok(values) => values,
                        Err(()) => {
                            reply(stream, 400);
                            continue;
                        }
                    };
                    if self.cancel.load(Ordering::Acquire) || Instant::now() >= self.deadline {
                        reply(stream, 409);
                        return Err(CommentaryFailure::cancelled());
                    }
                    reply(stream, 200);
                    // Invalid callbacks remain 400 even after a valid one was consumed.
                    let finished = AtomicBool::new(false);
                    let result = std::thread::scope(|scope| {
                        scope.spawn(|| {
                            while !finished.load(Ordering::Acquire) && !self.cancel.load(Ordering::Acquire) {
                                if let Ok((mut stream, _)) = self.listener.accept() {
                                    let status = if self.validate(&mut stream).is_ok() { 409 } else { 400 };
                                    reply(stream, status);
                                }
                                std::thread::sleep(Duration::from_millis(20));
                            }
                        });
                        let result = complete(values);
                        finished.store(true, Ordering::Release);
                        result
                    });
                    // The loop above stops at a cancel; callbacks arriving after it are waiting.
                    if self.cancel.load(Ordering::Acquire) {
                        self.refuse_waiting();
                    }
                    return result;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(25)),
                Err(_) => return Err(failure("network")),
            }
        }
    }
    /// Answers the callbacks waiting to be accepted as expired, so a browser that called back
    /// as the sign-in was cancelled is told so instead of waiting for the listener to close.
    fn refuse_waiting(&self) {
        while let Ok((stream, _)) = self.listener.accept() {
            // As in `validate`: accepted in the listener's non-blocking mode on macOS and
            // Windows, where the drain after the reply could not wait for the browser.
            if stream.set_nonblocking(false).is_ok()
                && stream.set_write_timeout(Some(Duration::from_millis(250))).is_ok()
            {
                reply(stream, 400);
            }
        }
    }
    fn validate(&self, stream: &mut TcpStream) -> Result<BTreeMap<String, String>, ()> {
        // Both accepts hand over a socket in the listener's non-blocking mode on macOS and
        // Windows, where a request line not yet arrived would read as an error; the timeouts
        // below bound a blocking read.
        stream.set_nonblocking(false).map_err(|_| ())?;
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .map_err(|_| ())?;
        stream
            .set_write_timeout(Some(Duration::from_millis(250)))
            .map_err(|_| ())?;
        let mut line = Vec::new();
        let mut byte = [0];
        while line.len() <= 16_410 {
            if self.cancel.load(Ordering::Acquire) || Instant::now() >= self.deadline {
                return Err(());
            }
            if stream.read(&mut byte).map_err(|_| ())? != 1 {
                return Err(());
            }
            if byte[0] == b'\n' {
                break;
            }
            line.push(byte[0]);
        }
        let line = std::str::from_utf8(&line).map_err(|_| ())?;
        let mut parts = line.trim_end_matches('\r').split(' ');
        if parts.next() != Some("GET") {
            return Err(());
        }
        let uri = parts.next().ok_or(())?;
        if uri.len() > 16_384 || !matches!(parts.next(), Some("HTTP/1.0" | "HTTP/1.1")) || parts.next().is_some() {
            return Err(());
        }
        if uri.split('?').next() != Some("/auth/callback") || uri.contains('#') {
            return Err(());
        }
        let bytes = uri.as_bytes();
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'%'
                && (index + 2 >= bytes.len()
                    || !bytes[index + 1].is_ascii_hexdigit()
                    || !bytes[index + 2].is_ascii_hexdigit())
            {
                return Err(());
            }
        }
        let url = reqwest::Url::parse(&format!("http://127.0.0.1{uri}")).map_err(|_| ())?;
        let mut values = BTreeMap::new();
        for (key, value) in url.query_pairs() {
            if values.insert(key.into_owned(), value.into_owned()).is_some() {
                return Err(());
            }
        }
        let state = values.get("state").map(String::as_bytes).unwrap_or_default();
        if !bool::from(self.state.as_bytes().ct_eq(state)) {
            return Err(());
        }
        Ok(values)
    }
    fn complete(
        &self,
        app: &AppHandle,
        http: &mut Http,
        values: BTreeMap<String, String>,
    ) -> Result<(), CommentaryFailure> {
        if let Some(error) = values.get("error") {
            return Err(failure(if error == "access_denied" { "denied" } else { "network" }));
        }
        let client =
            values
                .get("client_id")
                .map(String::as_str)
                .unwrap_or(if self.context.client == "dynamic_agent_client" {
                    ""
                } else {
                    &self.context.client
                });
        if client.trim().is_empty()
            || client == "dynamic_agent_client"
            || (self.context.client != "dynamic_agent_client" && client != self.context.client)
        {
            return Err(failure("identity"));
        }
        let code = values
            .get("code")
            .filter(|code| !code.trim().is_empty())
            .ok_or_else(|| failure("protocol"))?;
        sessions::cancelled(&self.cancel)?;
        let adapter = app.state::<Adapter>();
        if self.context.profile.is_none() {
            adapter.sessions.lock().unwrap().retain_registration(client)?;
        }
        let reply = http
            .form(
                &format!("{AUTH}/api/accounts/oauth/token"),
                &[
                    ("grant_type", "authorization_code"),
                    ("client_id", client),
                    ("code", code),
                    ("code_verifier", &self.verifier),
                    ("redirect_uri", &self.callback),
                    ("resource", RESOURCE),
                ],
            )
            .map_err(|error| {
                if error.cancelled {
                    CommentaryFailure::cancelled()
                } else {
                    failure("network")
                }
            })?;
        let tokens = sessions::json_reply(reply).map_err(|e| e.failure())?;
        let identity = sessions::verify_identity(
            http,
            tokens["id_token"].as_str().ok_or_else(|| failure("identity"))?,
            client,
            Some(&self.nonce),
            self.context.subject.as_deref(),
        )?;
        // Cancel and persistence serialize on the same mutex. Once persistence starts, its result
        // wins, matching Java's synchronized accept/close boundary.
        let pending = adapter.sign_in.lock().unwrap();
        sessions::cancelled(&self.cancel)?;
        if Instant::now() >= self.deadline {
            return Err(failure("timeout"));
        }
        if !pending.as_ref().is_some_and(|flag| Arc::ptr_eq(flag, &self.cancel)) {
            return Err(CommentaryFailure::cancelled());
        }
        let mut sessions = adapter.sessions.lock().unwrap();
        sessions.accept(&self.context, client, identity, &tokens)
    }
}
/// The drain after a reply ends at the browser's close, after this long in all, or after this
/// many bytes, whichever comes first.
const DRAIN_TIME: Duration = Duration::from_millis(250);
const DRAIN_BYTES: usize = 64 * 1024;

/// Answers the callback and closes the write side, then drains what is left of the browser's
/// request on a thread of its own: a socket closed with unread bytes is reset, and the reset can
/// discard the reply before the browser reads it, while a browser that keeps its side open must
/// not hold up the sign-in or the next callback.
fn reply(mut stream: TcpStream, status: u16) {
    let body = if status == 200 {
        "Return to LizzieYzy Next to finish connecting ChatGPT."
    } else {
        "This sign-in callback is invalid or has expired."
    };
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Conflict",
    };
    let _ = write!(stream, "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    let _ = stream.shutdown(Shutdown::Write);
    std::thread::spawn(move || drain(&mut stream));
}

/// Reads and discards the rest of the browser's request, within `DRAIN_TIME` and `DRAIN_BYTES`.
fn drain(stream: &mut TcpStream) {
    let deadline = Instant::now() + DRAIN_TIME;
    let mut buffer = [0; 4096];
    let mut drained = 0;
    while drained < DRAIN_BYTES {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            break;
        }
        let room = buffer.len().min(DRAIN_BYTES - drained);
        match stream.read(&mut buffer[..room]) {
            Ok(0) | Err(_) => break,
            Ok(read) => drained += read,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread::sleep;

    /// Sends `parts` to the callback port, pausing `pause` before each, and returns the reply's
    /// status code (0 without one). The parts end with the request line, which is all the
    /// callback needs before it answers.
    fn request(port: u16, pause: Duration, parts: &[&str]) -> u16 {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        for part in parts {
            sleep(pause);
            let _ = stream.write_all(part.as_bytes());
        }
        // The status line is enough here; `exchange` checks a whole reply and its close.
        let mut status = String::new();
        let _ = std::io::BufRead::read_line(&mut std::io::BufReader::new(stream), &mut status);
        status.split(' ').nth(1).and_then(|code| code.parse().ok()).unwrap_or(0)
    }

    /// Sets the sign-in's cancel flag when dropped, so a failed assertion ends `serve` instead of
    /// leaving it waiting for its five-minute deadline.
    struct Cancel<'a>(&'a AtomicBool);
    impl Drop for Cancel<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    fn fixture(cancel: Arc<AtomicBool>) -> SignIn {
        let context = SignInContext {
            profile: None,
            client: "dynamic_agent_client".into(),
            host: "loopback-test".into(),
            subject: None,
            revision: 0,
            reconsent: false,
        };
        SignIn::new(context, cancel).unwrap()
    }

    /// Sends a complete browser request for `target` (request line, headers, blank line) and
    /// returns the connection, still open in both directions.
    fn send(port: u16, target: &str) -> Result<TcpStream, String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("connect: {e}"))?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\
             User-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\r\n\
             Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8\r\n\
             Accept-Encoding: gzip, deflate, br\r\nAccept-Language: en-US,en;q=0.9\r\n\
             Sec-Fetch-Dest: document\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Site: cross-site\r\n\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("write: {e}"))?;
        Ok(stream)
    }

    /// Reads the reply on `stream` to the end of the stream and returns its status and body. A
    /// read error such as a reset, or a body that disagrees with its `Content-Length`, is returned
    /// as the error.
    fn receive(stream: &mut TcpStream) -> Result<(u16, String), String> {
        let mut reply = Vec::new();
        stream
            .read_to_end(&mut reply)
            .map_err(|e| format!("read after {} bytes: {e}", reply.len()))?;
        let reply = String::from_utf8(reply).map_err(|e| e.to_string())?;
        let (head, body) = reply
            .split_once("\r\n\r\n")
            .ok_or_else(|| format!("no header end: {reply:?}"))?;
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .ok_or_else(|| format!("no status: {head:?}"))?;
        let length: usize = head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .and_then(|value| value.parse().ok())
            .ok_or_else(|| format!("no Content-Length: {head:?}"))?;
        if body.len() != length {
            return Err(format!("body of {} bytes, Content-Length {length}", body.len()));
        }
        Ok((status, body.to_owned()))
    }

    /// A browser's whole exchange: `send`, `receive`, close.
    fn exchange(port: u16, target: &str) -> Result<(u16, String), String> {
        receive(&mut send(port, target)?)
    }

    const EXPIRED: &str = "This sign-in callback is invalid or has expired.";
    const FINISH: &str = "Return to LizzieYzy Next to finish connecting ChatGPT.";
    /// Well inside the drain's time cap: a sign-in step that waits for a drain takes longer.
    const PROMPT: Duration = Duration::from_millis(200);

    #[test]
    fn a_browser_that_keeps_its_connection_open_after_the_200_does_not_hold_up_the_sign_in() {
        let cancel = Arc::new(AtomicBool::new(false));
        let signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        let (completed, completion) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let server = scope.spawn(|| {
                let (completed, released) = (completed, released);
                signin.serve(|values| {
                    completed.send(values).unwrap();
                    let _ = released.recv_timeout(Duration::from_secs(10));
                    Ok(())
                })
            });
            let _stop = Cancel(&cancel);
            // The browser reads the whole page but keeps its side of the connection open.
            let mut held = send(port, &valid).unwrap();
            let accepted = receive(&mut held);
            let values = completion.recv_timeout(PROMPT);
            let conflict = exchange(port, &valid);
            assert_eq!(
                [accepted, conflict],
                [Ok((200, FINISH.into())), Ok((409, EXPIRED.into()))]
            );
            let values = values.expect("the sign-in waited for the browser to close its connection");
            assert_eq!(values.get("code").map(String::as_str), Some("fixture-code"));
            release.send(()).unwrap();
            assert!(server.join().unwrap().is_ok());
            assert!(completion.try_recv().is_err(), "the sign-in completes once");
            drop(held);
        });
    }

    #[test]
    fn a_callback_just_before_the_deadline_completes_while_the_browser_keeps_its_connection_open() {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        let (completed, completion) = mpsc::channel();
        // The callback is waiting to be accepted when the sign-in starts, close to its deadline: the
        // time left covers the sign-in alone, not a busy computer starting a thread or connecting.
        let mut held = send(port, &valid).unwrap();
        std::thread::scope(|scope| {
            let server = scope.spawn(|| {
                let completed = completed;
                signin.deadline = Instant::now() + PROMPT;
                let result = signin.serve(|_| {
                    completed.send(Instant::now()).unwrap();
                    Ok(())
                });
                (result, signin.deadline)
            });
            let _stop = Cancel(&cancel);
            assert_eq!(receive(&mut held), Ok((200, FINISH.into())));
            let (result, deadline) = server.join().unwrap();
            assert!(result.is_ok());
            // `complete` gives up once the deadline has passed, so it must start before then.
            let started = completion.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(
                started < deadline,
                "the sign-in started {:?} after its deadline",
                started - deadline
            );
            assert!(completion.try_recv().is_err(), "the sign-in completes once");
            drop(held);
        });
    }

    #[test]
    fn cancelling_while_a_callback_arrives_ends_the_sign_in_while_the_browser_keeps_its_connection_open() {
        let cancel = Arc::new(AtomicBool::new(false));
        let signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        let (completed, completion) = mpsc::channel();
        let (ended, end) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let completed = completed;
                ended
                    .send(signin.serve(|values| {
                        completed.send(values).unwrap();
                        Ok(())
                    }))
                    .unwrap();
            });
            let _stop = Cancel(&cancel);
            // The sign-in is cancelled while the callback's request line is arriving.
            let mut held = TcpStream::connect(("127.0.0.1", port)).unwrap();
            held.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let (head, tail) = valid.split_at(valid.len() / 2);
            held.write_all(format!("GET {head}").as_bytes()).unwrap();
            sleep(Duration::from_millis(100));
            cancel.store(true, Ordering::Release);
            held.write_all(format!("{tail} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes())
                .unwrap();
            assert_eq!(receive(&mut held), Ok((400, EXPIRED.into())));
            let result = end
                .recv_timeout(PROMPT)
                .expect("the sign-in waited for the browser to close its connection");
            assert_eq!(result.map_err(|failure| failure.cancelled), Err(true));
            assert!(completion.try_recv().is_err(), "a cancelled sign-in does not complete");
            drop(held);
        });
    }

    #[test]
    fn the_drain_after_a_reply_reads_no_more_than_its_byte_cap() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let total = DRAIN_BYTES + 16 * 1024;
        let (written, all_written) = mpsc::channel();
        let (finish, finished) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let mut browser = TcpStream::connect(("127.0.0.1", port)).unwrap();
                // A short first piece puts the drain's reads off any 4 KiB boundary.
                browser.write_all(b"abc").unwrap();
                sleep(Duration::from_millis(30));
                browser.write_all(&vec![b'x'; total - 3]).unwrap();
                written.send(()).unwrap();
                let _ = finished.recv_timeout(Duration::from_secs(5));
            });
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_nonblocking(false).unwrap();
            sleep(Duration::from_millis(10));
            drain(&mut stream);
            all_written.recv_timeout(Duration::from_secs(5)).unwrap();
            // What the drain left unread is still waiting on the socket.
            stream.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
            let mut left = 0;
            let mut buffer = [0; 4096];
            while let Ok(read @ 1..) = stream.read(&mut buffer) {
                left += read;
            }
            finish.send(()).unwrap();
            let drained = total - left;
            assert!(drained <= DRAIN_BYTES, "drained {drained} bytes, cap {DRAIN_BYTES}");
        });
    }

    #[test]
    fn a_complete_browser_request_receives_its_whole_reply_before_a_clean_close() {
        let cancel = Arc::new(AtomicBool::new(false));
        let signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        let (completed, completion) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let server = scope.spawn(|| {
                let (completed, released) = (completed, released);
                signin.serve(|values| {
                    completed.send(values).unwrap();
                    let _ = released.recv_timeout(Duration::from_secs(10));
                    Ok(())
                })
            });
            let _stop = Cancel(&cancel);
            let invalid = exchange(port, "/auth/elsewhere");
            let accepted = exchange(port, &valid);
            let values = completion.recv_timeout(Duration::from_secs(5)).unwrap();
            // While the sign-in completes, the same callback again is a conflict.
            let conflict = exchange(port, &valid);
            let expired = "This sign-in callback is invalid or has expired.";
            let finish = "Return to LizzieYzy Next to finish connecting ChatGPT.";
            assert_eq!(
                [invalid, accepted, conflict],
                [
                    Ok((400, expired.into())),
                    Ok((200, finish.into())),
                    Ok((409, expired.into()))
                ]
            );
            assert_eq!(values.get("code").map(String::as_str), Some("fixture-code"));
            release.send(()).unwrap();
            assert!(server.join().unwrap().is_ok());
            assert!(completion.try_recv().is_err(), "the sign-in completes once");
        });
    }

    #[test]
    fn a_callback_whose_request_arrives_late_and_in_pieces_completes_the_sign_in() {
        let cancel = Arc::new(AtomicBool::new(false));
        let signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        let (completed, completion) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let server = scope.spawn(|| {
                let (completed, released) = (completed, released);
                signin.serve(|values| {
                    completed.send(values).unwrap();
                    let _ = released.recv_timeout(Duration::from_secs(10));
                    Ok(())
                })
            });
            let _stop = Cancel(&cancel);
            assert_eq!(request(port, Duration::ZERO, &["GET /auth/elsewhere HTTP/1.1\r\n"]), 400);
            // The browser connects, then sends the request line late and in two pieces: after
            // the accept (polled every 25 ms), well within the 250 ms each read may wait.
            let late = Duration::from_millis(60);
            let (head, tail) = valid.split_at(valid.len() / 2);
            let first = format!("GET {head}");
            let second = format!("{tail} HTTP/1.1\r\n");
            assert_eq!(request(port, late, &[&first, &second]), 200);
            let values = completion.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(values.get("code").map(String::as_str), Some("fixture-code"));
            // While the sign-in completes, the same callback again is a conflict and an invalid
            // one still bad, however late their request lines arrive.
            assert_eq!(request(port, late, &[&first, &second]), 409);
            assert_eq!(request(port, late, &["GET /auth/else", "where HTTP/1.1\r\n"]), 400);
            release.send(()).unwrap();
            assert!(server.join().unwrap().is_ok());
        });
    }

    #[test]
    fn a_callback_waiting_when_the_sign_in_is_cancelled_is_told_it_has_expired() {
        let cancel = Arc::new(AtomicBool::new(false));
        let signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        // The browser's callback is waiting to be accepted when the sign-in is cancelled: the
        // pause lets the system finish queuing the connection the browser has just made.
        let mut waiting = send(port, &valid).unwrap();
        sleep(Duration::from_millis(100));
        cancel.store(true, Ordering::Release);
        let result = signin.serve(|_| panic!("a cancelled sign-in does not complete"));
        assert_eq!(result.map_err(|failure| failure.cancelled), Err(true));
        assert_eq!(receive(&mut waiting), Ok((400, EXPIRED.into())));
    }

    #[test]
    fn a_callback_waiting_when_the_sign_in_is_cancelled_during_the_token_exchange_is_told_it_has_expired() {
        let cancel = Arc::new(AtomicBool::new(false));
        let signin = fixture(cancel.clone());
        let port = signin.listener.local_addr().unwrap().port();
        let valid = format!("/auth/callback?code=fixture-code&state={}", signin.state);
        let (exchanging, exchange_started) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let server = scope.spawn(|| {
                let (exchanging, released) = (exchanging, released);
                signin.serve(|_| {
                    exchanging.send(()).unwrap();
                    let _ = released.recv_timeout(Duration::from_secs(10));
                    // The exchange sees the cancel, as `complete` does.
                    Err(CommentaryFailure::cancelled())
                })
            });
            let _stop = Cancel(&cancel);
            assert_eq!(exchange(port, &valid), Ok((200, FINISH.into())));
            exchange_started.recv_timeout(Duration::from_secs(5)).unwrap();
            // Cancelled while the tokens are being exchanged: the listener's loop for later
            // callbacks stops within its 20 ms poll; a callback after that waits to be accepted.
            cancel.store(true, Ordering::Release);
            sleep(Duration::from_millis(300));
            let mut waiting = send(port, &valid).unwrap();
            sleep(Duration::from_millis(100));
            release.send(()).unwrap();
            let result = server.join().unwrap();
            assert_eq!(result.map_err(|failure| failure.cancelled), Err(true));
            assert_eq!(receive(&mut waiting), Ok((400, EXPIRED.into())));
        });
    }
}
