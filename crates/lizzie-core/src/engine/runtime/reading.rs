//! One original-position reading request on a borrowed foreground engine.

use std::collections::{HashSet, VecDeque};
use std::path::Path;

use super::{color_letter, gtp, play_command, Engines, Instance, InstanceId, LeaseStep, Phase, Prepared, Request, Target, LEASE_COMMANDS};
use crate::engine::rules::KataRules;
use crate::record::{GameRules, GameType, NodeKind, PlayRules, Point, Position, Stone};

pub(in crate::engine) const VISITS: u64 = 1_000;
pub(in crate::engine) const DEPTH: u8 = 7;
pub(in crate::engine) const CLOUD_COMMAND: &str = "lizzie-reading-analyze";

pub(super) fn reserved(command: &str) -> bool {
    command.split_whitespace().any(|word| word.eq_ignore_ascii_case(CLOUD_COMMAND) || word.eq_ignore_ascii_case(CLOUD_PROBE))
}

pub(super) const GET_HISTORY: &str = "kata-get-param analysisIgnorePreRootHistory";
pub(in crate::engine) const CLOUD_PROBE: &str = "lizzie-reading-capability";
pub(super) const KEEP_HISTORY: &str = "kata-set-param analysisIgnorePreRootHistory false";
pub(super) const RESTORE_HISTORY: &str = "kata-set-param analysisIgnorePreRootHistory true";

pub(in crate::engine) fn exact_komi(komi: f64) -> bool {
    (-150.0..=150.0).contains(&komi) && (komi * 2.0).fract() == 0.0
}

#[derive(Clone, Copy)]
pub(super) enum Perspective {
    Unknown,
    Root,
    Fixed(Stone),
}

impl Perspective {
    /// GTP does not expose this config parameter at runtime. Only use a known launch value;
    /// defaults in an unobserved config or values pulled in by includes are not evidence.
    pub(super) fn from_launch(spec: &gtp::LaunchSpec) -> Self {
        if spec.remote.is_some() || spec.cloud.is_some() {
            return Self::Unknown;
        }
        let setting = |line: &str| {
            let (key, value) = line.split_once('=')?;
            if key.trim() != "reportAnalysisWinratesAs" {
                return None;
            }
            Some(match value.trim().to_ascii_lowercase().as_str() {
                "b" | "black" => Self::Fixed(Stone::Black),
                "w" | "white" => Self::Fixed(Stone::White),
                "sidetomove" => Self::Root,
                _ => Self::Unknown,
            })
        };
        let mut config = None;
        let mut override_value = None;
        for pair in spec.args.windows(2) {
            match pair[0].as_str() {
                "-config" | "--config" => {
                    if config.is_some() {
                        config = Some(Err(()));
                    } else {
                        config = Some(Ok(&pair[1]));
                    }
                }
                "-override-config" | "--override-config" => {
                    for item in pair[1].split(',') {
                        override_value = setting(item).or(override_value);
                    }
                }
                _ => {}
            }
        }
        if let Some(value) = override_value {
            return value;
        }
        let Some(Ok(config)) = config else { return Self::Unknown };
        let Ok(config) = std::fs::read_to_string(spec.resolve(Path::new(config))) else { return Self::Unknown };
        let mut value = Self::Root; // KataGo's default when this explicit config omits the key.
        for line in config.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.starts_with('@') {
                return Self::Unknown;
            }
            value = setting(line).unwrap_or(value);
        }
        value
    }

    pub(super) fn ownership_sign(self, root: Stone) -> Option<f64> {
        match self {
            Self::Unknown => None,
            Self::Fixed(color) if color != root => Some(-1.0),
            _ => Some(1.0),
        }
    }
}

pub(super) struct Reading {
    pub rules: KataRules,
    pub perspective: Perspective,
    pub restore_history: bool,
    pub stream_ended: bool,
    pub stop_acked: bool,
}

impl Engines {
    pub(crate) fn reading_unsupported(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|inst| inst.reading_unsupported)
    }

    /// The caller separately checks whether this instance is the available foreground.
    pub fn reading_capable(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|inst| {
            inst.phase == Phase::Ready
                && inst.unrestored.is_none()
                && !inst.reading_unsupported
                && inst.supports_root_info()
                && LEASE_COMMANDS.iter().all(|command| inst.has(command))
                && ((inst.has(CLOUD_PROBE) && inst.has(CLOUD_COMMAND))
                    || (!inst.has(CLOUD_COMMAND) && inst.has("get_komi")
                        && inst.has("kata-get-param") && inst.has("kata-set-param")))
        })
    }

    /// Run one bounded local reading search, once after `LeaseReady`. Return false without
    /// writing any position if the history, rules, or geometry cannot be represented exactly.
    pub fn lease_reading(&mut self, lease: u64, target: &Target, points: &[Point], rules: Option<&str>) -> bool {
        let Some(l) = self.lease.as_ref().filter(|l| l.reading.is_none() && l.overview.is_none()) else { return false };
        let id = l.instance;
        if !self.lease_idle(lease) || self.foreground != Some(id) || !self.reading_capable(id) {
            return false;
        }
        let inst = self.get(id).unwrap();
        let Some(captured) = l.captured_rules.as_deref().and_then(KataRules::parse).filter(KataRules::reading_safe) else { return false };
        let requested = match rules {
            Some(text) => {
                let Some(rules) = KataRules::parse(text) else { return false };
                rules
            }
            None => target.rules.clone().unwrap_or_else(|| captured.clone()),
        };
        if target.rules.as_ref().is_some_and(|rules| *rules != requested) {
            return false;
        }
        let Some((mut setup, prepared)) = prepare(inst, target, points, &requested) else { return false };
        let rules_changed = requested != captured;
        if rules_changed {
            setup.push_front("kata-get-rules".into());
            setup.push_front(format!("kata-set-rules {}", requested.to_gtp_argument()));
        }
        let custom = inst.has(CLOUD_COMMAND);
        let perspective = if custom { Perspective::Root } else { inst.reading_perspective };
        if custom {
            setup.push_front(CLOUD_PROBE.into());
        } else {
            setup.push_front(KEEP_HISTORY.into());
            setup.push_front(GET_HISTORY.into());
        }
        let l = self.lease.as_mut().unwrap();
        l.reading = Some(Reading {
            rules: requested, perspective, restore_history: false, stream_ended: false, stop_acked: false,
        });
        l.step = LeaseStep::Setup;
        let ov = l.overview.get_or_insert_with(Default::default);
        ov.pending = setup;
        ov.prepared = Some(prepared);
        let mut events = Vec::new();
        self.lease_overview_pump(std::time::Instant::now(), &mut events);
        self.pending.append(&mut events);
        true
    }
}

fn prepare(inst: &Instance, target: &Target, points: &[Point], rules: &KataRules) -> Option<(VecDeque<String>, Prepared)> {
    let rec = &target.record;
    let size = rec.size;
    if rec.game_type() != GameType::Go || size.width == 0 || size.height == 0
        || size.width > 25 || size.height > 25 || !exact_komi(target.komi)
        || (size.width != size.height && !inst.has("rectangular_boardsize"))
        || points.is_empty() || points.iter().any(|&p| !size.contains(p))
    {
        return None;
    }
    let area: HashSet<Point> = points.iter().copied().collect();
    let to_play = rec.node(target.node).to_play;
    let path = rec.path_to(target.node);
    let first_move = path.iter().position(|&node| rec.node(node).kind.is_action()).unwrap_or(path.len());
    // Consecutive setup snapshots before any recorded move are a single initial position.
    let anchor = path[first_move.checked_sub(1)?];
    if !rules.reading_safe() {
        return None;
    }
    let ko = match rules.field("ko")?.as_str()? {
        "SIMPLE" => Ko::Simple,
        "POSITIONAL" => Ko::Positional,
        "SITUATIONAL" => Ko::Situational,
        _ => return None,
    };
    let play = PlayRules { allow_suicide: rules.field("suicide")?.as_bool()? };
    let mut position = rec.position(anchor);
    let mut next = rec.node(anchor).to_play;
    let mut history = History::new(ko, &position, next);
    let mut passed = false;
    let mut setup = VecDeque::new();
    let (w, h) = (size.width, size.height);
    setup.push_back(if w == h { format!("boardsize {w}") } else { format!("rectangular_boardsize {w} {h}") });
    setup.push_back("clear_board".into());
    setup.push_back(format!("komi {}", super::komi_text(target.komi)));
    if !inst.has(CLOUD_COMMAND) {
        setup.push_back("get_komi".into());
    }
    let mut placement = String::from("set_position");
    for (i, stone) in position.stones.iter().enumerate() {
        if let Some(stone) = stone {
            let point = Point { x: (i % w as usize) as u16, y: (i / w as usize) as u16 };
            use std::fmt::Write;
            write!(placement, " {} {}", color_letter(*stone), gtp::vertex(size, point)).unwrap();
        }
    }
    if placement != "set_position" {
        setup.push_back(placement);
    }
    for node in path.into_iter().skip(first_move) {
        let n = rec.node(node);
        if !n.setup.is_empty() {
            return None; // Re-anchoring here would discard existing moves and ko context.
        }
        match n.kind {
            NodeKind::Move { color, point } if color == next && size.contains(point) => {
                let played = history.play(&position, color, point, play)?;
                history.advance(position, &played, color.opposite());
                position = played;
                passed = false;
                next = color.opposite();
                setup.push_back(play_command(rec, node));
            }
            NodeKind::Pass { color } if color == next && !passed => {
                history.pass(&position, color.opposite());
                passed = true;
                next = color.opposite();
                setup.push_back(play_command(rec, node));
            }
            NodeKind::Snapshot | NodeKind::DummyPass => {}
            _ => return None,
        }
        if n.to_play != next {
            return None; // KataGo clears ko history if a new turn disagrees with the replay.
        }
    }
    if !area.iter().any(|&point| history.play(&position, to_play, point, play).is_some()) {
        return None;
    }
    let region = (0..h).flat_map(|y| (0..w).map(move |x| Point { x, y }))
        .filter(|point| area.contains(point))
        .map(|point| gtp::vertex(size, point))
        .collect::<Vec<_>>().join(",");
    let player = color_letter(to_play);
    let command = if inst.has(CLOUD_COMMAND) {
        format!("{CLOUD_COMMAND} {player} {region}")
    } else {
        format!("kata-analyze {player} 10 maxmoves {} rootInfo true movesOwnership true allow B {region} {DEPTH} allow W {region} {DEPTH}", area.len() + 1)
    };
    Some((setup, Prepared {
        command,
        request: Request { key: target.key(), to_play, size, started: std::time::Instant::now() },
        target_visits: VISITS,
    }))
}

#[derive(Clone, Copy)]
enum Ko { Simple, Positional, Situational }

struct History {
    ko: Ko,
    before: Option<Vec<Option<Stone>>>,
    seen: HashSet<(Vec<Option<Stone>>, Option<Stone>)>,
}

impl History {
    fn new(ko: Ko, start: &Position, next: Stone) -> Self {
        let mut history = Self { ko, before: None, seen: HashSet::new() };
        history.remember(start, next);
        history
    }

    fn remember(&mut self, pos: &Position, next: Stone) {
        if !matches!(self.ko, Ko::Simple) {
            self.seen.insert((pos.stones.clone(), matches!(self.ko, Ko::Situational).then_some(next)));
        }
    }

    fn play(&self, pos: &Position, color: Stone, point: Point, play: PlayRules) -> Option<Position> {
        let next = GameRules::Go.try_play(pos, self.before.as_deref(), color, point, play)?;
        // Probe using the new stones without cloning them for each legal move check.
        let key = (next.stones, matches!(self.ko, Ko::Situational).then_some(color.opposite()));
        (!self.seen.contains(&key)).then(|| Position { stones: key.0, ..next })
    }

    fn advance(&mut self, prev: Position, next: &Position, to_play: Stone) {
        if matches!(self.ko, Ko::Simple) {
            self.before = Some(prev.stones);
        }
        self.remember(next, to_play);
    }

    fn pass(&mut self, pos: &Position, next: Stone) {
        self.before = None;
        self.remember(pos, next);
    }
}
