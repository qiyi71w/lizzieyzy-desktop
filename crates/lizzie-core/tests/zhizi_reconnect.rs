//! A 智子 session lost after it was established, through the public `Workbench` against a
//! loopback service: it is reconnected at most three times in a row after 1, 2 and 4 seconds,
//! analysis output (a borrowed search's result included) starts the count again, a session lost
//! once more is reported as an engine that failed to start, and 断开智子引擎 ends a reconnection
//! whether it waits or connects. A service that cannot be reached at all is still rebuilt once
//! with three attempts.
//!
//! The launcher records the wait each launch asks for. Unless a test honours it, the transport
//! connects at once, so the intervals are read exactly and cost no time.

use std::io::{ErrorKind, Read};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lizzie_core::api::{EngineFailureView, FlashOutcome, FlashTarget, OpenSource, ZhiziConnection};
use lizzie_core::cloud::{CloudSettings, Provider};
use lizzie_core::engine::cloud::{CloudConnector, CloudStartFailure, SocketCredentials};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::formats::sgf;
use lizzie_core::record::RecordFormat;
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, Workbench};
use serde_json::Value;
use tokio_tungstenite::tungstenite::{accept, Message};

const KATA: &str = "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nset_position\nkata-analyze\nkata-set-rules\nkata-get-rules\ngenmove\nstop";
const RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#;
const INFO: &str = "info move Q16 visits 50 winrate 0.6 scoreLead 1.5 prior 0.2 order 0 pv Q16 D4 rootInfo visits 50\n";
/// The answer to a borrowed engine's finite search, enough visits for any budget.
const RESULT: &str = "info move K10 visits 1000000 winrate 0.6 scoreLead 1.5 prior 0.2 order 0 pv K10 rootInfo visits 1000000 winrate 0.6 scoreLead 1.5\n";
const WAIT: Duration = Duration::from_secs(10);
const SECOND: Duration = Duration::from_secs(1);

fn gtp_answer(n: &str, cmd: &str) -> Option<String> {
    let reply = match cmd.split(' ').next().unwrap() {
        "name" => "KataGo",
        "version" => "1.16.4",
        "list_commands" => KATA,
        "kata-get-rules" => RULES,
        "genmove" => return None,
        _ => "",
    };
    Some(if cmd.starts_with("kata-analyze") { format!("\n={n} \n") } else { format!("\n={n} {reply}\n\n") })
}

/// What the service does with a new connection.
const SERVE: u64 = 0; // a session that answers GTP
const DOWN: u64 = 1; // closed at once
const SILENT: u64 = 2; // accepted, never answered

struct Service {
    address: String,
    connections: Arc<AtomicUsize>,
    open: Arc<AtomicUsize>,
    mode: Arc<AtomicU64>,
    /// A session ends as soon as the engine it reported ready is spoken to.
    flap: Arc<AtomicBool>,
    /// `kata-analyze` is answered with an analysis line.
    analysis: Arc<AtomicBool>,
    /// A borrowed engine's finite search (`maxmoves 1`) is answered with its result.
    borrowed: Arc<AtomicBool>,
    /// Bumped to end every session open now.
    generation: Arc<AtomicU64>,
}

fn service() -> Service {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let s = Service {
        address: format!("http://{}", listener.local_addr().unwrap()),
        connections: Arc::default(),
        open: Arc::default(),
        mode: Arc::default(),
        flap: Arc::default(),
        analysis: Arc::default(),
        borrowed: Arc::default(),
        generation: Arc::default(),
    };
    let (count, open, mode, flap, analysis, borrowed, generation) = (
        s.connections.clone(),
        s.open.clone(),
        s.mode.clone(),
        s.flap.clone(),
        s.analysis.clone(),
        s.borrowed.clone(),
        s.generation.clone(),
    );
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            count.fetch_add(1, Ordering::SeqCst);
            let mode = mode.load(Ordering::SeqCst);
            if mode == DOWN {
                continue;
            }
            open.fetch_add(1, Ordering::SeqCst);
            let (open, flap, analysis, borrowed, generation) =
                (open.clone(), flap.clone(), analysis.clone(), borrowed.clone(), generation.clone());
            thread::spawn(move || {
                if mode == SILENT {
                    let mut buf = [0u8; 1024];
                    while matches!(stream.read(&mut buf), Ok(n) if n > 0) {}
                } else {
                    serve_engine(stream, flap.load(Ordering::SeqCst), &analysis, &borrowed, &generation);
                }
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    s
}

fn serve_engine(stream: std::net::TcpStream, flap: bool, analysis: &AtomicBool, borrowed: &AtomicBool, generation: &AtomicU64) {
    let born = generation.load(Ordering::SeqCst);
    let Ok(mut ws) = accept(stream) else { return };
    let handshake = "0{\"sid\":\"fixture\",\"upgrades\":[],\"pingInterval\":25000,\"pingTimeout\":20000}";
    if ws.send(Message::Text(handshake.into())).is_err() {
        return;
    }
    loop {
        match ws.read() {
            Ok(Message::Text(text)) if text.as_str() == "40" => break,
            Ok(_) => continue,
            Err(_) => return,
        }
    }
    for packet in ["40{\"sid\":\"fixture\"}", "42[\"ready\"]"] {
        if ws.send(Message::Text(packet.into())).is_err() {
            return;
        }
    }
    ws.get_mut().set_read_timeout(Some(Duration::from_millis(20))).unwrap();
    loop {
        if generation.load(Ordering::SeqCst) != born {
            return;
        }
        let text = match ws.read() {
            Ok(Message::Text(text)) => text.to_string(),
            Ok(Message::Close(_)) => return,
            Err(tokio_tungstenite::tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(_) => return,
            Ok(_) => continue,
        };
        // The engine was reported ready and the client, having read that, wrote to it.
        if flap {
            return;
        }
        let Some(event) = text.strip_prefix("42").and_then(|e| serde_json::from_str::<Value>(e).ok()) else { continue };
        if event[0] != "stdin" {
            continue;
        }
        for line in event[1].as_str().unwrap_or_default().lines() {
            let Some((n, cmd)) = line.split_once(' ') else { continue };
            let Some(mut answer) = gtp_answer(n, cmd) else { continue };
            if cmd.starts_with("kata-analyze") {
                let finite = cmd.contains("maxmoves 1");
                if finite && borrowed.load(Ordering::SeqCst) {
                    answer.push_str(RESULT);
                } else if !finite && analysis.load(Ordering::SeqCst) {
                    answer.push_str(INFO);
                }
            }
            let out = serde_json::to_string(&serde_json::json!(["stdout", answer])).unwrap();
            if ws.send(Message::Text(format!("42{out}").into())).is_err() {
                return;
            }
        }
    }
}

/// Launches 智子 engines over the real transport and records the wait each launch asks for.
struct Zhizi {
    connector: CloudConnector,
    tx: Mutex<mpsc::Sender<(InstanceId, EngineInput)>>,
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
    waits: Arc<Mutex<Vec<Duration>>>,
    launch_times: Arc<Mutex<Vec<Instant>>>,
    /// The transport waits as asked; otherwise it connects at once.
    honour: bool,
}

impl Launcher for Zhizi {
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        let cloud = spec.cloud.as_ref().expect("only 智子 engines are started");
        self.launch_times.lock().unwrap().push(Instant::now());
        self.waits.lock().unwrap().push(spec.cloud_wait);
        let tx = Mutex::new(self.tx.lock().unwrap().clone());
        let wait = if self.honour { spec.cloud_wait } else { Duration::ZERO };
        self.connector.launch_after(
            id,
            cloud,
            wait,
            Arc::new(move |i, e| {
                let _ = tx.lock().unwrap().send((i, e));
            }),
            self.endings.clone(),
        )
    }
}

struct Bench {
    wb: Workbench,
    service: Service,
    tokens: Arc<AtomicUsize>,
    token_times: Arc<Mutex<Vec<Instant>>>,
    waits: Arc<Mutex<Vec<Duration>>>,
    launch_times: Arc<Mutex<Vec<Instant>>>,
    events: mpsc::Receiver<(InstanceId, EngineInput)>,
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
    _dir: tempfile::TempDir,
}

impl Bench {
    /// A workbench whose 智子 session is established and idle.
    fn connected(honour: bool) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let service = service();
        let socket_url = service.address.clone();
        let tokens = Arc::new(AtomicUsize::new(0));
        let counted = tokens.clone();
        let token_times = Arc::new(Mutex::new(Vec::new()));
        let recorded_tokens = token_times.clone();
        let (tx, events) = mpsc::channel();
        let endings = Arc::new(Mutex::new(Vec::new()));
        let waits = Arc::new(Mutex::new(Vec::new()));
        let launch_times = Arc::new(Mutex::new(Vec::new()));
        let launcher = Zhizi {
            connector: CloudConnector::new(Arc::new(move |_, _| {
                recorded_tokens.lock().unwrap().push(Instant::now());
                counted.fetch_add(1, Ordering::SeqCst);
                Ok(SocketCredentials { socket_url: socket_url.clone(), token: "fixture-token".into() })
            })),
            tx: Mutex::new(tx),
            endings: endings.clone(),
            waits: waits.clone(),
            launch_times: launch_times.clone(),
            honour,
        };
        let mut wb = Workbench::new(
            Storage::in_dirs(&dir.path().join("config"), &dir.path().join("data")),
            None,
            Box::new(launcher),
            Vec::new(),
        );
        wb.set_auto_quick_analyze(false).unwrap();
        let settings = CloudSettings { provider: Provider::Zhizi, identifier: "fixture-account".into(), ..CloudSettings::default() };
        wb.activate_cloud(wb.cloud_ticket(), settings, true).unwrap();
        let mut b = Bench { wb, service, tokens, token_times, waits, launch_times, events, endings, _dir: dir };
        assert!(b.until(|b| b.state() == ZhiziConnection::Connected), "the first session is established");
        b
    }

    fn pump(&mut self) {
        if let Ok((id, e)) = self.events.recv_timeout(Duration::from_millis(10)) {
            self.wb.engine_input(id, e);
        }
    }

    fn until_within(&mut self, limit: Duration, mut done: impl FnMut(&mut Bench) -> bool) -> bool {
        let end = Instant::now() + limit;
        loop {
            self.pump();
            if done(self) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
        }
    }

    fn until(&mut self, done: impl FnMut(&mut Bench) -> bool) -> bool {
        self.until_within(WAIT, done)
    }

    /// Lets `span` pass with the engines' events handled.
    fn pass(&mut self, span: Duration) {
        self.until_within(span, |_| false);
    }

    fn state(&self) -> ZhiziConnection {
        self.wb.inspect().engine.zhizi
    }

    /// The seat is empty.
    fn vacated(&self) -> bool {
        self.wb.inspect().engine.foreground.is_none()
    }

    fn launches(&self) -> usize {
        self.waits.lock().unwrap().len()
    }

    fn tokens(&self) -> usize {
        self.tokens.load(Ordering::SeqCst)
    }

    fn connections(&self) -> usize {
        self.service.connections.load(Ordering::SeqCst)
    }

    /// The waits the launches asked for, in seconds.
    fn waits(&self) -> Vec<u64> {
        self.waits.lock().unwrap().iter().map(Duration::as_secs).collect()
    }

    fn launch_time(&self, index: usize) -> Instant {
        self.launch_times.lock().unwrap()[index]
    }

    fn token_time(&self, index: usize) -> Instant {
        self.token_times.lock().unwrap()[index]
    }

    /// The service ends the session open now; new connections meet `mode`.
    fn lose(&mut self, mode: u64) {
        self.service.mode.store(mode, Ordering::SeqCst);
        self.service.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// The session is lost and its reconnection, the `launch`th launch, is established.
    fn lose_and_reconnect(&mut self, launch: usize) {
        self.lose(SERVE);
        assert!(self.until(|b| b.launches() == launch), "launch {launch}");
        assert!(self.until(|b| b.state() == ZhiziConnection::Connected), "launch {launch} is established");
    }

    /// The failures reported since they were last taken.
    fn failures(&mut self) -> Vec<EngineFailureView> {
        self.wb.view(false).engine_failures
    }

    /// The seat was vacated by an engine reported as one that failed to start, like a 智子
    /// service that could not be reached; no 智子 engine runs.
    fn assert_start_failure(&mut self) -> EngineFailureView {
        let down = self.wb.inspect().engine.down.expect("the seat's engine is down");
        assert!(down.during_startup, "down as a failed start");
        assert_eq!(self.state(), ZhiziConnection::Disconnected);
        let mut failures = self.failures();
        assert_eq!(failures.len(), 1, "reported once: {failures:?}");
        let failure = failures.remove(0);
        assert!(failure.during_startup && failure.cloud.is_some(), "a 智子 start failure: {failure:?}");
        failure
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.wb.end_engines();
        for handle in std::mem::take(&mut *self.endings.lock().unwrap()) {
            let _ = handle.join();
        }
    }
}

#[test]
fn a_session_that_keeps_dropping_is_reconnected_three_times_and_then_reported_as_not_started() {
    let mut b = Bench::connected(false);
    b.service.flap.store(true, Ordering::SeqCst);
    b.lose(SERVE);

    assert!(b.until(|b| b.launches() == 4 && b.vacated()), "three reconnections, then none: {:?}", b.waits());
    assert_eq!(b.waits(), [0, 1, 2, 4], "the reconnections wait 1, 2 and 4 seconds");
    let failure = b.assert_start_failure();
    assert_eq!(failure.cloud, Some(CloudStartFailure::Disconnected));

    // Nothing connects afterwards.
    b.pass(Duration::from_millis(400));
    assert_eq!((b.launches(), b.tokens(), b.connections()), (4, 4, 4));
    assert!(b.failures().is_empty());
    assert_eq!(b.wb.disconnect_zhizi(), ZhiziConnection::Disconnected);
}

#[test]
fn analysis_output_after_a_reconnection_starts_the_count_again() {
    let mut b = Bench::connected(false);
    b.lose_and_reconnect(2);
    b.lose_and_reconnect(3);
    // The third reconnection in a row analyses.
    b.service.analysis.store(true, Ordering::SeqCst);
    b.lose_and_reconnect(4);
    assert!(b.until(|b| b.wb.inspect().analysis.is_some()), "its analysis is taken");
    b.service.analysis.store(false, Ordering::SeqCst);

    // A fourth loss in a row would have ended it; this one is a first loss again.
    b.lose_and_reconnect(5);
    b.lose_and_reconnect(6);
    b.lose_and_reconnect(7);
    assert!(b.failures().is_empty(), "reconnections are quiet");
    b.lose(SERVE);
    assert!(b.until(|b| b.vacated()));
    assert_eq!(b.waits(), [0, 1, 2, 4, 1, 2, 4]);
    b.assert_start_failure();
}

/// The third reconnection in a row is paused and only lends its engine to 整盘速览: the
/// results of the borrowed searches start the count again like its own analysis would.
#[test]
fn a_borrowed_search_result_after_a_reconnection_starts_the_count_again() {
    let mut b = Bench::connected(false);
    let ticket = b.wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    assert!(b.wb.complete_open(ticket, Ok((RecordFormat::Sgf, sgf::read("(;SZ[19];B[pd];W[dd])").unwrap()))));
    // The engine never analyses on its own account.
    assert!(b.wb.toggle_analysis().unwrap());
    b.lose_and_reconnect(2);
    b.lose_and_reconnect(3);
    b.lose_and_reconnect(4);

    b.service.borrowed.store(true, Ordering::SeqCst);
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(b.wb.inspect().flash.expect("a flash run").borrowed);
    assert!(
        b.until(|b| b.wb.inspect().flash.is_none()),
        "the run ends and the engine is given back: {:?}",
        b.wb.inspect().flash
    );
    assert!(matches!(b.wb.inspect().flash_outcome, Some(FlashOutcome::Completed { .. })), "{:?}", b.wb.inspect().flash_outcome);

    // A fourth loss in a row would have ended it; this one is a first loss again.
    b.lose_and_reconnect(5);
    assert_eq!(b.waits(), [0, 1, 2, 4, 1]);
    assert!(b.failures().is_empty(), "reconnections are quiet");
}

#[test]
fn a_reconnection_connects_only_after_its_wait() {
    let mut b = Bench::connected(true);
    b.lose(SERVE);
    assert!(b.until(|b| b.launches() == 2));
    // While it waits the engine is starting in its seat and the connection is busy.
    let view = b.wb.inspect();
    assert!(view.engine.foreground.is_some_and(|f| !f.ready) && view.engine.down.is_none());
    assert_eq!(view.engine.zhizi, ZhiziConnection::Busy);
    assert_eq!((b.tokens(), b.connections()), (1, 1), "nothing is asked of the service yet");

    assert!(b.until(|b| b.tokens() == 2));
    // Measure from just before the reconnection launch began its wait until the transport asked
    // for a token, so scheduling lag before observing `launches() == 2` cannot shorten the span.
    let waited = b.token_time(1).saturating_duration_since(b.launch_time(1));
    assert!(waited >= SECOND, "connected after {waited:?}");
    assert!(b.until(|b| b.state() == ZhiziConnection::Connected));
    assert!(b.failures().is_empty());
}

#[test]
fn disconnecting_while_a_reconnection_waits_ends_it_before_it_connects() {
    let mut b = Bench::connected(true);
    b.lose(SERVE);
    assert!(b.until(|b| b.launches() == 2));
    assert_eq!(b.state(), ZhiziConnection::Busy);

    assert_eq!(b.wb.disconnect_zhizi(), ZhiziConnection::Disconnected, "not refused as busy");
    assert!(b.vacated());
    assert_eq!(b.state(), ZhiziConnection::Disconnected);

    // Past the wait: the service was never asked again.
    b.pass(Duration::from_millis(1500));
    assert_eq!((b.launches(), b.tokens(), b.connections()), (2, 1, 1));
    assert!(b.vacated() && b.failures().is_empty());
}

#[test]
fn disconnecting_while_a_reconnection_connects_ends_it() {
    let mut b = Bench::connected(false);
    // The service accepts the reconnection and never answers.
    b.lose(SILENT);
    assert!(b.until(|b| b.connections() == 2));
    assert_eq!(b.state(), ZhiziConnection::Busy);

    assert_eq!(b.wb.disconnect_zhizi(), ZhiziConnection::Disconnected, "not refused as busy");
    assert!(b.vacated());
    assert_eq!(b.state(), ZhiziConnection::Disconnected);
    assert!(b.until(|b| b.service.open.load(Ordering::SeqCst) == 0), "its connection is closed");

    b.pass(Duration::from_millis(400));
    assert_eq!((b.launches(), b.tokens(), b.connections()), (2, 2, 2));
    assert!(b.failures().is_empty());
}

/// The service cannot be reached at all after an established session: as before, the session is
/// rebuilt once, that start tries three times (1.5 and 4 seconds apart) and its failure is
/// reported with the seat left empty.
#[test]
fn an_unreachable_service_is_rebuilt_once_with_three_attempts() {
    let mut b = Bench::connected(false);
    b.lose(DOWN);
    let lost = Instant::now();
    assert!(b.until(|b| b.launches() == 2 && b.vacated()));
    assert!(lost.elapsed() >= Duration::from_millis(5500), "three attempts took {:?}", lost.elapsed());
    assert_eq!(b.waits(), [0, 1]);
    assert_eq!((b.tokens(), b.connections()), (4, 4), "three attempts of the one rebuilt session");
    b.assert_start_failure();

    b.pass(Duration::from_millis(400));
    assert_eq!((b.launches(), b.tokens()), (2, 4));
}

#[test]
fn disconnecting_between_the_attempts_at_an_unreachable_service_ends_them() {
    let mut b = Bench::connected(false);
    b.lose(DOWN);
    // The rebuilt session's first attempt failed; it waits for its second.
    assert!(b.until(|b| b.connections() == 2));
    assert_eq!(b.state(), ZhiziConnection::Busy);

    assert_eq!(b.wb.disconnect_zhizi(), ZhiziConnection::Disconnected, "not refused as busy");
    assert!(b.vacated());
    assert_eq!(b.state(), ZhiziConnection::Disconnected);

    // Past the second attempt's time.
    b.pass(Duration::from_millis(2000));
    assert_eq!((b.launches(), b.tokens(), b.connections()), (2, 2, 2));
    assert!(b.failures().is_empty());
}
