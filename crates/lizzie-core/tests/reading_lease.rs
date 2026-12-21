use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::profile::EngineProfile;
use lizzie_core::engine::rules::KataRules;
use lizzie_core::engine::runtime::{
    Bootstrap, EngineInput, EngineIo, Engines, InstanceId, Launcher, LeaseAvailability, LeaseFailure,
    ReadingPermit, RuntimeEvent, SearchRegion, Target,
};
use lizzie_core::formats::sgf;
use lizzie_core::record::{GameType, Point, Stone, ROOT};

const COMMANDS: &str = "name\nversion\nlist_commands\nboardsize\nrectangular_boardsize\nkomi\nget_komi\nclear_board\nset_position\nplay\nundo\nkata-get-rules\nkata-set-rules\nkata-get-param\nkata-set-param\nkata-analyze\nstop";
const KO: &str = "(;SZ[5:4]KM[5.5]C[private fixture]AB[ab][ba][cb]AW[bb][ac][cc][bd]PL[B];B[ea];W[];B[bc])";
const B3: Point = Point { x: 1, y: 1 };
const B2: Point = Point { x: 1, y: 2 };
const D2: Point = Point { x: 3, y: 2 };

type Queued = (String, Option<ReadingPermit>);

#[derive(Clone, Default)]
struct Wire(Arc<Mutex<VecDeque<Queued>>>);

impl Launcher for Wire {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Ok(Box::new(self.clone()))
    }
}

impl EngineIo for Wire {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().push_back((line.to_owned(), None));
        Ok(())
    }

    fn send_reading(&mut self, line: &str, permit: &ReadingPermit) -> std::io::Result<()> {
        self.0.lock().unwrap().push_back((line.to_owned(), Some(permit.clone())));
        Ok(())
    }

    fn terminate(self: Box<Self>) {}
}

struct Receiver {
    wire: Wire,
    runtime: Engines,
    id: InstanceId,
    rules: String,
    ignore_history: bool,
    komi: f64,
    events: Vec<RuntimeEvent>,
    now: Instant,
}

impl Receiver {
    fn new(version: &str) -> Self {
        Self::with_commands(version, COMMANDS)
    }

    fn with_commands(version: &str, commands: &str) -> Self {
        let wire = Wire::default();
        let mut runtime = Engines::new(Box::new(wire.clone()), Vec::new());
        let profile = EngineProfile {
            id: "reading-test".into(),
            command: "katago gtp -override-config reportAnalysisWinratesAs=BLACK".into(),
            ..Default::default()
        };
        let id = runtime.start(&profile, Bootstrap {
            komi: 7.5, game_type: GameType::Go, draw_bias: 0, rules: None,
            pda: None, wrn: None, pda_side: None, leela_options: Vec::new(), custom_pda: Default::default(),
        }).unwrap();
        runtime.set_foreground(Some(id), false);
        let mut peer = Self {
            wire, runtime, id, rules: rules("chinese"), ignore_history: true,
            komi: 7.5,
            events: Vec::new(), now: Instant::now(),
        };
        for _ in 0..40 {
            let Some((n, command)) = peer.next() else { return peer; };
            match command.as_str() {
                "version" => peer.reply(n, true, version),
                "list_commands" => peer.reply(n, true, commands),
                _ => peer.answer(n, &command),
            }
        }
        panic!("engine bootstrap did not settle");
    }

    fn next(&self) -> Option<(u64, String)> {
        let mut wire = self.wire.0.lock().unwrap();
        let line = loop {
            let (line, permit) = wire.pop_front()?;
            if permit.is_none_or(|permit| permit.allows()) { break line; }
        };
        let (n, command) = line.split_once(' ').unwrap();
        Some((n.parse().unwrap(), command.into()))
    }

    fn expect(&self, command: &str) -> u64 {
        let (n, sent) = self.next().expect("a command was sent");
        assert_eq!(sent, command);
        n
    }

    fn input(&mut self, line: &str) {
        self.events.extend(self.runtime.input(self.id, EngineInput::Stdout(line.into()), self.now));
    }

    fn reply(&mut self, n: u64, ok: bool, body: &str) {
        self.input(&format!("{}{n} {body}", if ok { '=' } else { '?' }));
        self.input("");
    }

    fn answer(&mut self, n: u64, command: &str) {
        if let Some(value) = command.strip_prefix("kata-set-rules ") {
            self.rules = value.into();
        }
        if let Some(value) = command.strip_prefix("kata-set-param analysisIgnorePreRootHistory ") {
            self.ignore_history = value == "true";
        }
        if let Some(value) = command.strip_prefix("komi ") {
            self.komi = value.parse().unwrap();
        }
        let body = match command {
            "name" => "KataGo".to_owned(),
            "kata-get-rules" => self.rules.clone(),
            "get_komi" => self.komi.to_string(),
            "kata-get-param analysisIgnorePreRootHistory" => self.ignore_history.to_string(),
            c if c.starts_with("kata-get-param ") => "0".into(),
            _ => String::new(),
        };
        self.reply(n, true, &body);
    }

    fn ack(&mut self, command: &str) {
        let n = self.expect(command);
        self.answer(n, command);
    }

    fn borrow(&mut self) -> u64 {
        let lease = self.runtime.begin_lease().unwrap();
        self.ack("stop");
        self.ack("kata-get-rules");
        assert!(self.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseReady { lease: id } if *id == lease)));
        self.events.clear();
        lease
    }

    fn ready_to_read(&mut self, lease: u64, position: &Target) -> u64 {
        assert!(self.runtime.lease_reading(lease, position, &[D2, B2, B3], Some("japanese")));
        self.finish_reading_setup()
    }

    fn ready_to_read_at(&mut self, lease: u64, position: &Target, visits: u32) -> u64 {
        assert!(self.runtime.lease_reading_at(lease, position, &[D2, B2, B3], Some("japanese"), visits));
        self.finish_reading_setup()
    }

    fn finish_reading_setup(&mut self) -> u64 {
        self.ack("kata-get-param analysisIgnorePreRootHistory");
        self.ack("kata-set-param analysisIgnorePreRootHistory false");
        self.ack(&format!("kata-set-rules {}", rules("japanese")));
        self.ack("kata-get-rules");
        self.ack("rectangular_boardsize 5 4");
        self.ack("clear_board");
        self.ack("komi 5.5");
        self.ack("get_komi");
        self.ack("set_position B B4 B A3 W B3 B C3 W A2 W C2 W B1");
        let first = self.expect("play B E4");
        let pass = self.expect("play W pass");
        let play = self.expect("play B B2");
        self.reply(first, true, "");
        self.reply(pass, true, "");
        assert!(self.next().is_none(), "no query until the entire replay is accepted");
        self.reply(play, true, "");
        self.expect("kata-analyze W 10 maxmoves 4 rootInfo true movesOwnership true allow B B3,B2,D2 7 allow W B3,B2,D2 7")
    }
}

fn target(doc: u64, text: &str) -> Target {
    let record = sgf::read(text).unwrap();
    Target {
        doc, node: record.line_end(ROOT), komi: record.info.komi, record: Arc::new(record),
        draw_bias: 0, rules: None, rules_rev: 0,
    }
}

fn rules(name: &str) -> String {
    KataRules::preset(name).unwrap().to_gtp_argument()
}

#[test]
fn reading_replays_the_position_streams_reports_and_releases_to_the_latest_paused_wish() {
    let mut peer = Receiver::new("1.16.4");
    assert!(peer.runtime.reading_capable(peer.id));
    let original = target(1, "(;SZ[9]KM[7.5])");
    peer.runtime.want(Some(original), false);
    for command in ["boardsize 9", "clear_board", "komi 7.5"] { peer.ack(command); }
    let region = SearchRegion { allow: true, points: vec![Point { x: 0, y: 0 }], until_move: 4 };
    peer.runtime.set_search(Some(region), None);
    peer.runtime.want(Some(target(2, "(;SZ[9]KM[6.5];B[bb];W[dd])")), false);
    for command in ["boardsize 9", "clear_board", "komi 6.5", "play B B8", "play W D6"] { peer.ack(command); }
    peer.runtime.want(Some(target(3, "(;SZ[9]KM[6.5];B[bb];W[dd])")), true);
    for command in ["boardsize 9", "clear_board", "komi 6.5", "play B B8", "play W D6"] { peer.ack(command); }
    let (ordinary_id, ordinary) = peer.next().unwrap();
    assert!(ordinary.starts_with("kata-analyze B ") && ordinary.contains("allow b A9 4") && !ordinary.contains("maxmoves"));
    peer.input(&format!("={ordinary_id}"));
    let lease = peer.runtime.begin_lease().unwrap();
    peer.input("");
    peer.ack("stop");
    peer.ack("kata-get-rules");
    let position = target(4, KO);
    let n = peer.ready_to_read(lease, &position);
    peer.events.clear();
    peer.input(&format!("={n}"));
    let ownership = "0.5 ".repeat(20);
    let malformed = "0.1 ".repeat(21);
    peer.input(&format!("info move D2 visits 80 winrate 0.27 order 0 pv D2 B3 Q20 E4 movesOwnership {ownership}info move B3 visits 20 isSymmetryOf D2 order 1 pv B3 movesOwnership {malformed}rootInfo visits 100"));
    let [RuntimeEvent::LeaseReading { lease: owner, line }] = peer.events.as_slice() else { panic!("only a reading report was expected: {:?}", peer.events); };
    assert_eq!(*owner, lease);
    assert_eq!(line.root_visits, Some(100));
    assert_eq!(line.candidates[0].pv, [Some(D2), Some(B3)]);
    assert_eq!(line.candidates[0].ownership.as_deref(), Some(&[-0.5; 20][..]));
    assert_eq!(line.candidates[0].winrate, 27.0); // Other original stats are not normalized.
    assert!(line.candidates[1].is_symmetry && line.candidates[1].ownership.is_none());
    peer.input("info move D2 visits 1400 order 0 pv D2");
    assert!(peer.next().is_none(), "candidate visits do not replace the root budget");
    peer.input("info move D2 visits 999 order 0 pv D2 rootInfo visits 1003");
    let budget_stop = peer.expect("stop");
    peer.reply(budget_stop, true, "");
    assert!(!peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseResult { .. })));
    peer.input(""); // The numbered stop receipt may arrive before the stream boundary.
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseResult {
        lease: owner, doc: 4, to_play: Stone::White, line, ..
    } if *owner == lease && line.root_visits == Some(1003))));
    assert!(!peer.events.iter().any(|event| matches!(event, RuntimeEvent::Analysis { .. })));
    assert!(!peer.runtime.lease_reading(lease, &position, &[D2], None));

    let latest = target(5, "(;SZ[9]KM[6.5];B[cc];W[dd])");
    peer.runtime.want(Some(latest.clone()), false);
    assert!(peer.next().is_none(), "the seat wish cannot interrupt the lease");
    peer.runtime.end_lease(lease);
    peer.ack("stop");
    for command in ["kata-set-param analysisIgnorePreRootHistory true", &format!("kata-set-rules {}", rules("chinese")),
        "boardsize 9", "clear_board", "komi 6.5", "play B C7", "play W D6", "name"] { peer.ack(command); }
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseEnded { lease: owner, failure: None } if *owner == lease)));
    assert!(peer.runtime.holds_wish(peer.id));
    assert!(peer.next().is_none(), "handback preserves pause");
    peer.runtime.want(Some(latest), true);
    peer.expect(&ordinary);
}

#[test]
fn reading_uses_each_exact_root_visit_target_and_accepts_overshoot() {
    let position = target(1, KO);
    for visits in [1_000, 5_000, 20_000, 50_000, 100_000] {
        let mut peer = Receiver::new("1.16.4");
        let lease = peer.borrow();
        for invalid in [0, 999, 5_001, 100_001, u32::MAX] {
            assert!(!peer.runtime.lease_reading_at(lease, &position, &[D2], None, invalid));
        }
        assert!(peer.next().is_none(), "invalid budgets must not send setup");

        let n = peer.ready_to_read_at(lease, &position, visits);
        peer.input(&format!("={n}"));
        peer.input(&format!("info move D2 visits 20 pv D2 rootInfo visits {}", visits - 1));
        assert!(peer.next().is_none(), "search stopped below {visits}");
        let reported = u64::from(visits) + 3;
        peer.input(&format!("info move D2 visits 20 pv D2 rootInfo visits {reported}"));
        let budget_stop = peer.expect("stop");
        peer.input("");
        peer.reply(budget_stop, true, "");
        assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseResult {
            lease: owner, line, ..
        } if *owner == lease && line.root_visits == Some(reported))));
        assert!(peer.next().is_none(), "there must be only one query");
    }
}

#[test]
fn cloud_reading_submits_each_exact_budget_in_one_query() {
    let commands = format!("{COMMANDS}\nlizzie-reading-capability\nlizzie-reading-analyze");
    let position = target(1, "(;SZ[5:4]KM[5.5]AB[aa])");
    for visits in [1_000, 5_000, 20_000, 50_000, 100_000] {
        let mut peer = Receiver::with_commands("1.16.4", &commands);
        let lease = peer.borrow();
        assert!(peer.runtime.lease_reading_at(lease, &position, &[D2], None, visits));
        for command in ["lizzie-reading-capability", "rectangular_boardsize 5 4", "clear_board",
            "komi 5.5", "set_position B A4"] { peer.ack(command); }
        let n = peer.expect(&format!("lizzie-reading-analyze B D2 {visits}"));
        peer.input(&format!("={n}"));
        peer.input(&format!("info move D2 visits 20 pv D2 rootInfo visits {visits}"));
        let budget_stop = peer.expect("stop");
        peer.input("");
        peer.reply(budget_stop, true, "");
        assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseResult {
            lease: owner, line, ..
        } if *owner == lease && line.root_visits == Some(u64::from(visits)))));
        assert!(peer.next().is_none(), "there must be only one query");
    }
}

#[test]
fn manual_deep_reading_remains_active_past_30_seconds_and_returns_on_stop() {
    let mut peer = Receiver::new("1.16.4");
    peer.runtime.want(Some(target(1, "(;SZ[9]KM[7.5];B[aa])")), false);
    for command in ["boardsize 9", "clear_board", "komi 7.5", "play B A9"] { peer.ack(command); }
    let lease = peer.borrow();
    let n = peer.ready_to_read_at(lease, &target(2, KO), 100_000);
    peer.input(&format!("={n}"));
    for visits in [1_000, 2_000, 3_000, 4_000, 5_000, 6_000] {
        peer.now += Duration::from_secs(6);
        peer.events.extend(peer.runtime.tick(peer.now));
        peer.input(&format!("info move D2 visits 20 pv D2 B3 rootInfo visits {visits}"));
        assert!(peer.next().is_none(), "active manual search must not stop before its budget");
    }
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseReading {
        lease: owner, line,
    } if *owner == lease && line.root_visits == Some(6_000) && line.candidates[0].pv == [Some(D2), Some(B3)])));
    peer.events.clear();

    peer.runtime.end_lease(lease);
    let stop = peer.expect("stop");
    peer.input("info move D2 visits 50000 pv D2 rootInfo visits 100001");
    peer.input("");
    peer.reply(stop, true, "");
    for command in ["stop", "kata-set-param analysisIgnorePreRootHistory true",
        &format!("kata-set-rules {}", rules("chinese")), "boardsize 9", "clear_board", "komi 7.5",
        "play B A9", "name"] { peer.ack(command); }
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseEnded { lease: owner, failure: None } if *owner == lease)));
    assert!(!peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseReading { .. } | RuntimeEvent::LeaseResult { .. })));
    assert!(peer.runtime.holds_wish(peer.id));
    assert!(peer.next().is_none(), "handback preserves pause");
}

#[test]
fn reading_rejects_a_ko_only_region_and_unreproducible_history_before_setup() {
    let mut peer = Receiver::new("1.16.4");
    let lease = peer.borrow();
    let position = target(1, KO);
    for points in [&[][..], &[B3][..], &[B2][..], &[Point { x: 5, y: 0 }][..]] {
        assert!(!peer.runtime.lease_reading(lease, &position, points, None));
        assert!(peer.next().is_none());
    }
    for sgf in ["(;SZ[5:4];B[bc];AW[ba])", "(;SZ[5:4];B[bc];PL[B])", "(;SZ[5:4];B[];W[])"] {
        assert!(!peer.runtime.lease_reading(lease, &target(1, sgf), &[D2], None));
        assert!(peer.next().is_none());
    }
    assert!(!peer.runtime.lease_reading(lease, &position, &[D2], Some("{\"ko\":\"SIMPLE\"}")));
    assert!(peer.next().is_none());
    assert!(!Receiver::new("1.16.3").runtime.reading_capable(peer.id));
}

#[test]
fn reading_never_searches_after_refused_rules_and_a_failed_handback_quarantines_the_engine() {
    let mut peer = Receiver::new("1.16.4");
    let lease = peer.borrow();
    assert!(peer.runtime.lease_reading(lease, &target(1, KO), &[D2], Some("japanese")));
    peer.ack("kata-get-param analysisIgnorePreRootHistory");
    peer.ack("kata-set-param analysisIgnorePreRootHistory false");
    let n = peer.expect(&format!("kata-set-rules {}", rules("japanese")));
    // A successful set is not enough: this peer kept its old rules.
    peer.reply(n, true, "");
    peer.ack("kata-get-rules");
    assert!(peer.next().is_none());
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseSearchFailed { lease: owner } if *owner == lease)));
    peer.runtime.end_lease(lease);
    peer.ack("stop");
    let restore = peer.expect("kata-set-param analysisIgnorePreRootHistory true");
    peer.reply(restore, false, "refused");
    peer.ack(&format!("kata-set-rules {}", rules("chinese")));
    peer.ack("name");
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseEnded { lease: owner, failure: Some(LeaseFailure::RestoreFailed) } if *owner == lease)));
    assert_eq!(peer.runtime.lease_availability(), LeaseAvailability::EngineStateUnrestored);
    assert!(!peer.runtime.reading_capable(peer.id));
}

#[test]
fn reading_requires_the_engine_to_confirm_effective_komi() {
    let mut peer = Receiver::new("1.16.4");
    let lease = peer.borrow();
    assert!(peer.runtime.lease_reading(lease, &target(1, KO), &[D2], None));
    for command in ["kata-get-param analysisIgnorePreRootHistory", "kata-set-param analysisIgnorePreRootHistory false",
        "rectangular_boardsize 5 4", "clear_board", "komi 5.5"] { peer.ack(command); }
    let query = peer.expect("get_komi");
    peer.reply(query, true, "7.5");
    assert!(peer.next().is_none());
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseSearchFailed { lease: owner } if *owner == lease)));
}

#[test]
fn deep_reading_ignores_late_reports_after_root_visits_stall() {
    let mut peer = Receiver::new("1.16.4");
    let lease = peer.borrow();
    let n = peer.ready_to_read_at(lease, &target(1, KO), 20_000);
    peer.input(&format!("={n}"));
    peer.input("info move D2 visits 20 pv D2 rootInfo visits 21");
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseReading { .. })));
    peer.now += Duration::from_secs(6);
    peer.input("info move D2 visits 20 pv D2 rootInfo visits 21");
    assert!(peer.next().is_none());
    peer.events.clear();
    peer.now += Duration::from_secs(3);
    peer.events.extend(peer.runtime.tick(peer.now));
    let stop = peer.expect("stop");
    peer.input("info move D2 visits 20100 pv D2 rootInfo visits 20101");
    peer.input("");
    peer.reply(stop, true, "");
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseSearchFailed { .. })));
    assert!(!peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseReading { .. } | RuntimeEvent::LeaseResult { .. })));
}

#[test]
fn reading_switch_drains_before_disconnect() {
    let mut peer = Receiver::new("1.16.4");
    let lease = peer.borrow();
    let n = peer.ready_to_read(lease, &target(1, KO));
    peer.input(&format!("={n}"));
    peer.runtime.set_foreground(None, false);
    let stop = peer.expect("stop");
    assert!(peer.runtime.lease_alive(lease));
    peer.input("");
    peer.reply(stop, true, "");
    assert!(!peer.events.iter().any(|e| matches!(e, RuntimeEvent::LeaseResult { .. })));
}


#[test]
fn reading_unsupported_probe_disables_instance() {
    let mut peer = Receiver::with_commands("1.16.4", &format!("{COMMANDS}\nlizzie-reading-capability\nlizzie-reading-analyze"));
    let lease = peer.borrow();
    assert!(peer.runtime.lease_reading(lease, &target(1, KO), &[D2], Some("japanese")));
    let probe = peer.expect("lizzie-reading-capability");
    peer.reply(probe, false, "restricted cloud reading is not supported");
    assert!(!peer.runtime.reading_capable(peer.id));
}

#[test]
fn reading_skip_drops_queued_history_and_restores_only_the_seat_position() {
    let mut peer = Receiver::new("1.16.4");
    peer.runtime.want(Some(target(81, "(;SZ[9]KM[7.5];B[aa])")), false);
    for command in ["boardsize 9", "clear_board", "komi 7.5", "play B A9"] { peer.ack(command); }
    let lease = peer.borrow();
    assert!(peer.runtime.lease_reading(lease, &target(82, KO), &[D2], None));
    for command in ["kata-get-param analysisIgnorePreRootHistory", "kata-set-param analysisIgnorePreRootHistory false",
        "rectangular_boardsize 5 4", "clear_board", "komi 5.5", "get_komi", "set_position B B4 B A3 W B3 B C3 W A2 W C2 W B1"] {
        peer.ack(command);
    }
    let (first, command) = peer.next().unwrap();
    assert_eq!(command, "play B E4");
    peer.runtime.end_lease(lease);
    peer.reply(first, true, ""); // An in-flight reply cannot unlock the remaining history.
    for command in ["stop", "kata-set-param analysisIgnorePreRootHistory true", "boardsize 9",
        "clear_board", "komi 7.5", "play B A9", "name"] { peer.ack(command); }
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseEnded { lease: owner, failure: None } if *owner == lease)));
    assert!(peer.runtime.holds_wish(peer.id));
    assert!(peer.next().is_none());
}

#[test]
fn reading_switch_drops_a_queued_search_even_if_the_original_seat_is_reselected() {
    let mut peer = Receiver::new("1.16.4");
    let lease = peer.borrow();
    assert!(peer.runtime.lease_reading(lease, &target(83, "(;SZ[9]KM[7.5]AB[aa])"), &[D2], None));
    for command in ["kata-get-param analysisIgnorePreRootHistory", "kata-set-param analysisIgnorePreRootHistory false",
        "boardsize 9", "clear_board", "komi 7.5", "get_komi", "set_position B A9"] { peer.ack(command); }
    peer.runtime.set_foreground(None, true);
    peer.runtime.set_foreground(Some(peer.id), true);
    // No search reached this peer, so there is no analysis stream boundary to wait for.
    for command in ["stop", "stop", "kata-set-param analysisIgnorePreRootHistory true", "name"] { peer.ack(command); }
    assert!(peer.events.iter().any(|event| matches!(event, RuntimeEvent::LeaseEnded { lease: owner, failure: None } if *owner == lease)));
    assert!(peer.next().is_none());
    peer.borrow(); // Handback still makes the original connection available for a new round.
}
