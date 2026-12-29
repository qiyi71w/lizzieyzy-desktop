//! Synchronous core seam backed by a cancellable reqwest response task. Dropping the async
//! request/response closes the stream, including when the server withholds all body bytes.
use lizzie_core::diagnostics::journal::{Operation, ResultCode};
use std::io::{self, BufReader, Read};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::{Duration, Instant};

use lizzie_core::commentary::api_key::{HttpExchange, HttpFailure, HttpReply};
use lizzie_core::settings::{NetworkSettings, ProxyMode};

pub struct Http {
    client: reqwest::Client,
    cancel: Arc<AtomicBool>,
}
impl Http {
    pub fn new(settings: &NetworkSettings, cancel: Arc<AtomicBool>, chatgpt: bool) -> Result<Self, HttpFailure> {
        let mut builder = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(if chatgpt { 20 } else { 15 }))
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never());
        match settings.proxy_mode {
            ProxyMode::Direct => builder = builder.no_proxy(),
            ProxyMode::System => {}
            ProxyMode::Manual => {
                let host = settings.proxy_host.trim();
                if host.is_empty() || settings.proxy_port == 0 {
                    return Err(failed(false));
                }
                let host = if host.contains(':') && !host.starts_with('[') {
                    format!("[{host}]")
                } else {
                    host.to_owned()
                };
                let proxy =
                    reqwest::Proxy::all(format!("http://{host}:{}", settings.proxy_port)).map_err(|_| failed(false))?;
                builder = builder.no_proxy().proxy(proxy);
            }
        }
        Ok(Self {
            client: builder.build().map_err(|_| failed(false))?,
            cancel,
        })
    }
    pub fn form(&mut self, url: &str, values: &[(&str, &str)]) -> Result<HttpReply, HttpFailure> {
        let mut encoded = reqwest::Url::parse("http://localhost/").map_err(|_| failed(false))?;
        encoded.query_pairs_mut().extend_pairs(values.iter().copied());
        self.post(
            url,
            &[("Content-Type".into(), "application/x-www-form-urlencoded".into())],
            encoded.query().unwrap_or("").to_owned(),
            Duration::from_secs(30),
        )
    }
    fn send(&self, request: reqwest::RequestBuilder, timeout: Duration) -> Result<HttpReply, HttpFailure> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(failed(true));
        }
        let started = Instant::now();
        let transport_failure = || crate::logging::network(Operation::Commentary, ResultCode::Transport, started);
        let (headers_tx, headers_rx) = mpsc::sync_channel(1);
        // Bounded backpressure; chunks retain reqwest's Bytes allocation without copying.
        let (body_tx, body_rx) = tokio::sync::mpsc::channel(2);
        let cancel = self.cancel.clone();
        tauri::async_runtime::spawn(async move {
            let result = tokio::select! {
                _ = wait_cancel(&cancel) => return,
                _ = body_tx.closed() => return,
                result = request.timeout(timeout).send() => result,
            };
            let mut response = match result {
                Ok(response) => response,
                Err(_) => {
                    let _ = headers_tx.send(Err(failed(cancel.load(Ordering::Acquire))));
                    return;
                }
            };
            if headers_tx.send(Ok(response.status().as_u16())).is_err() {
                return;
            }
            loop {
                let chunk = tokio::select! {
                    _ = wait_cancel(&cancel) => return,
                    _ = body_tx.closed() => return,
                    result = response.chunk() => result,
                };
                let chunk = match chunk {
                    Ok(Some(bytes)) => Ok(bytes),
                    Ok(None) => return,
                    Err(_) => Err(()),
                };
                let failed = chunk.is_err();
                tokio::select! {
                    _ = wait_cancel(&cancel) => return,
                    result = body_tx.send(chunk) => if result.is_err() { return; },
                }
                if failed {
                    return;
                }
            }
        });
        let deadline = Instant::now() + timeout;
        let status = loop {
            if self.cancel.load(Ordering::Acquire) {
                return Err(failed(true));
            }
            if Instant::now() >= deadline {
                transport_failure();
                return Err(failed(false));
            }
            match headers_rx.recv_timeout(Duration::from_millis(25)) {
                Ok(Ok(status)) => break status,
                Ok(Err(failure)) => {
                    if !failure.cancelled {
                        transport_failure();
                    }
                    return Err(failure);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(failed(self.cancel.load(Ordering::Acquire))),
            }
        };
        let body = Body {
            started,
            result: ResultCode::http(Some(status), (200..300).contains(&status)),
            receiver: body_rx,
            cancel: self.cancel.clone(),
            bytes: bytes::Bytes::new(),
            offset: 0,
        };
        Ok(HttpReply {
            status,
            body: Box::new(BufReader::new(body)),
        })
    }
}
async fn wait_cancel(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
fn failed(cancelled: bool) -> HttpFailure {
    // reqwest errors may contain URLs or credentials; never retain their text.
    HttpFailure {
        message: if cancelled {
            "AI commentary request was cancelled."
        } else {
            "Could not connect to the AI service."
        }
        .into(),
        cancelled,
    }
}
impl HttpExchange for Http {
    fn get(&mut self, url: &str, headers: &[(String, String)], timeout: Duration) -> Result<HttpReply, HttpFailure> {
        let mut request = self.client.get(url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        self.send(request, timeout)
    }
    fn post(
        &mut self,
        url: &str,
        headers: &[(String, String)],
        body: String,
        timeout: Duration,
    ) -> Result<HttpReply, HttpFailure> {
        let mut request = self.client.post(url).body(body);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        self.send(request, timeout)
    }
}
struct Body {
    started: Instant,
    result: ResultCode,
    receiver: tokio::sync::mpsc::Receiver<Result<bytes::Bytes, ()>>,
    cancel: Arc<AtomicBool>,
    bytes: bytes::Bytes,
    offset: usize,
}
// A consumer can finish at the SSE end marker before EOF, or ignore a non-2xx body.
// Publish once, after the consumer has seen any read error. User cancellation is not a failure.
impl Drop for Body {
    fn drop(&mut self) {
        if !self.cancel.load(Ordering::Acquire) {
            crate::logging::network(Operation::Commentary, self.result, self.started);
        }
    }
}

/// A cancelled body ends with a terminal error. `Interrupted` would be retried forever by
/// `BufRead::read_line`/`read_to_end`, spinning the worker after the connection is gone.
fn cancelled_read() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "AI commentary request was cancelled.")
}
impl Read for Body {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        loop {
            if self.cancel.load(Ordering::Acquire) {
                return Err(cancelled_read());
            }
            if self.offset < self.bytes.len() {
                let n = output.len().min(self.bytes.len() - self.offset);
                output[..n].copy_from_slice(&self.bytes[self.offset..self.offset + n]);
                self.offset += n;
                return Ok(n);
            }
            match self.receiver.blocking_recv() {
                Some(Ok(bytes)) => {
                    self.bytes = bytes;
                    self.offset = 0;
                }
                Some(Err(())) => {
                    if self.result == ResultCode::Ok {
                        self.result = ResultCode::Transport;
                    }
                    return Err(io::Error::other("AI service response was interrupted."));
                }
                None if self.cancel.load(Ordering::Acquire) => return Err(cancelled_read()),
                None => return Ok(0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lizzie_core::commentary::{api_key::ApiKeyClient, ChatTransport, Message};
    use std::io::Write;
    use std::net::TcpListener;

    /// Stop while a streamed answer waits for its line end: the commentary worker must return
    /// the cancellation and the service must see its connection closed, without more bytes.
    #[test]
    fn stop_while_a_streamed_line_is_incomplete_ends_the_worker_and_closes_the_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (sent, partial_sent) = mpsc::channel();
        let (closed, connection_closed) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buffer).unwrap();
                assert!(n > 0, "request ended before its headers");
                request.extend_from_slice(&buffer[..n]);
            }
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n\
                      data: {\"choices\":[{\"delta\":{\"content\":\"D4",
                )
                .unwrap();
            stream.flush().unwrap();
            sent.send(()).unwrap();
            // Drain the rest of the request; a zero-length read is the client closing.
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => break closed.send(true).unwrap(),
                    Ok(_) => {}
                    Err(_) => break closed.send(false).unwrap(),
                }
            }
        });
        let cancel = Arc::new(AtomicBool::new(false));
        let network = NetworkSettings {
            proxy_mode: ProxyMode::Direct,
            ..NetworkSettings::default()
        };
        let http = Http::new(&network, cancel.clone(), false).unwrap();
        let mut transport = ApiKeyClient::new(&base, "sk-test", "test-model")
            .unwrap()
            .with_exchange(http);
        let (done, finished) = mpsc::channel();
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let messages = [Message::new("user", "Explain this move.")];
            let _ = done.send(transport.complete(&messages, &flag));
        });
        partial_sent.recv_timeout(Duration::from_secs(10)).unwrap();
        // Let the worker block on the missing line end before Stop.
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            finished.try_recv().is_err(),
            "the worker answered before its line was complete"
        );
        cancel.store(true, Ordering::Release);
        let outcome = finished
            .recv_timeout(Duration::from_secs(3))
            .expect("the commentary worker did not end after Stop");
        assert!(outcome.is_err_and(|failure| failure.cancelled));
        assert_eq!(connection_closed.recv_timeout(Duration::from_secs(3)), Ok(true));
    }
}
