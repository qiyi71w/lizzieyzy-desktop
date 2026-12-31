//! 智子 as a Gomoku engine: the weight chosen in 智子模型 decides the entry's 引擎类别 and the
//! engine type the service starts, a weight known not to be for the open record pauses the
//! analysis as 棋类不符 does, a weight this program does not know never does, and a rule change
//! reaches the running engine as its rule command alone. The workbench talks through the product
//! `CloudConnector` to a loopback Socket.IO service; the engine behind it answers as KataGomo
//! (or KataGo) according to the engine type the start was asked for.

#[allow(dead_code)]
#[path = "cloud_transport/workbench.rs"]
mod workbench;

use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use lizzie_core::api::{BatchMode, EditCommand, FlashTarget, LeaseAvailabilityView, OpenSource, ZhiziConnection};
use lizzie_core::cloud::{Catalog, CloudSettings, Provider};
use lizzie_core::engine::cloud::{CloudConnector, CloudStartFailure, SocketCredentials};
use lizzie_core::engine::runtime::DownReason;
use lizzie_core::engine::dialect::{CategoryChoice, CategoryOrder, CategorySource, EngineCategory};
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::record::GomokuRule;
use lizzie_core::workbench::Workbench;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::{self, accept, Message};
use workbench::Bench;

const COMMANDS: &str = "name\nversion\nlist_commands\nboardsize\nclear_board\nkomi\nplay\nundo\nset_position\nkata-get-rules\nkata-set-rules\nkata-analyze\nlz-analyze\nstop";
const GO_RULES: &str = r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":true,"tax":"NONE","whiteHandicapBonus":"0"}"#;

/// What the service runs for one start: KataGo for `--engine-type go`, else KataGomo (Caro2024
/// for the `caro` weight) starting with the weight's rule.
struct Engine {
    connection: usize,
    game: String,
    analysing: bool,
}

impl Engine {
    fn new(connection: usize, args: &str) -> Engine {
        let option = |name: &str| {
            let words: Vec<&str> = args.split_whitespace().collect();
            words.windows(2).find(|w| w[0] == name).map_or(String::new(), |w| w[1].to_string())
        };
        let game = match (option("--engine-type").as_str(), option("--kata-weight").as_str()) {
            ("go", _) => "go".to_string(),
            (_, "caro") => "caro".to_string(),
            (_, "renju") => "RENJU".to_string(),
            (_, "standard") => "STANDARD".to_string(),
            _ => "FREESTYLE".to_string(),
        };
        Engine { connection, game, analysing: false }
    }

    fn command(&mut self, line: &str, out: &mut Vec<String>) {
        if std::mem::take(&mut self.analysing) {
            out.push("\n".into());
        }
        let (id, command) = line.split_once(' ').expect("numbered command");
        let name = command.split_whitespace().next().unwrap();
        let reply = match name {
            "name" => "KataGo".to_string(),
            "version" => "1.16.0".to_string(),
            "list_commands" => COMMANDS.to_string(),
            "kata-get-rules" => match self.game.as_str() {
                "go" => GO_RULES.to_string(),
                "caro" => r#"{"sixwinrule":"SIXWINRULE_ALWAYS","vcnrule":"NOVC","firstpasswin":false,"maxmoves":0}"#.into(),
                rule => format!(r#"{{"basicrule":"{rule}","vcnrule":"NOVC","firstpasswin":false,"maxmoves":0}}"#),
            },
            "freestyle" | "standard" | "renju" if self.game != "go" && self.game != "caro" => {
                self.game = name.to_ascii_uppercase();
                String::new()
            }
            "kata-analyze" | "lz-analyze" => {
                self.analysing = true;
                out.push(format!(
                    "={id}\ninfo move H8 visits 100000 edgeVisits 100000 utility 0.1 winrate 0.6 scoreMean 20 scoreLead 20 \
                     scoreStdev 0 prior 0.4 lcb 0.58 utilityLcb 0.1 order 0 pv H8\n"
                ));
                return;
            }
            _ => String::new(),
        };
        out.push(format!("={id}{}{reply}\n\n", if reply.is_empty() { "" } else { " " }));
    }
}

#[derive(Default)]
struct State {
    /// The launch arguments of each socket request, in order.
    starts: Vec<String>,
    connections: usize,
    /// Every command line received, with its connection.
    log: Vec<(usize, String)>,
    /// Weights the service has no file for: a start with one answers `err:no_weight_file` after
    /// `ready` and closes, as the live service does for bigboard and caro.
    missing: Vec<&'static str>,
    /// That answer in the live service's shape: its client banner on stderr, then
    /// `Something error happens...` / `err:no_weight_file` on stdout (the GTP console of the
    /// live run shows them as engine output). Otherwise all of it on stderr.
    missing_on_stdout: bool,
    /// Finite searches (with `maxmoves`) are answered with their header only; their report waits
    /// in `held` until `release`.
    hold: bool,
    /// `play` commands are answered (with anything their arrival ends) only at `release`.
    hold_plays: bool,
    held: Vec<String>,
    release: bool,
}

/// A loopback 智子 service: a socket request records the launch arguments, then each Socket.IO
/// session (Engine.IO open, namespace connect, `ready`) runs the engine they asked for.
struct Service {
    url: String,
    state: Arc<Mutex<State>>,
}

fn service() -> Service {
    service_missing(&[], false)
}

/// A service that has no file for `missing`, answering on stdout as the live one does when
/// `on_stdout`.
fn service_missing(missing: &[&'static str], on_stdout: bool) -> Service {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let state = Arc::new(Mutex::new(State { missing: missing.to_vec(), missing_on_stdout: on_stdout, ..State::default() }));
    let shared = state.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let state = shared.clone();
            thread::spawn(move || serve(stream, &state));
        }
    });
    Service { url, state }
}

fn serve(stream: TcpStream, state: &Mutex<State>) {
    let Ok(mut ws) = accept(stream) else { return };
    let open = "0{\"sid\":\"fixture\",\"upgrades\":[],\"pingInterval\":25000,\"pingTimeout\":20000}";
    if ws.send(Message::Text(open.into())).is_err() {
        return;
    }
    loop {
        match ws.read() {
            Ok(Message::Text(text)) if text.starts_with("40") => break,
            Ok(_) => {}
            Err(_) => return,
        }
    }
    let (mut engine, missing, on_stdout) = {
        let mut s = state.lock().unwrap();
        s.connections += 1;
        let args = s.starts.last().map_or("", String::as_str);
        let missing = s.missing.iter().any(|w| args.ends_with(&format!(" {w}")));
        (Engine::new(s.connections, args), missing, s.missing_on_stdout)
    };
    for text in ["40{\"sid\":\"fixture\"}", "42[\"ready\"]"] {
        if ws.send(Message::Text(text.into())).is_err() {
            return;
        }
    }
    if missing {
        let packets: &[(&str, &str)] = if on_stdout {
            &[
                ("stderr", "ikatago version:  1.7.1\n"),
                ("stderr", "DEBUG Platform: [all] User: [zz-fixture]\n"),
                ("stdout", "Something error happens...\n"),
                ("stdout", "err:no_weight_file\n"),
            ]
        } else {
            // All on stderr, the last line split over two packets.
            &[("stderr", "ikatago version:  1.7.1\nSomething error happens...\n"), ("stderr", "err:no_wei"), ("stderr", "ght_file\n")]
        };
        for (event, text) in packets {
            let _ = ws.send(Message::Text(format!("42{}", json!([event, text])).into()));
        }
        let _ = ws.close(None);
        let _ = ws.flush();
        // The client's Close ends the handshake, as with the live service. Dropping the socket
        // with the client's data unread would reset the connection, and on Windows a reset
        // discards what the client has not read yet: the answer above.
        let _ = ws.get_mut().set_read_timeout(Some(Duration::from_secs(5)));
        while ws.read().is_ok() {}
        return;
    }
    ws.get_mut().set_read_timeout(Some(Duration::from_millis(5))).unwrap();
    loop {
        let mut out = Vec::new();
        match ws.read() {
            Ok(Message::Text(text)) => {
                if let Some(event) = text.strip_prefix("42") {
                    let event: Value = serde_json::from_str(event).unwrap();
                    if event[0] == "stdin" {
                        for line in event[1].as_str().unwrap().lines().filter(|l| !l.trim().is_empty()) {
                            let mut s = state.lock().unwrap();
                            s.log.push((engine.connection, line.to_string()));
                            let from = out.len();
                            engine.command(line, &mut out);
                            if s.hold && line.contains("kata-analyze") && line.contains("maxmoves") {
                                // The answer to the search (a previous search's closing blank line
                                // may come first).
                                let answer = out.iter_mut().skip(from).find(|o| o.starts_with('='));
                                if let Some(answer) = answer {
                                    let (header, report) = answer.split_once('\n').unwrap();
                                    s.held.push(report.to_string());
                                    *answer = format!("{header}\n");
                                }
                            }
                            if s.hold_plays && line.split_whitespace().nth(1) == Some("play") {
                                let answers: Vec<String> = out.drain(from..).collect();
                                s.held.extend(answers);
                            }
                        }
                    }
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        {
            let mut s = state.lock().unwrap();
            if std::mem::take(&mut s.release) {
                out.append(&mut s.held);
            }
        }
        for text in out {
            if ws.send(Message::Text(format!("42{}", json!(["stdout", text])).into())).is_err() {
                return;
            }
        }
    }
}

impl Service {
    fn bench(&self) -> Bench {
        let (url, state) = (self.url.clone(), self.state.clone());
        let connector = CloudConnector::new(Arc::new(move |_, args| {
            state.lock().unwrap().starts.push(args.to_string());
            Ok(SocketCredentials {
                socket_url: url.clone(),
                token: "fixture-token".into(),
            })
        }));
        workbench::bench_with(connector)
    }

    fn starts(&self) -> Vec<String> {
        self.state.lock().unwrap().starts.clone()
    }

    fn connections(&self) -> usize {
        self.state.lock().unwrap().connections
    }

    /// The commands (without their ids) the latest engine received.
    fn latest(&self) -> Vec<String> {
        let s = self.state.lock().unwrap();
        s.log
            .iter()
            .filter(|(c, _)| *c == s.connections)
            .map(|(_, line)| line.split_once(' ').unwrap().1.to_string())
            .collect()
    }
}

fn args(weight: &str) -> String {
    format!("--platform all --engine-type go --gpu-type 1x --kata-name katago-TENSORRT --kata-weight {weight}")
}

/// 一键启用 with `weight` chosen in 智子模型 (the dialog's plans all name `--engine-type go`).
fn activate(b: &mut Bench, weight: &str) {
    let settings = CloudSettings {
        provider: Provider::Zhizi,
        identifier: "fixture-account".into(),
        args: args(weight),
        ..CloudSettings::default()
    };
    b.wb.activate_cloud(b.wb.cloud_ticket(), settings, true).unwrap();
}

fn zhizi_entry(wb: &Workbench) -> EngineProfile {
    wb.config().engine.engines.iter().find(|p| p.cloud.is_some()).unwrap().clone()
}

fn analysing(s: &Service) -> bool {
    s.latest().iter().any(|c| c.starts_with("kata-analyze"))
}

/// The foreground engine is ready and has been given its position (no command of its own left
/// unanswered, so nothing more is on its way).
fn settled(b: &mut Bench, s: &Service, also: impl Fn(&mut Workbench, &Service) -> bool) {
    assert!(
        b.pump_until(Duration::from_secs(10), |wb| workbench::ready(wb) && also(wb, s)),
        "{:?} {:?}",
        s.starts(),
        s.latest()
    );
    // Whatever the engine was still sending arrives.
    b.pump_until(Duration::from_millis(300), |_| false);
}

const RENJU_15: &str = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi];B[ih])";
const FREESTYLE_17: &str = "(;GM[4]FF[4]RU[Gomoku Freestyle]SZ[17];B[ii];W[ij])";
const CARO_15: &str = "(;GM[4]FF[4]RU[Caro]SZ[15];B[hh];W[hi])";
const GO_19: &str = "(;SZ[19];B[pd];W[dd])";

/// A cloud activation becomes the last engine only after it is ready.
#[test]
fn the_activated_entry_is_the_last_engine_wherever_its_group_stands() {
    let s = service();
    let mut b = s.bench();
    let user = |category| Some(CategoryChoice { category, source: CategorySource::User });
    let gomoku = EngineProfile { id: "gomo".into(), command: "katagomo gtp".into(), is_default: true, category: user(EngineCategory::Gomoku), ..EngineProfile::default() };
    b.wb.save_engine_settings(vec![gomoku], EngineStartup::Empty).unwrap();
    b.wb.set_engine_category_order(CategoryOrder::new(&[EngineCategory::Gomoku])).unwrap();
    b.open(GO_19);
    activate(&mut b, "10b512t");
    assert_eq!(b.wb.config().engine.last_engine, None);
    settled(&mut b, &s, |_, s| analysing(s));
    let settings = &b.wb.config().engine;
    assert_eq!(settings.engines[0].id, "gomo");
    assert_eq!(settings.default_index(), Some(0));
    assert_eq!(settings.last_engine, Some(zhizi_entry(&b.wb).id));
    b.finish();
}

/// A Gomoku weight starts the service's Gomoku engine with that weight, and the entry is a
/// Gomoku engine: it gets the record's rule command, never KataGo rules, and analyses.
#[test]
fn a_gomoku_weight_starts_a_gomoku_engine_with_that_weight() {
    let s = service();
    let mut b = s.bench();
    b.open(RENJU_15);
    activate(&mut b, "renju");
    settled(&mut b, &s, |_, s| analysing(s));

    let starts = s.starts();
    assert_eq!(starts.len(), 1, "{starts:?}");
    let words: Vec<&str> = starts[0].split_whitespace().collect();
    assert!(words.windows(2).any(|w| w == ["--engine-type", "gomoku"]), "{starts:?}");
    assert!(words.windows(2).any(|w| w == ["--kata-weight", "renju"]), "{starts:?}");
    assert!(!words.contains(&"go"), "one engine type: {starts:?}");

    let entry = zhizi_entry(&b.wb);
    assert_eq!(
        entry.category,
        Some(CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::Weight })
    );
    assert_eq!((entry.width, entry.height), (15, 15));
    let log = s.latest();
    assert!(log.iter().any(|c| c == "renju"), "{log:?}");
    assert!(!log.iter().any(|c| c.starts_with("kata-set-rules")), "{log:?}");
    let v = b.wb.view(false);
    assert_eq!(v.engine.mismatch, None);
    assert!(v.engine.analysing);
    b.finish();
}

/// The `caro` weight makes the entry a Caro engine, started as
/// a Gomoku engine type; a Go weight leaves a Go entry and its start exactly as they were.
#[test]
fn a_caro_weight_entry_is_a_caro_engine_and_a_go_weight_stays_go() {
    let s = service();
    let mut b = s.bench();
    b.open(CARO_15);
    activate(&mut b, "caro");
    settled(&mut b, &s, |_, s| analysing(s));
    let entry = zhizi_entry(&b.wb);
    assert_eq!(entry.engine_category(), EngineCategory::Caro);
    let settings = &b.wb.config().engine;
    let caro = settings.matching_index(EngineCategory::Caro).map(|i| settings.engines[i].id.clone());
    assert_eq!(caro, Some(entry.id.clone()), "the compatible Caro engine");
    assert!(s.starts()[0].contains("--engine-type gomoku"), "{:?}", s.starts());
    assert!(!s.latest().iter().any(|c| matches!(c.as_str(), "freestyle" | "standard" | "renju")), "Caro takes no rule command");
    assert_eq!(b.wb.view(false).engine.mismatch, None);

    // Back to a Go weight on a Go record: the entry is unidentified as any Go entry and starts
    // with the saved arguments as they are.
    b.open(GO_19);
    activate(&mut b, "10b512t");
    settled(&mut b, &s, |_, s| s.connections() == 2 && analysing(s));
    assert_eq!(s.starts()[1], args("10b512t"));
    let entry = zhizi_entry(&b.wb);
    assert_eq!(entry.category, Some(CategoryChoice { category: EngineCategory::Go, source: CategorySource::Rules }));
    assert!(s.latest().iter().any(|c| c == "komi 7.5"), "spoken to as a Go engine: {:?}", s.latest());
    assert_eq!(b.wb.view(false).engine.mismatch, None);
    b.finish();
}

/// A known weight that is not for the record's rule or size pauses the analysis as 棋类不符 does
/// (the record stays, 继续分析 is refused) and says which weight; a weight this program does not
/// know never does, nor does a known weight that is.
#[test]
fn a_weight_not_for_the_record_pauses_and_an_unknown_weight_never_does() {
    let s = service();
    let mut b = s.bench();
    b.open(FREESTYLE_17);
    activate(&mut b, "renju");
    settled(&mut b, &s, |wb, _| wb.view(false).engine.mismatch.is_some());
    let v = b.wb.view(false);
    let mismatch = v.engine.mismatch.clone().unwrap();
    assert_eq!(mismatch.weight.as_deref(), Some("renju"));
    assert_eq!((mismatch.record, mismatch.engine), (EngineCategory::Gomoku, EngineCategory::Gomoku));
    assert_eq!(mismatch.default_index, None, "no other Gomoku engine to switch to");
    assert!(!v.engine.analysing);
    assert!(!analysing(&s), "no analysis of a record the weight is not for: {:?}", s.latest());
    let refused = b.wb.toggle_analysis().unwrap_err();
    assert_eq!(refused.message, "product.zhiziWeightMismatchPaused");
    assert_eq!(b.wb.document().record.size.width, 17, "the record stays");

    // A weight this program does not know: started in the record's category, never paused.
    activate(&mut b, "gomoku-exp-0412");
    settled(&mut b, &s, |_, s| s.connections() == 2 && analysing(s));
    assert!(s.starts()[1].contains("--engine-type gomoku --gpu-type 1x --kata-name katago-TENSORRT --kata-weight gomoku-exp-0412"), "{:?}", s.starts());
    assert_eq!(zhizi_entry(&b.wb).engine_category(), EngineCategory::Gomoku);
    assert_eq!(b.wb.view(false).engine.mismatch, None);

    // bigboard is for every rule on 16–20 lines.
    activate(&mut b, "bigboard");
    settled(&mut b, &s, |_, s| s.connections() == 3 && analysing(s));
    assert_eq!(b.wb.view(false).engine.mismatch, None);
    let entry = zhizi_entry(&b.wb);
    assert_eq!((entry.width, entry.height), (17, 17));
    b.finish();
}

#[test]
fn a_borrowed_flash_batch_checks_the_queued_rule_and_size_against_the_zhizi_weight() {
    let s = service();
    let mut b = s.bench();
    b.open(RENJU_15);
    activate(&mut b, "renju");
    settled(&mut b, &s, |_, s| analysing(s));
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("freestyle.sgf", "(;GM[4]RU[Gomoku Freestyle]SZ[15];B[hh])"),
        ("large.sgf", "(;GM[4]RU[Gomoku Renju]SZ[17];B[ii])"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        let wb = &mut b.wb;
        wb.open_batch(BatchMode::Flash, vec![path.to_string_lossy().into_owned()], OpenSource::Chooser).unwrap();
        for (ticket, file) in wb.take_batch_reads() {
            wb.complete_batch_read(ticket, lizzie_core::formats::read_file(&file));
        }
        assert_eq!(wb.start_batch_flash(-1, -1, 2, false).unwrap(), Ok(true));
        let v = wb.view(false);
        assert_eq!(v.batch.notice.unwrap().message_key, "product.zhiziWeightMismatchPaused");
        assert_eq!(v.batch.items[0].name, name);
        assert!(v.batch.running.is_none() && wb.take_background_saves().is_empty());
        assert_eq!(v.engine.lease, LeaseAvailabilityView::Available);
        assert!(v.engine.analysing && v.engine.mismatch.is_none());
    }
    assert!(!s.latest().iter().any(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")));
    b.finish();
}

/// Within one engine, switching between Renju, Freestyle and Standard sends the rule command
/// and nothing that rebuilds or restarts it: no new service start, connection, board or rules.
#[test]
fn switching_the_rule_sends_only_the_rule_command_without_a_restart() {
    let s = service();
    let mut b = s.bench();
    b.open("(;GM[4]FF[4]RU[Gomoku Renju]SZ[18];B[ii];W[ij])");
    activate(&mut b, "bigboard");
    settled(&mut b, &s, |_, s| analysing(s) && s.latest().iter().any(|c| c == "renju"));
    for (rule, command) in [(GomokuRule::Freestyle, "freestyle"), (GomokuRule::Standard, "standard"), (GomokuRule::Renju, "renju")] {
        let before = s.latest().len();
        b.wb.edit(EditCommand::ApplyGomokuRules {
            document: b.wb.document().id,
            rule,
            draw_bias: 0,
        })
        .unwrap();
        settled(&mut b, &s, |_, s| s.latest()[before..].iter().any(|c| c == command));
        let sent: Vec<String> = s.latest()[before..].to_vec();
        let names: Vec<&str> = sent.iter().filter_map(|c| c.split_whitespace().next()).collect();
        assert!(
            names.iter().all(|n| matches!(*n, "stop" | "kata-analyze") || *n == command),
            "only {command} and the analysis around it: {sent:?}"
        );
        assert_eq!(names.iter().filter(|n| **n == command).count(), 1, "{sent:?}");
        assert_eq!((s.starts().len(), s.connections()), (1, 1), "no restart");
        let v = b.wb.view(false);
        assert_eq!(v.engine.mismatch, None);
        assert!(v.engine.analysing);
    }
    b.finish();
}

/// A Gomoku weight chosen on a Go record makes the entry a Gomoku engine, which is 棋类不符 with
/// the Go record: the card offers the Go default engine rather than blaming the weight.
#[test]
fn a_gomoku_weight_on_a_go_record_is_a_category_mismatch() {
    let s = service();
    let mut b = s.bench();
    b.open(GO_19);
    activate(&mut b, "standard");
    settled(&mut b, &s, |wb, _| wb.view(false).engine.mismatch.is_some());
    let mismatch = b.wb.view(false).engine.mismatch.unwrap();
    assert_eq!((mismatch.record, mismatch.engine, mismatch.weight), (EngineCategory::Go, EngineCategory::Gomoku, None));
    assert!(!analysing(&s), "{:?}", s.latest());
    assert_eq!(b.wb.toggle_analysis().unwrap_err().message, "product.categoryMismatchPaused");
    b.finish();
}

/// 双引擎模式 with a 智子 secondary engine: one in the record's 引擎类别 whose weight is not for
/// the record's rule or size holds its analysis as 智子模型不适用, one of another 引擎类别 as 棋类不符;
/// the foreground engine, which fits, goes on either way.
#[test]
fn a_secondary_zhizi_engine_says_whether_its_weight_or_its_category_does_not_fit() {
    use lizzie_core::api::MismatchReason;
    use lizzie_core::layout::{Format, LayoutId};
    for (record, foreground, secondary, reason) in [
        (FREESTYLE_17, "bigboard", "renju", MismatchReason::Weight),
        (GO_19, "10b512t", "standard", MismatchReason::Category),
    ] {
        let s = service();
        let mut b = s.bench();
        b.open(record);
        activate(&mut b, foreground);
        settled(&mut b, &s, |_, s| analysing(s));
        let first = zhizi_entry(&b.wb);
        let mut second = EngineProfile {
            id: "second".into(),
            name: "second".into(),
            category: Some(CategoryChoice { category: EngineCategory::Gomoku, source: CategorySource::Weight }),
            width: 15,
            height: 15,
            ..first.clone()
        };
        second.cloud.as_mut().unwrap().args = args(secondary);
        let startup = b.wb.config().engine.startup;
        b.wb.save_engine_settings(vec![first, second], startup).unwrap();
        assert!(b.wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap());
        let index = b.wb.config().engine.engines.iter().position(|e| e.id == "second").unwrap() as u32;
        assert!(b.wb.switch_secondary_engine(index).unwrap());
        assert!(
            b.pump_until(Duration::from_secs(10), |wb| wb.view(false).engine.secondary.is_some_and(|e| e.ready)),
            "{secondary}: {:?}",
            s.starts()
        );
        b.pump_until(Duration::from_millis(300), |_| false);
        let v = b.wb.view(false);
        let shown = v.engine.secondary.unwrap();
        assert_eq!((shown.mismatch, shown.analysing), (Some(reason), false), "{secondary} on {record}");
        assert_eq!(v.engine.mismatch, None, "{foreground} fits {record}");
        assert!(v.engine.analysing, "{foreground} goes on");
        b.finish();
    }
}

/// The service's list of models names only Go weights (as the live service's `query-server`
/// does): a refresh keeps renju, which the service starts without listing it, and the engine
/// starts with it; bigboard and caro (the service has no file for them) and Go weights resolve
/// against the list exactly as before.
#[test]
fn renju_survives_a_service_list_of_go_weights_only() {
    let catalog = Catalog::from_server(&json!({
        "serverVersion": "8.0.1",
        "defaultKataWeight": "10b512t",
        "supportKataWeights": ["10b384t", "10b512t", "11b768t"],
    }))
    .unwrap();
    for (asked, kept) in [("renju", "renju"), ("RENJU", "renju"), ("Freestyle", "freestyle"), ("standard", "standard")] {
        assert_eq!(catalog.resolve_args(&args(asked)), args(kept), "{asked}");
    }
    // Unlisted and not started by the service: its default, like any retired weight.
    for asked in ["bigboard", "caro", "28bnbt", "gomoku-exp-0412"] {
        assert_eq!(catalog.resolve_args(&args(asked)), args("10b512t"), "{asked}");
    }
    assert_eq!(catalog.resolve_args(&args("10B384T")), args("10b384t"));

    let s = service();
    let mut b = s.bench();
    b.open(RENJU_15);
    let settings = CloudSettings {
        provider: Provider::Zhizi,
        identifier: "fixture-account".into(),
        args: catalog.resolve_args(&args("renju")),
        catalog,
        ..CloudSettings::default()
    };
    b.wb.activate_cloud(b.wb.cloud_ticket(), settings, true).unwrap();
    settled(&mut b, &s, |_, s| analysing(s));
    let starts = s.starts();
    assert!(starts[0].contains("--engine-type gomoku") && starts[0].contains("--kata-weight renju"), "{starts:?}");
    assert_eq!(zhizi_entry(&b.wb).engine_category(), EngineCategory::Gomoku);
    assert_eq!(b.wb.view(false).engine.mismatch, None);
    b.finish();
}

/// The service has no file for the weight (`err:no_weight_file` after `ready`, then it closes):
/// the start fails once, naming the weight, and is not rebuilt; nothing of 智子 is left running,
/// so 断开智子引擎 is free. A Go start is answered the same way; the answer counts on stderr and
/// in the live service's shape, on stdout.
#[test]
fn a_weight_the_service_has_no_file_for_fails_the_start_once() {
    for on_stdout in [false, true] {
        for (record, weight) in [(CARO_15, "caro"), (GO_19, "40b")] {
            let s = service_missing(&["caro", "40b"], on_stdout);
            let mut b = s.bench();
            b.open(record);
            activate(&mut b, weight);
            assert!(
                b.pump_until(Duration::from_secs(10), |wb| wb.view(false).engine.down.is_some()),
                "{weight} on_stdout={on_stdout}: {:?}",
                s.starts()
            );
            // Long enough for a rebuilt session to have connected again.
            b.pump_until(Duration::from_millis(1500), |_| false);
            let down = b.wb.view(false).engine.down.unwrap();
            assert_eq!(
                down.reason,
                DownReason::Cloud { failure: CloudStartFailure::MissingWeight { weight: weight.into() } },
                "{weight} on_stdout={on_stdout}"
            );
            assert_eq!((s.starts().len(), s.connections()), (1, 1), "{weight} on_stdout={on_stdout}: one start, no reconnect");
            assert!(b.wb.view(false).engine.foreground.is_none(), "{weight} on_stdout={on_stdout}");
            assert_eq!(b.wb.disconnect_zhizi(), ZhiziConnection::Disconnected, "{weight} on_stdout={on_stdout}");
            b.finish();
        }
    }
}

/// 闪电分析 borrowing the 智子 engine, its weight `renju`: the rule changed to 无禁手 between two
/// of its searches leaves the weight not for the record, and from then on the engine searches
/// nothing more for the run, which ends with that reason; nothing of it is stored. The rule back,
/// 闪电分析 borrows the engine again.
#[test]
fn a_rule_the_borrowed_weight_is_not_for_ends_a_flash_analysis_mid_run() {
    let s = service();
    let mut b = s.bench();
    b.open("(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi];B[ih];W[ii];B[jh];W[gh])");
    activate(&mut b, "renju");
    settled(&mut b, &s, |_, s| analysing(s));
    let searches = |s: &Service| s.latest().iter().filter(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")).count();
    let rule = |b: &mut Bench, rule| {
        let document = b.wb.document().id;
        b.wb.edit(EditCommand::ApplyGomokuRules { document, rule, draw_bias: 0 }).unwrap();
    };
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(b.pump_until(Duration::from_secs(10), |_| searches(&s) >= 2), "{:?}", s.latest());
    rule(&mut b, GomokuRule::Freestyle);
    let at = searches(&s);
    let mut outcome = None;
    assert!(
        b.pump_until(Duration::from_secs(10), |wb| {
            let v = wb.view(false);
            outcome = outcome.take().or(v.flash_outcome);
            v.flash.is_none()
        }),
        "{:?}",
        s.latest()
    );
    b.pump_until(Duration::from_millis(500), |_| false);
    assert_eq!(searches(&s), at, "{:?}", s.latest());
    assert!(
        matches!(&outcome, Some(lizzie_core::api::FlashOutcome::Failed { message_key, .. }) if message_key == "product.zhiziWeightMismatchPaused"),
        "{outcome:?}"
    );
    assert_eq!(b.wb.view(false).problems.analyzed, 0);
    // Renju again: borrowed again.
    rule(&mut b, GomokuRule::Renju);
    settled(&mut b, &s, |wb, _| wb.view(false).engine.mismatch.is_none());
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(b.pump_until(Duration::from_secs(10), |_| searches(&s) > at), "{:?}", s.latest());
    b.finish();
}

/// 闪电分析 borrowing the 智子 engine (its weight `renju`) waits for the report on the last
/// position it asked about when the rule changes to 无禁手, which the weight is not for: the run
/// ends with that reason, as a change between two of its searches does, not as analysed in full.
/// Both an ordinary run (局部精析 of one move) and 整盘速览 of the one move left.
#[test]
fn a_rule_the_weight_is_not_for_while_the_last_report_is_awaited_ends_the_run_with_that_reason() {
    for overview in [false, true] {
        let s = service();
        let mut b = s.bench();
        b.open("(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi];B[ih];W[ii];B[jh];W[gh])");
        activate(&mut b, "renju");
        settled(&mut b, &s, |_, s| analysing(s));
        b.wb.toggle_analysis().unwrap();
        let rule = |b: &mut Bench, rule| {
            let document = b.wb.document().id;
            b.wb.edit(EditCommand::ApplyGomokuRules { document, rule, draw_bias: 0 }).unwrap();
        };
        let target = if overview {
            // Every move but the last analysed already: 整盘速览 asks about that one alone.
            assert_eq!(b.wb.start_flash_analysis(FlashTarget::MoveRange { start_move: 1, end_move: 6 }).unwrap(), Ok(true));
            assert!(b.pump_until(Duration::from_secs(10), |wb| wb.view(false).flash.is_none()), "{:?}", s.latest());
            b.pump_until(Duration::from_millis(300), |_| false);
            FlashTarget::WholeGame
        } else {
            FlashTarget::MoveRange { start_move: 3, end_move: 4 }
        };
        s.state.lock().unwrap().hold = true;
        assert_eq!(b.wb.start_flash_analysis(target).unwrap(), Ok(true));
        let run = b.wb.view(false).flash.unwrap();
        assert_eq!((run.borrowed, run.total), (true, 1), "overview={overview}");
        // The search is written and its report held.
        assert!(b.pump_until(Duration::from_secs(10), |_| !s.state.lock().unwrap().held.is_empty()), "{:?}", s.latest());
        b.pump_until(Duration::from_millis(300), |_| false);
        rule(&mut b, GomokuRule::Freestyle);
        s.state.lock().unwrap().release = true;
        let mut outcome = None;
        assert!(
            b.pump_until(Duration::from_secs(10), |wb| {
                let v = wb.view(false);
                outcome = outcome.take().or(v.flash_outcome);
                v.flash.is_none()
            }),
            "overview={overview}: {:?}",
            s.latest()
        );
        assert!(
            matches!(&outcome, Some(lizzie_core::api::FlashOutcome::Failed { message_key, .. }) if message_key == "product.zhiziWeightMismatchPaused"),
            "overview={overview}: {outcome:?}"
        );
        b.finish();
    }
}

/// 整盘速览 on the borrowed 智子 engine names the next position while a search runs. The rule
/// changed to one the `renju` weight is not for after that, before the search reached its visits:
/// when it does, the engine is not set up for the named position nor asked to search it, the run
/// ends with the reason and nothing is stored. The rule back, 闪电分析 borrows the engine again.
#[test]
fn a_rule_the_weight_is_not_for_withdraws_the_next_overview_position() {
    let s = service();
    let mut b = s.bench();
    b.open("(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi];B[ih];W[ii];B[jh];W[gh])");
    activate(&mut b, "renju");
    settled(&mut b, &s, |_, s| analysing(s));
    let searches = |s: &Service| s.latest().iter().filter(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")).count();
    let rule = |b: &mut Bench, rule| {
        let document = b.wb.document().id;
        b.wb.edit(EditCommand::ApplyGomokuRules { document, rule, draw_bias: 0 }).unwrap();
    };
    s.state.lock().unwrap().hold = true;
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(b.wb.view(false).flash.as_ref().is_some_and(|f| f.borrowed));
    // The first search is written and its report held: the next position is named meanwhile.
    assert!(b.pump_until(Duration::from_secs(10), |_| !s.state.lock().unwrap().held.is_empty()), "{:?}", s.latest());
    b.pump_until(Duration::from_millis(300), |_| false);
    assert_eq!(searches(&s), 1, "{:?}", s.latest());
    rule(&mut b, GomokuRule::Freestyle);
    let at = s.latest().len();
    // The search reaches its visits.
    s.state.lock().unwrap().release = true;
    let mut outcome = None;
    assert!(
        b.pump_until(Duration::from_secs(10), |wb| {
            let v = wb.view(false);
            outcome = outcome.take().or(v.flash_outcome);
            v.flash.is_none()
        }),
        "{:?}",
        s.latest()
    );
    b.pump_until(Duration::from_millis(500), |_| false);
    let after: Vec<String> = s.latest()[at..].to_vec();
    assert!(!after.iter().any(|c| c.starts_with("play") || c.contains("maxmoves")), "{after:?}");
    assert!(
        matches!(&outcome, Some(lizzie_core::api::FlashOutcome::Failed { message_key, .. }) if message_key == "product.zhiziWeightMismatchPaused"),
        "{outcome:?}"
    );
    assert_eq!(b.wb.view(false).problems.analyzed, 0);
    // Renju again: borrowed again.
    {
        let mut st = s.state.lock().unwrap();
        st.hold = false;
        st.held.clear();
    }
    rule(&mut b, GomokuRule::Renju);
    settled(&mut b, &s, |wb, _| wb.view(false).engine.mismatch.is_none());
    let at = searches(&s);
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(b.pump_until(Duration::from_secs(10), |_| searches(&s) > at + 1), "{:?}", s.latest());
    b.finish();
}

/// 整盘速览 going on to a position more than eight moves ahead (局部精析 analysed the ones between)
/// replays the moves to it and writes its search once they are answered. The rule changed to one
/// the `renju` weight is not for while the replay waits for its answers: once they arrive the
/// search is not written, the run ends with the reason and nothing is stored. The rule back,
/// 闪电分析 borrows the engine again.
#[test]
fn a_rule_the_weight_is_not_for_withdraws_a_search_waiting_for_its_replay() {
    let s = service();
    let mut b = s.bench();
    b.open("(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[aa];W[ob];B[cc];W[od];B[ee];W[of];B[gg];W[oh];B[ii];W[oj];B[kk])");
    activate(&mut b, "renju");
    settled(&mut b, &s, |_, s| analysing(s));
    let searches = |s: &Service| s.latest().iter().filter(|c| c.starts_with("kata-analyze") && c.contains("maxmoves")).count();
    let held = |s: &Service| s.state.lock().unwrap().held.len();
    let release = |s: &Service| s.state.lock().unwrap().release = true;
    let rule = |b: &mut Bench, rule| {
        let document = b.wb.document().id;
        b.wb.edit(EditCommand::ApplyGomokuRules { document, rule, draw_bias: 0 }).unwrap();
    };
    // The foreground engine's own analysis paused: only the flash analyses store results. 局部精析
    // of moves 2–11 then leaves moves 1 and 11 without one.
    b.wb.toggle_analysis().unwrap();
    assert!(b.wb.view(false).engine.paused);
    let range = FlashTarget::MoveRange { start_move: 2, end_move: 11 };
    assert_eq!(b.wb.start_flash_analysis(range).unwrap(), Ok(true));
    assert!(b.pump_until(Duration::from_secs(10), |wb| wb.view(false).flash.is_none()), "{:?}", s.latest());
    b.pump_until(Duration::from_millis(300), |_| false);

    // Every move is answered only when the test releases it.
    s.state.lock().unwrap().hold_plays = true;
    let first = searches(&s);
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(
        b.pump_until(Duration::from_secs(10), |_| {
            if searches(&s) == first && held(&s) > 0 {
                release(&s);
            }
            searches(&s) > first
        }),
        "move 1 searched: {:?}",
        s.latest()
    );
    // Move 2 replaces `stop`; then the replay to move 11: eight unanswered moves.
    assert!(b.pump_until(Duration::from_secs(10), |_| held(&s) >= 1), "{:?}", s.latest());
    release(&s);
    assert!(b.pump_until(Duration::from_secs(10), |_| held(&s) >= 8), "{:?}", s.latest());
    b.pump_until(Duration::from_millis(300), |_| false);
    assert_eq!(searches(&s), first + 1, "{:?}", s.latest());
    rule(&mut b, GomokuRule::Freestyle);
    let mut outcome = None;
    b.pump_until(Duration::from_secs(10), |wb| {
        if held(&s) > 0 {
            release(&s);
        }
        let v = wb.view(false);
        outcome = outcome.take().or(v.flash_outcome);
        v.flash.is_none()
    });
    b.pump_until(Duration::from_millis(500), |_| false);
    assert_eq!(searches(&s), first + 1, "no search after the change: {:?}", s.latest());
    assert!(
        matches!(&outcome, Some(lizzie_core::api::FlashOutcome::Failed { message_key, .. }) if message_key == "product.zhiziWeightMismatchPaused"),
        "{outcome:?}"
    );
    assert!(b.wb.view(false).flash.is_none());
    assert_eq!(b.wb.view(false).problems.analyzed, 0);
    // Renju again: borrowed again.
    s.state.lock().unwrap().hold_plays = false;
    release(&s);
    rule(&mut b, GomokuRule::Renju);
    settled(&mut b, &s, |wb, _| wb.view(false).engine.mismatch.is_none());
    let at = searches(&s);
    assert_eq!(b.wb.start_flash_analysis(FlashTarget::WholeGame).unwrap(), Ok(true));
    assert!(b.pump_until(Duration::from_secs(10), |_| searches(&s) > at), "{:?}", s.latest());
    b.finish();
}
