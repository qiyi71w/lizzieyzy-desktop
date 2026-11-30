//! What the 野狐棋谱 and 腾讯棋谱 tabs share on the platform side: Java's HTTP request over the
//! configured proxy.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use lizzie_core::kifu_web::{form_encode, Http};
use lizzie_core::settings::NetworkSettings;

/// `HTTP_CONNECT_TIMEOUT_MS`. Java's 25 s read timeout bounds each read; a blocking client has
/// only a whole-request limit, the sum of both.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
/// `HTTP_MAX_RETRIES`, with a 350 ms × attempt pause after a failed attempt.
const ATTEMPTS: u32 = 3;

/// Java's `httpRequest` / `httpGet` over the configured proxy: the body of any status as UTF-8
/// (lossy), up to three attempts on transport failures. `cancelled` stops further attempts once
/// the search is replaced.
pub struct Transport {
    client: reqwest::blocking::Client,
    cancelled: Arc<AtomicBool>,
}

impl Transport {
    pub fn new(network: &NetworkSettings, cancelled: Arc<AtomicBool>) -> Result<Transport, String> {
        let builder = reqwest::blocking::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT);
        let client = crate::resources::with_proxy(builder, network)?
            .build()
            .map_err(|e| e.without_url().to_string())?;
        Ok(Transport { client, cancelled })
    }

    fn send(&self, request: impl Fn() -> reqwest::blocking::RequestBuilder) -> Result<String, String> {
        let mut last = String::new();
        for attempt in 1..=ATTEMPTS {
            if self.cancelled.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            let outcome = request()
                .header(reqwest::header::ACCEPT, "application/json,text/plain,*/*")
                .header(reqwest::header::CONNECTION, "close")
                .send()
                .and_then(|reply| Ok((reply.status(), reply.bytes()?)));
            match outcome {
                Ok((status, body)) if body.is_empty() && !(status.is_success() || status.is_redirection()) => {
                    last = format!("HTTP {} with empty body", status.as_u16());
                }
                Ok((_, body)) => return Ok(String::from_utf8_lossy(&body).into_owned()),
                Err(e) => last = e.without_url().to_string(),
            }
            if attempt < ATTEMPTS {
                std::thread::sleep(Duration::from_millis(350 * u64::from(attempt)));
            }
        }
        Err(last)
    }
}

impl Http for Transport {
    fn get(&mut self, url: &str, user_agent: &str) -> Result<String, String> {
        self.send(|| self.client.get(url).header(reqwest::header::USER_AGENT, user_agent))
    }

    fn post_form(&mut self, url: &str, form: &[(&str, &str)], user_agent: &str) -> Result<String, String> {
        let body = form
            .iter()
            .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        self.send(|| {
            self.client
                .post(url)
                .header(reqwest::header::USER_AGENT, user_agent)
                .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(body.clone())
        })
    }
}
