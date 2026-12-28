//! Engine-versus-engine matches: one writer for acceptance, turns, retirement and batch succession.
//! Runtime reservations own processes; every document mutation uses apply_edit/edit_document.
mod parameters;
mod rules;
mod saving;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{SaveJob, Workbench};
use crate::api::*;
use crate::engine::profile::EngineProfile;
use crate::engine::runtime::{Bootstrap, GenmoveReply, InstanceId, LeaseFailure, LeelaOption, Phase, RuntimeEvent};
use crate::record::{DocumentEdit, DrawReason, GameRecord, GameType, NodeId, NodeKind, Point, RecordFormat, RuleResult, Stone, ROOT};
use crate::settings::{MatchIdentity, MatchSettings, MatchTimeMode};

/// EngineManager.java:77–78,3385–3436: shared readiness/setup deadline.
const MATCH_STARTUP: Duration = Duration::from_secs(180);
/// EngineManager.restoreMatchRulesSide waits 30 seconds before reporting unrestored.
const MATCH_RETIRE: Duration = Duration::from_secs(30);

struct Turn {
    request: u64,
    game: u64,
    seat: u64,
    doc: u64,
    node: NodeId,
    stamp: u64,
    side: Stone,
    started: Instant,
}
struct Participant {
    /// The entry's identity: the list is grouped by 引擎类别 and an entry identified during the
    /// match moves, so a position would name another entry.
    profile: String,
    instance: InstanceId,
    reservation: u64,
    name: String,
    entry_name: String,
    start_failure: Option<&'static str>,
    restoring: bool,
    setup: bool,
    rules: rules::SideRules,
    awaiting: Vec<u64>,
    captures: Vec<(u64, String)>,
    /// Commands undoing the game's parameter changes; its rules are `rules.handback()`.
    restore: Vec<String>,
    released: bool,
    resign_count: u32,
    seconds: f64,
    clock: Option<crate::play::EngineClock>,
    visits: f64,
    pda: Option<f64>,
    wrn: Option<f64>,
}
struct Run {
    id: u64,
    game: u64,
    doc: u64,
    rules_consent: bool,
    phase: MatchPhase,
    settings: MatchSettings,
    /// The name of `settings.rules` in the display language, which the rules consent names as
    /// the target (`MatchRuleOption.displayName`, else 自定义); the rules stay the run's.
    rules_target_name: String,
    values: MatchSessionSettings,
    sides: [Participant; 2],
    first_is_black: bool,
    ordinal: u32,
    completed: u32,
    limit: u32,
    score: MatchScoreView,
    total_seconds: [f64; 2],
    previous: [Option<NodeAnalysisView>; 2],
    /// The latest recorded engine-game summary without its move time (document, node, text):
    /// the pane shows it while the next position has no result yet, with the live move time.
    recorded: Option<(u64, NodeId, String)>,
    opening_scores: Vec<(u32, MatchScoreView)>,
    opening: Option<usize>,
    /// 加载开局 开局库 on a Gomoku record (when not SGF 文件…): the games start from its openings.
    library: Option<std::sync::Arc<crate::openings::OpeningLibrary>>,
    fixed: Option<(GameRecord, NodeId)>,
    turn: Option<Turn>,
    next_request: u64,
    manual: bool,
    play_now: bool,
    stop_batch: bool,
    /// The ending game's engines are being given back (or are back): a restore of the batch's
    /// parameters now waits until they are and takes them again (`match_finish_batch`).
    handing_back: bool,
    image_pending: bool,
    sgf_ticket: Option<u64>,
    summary_ticket: Option<u64>,
    saved_record: bool,
    save_failures: MatchSaveFailures,
    next_game: Option<Instant>,
    started: Instant,
    setup_deadline: Option<Instant>,
    folder: PathBuf,
    timestamp: String,
    outcome: Option<MatchOutcomeView>,
    komi_pending: Option<f64>,
    komi_in_flight: Option<f64>,
    komi_awaiting: Vec<(u64, u64)>,
    /// Participants that ended unexpectedly (profile id, whether it held the foreground seat):
    /// restarted once the match is retired (EngineManager.java:5403-5506, 8845-9093), or replaced
    /// by their entry's other process ([`Workbench::restart_participant`]).
    failed: Vec<(String, bool)>,
    /// 对局参数会话 of an analysis-mode batch; a Genmove batch leaves the parameters alone.
    parameters: Option<parameters::ParameterSession>,
    /// The node being decided, the time a parameter revision took from its move and the elapsed
    /// time of its latest result: the move keeps its time across a revision.
    move_time: (NodeId, Duration, Duration),
    /// A Go game: 本局规则 (KataGo rules overlaid, read back and given back), komi and handicap
    /// belong to it. A Gomoku game's rule is its record's, which the engine dialect gives each
    /// engine, and the session's 和棋归属 takes the komi's place.
    go: bool,
    /// The 禁手点 the black engine chose, for the outcome of the game it ends.
    forbidden: Option<ForbiddenMoveView>,
    /// The participant found, once ready, to be of another 引擎类别, for the outcome.
    category_stop: Option<(u8, CategoryStopView)>,
    /// Why the Gomoku game the record's rules ended is a draw, for the outcome.
    draw: Option<DrawReason>,
}
impl Run {
    /// Whether the game's rules let it start, once both sides answered. A Gomoku game asks the
    /// engines nothing about KataGo rules.
    fn rules_admission(&self) -> rules::Admission {
        if !self.go {
            return rules::Admission::Confirmed;
        }
        let black = side_index(self.first_is_black, Stone::Black);
        let target = crate::engine::rules::KataRules::parse(&self.settings.rules);
        rules::admission(target.as_ref(), &self.sides[black].rules, &self.sides[1 - black].rules)
    }
}
#[derive(Default)]
pub(super) struct MatchFlow {
    /// Only this foreground failure is explained by a match notice. The status card must
    /// not independently expose the last startup line, even while handback is pending.
    pub(super) foreground_failure: Option<u64>,
    /// A failed release write can retire the reservation before its reader reports EOF.
    awaiting_exit: Vec<InstanceId>,
    run: Option<Run>,
    next: u64,
    openings: Vec<(String, GameRecord)>,
    outcome: Option<MatchOutcomeView>,
    notices: Vec<MatchNotice>,
    image: Option<MatchWinrateImageRequest>,
    image_write: Option<MatchWinrateImageRequest>,
    jobs: Vec<SaveJob>,
    /// The latest game's 本局规则 (`EngineGameModule.matchRulesSnapshot`), kept after the match.
    rules: Option<rules::RulesSnapshot>,
    /// The 本局规则 of the game played on document `.0` (`GameInfo`'s engine-game record).
    rules_record: Option<(u64, rules::RulesSnapshot)>,
}
// Only closed categories cross the match boundary. Even a plain refusal may contain
// a command, credentials or unrelated service text.
fn start_failure(f: &crate::engine::runtime::EngineFailure) -> &'static str {
    use crate::engine::cloud::CloudStartFailure::*;
    use crate::engine::diagnosis::StartupDiagnosis::IkatagoPasswordMissing;
    use crate::engine::ssh::RemoteFailure;
    if !f.during_startup {
        return "matchClosed";
    }
    match &f.remote {
        Some(RemoteFailure::Authentication) => return "matchSshDenied",
        Some(RemoteFailure::PasswordMissing { .. }) => return "matchSshPassword",
        _ => {}
    }
    if let Some(IkatagoPasswordMissing { user_name }) = &f.diagnosis {
        return if user_name.is_some() { "matchIkaPassword" } else { "matchIkaUser" };
    }
    match &f.cloud {
        Some(Refused { detail }) if detail == "连接数超过上限" => "matchLimit",
        Some(Refused { .. }) => "matchRefused",
        Some(Disconnected) => "matchDisconnected",
        Some(NotReady) => "matchLoadTimeout",
        Some(Unreachable) => "matchUnreachable",
        Some(Token { .. }) => "matchToken",
        Some(MissingWeight { .. }) => "matchWeight",
        None => "matchNotLoaded",
    }
}

fn participant_notice(key: &str, index: usize, name: &str) -> MatchNotice {
    let mut notice = MatchNotice::new(key);
    notice.arguments = vec![(index + 1).to_string(), name.to_owned()];
    notice
}

fn refused(key: &str) -> CommandResult {
    CommandResult::Refused {
        message_key: key.into(),
    }
}
fn side_index(first_black: bool, side: Stone) -> usize {
    usize::from((side == Stone::Black) != first_black)
}
/// The values of the root `DZ` (SGFParser.java:775-791).
fn recorded_dz(rec: &GameRecord) -> impl Iterator<Item = &str> {
    rec.node(ROOT).properties.iter().filter(|p| p.id == "DZ").flat_map(|p| &p.values).map(String::as_str)
}
/// The engine-game marks of a saved engine game: `Y` without a scoring engine, `KB` / `KW` with
/// the black / white engine giving the score; `None` for any other record.
fn recorded_pk_side(rec: &GameRecord) -> Option<Option<Stone>> {
    recorded_dz(rec).find_map(|v| match v {
        "Y" => Some(None),
        "KB" => Some(Some(Stone::Black)),
        "KW" => Some(Some(Stone::White)),
        _ => None,
    })
}
/// `Board.isKataBoard` as read: a KataGo record (`G`) or an engine game a KataGo engine scored.
fn recorded_kata(rec: &GameRecord) -> bool {
    recorded_dz(rec).any(|v| matches!(v, "G" | "KB" | "KW"))
}
/// The participants' names in the game, its record and its files: two equal ones are numbered,
/// the first engine (1) and the second (2), whichever colour each plays.
fn participant_names(first: &str, second: &str) -> [String; 2] {
    if first == second {
        [format!("{first} (1)"), format!("{second} (2)")]
    } else {
        [first.into(), second.into()]
    }
}
fn safe(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if "/\\:*?|".contains(c) {
                '.'
            } else if "\"<>".contains(c) {
                '\''
            } else if c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn record_outcome(score: &mut MatchScoreView, end: MatchEnd, winner: Option<Stone>, first_black: bool) {
    match end {
        MatchEnd::DoublePass => score.double_passes += 1,
        MatchEnd::MaxMoves => score.max_moves += 1,
        MatchEnd::Draw => score.draws += 1,
        MatchEnd::Resigned | MatchEnd::Five => {
            if let Some(winner) = winner {
                match (side_index(first_black, winner), winner) {
                    (0, Stone::Black) => score.first_black_wins += 1,
                    (0, Stone::White) => score.first_white_wins += 1,
                    (1, Stone::Black) => score.second_black_wins += 1,
                    _ => score.second_white_wins += 1,
                }
            }
        }
        _ => {}
    }
}
impl Workbench {
    pub(super) fn match_active(&self) -> bool {
        self.matches.run.is_some()
    }
    /// An engine game in genmove mode runs (`engineGame.current().playingGenmove()`).
    pub(super) fn genmove_match_active(&self) -> bool {
        self.matches
            .run
            .as_ref()
            .is_some_and(|r| r.values.kind == GameKind::Genmove)
    }
    /// Whether the match, also between its games and while it retires, has a participant whose
    /// profile `uses` picks: a running one, or one that ended during it and starts again after it
    /// (Java's active or retiring `EngineGameOwnerTransaction` engines).
    pub(super) fn match_uses(&self, uses: impl Fn(&EngineProfile) -> bool) -> bool {
        let Some(run) = &self.matches.run else { return false };
        run.sides.iter().any(|side| {
            self.engines.profile_of(side.instance).or_else(|| self.match_entry(&side.profile)).is_some_and(&uses)
        }) || run.failed.iter().any(|(id, _)| self.config.engine.engines.iter().any(|p| p.id == *id && uses(p)))
    }
    /// The entry of a participant: by its identity, as the list may have regrouped since the
    /// match started (an entry identified meanwhile moves to its 引擎类别's group).
    fn match_entry(&self, profile: &str) -> Option<&EngineProfile> {
        self.config.engine.engines.iter().find(|p| p.id == profile)
    }
    /// Where a participant's entry stands in the list now (`u32::MAX` once it is gone).
    fn match_entry_index(&self, profile: &str) -> u32 {
        self.config.engine.index_of(profile).map_or(u32::MAX, |i| i as u32)
    }
    /// The side whose engine gives an engine game's score (EngineManager.java:15801-15805,
    /// SGFParser.java:1448-1462): the white engine when it is KataGo or Sai, else the black one
    /// when it is.
    fn match_score_side(&self, r: &Run) -> Option<Stone> {
        let black = side_index(r.first_is_black, Stone::Black);
        let scores = |n: usize| self.engines.reports_score(r.sides[n].instance);
        if scores(1 - black) {
            Some(Stone::White)
        } else if scores(black) {
            Some(Stone::Black)
        } else {
            None
        }
    }
    /// [`WorkbenchView::pk_board`]: the running match's engines decide while it exists; else
    /// the marks of the open document.
    pub(super) fn pk_board_view(&self) -> Option<PkBoardView> {
        let score_side = match &self.matches.run {
            Some(r) => self.match_score_side(r),
            None => self.pk_board.filter(|(doc, _)| *doc == self.doc.id)?.1,
        };
        Some(PkBoardView { score_side })
    }
    /// The marks of a new document as its saved root `DZ` gives them (SGFParser.java:775-791,
    /// `syncBoardKataFlagsWithHistory`).
    pub(super) fn read_record_marks(&mut self) {
        let (id, rec) = (self.doc.id, &self.doc.record);
        self.pk_board = recorded_pk_side(rec).map(|side| (id, side));
        self.kata_board = recorded_kata(rec).then_some(id);
    }
    /// `Board.clearPkBoardStat` (AnalysisEngine.java:1222): an analysis-process request on
    /// document `doc` reached `setResult` (every query answered, none failed), so that document
    /// is no engine game any more. Flash analysis, 自动棋谱快析 and 整盘精析 all end that way.
    pub(super) fn analysis_request_completed(&mut self, doc: u64) {
        if self.pk_board.is_some_and(|(marked, _)| marked == doc) {
            self.pk_board = None;
        }
    }
    pub(super) fn match_analyse(&self) -> Option<bool> {
        self.matches.run.as_ref().map(|r| {
            r.phase == MatchPhase::Playing
                && r.values.kind == GameKind::Analysis
                && r.komi_pending.is_none()
                && r.komi_in_flight.is_none()
                && r.komi_awaiting.is_empty()
                && !self.match_params_blocked()
        })
    }
    fn match_side(&self) -> Stone {
        self.doc.record.node(self.cursor).to_play
    }
    pub(super) fn match_foreground_current(&self) -> bool {
        let Some(run) = &self.matches.run else { return true };
        if matches!(run.phase, MatchPhase::Ending | MatchPhase::BetweenGames) {
            return true;
        }
        let mover = run.sides[side_index(run.first_is_black, self.match_side())].instance;
        self.engines.foreground() == Some(mover)
    }
    pub(super) fn match_rules(&self) -> Option<crate::engine::rules::KataRules> {
        let r = self.matches.run.as_ref().filter(|r| r.go)?;
        if !matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused) {
            return None;
        }
        crate::engine::rules::KataRules::parse(&r.settings.rules)
    }
    pub(super) fn match_edit_refusal(&self, op: &EditCommand) -> Option<CommandResult> {
        let run = self.matches.run.as_ref()?;
        match op {
            EditCommand::Play { color, point }
                if run.manual && run.phase == MatchPhase::Playing && color.is_none_or(|c| c == self.match_side()) =>
            {
                // A 禁手点 is not played by hand either.
                self.forbidden_move(self.match_side(), *point).map(|_| CommandResult::Unchanged)
            }
            EditCommand::Pass if run.manual && run.phase == MatchPhase::Playing => None,
            EditCommand::SetComment { .. } | EditCommand::ToggleMark { .. } | EditCommand::ClearMarks => None,
            _ if self.draw_bias_only(op) => None,
            _ => Some(refused("LizzieFrame.engineGameStopFirstHint")),
        }
    }
    pub(super) fn match_gate(&self, command: &Command) -> Option<CommandResult> {
        if !self.match_active() {
            return None;
        }
        match command {
            Command::Match { .. } | Command::SetKomi { .. } => None,
            Command::ChooseAndOpenRecord
            | Command::OpenRecord { .. }
            | Command::PasteRecord { .. }
            | Command::Recovery {
                op: RecoveryCommand::LoadSlot { .. },
            } => Some(refused(super::play::OPEN_IN_GAME)),
            Command::Navigate { .. }
            | Command::GotoNode { .. }
            | Command::GotoMoveNumber { .. }
            | Command::JumpToProblemMove { .. }
            | Command::Hawkeye {
                op:
                    HawkeyeCommand::GotoRow { .. } | HawkeyeCommand::GotoMove { .. } | HawkeyeCommand::GotoMoveNumber { .. },
            } => Some(CommandResult::Unchanged),
            Command::Edit { op } => self.match_edit_refusal(op),
            Command::SendGtpCommand { .. } => Some(refused("GtpConsolePane.isEngineGame")),
            Command::Game { .. }
            | Command::SwitchEngine { .. }
            | Command::CloudActivate { .. }
            | Command::CloudLocal
            | Command::CloudCancel
            | Command::RestartEngine
            | Command::ShutdownEngines { .. }
            | Command::SaveEngineSettings { .. }
            | Command::SetEngineCategoryOrder { .. }
            | Command::SetKataRules { .. }
            | Command::SaveStartupRules { .. }
            | Command::SetKataParam { .. }
            | Command::SetKataPdaSide { .. }
            | Command::SaveLeelaEngineOptions { .. }
            | Command::ToggleRawNet
            | Command::StopRawNet
            | Command::StartFlashAnalysis { .. }
            | Command::RedoFlashAnalysis
            | Command::StartAutoAnalysis { .. }
            | Command::StartWholeGameAnalysis { .. }
            | Command::ResumeWholeGameAnalysis
            | Command::Region { .. }
            | Command::Tracking { .. }
            | Command::Batch { .. }
            | Command::Tsumego { .. }
            | Command::Tuning {
                op: TuningCommand::StartBenchmark { .. },
            } => Some(refused("LizzieFrame.engineGameStopFirstHint")),
            _ => None,
        }
    }
    pub fn engine_match(&mut self, op: MatchCommand) -> Result<CommandResult, ApiError> {
        if matches!(op, MatchCommand::Start { .. }) && self.tsumego_active() {
            return self.starting_over_tsumego(|wb| wb.engine_match(op));
        }
        if self.human_sl_active() { return Ok(refused("AnalysisSettings.reuseStatus.human_sl_game")); }
        match op {
            MatchCommand::Start {
                mut settings,
                session,
                first_engine,
                second_engine,
            } => {
                if self.match_active() || self.game_active() || self.play_analyse().is_some() {
                    return Ok(refused(super::play::PLAY_MODE));
                }
                if self.setup_mode() {
                    return Ok(refused("EngineManager.setupModeActive"));
                }
                self.validate_match(&settings, &session)?;
                // The chosen entries where the list has them now; a removed one is not replaced.
                let mut profiles = Vec::new();
                for id in [&first_engine, &second_engine] {
                    match self.match_entry(id) {
                        Some(p) => profiles.push(p.clone()),
                        None => return Ok(refused(super::play::ENGINE_GONE)),
                    }
                }
                // Both engines must be of the category the record needs.
                if let Some(refusal) = profiles.iter().find_map(|p| self.category_refusal(p)) {
                    return Ok(refusal);
                }
                // 加载开局 开局库: only a Gomoku record has one to start from.
                let library = match settings.opening_library.as_deref() {
                    Some(id) if !settings.sgf_start && self.doc.record.game_type() == GameType::Gomoku => {
                        match self.opening_library_for(id) {
                            Ok(library) => Some(library),
                            Err(refusal) => return Ok(refusal),
                        }
                    }
                    _ => None,
                };
                settings.first = MatchIdentity::of(&profiles[0]);
                settings.second = MatchIdentity::of(&profiles[1]);
                if session.kind == GameKind::Analysis {
                    for (seconds, visits, first_visits) in [
                        (session.first_seconds, session.first_visits, session.first_move_visits),
                        (
                            session.second_seconds,
                            session.second_visits,
                            session.second_move_visits,
                        ),
                    ] {
                        if !(session.time_enabled && seconds > 0.0)
                            && !(session.visits_enabled && visits > 0)
                            && !(session.first_move_visits_enabled && first_visits > 0)
                        {
                            return Ok(refused("EngineManager.engineGameBlackSettingWrong"));
                        }
                    }
                }
                if settings.sgf_start && self.matches.openings.is_empty() {
                    return Ok(refused("NewEngineGameDialog.message"));
                }
                if settings.sgf_start && self.matches.openings.len() > 1 && !session.batch_enabled {
                    return Ok(refused("NewEngineGameDialog.multiSgfNotBatch"));
                }
                if settings.rules.trim().is_empty() {
                    settings.rules = self.match_settings_view().rules_prefill;
                }
                if self.quick_holds_foreground()
                    || self.flash_holds_foreground()
                    || self.whole_game_holds_foreground()
                    || self.batch_holds_foreground()
                    || self.auto_analysis_active()
                {
                    return Ok(refused(super::play::PLAY_MODE));
                }
                self.match_values(settings.clone(), session.clone())?;
                self.paused = true;
                self.start_komi = None;
                self.engines.stop_raw_net();
                self.engines.want_secondary(None, false);
                self.engines.want(None, false);
                let wanted = [&profiles[0].id, &profiles[1].id];
                for (id, profile, _) in self.engines.running() {
                    if !wanted.iter().any(|p| **p == profile) {
                        self.engines.terminate(id);
                    }
                }
                let names = participant_names(&profiles[0].name, &profiles[1].name);
                let mut seats: Vec<Participant> = Vec::new();
                for (profile, name) in profiles.iter().zip(&names) {
                    // An entry playing itself has one process per side.
                    let running =
                        self.engines.instance_of(&profile.id).filter(|id| seats.iter().all(|p| p.instance != *id));
                    let id = match running {
                        Some(id) => id,
                        // An engine started for the match plays with its own side for the 激进度
                        // (the toolbar's 黑方／白方 belongs to analysis and 人机对弈).
                        None => match self.engines.start(profile, Bootstrap { pda_side: None, ..self.bootstrap(profile) }) {
                            Ok(id) => id,
                            Err(f) => {
                                for p in &seats {
                                    self.engines.release_game(p.reservation, &[]);
                                }
                                self.matches.notices.push(participant_notice(start_failure(&f), seats.len(), &profile.name));
                                return Ok(refused("matchStartNotice"));
                            }
                        },
                    };
                    let reservation = match self.engines.reserve_game_instance(id) {
                        Ok(r) => r,
                        Err(_) => {
                            for p in &seats {
                                self.engines.release_game(p.reservation, &[]);
                            }
                            self.matches.notices.push(participant_notice("matchUnavailable", seats.len(), &profile.name));
                            return Ok(refused("matchStartNotice"));
                        }
                    };
                    seats.push(Participant {
                        profile: profile.id.clone(),
                        instance: id,
                        reservation,
                        name: name.clone(),
                        entry_name: profile.name.clone(),
                        start_failure: None,
                        restoring: false,
                        setup: false,
                        rules: rules::SideRules::default(),
                        awaiting: Vec::new(),
                        captures: Vec::new(),
                        restore: Vec::new(),
                        released: false,
                        resign_count: 0,
                        seconds: 0.0,
                        visits: 0.0,
                        clock: None,
                        pda: None,
                        wrn: None,
                    });
                }
                let fixed = session
                    .continue_position
                    .then(|| ((*self.doc.record).clone(), self.cursor));
                let timestamp = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
                let mut folder = self
                    .storage
                    .save_dir
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join("EngineGames");
                if session.batch_enabled {
                    folder = folder.join(if session.batch_name.is_empty() {
                        safe(&format!("{}_VS_{}_{timestamp}", names[0], names[1]))
                    } else {
                        safe(&session.batch_name)
                    });
                }
                self.matches.next += 1;
                let id = self.matches.next;
                let parameters =
                    (session.kind == GameKind::Analysis).then(|| parameters::ParameterSession::new(&settings.opening));
                let rules_target_name = self.match_rules_name(&settings.rules);
                self.matches.run = Some(Run {
                    id,
                    game: id,
                    doc: self.doc.id,
                    phase: MatchPhase::Starting,
                    rules_consent: false,
                    settings,
                    rules_target_name,
                    values: session.clone(),
                    sides: seats.try_into().ok().unwrap(),
                    first_is_black: true,
                    ordinal: 1,
                    completed: 0,
                    limit: if session.batch_enabled {
                        session.batch_limit.max(1)
                    } else {
                        1
                    },
                    score: MatchScoreView::default(),
                    total_seconds: [0.0, 0.0],
                    previous: [None, None],
                    recorded: None,
                    opening_scores: Vec::new(),
                    opening: None,
                    fixed,
                    turn: None,
                    next_request: 1,
                    manual: false,
                    play_now: false,
                    stop_batch: false,
                    handing_back: false,
                    image_pending: false,
                    sgf_ticket: None,
                    summary_ticket: None,
                    saved_record: false,
                    save_failures: MatchSaveFailures::default(),
                    next_game: None,
                    started: Instant::now(),
                    setup_deadline: Some(Instant::now() + MATCH_STARTUP),
                    folder,
                    library,
                    timestamp,
                    outcome: None,
                    komi_pending: None,
                    komi_in_flight: None,
                    komi_awaiting: Vec::new(),
                    failed: Vec::new(),
                    parameters,
                    move_time: (ROOT, Duration::ZERO, Duration::ZERO),
                    go: self.doc.record.game_type() == GameType::Go,
                    forbidden: None,
                    category_stop: None,
                    draw: None,
                });
                self.persisted.matches.batch_name.clear();
                self.match_prepare_board();
                self.match_rules_publish(rules::RulesPhase::Preparing, false);
                self.match_setup();
                Ok(CommandResult::Done)
            }
            MatchCommand::StartToolbar => {
                let view = self.match_settings_view();
                let engines = &self.config.engine.engines;
                // Without a remembered choice of one entry for both, White takes another than Black's.
                let first = view.first_engine.unwrap_or(0);
                let second = match view.second_engine {
                    Some(second) if view.first_engine.is_some() || second != first => second,
                    _ if first as usize + 1 < engines.len() => first + 1,
                    _ => first.saturating_sub(1),
                };
                let id = |index: u32| engines.get(index as usize).map_or_else(String::new, |p| p.id.clone());
                let (first_engine, second_engine) = (id(first), id(second));
                self.engine_match(MatchCommand::Start {
                    settings: view.settings,
                    session: view.session,
                    first_engine,
                    second_engine,
                })
            }
            MatchCommand::SetValues { settings, session } => {
                self.validate_match(&settings, &session)?;
                self.match_values(settings, session)?;
                Ok(CommandResult::Done)
            }
            MatchCommand::Stop => {
                if let Some(r) = &mut self.matches.run {
                    r.stop_batch = true;
                }
                self.match_end(MatchEnd::UserStopped, None);
                Ok(CommandResult::Done)
            }
            MatchCommand::Pause => {
                let unresolved = self.match_params_unresolved();
                let Some(r) = self.matches.run.as_mut() else {
                    return Ok(CommandResult::Unchanged);
                };
                match r.phase {
                    MatchPhase::Playing => {
                        r.phase = MatchPhase::Paused;
                    }
                    // Java `EngineGameModule.resume`: unconfirmed parameters keep the game paused.
                    MatchPhase::Paused if r.turn.is_none() && unresolved => {
                        return Ok(refused("EngineGameParameters.resumeBlocked"));
                    }
                    MatchPhase::Paused
                        if r.turn.is_none()
                            && r.komi_pending.is_none()
                            && r.komi_in_flight.is_none()
                            && r.komi_awaiting.is_empty() =>
                    {
                        r.phase = MatchPhase::Playing;
                    }
                    MatchPhase::Paused if r.turn.is_some() => return Ok(refused("BottomToolbar.genmoveStopHint")),
                    _ => return Ok(CommandResult::Unchanged),
                }
                self.match_dispatch();
                self.sync_engine();
                Ok(CommandResult::Done)
            }
            MatchCommand::ReviseBatchLimit { limit } => {
                if let Some(r) = &mut self.matches.run {
                    r.limit = limit;
                }
                self.persisted.matches.batch_limit = limit;
                self.save_persisted()?;
                self.match_retirement();
                Ok(CommandResult::Done)
            }
            MatchCommand::Intervention { op } => {
                let Some(r) = self
                    .matches
                    .run
                    .as_mut()
                    .filter(|r| matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused))
                else {
                    return Ok(CommandResult::Unchanged);
                };
                match op {
                    MatchIntervention::Resign { side } => self.match_end(MatchEnd::Resigned, Some(side.opposite())),
                    MatchIntervention::ToggleManual if r.values.kind == GameKind::Analysis => {
                        r.manual = !r.manual;
                    }
                    MatchIntervention::PlayNow if r.values.kind == GameKind::Analysis => {
                        r.play_now = true;
                        // The move takes the time of its search so far, as a result arriving now would.
                        let (time, _) = self.match_search_time();
                        if let Some(result) = self.store.get(&self.doc.record, self.cursor).cloned() {
                            self.match_analysis(&result, time);
                        }
                    }
                    _ => return Ok(CommandResult::Unchanged),
                }
                Ok(CommandResult::Done)
            }
            MatchCommand::ReplaceOpenings { files } => {
                if self.match_active() {
                    return Ok(refused("LizzieFrame.engineGameStopFirstHint"));
                }
                let mut openings = Vec::new();
                for file in files {
                    let record = crate::formats::parse(RecordFormat::Sgf, &crate::formats::decode(&file.bytes))
                        .map_err(|e| ApiError::new(ErrorKind::InvalidArgument, format!("{}: {e}", file.path)))?;
                    openings.push((file.path, record));
                }
                self.matches.openings = openings;
                Ok(CommandResult::Done)
            }
            MatchCommand::ConfirmRules { game, allow } => {
                let Some(run) = self
                    .matches
                    .run
                    .as_mut()
                    .filter(|r| r.game == game && r.phase == MatchPhase::Starting)
                else {
                    return Ok(CommandResult::Unchanged);
                };
                if allow {
                    run.rules_consent = true;
                    self.match_setup();
                } else {
                    // MatchRulesPrepareException("unverified-consent-refused").
                    self.matches
                        .notices
                        .push(MatchNotice::new("MatchRules.failed.consentRefused"));
                    self.match_end(MatchEnd::Retired, None);
                }
                Ok(CommandResult::Done)
            }
            MatchCommand::ReviseParameters {
                game,
                first_wrn,
                second_wrn,
                first_pda,
                second_pda,
            } => Ok(self.match_params_revise(game, [[first_wrn, second_wrn], [first_pda, second_pda]])),
            MatchCommand::WinrateImageDone { game, error } => {
                let Some(r) = self.matches.run.as_mut().filter(|r| r.game == game && r.image_pending) else {
                    return Ok(CommandResult::Unchanged);
                };
                r.image_pending = false;
                self.matches.image_write = None;
                self.matches.image = None;
                if error.is_some() {
                    r.save_failures.unsaved_images += 1;
                }
                self.match_retirement();
                Ok(CommandResult::Done)
            }
        }
    }
    fn validate_match(&self, s: &MatchSettings, v: &MatchSessionSettings) -> Result<(), ApiError> {
        if ![
            s.komi,
            s.first_resign.winrate,
            s.second_resign.winrate,
            s.random_visits_percent,
            v.first_seconds,
            v.second_seconds,
            v.random_winrate_diff,
        ]
        .iter()
        .all(|v| v.is_finite())
            || ![0, 2, 3, 4, 5, 6, 7, 8, 9].contains(&s.handicap)
            || (s.handicap > 0
                && self.doc.record.game_type() == GameType::Go
                && (self.doc.record.size.width != 19 || self.doc.record.size.height != 19))
        {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "match settings"));
        }
        if !s.rules.trim().is_empty()
            && crate::engine::rules::KataRules::parse(&s.rules).is_none_or(|r| !r.has_required_fields())
        {
            return Err(ApiError::new(
                ErrorKind::InvalidArgument,
                "NewEngineGameDialog.matchRulesCorrupt",
            ));
        }
        // Java joins the one-shot folder verbatim. A dot/separator-only component can escape
        // EngineGames (or collapse to a parent on Windows) rather than name a batch folder.
        if !v.batch_name.is_empty()
            && v.batch_name
                .chars()
                .all(|c| matches!(c, '.' | '/' | '\\' | ':' | '*' | '?' | '|') || c.is_whitespace())
        {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "batch folder name"));
        }
        for c in [&s.first_time_command, &s.second_time_command] {
            if c.contains(['\n', '\r']) {
                return Err(ApiError::new(ErrorKind::InvalidArgument, "time command"));
            }
        }
        // Java `EngineGameOpeningParameters`: breadth 0..=2, aggressiveness -3..=3.
        if !s.opening.valid() {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "match opening parameters"));
        }
        Ok(())
    }
    fn match_values(&mut self, settings: MatchSettings, session: MatchSessionSettings) -> Result<(), ApiError> {
        self.commit_config(|c| c.matches = settings)?;
        self.persisted.matches = session;
        self.save_persisted()
    }
    pub(super) fn match_settings_view(&self) -> MatchSettingsView {
        let profiles = &self.config.engine.engines;
        // An entry no longer found by its id is looked for by its command, as one replaced by an
        // import; settings without ids are always.
        let resolve = |identity: &MatchIdentity| -> Option<usize> {
            if *identity == MatchIdentity::default() {
                return None;
            }
            profiles
                .iter()
                .position(|p| !identity.id.is_empty() && p.id == identity.id)
                .or_else(|| profiles.iter().position(|p| p.command == identity.commands && p.name == identity.name))
                .or_else(|| profiles.iter().position(|p| p.command == identity.commands))
        };
        let (first, second) = (&self.config.matches.first, &self.config.matches.second);
        let first_engine = resolve(first);
        // One entry found for both sides counts only when that very entry was chosen for both:
        // otherwise the one chosen is gone and another merely has its command. An import may leave
        // only one side with an id.
        let same = (&first.commands, &first.name) == (&second.commands, &second.name);
        let second_engine = resolve(second).filter(|&i| {
            let named = |side: &MatchIdentity| side.id.is_empty() || side.id == profiles[i].id;
            first_engine != Some(i) || (same && named(first) && named(second))
        });
        let (first_engine, second_engine) = (first_engine.map(|i| i as u32), second_engine.map(|i| i as u32));
        use crate::engine::rules::{KataRules, MatchRuleOption};
        let stored = KataRules::parse(&self.config.matches.rules).filter(KataRules::has_required_fields);
        let rules_corrupt = !self.config.matches.rules.trim().is_empty() && stored.is_none();
        let prefill = stored
            .or_else(|| {
                self.config
                    .engine
                    .auto_load_kata_rules
                    .then(|| KataRules::parse(&self.config.engine.kata_rules))
                    .flatten()
            })
            .unwrap_or_else(|| KataRules::preset("chinese").unwrap());
        let rules_prefill = prefill.to_gtp_argument();
        // The entry shown: the remembered one tells the Chinese choices apart.
        let rules_choice =
            MatchRuleOption::matching(&prefill, self.config.matches.rules_choice.as_deref()).map(|o| o.id.to_string());
        MatchSettingsView {
            rules_prefill,
            rules_choice,
            rules_corrupt,
            settings: self.config.matches.clone(),
            session: self.persisted.matches.clone(),
            first_engine,
            second_engine,
            openings: self.matches.openings.iter().map(|(path, _)| path.clone()).collect(),
        }
    }
    fn match_prepare_board(&mut self) {
        let r = self.matches.run.as_ref().unwrap();
        let fixed = r.fixed.clone();
        // An 开局库 in order plays each opening twice (its two games exchange colours).
        let opening = if r.settings.sgf_start {
            Some(if r.settings.sgf_random {
                self.match_random(self.matches.openings.len())
            } else {
                (r.ordinal as usize - 1) % self.matches.openings.len()
            })
        } else {
            r.library.as_ref().map(|library| {
                if r.settings.sgf_random {
                    self.match_random(library.openings.len())
                } else {
                    (r.ordinal as usize - 1) / 2 % library.openings.len()
                }
            })
        };
        let library_opening = r.library.as_ref().zip(opening).map(|(library, i)| library.openings[i].clone());
        let source = match library_opening {
            Some(_) => None,
            None => opening
                .map(|i| {
                    let record = self.matches.openings[i].1.clone();
                    let end = crate::browse::navigate(&record, ROOT, crate::browse::Navigation::Last);
                    (record, end)
                })
                .or(fixed),
        };
        let black = &r.sides[side_index(r.first_is_black, Stone::Black)].profile;
        let empty_size = self.match_entry(black).map_or(self.doc.record.size, |black| crate::record::BoardSize {
            width: black.width,
            height: black.height,
        });
        let size = source.as_ref().map_or(empty_size, |(r, _)| r.size);
        match &library_opening {
            Some(o) => self.play_opening(o, true),
            None => self.reopen_empty_board(size, true),
        }
        if let Some((rec, end)) = source {
            let pos = rec.position(ROOT);
            for (n, stone) in pos.stones.iter().enumerate() {
                if let Some(color) = stone {
                    let _ = self.apply_edit(DocumentEdit::SetupStone {
                        point: Point {
                            x: (n % size.width as usize) as u16,
                            y: (n / size.width as usize) as u16,
                        },
                        stone: Some(*color),
                    });
                }
            }
            let _ = self.apply_edit(DocumentEdit::SetupSideToPlay {
                color: rec.node(ROOT).to_play,
            });
            for &node in rec.path_to(end).iter().skip(1) {
                let source = rec.node(node);
                let edit = match source.kind {
                    NodeKind::Move { color, point } => DocumentEdit::Play {
                        at: self.cursor,
                        color,
                        point,
                        alternate: false,
                        rules: self.play_rules(),
                    },
                    NodeKind::Pass { color } => DocumentEdit::Pass { at: self.cursor, color },
                    NodeKind::Snapshot => match super::play::snapshot_copy(&self.doc.record, self.cursor, source) {
                        Some(edit) => edit,
                        None => continue,
                    },
                    NodeKind::DummyPass => continue,
                };
                if let Some(node) = self.apply_edit(edit).ok().and_then(|a| a.node) {
                    self.cursor = node;
                }
            }
        } else {
            let r = self.matches.run.as_ref().unwrap();
            let handicap = r.settings.handicap;
            // Java Board.setupFixedHandicap: only on the 19x19 board actually used; any other
            // size starts without handicap stones or HA. A Gomoku game has none.
            if r.go && handicap >= 2 && size.width == 19 && size.height == 19 {
                // Java Board.setupFixedHandicap's standard 19x19 star points.
                let points = [
                    (15, 3),
                    (3, 15),
                    (15, 15),
                    (3, 3),
                    (3, 9),
                    (15, 9),
                    (9, 3),
                    (9, 15),
                    (9, 9),
                ];
                let mut chosen: Vec<_> = points[..handicap.min(9) as usize].to_vec();
                if handicap == 5 {
                    chosen[4] = (9, 9);
                }
                if handicap == 7 {
                    chosen[6] = (9, 9);
                }
                for (x, y) in chosen {
                    let _ = self.apply_edit(DocumentEdit::SetupStone {
                        point: Point { x, y },
                        stone: Some(Stone::Black),
                    });
                }
                let _ = self.apply_edit(DocumentEdit::SetupSideToPlay { color: Stone::White });
                let _ = self.apply_edit(DocumentEdit::SetHandicap { handicap });
            }
        }
        let r = self.matches.run.as_mut().unwrap();
        r.doc = self.doc.id;
        r.opening = opening;
        let (komi, go) = (r.settings.komi, r.go);
        let black = side_index(r.first_is_black, Stone::Black);
        let names = (r.sides[black].name.clone(), r.sides[1 - black].name.clone());
        // EngineManager.java:2918: the game's board is an engine game from its start; the
        // engine-game clear dropped the kata marks (Board.java:5485-5486), set again at its end.
        self.pk_board = Some((self.doc.id, None));
        // A Gomoku game keeps its record's komi: its engines take the 和棋归属 instead.
        if go {
            self.komi_changed = true;
            self.apply_komi(komi);
        }
        let _ = self.edit_document(DocumentEdit::SetPlayers {
            black: names.0,
            white: names.1,
        });
        self.sounds.clear();
        self.match_foreground();
        self.sync_engine();
    }
    pub(super) fn match_random(&self, count: usize) -> usize {
        use std::hash::{BuildHasher, Hasher};
        let hash = std::collections::hash_map::RandomState::new().build_hasher().finish();
        (hash % count.max(1) as u64) as usize
    }
    fn match_foreground(&mut self) {
        let Some(r) = &self.matches.run else { return };
        let n = side_index(r.first_is_black, self.match_side());
        self.engines.want(None, false);
        self.install_foreground(r.sides[n].instance, true, super::selection::Selection::TEMPORARY);
    }
    /// Publishes the game's 本局规则 (`publishMatchRulesSnapshot`); a game that starts playing
    /// also leaves them on its document (`attachRecordContextToCurrentHistoryLocked`).
    fn match_rules_publish(&mut self, phase: rules::RulesPhase, confirmed: bool) {
        let Some(run) = &self.matches.run else { return };
        let snapshot = rules::RulesSnapshot::of(run, phase, confirmed);
        if run.phase == MatchPhase::Playing {
            self.matches.rules_record = snapshot.clone().map(|s| (run.doc, s));
        }
        self.matches.rules = snapshot;
    }
    fn match_setup(&mut self) {
        let Some(r) = self.matches.run.as_ref().filter(|r| r.phase == MatchPhase::Starting) else {
            return;
        };
        let settings = r.settings.clone();
        let values = r.values.clone();
        // EngineManager.prepareMatchRulesForEngineGame verifies each overlay, or requires consent.
        for n in 0..2 {
            let r = self.matches.run.as_ref().unwrap();
            let p = &r.sides[n];
            if p.setup || self.engines.phase(p.instance) != Some(Phase::Ready) {
                continue;
            }
            let (seat, id) = (p.reservation, p.instance);
            // The entry fitted the record when the match started (one not identified yet counts
            // as Go); an engine now known to be of another 引擎类别 plays no game on it: nothing is
            // sent to it.
            if let Some(stop) = self.category_stop(id) {
                let stop = CategoryStopView { engine: p.entry_name.clone(), ..stop };
                self.log(true, format!("an engine game participant is of another category: {stop:?}"));
                self.matches.run.as_mut().unwrap().category_stop = Some((n as u8 + 1, stop));
                self.match_end(MatchEnd::CategoryMismatch, None);
                return;
            }
            let mut captures = Vec::new();
            let mut awaiting = Vec::new();
            let mut commands = Vec::new();
            // A Gomoku game's rule is its record's, given by the engine dialect: no KataGo rules
            // are read, overlaid or given back.
            let go = self.matches.run.as_ref().unwrap().go;
            let can_query = go && self.engines.has_command(id, "kata-get-rules");
            let can_set = go && self.engines.has_command(id, "kata-set-rules");
            // An engine without the query gets no rules (MatchRulesPrepareState: the overlay
            // needs both commands); what it reported before stays its last observation.
            let last_known = self.engines.confirmed_rules(id).cloned();
            let mut set_rules = None;
            if can_query {
                if let Some(command) = self.engines.game_send(seat, "kata-get-rules") {
                    captures.push((command, "rules".to_string()));
                    awaiting.push(command);
                }
                if can_set && !settings.rules.is_empty() {
                    set_rules = Some(commands.len());
                    commands.push(format!("kata-set-rules {}", settings.rules));
                }
            }
            // The values the move comments name. In an analysis match the parameter session
            // confirms the ones it sets and reads nothing else: a `KataGoPda` engine's own
            // aggressiveness is neither read nor written (Java `EngineGameParameterSession`).
            if values.kind != GameKind::Analysis
                && self.engines.is_katago(id)
                && self.engines.has_command(id, "kata-get-param")
            {
                for (parameter, role) in [
                    ("playoutDoublingAdvantage", "snapshotPda"),
                    ("analysisWideRootNoise", "snapshotWrn"),
                ] {
                    if let Some(command) = self.engines.game_send(seat, &format!("kata-get-param {parameter}")) {
                        captures.push((command, role.into()));
                        awaiting.push(command);
                    }
                }
            }
            if values.kind == GameKind::Genmove {
                let mode = if n == 0 {
                    settings.first_time_mode
                } else {
                    settings.second_time_mode
                };
                match mode {
                    MatchTimeMode::Fixed if values.time_enabled => {
                        let seconds = if n == 0 {
                            values.first_seconds
                        } else {
                            values.second_seconds
                        };
                        // DesktopTimeControl.sendEngineGameFixedTime: the 自建算力 engine takes
                        // the fixed time as KataGo's per-move limit, not `time_settings`.
                        if seconds > 0.0 && self.engines.is_custom_websocket(id) {
                            commands.push("kata-time_settings none".into());
                            commands.push(format!("kata-set-param maxTime {seconds}"));
                        } else if seconds > 0.0 {
                            commands.push(format!("time_settings 0 {seconds} 1"));
                        }
                    }
                    MatchTimeMode::RawAdvanced => commands.push(if n == 0 {
                        settings.first_time_command.clone()
                    } else {
                        settings.second_time_command.clone()
                    }),
                    _ => {}
                }
            }
            // EngineManager.java:2607-2617 (分析模式对战): Visits 自动加载 lifts a Leela Zero / Sai
            // participant's visit limit for the match; Java sends it to KataGo as well. Java never
            // gives the limit back, so a process that stays up keeps searching without one; here the
            // value the process had before is part of what the match restores at its end.
            let mut restore_visits = None;
            if values.kind == GameKind::Analysis
                && self.config.engine.leela_options.visits.auto_load
                && self.engines.takes_lz_options(id)
            {
                commands.push("lz-setoption name Visits value 1000000000".into());
                restore_visits = self.engines.leela_visits(id).and_then(|v| LeelaOption::Visits.command(v));
            }
            if self.engines.has_command(id, "clear_cache") {
                commands.push("clear_cache".into());
            }
            commands.push("name".into());
            let mut modified = false;
            for (at, c) in commands.iter().enumerate() {
                if let Some(command) = self.engines.game_send(seat, c) {
                    awaiting.push(command);
                    if set_rules == Some(at) {
                        captures.push((command, "setRules".into()));
                        modified = true;
                    } else if matches!(c.split_whitespace().next(), Some("time_settings" | "kata-time_settings")) {
                        captures.push((command, "timeSettings".into()));
                    }
                }
            }
            if can_query && can_set {
                if let Some(command) = self.engines.game_send(seat, "kata-get-rules") {
                    captures.push((command, "verifyRules".into()));
                    awaiting.push(command);
                }
            }
            let p = &mut self.matches.run.as_mut().unwrap().sides[n];
            p.setup = true;
            p.rules = rules::SideRules::prepare(can_query, can_set, modified, last_known);
            p.awaiting = awaiting;
            p.captures = captures;
            p.restore.extend(restore_visits);
            let mode = if n == 0 {
                settings.first_time_mode
            } else {
                settings.second_time_mode
            };
            let command = if n == 0 {
                &settings.first_time_command
            } else {
                &settings.second_time_command
            };
            let black = (n == 0) == self.matches.run.as_ref().unwrap().first_is_black;
            self.matches.run.as_mut().unwrap().sides[n].clock = if mode == MatchTimeMode::RawAdvanced {
                crate::play::EngineClock::parse(command, black)
            } else {
                None
            };
        }
        if self
            .matches
            .run
            .as_ref()
            .is_some_and(|r| r.sides.iter().all(|p| p.setup && p.awaiting.is_empty()))
        {
            let r = self.matches.run.as_mut().unwrap();
            let admission = r.rules_admission();
            match admission {
                rules::Admission::Rejected(key) => {
                    let target = crate::engine::rules::KataRules::parse(&r.settings.rules);
                    let notice = r.sides.iter().enumerate().find(|(_, p)| {
                        p.rules.hard_failure() == Some(key) || (key == "MatchRules.failed.mismatch"
                            && p.rules.can_query && target.as_ref().is_some_and(|t| !p.rules.matches(t)))
                    }).map_or_else(|| MatchNotice::new(key), |(index, p)| participant_notice(key, index, &p.entry_name));
                    self.matches.notices.push(notice);
                    self.match_end(MatchEnd::Retired, None);
                    return;
                }
                rules::Admission::Unverified if !r.rules_consent => return,
                _ => {}
            }
            let confirmed = admission == rules::Admission::Confirmed;
            // Java publishes the decision before the opening values are written
            // (`EngineManager.prepareMatchRulesForEngineGame`); a start failing after it keeps it.
            if self
                .matches
                .rules
                .as_ref()
                .is_some_and(|s| s.phase == rules::RulesPhase::Preparing)
            {
                self.match_rules_publish(rules::RulesPhase::Playing, confirmed);
            }
            // The game's opening breadth and aggressiveness are confirmed before it searches.
            if !self.match_params_opening() {
                return;
            }
            let r = self.matches.run.as_mut().unwrap();
            r.phase = MatchPhase::Playing;
            r.setup_deadline = None;
            r.started = Instant::now();
            self.keep_left_problem();
            let r = self.matches.run.as_ref().unwrap();
            // A Go match declares its 本局规则 as the record's 棋谱规则 only when both sides
            // confirmed them; an unverified match leaves `RU` omitted while keeping its snapshot.
            let confirmed_rules = (r.go && confirmed)
                .then(|| crate::engine::rules::KataRules::parse(&r.settings.rules))
                .flatten();
            if let Some(rules) = confirmed_rules {
                self.declare_rules(rules);
            }
            self.match_rules_publish(rules::RulesPhase::Playing, confirmed);
            // A Gomoku position the rules have already ended (当前局面续弈 after a five or two
            // passes in a row) has no game left to play: it ends so before any move or search.
            if self.match_rule_ended() {
                return;
            }
            self.sync_engine();
            self.match_dispatch();
        }
    }
    fn match_dispatch(&mut self) {
        // EngineManager.pauseEngineGame leaves an unsettled Genmove alone. The next attempted
        // turn records its pending side and stops both participants (Leelaz.genmoveForPk).
        if let Some(run) = self
            .matches
            .run
            .as_ref()
            .filter(|r| r.phase == MatchPhase::Paused && r.turn.is_none())
        {
            for participant in &run.sides {
                let command = if self.engines.is_katago(participant.instance) {
                    "stop"
                } else {
                    "name"
                };
                self.engines.game_send(participant.reservation, command);
            }
            return;
        }
        let side = self.match_side();
        let target = self.analysis_target();
        let Some(r) = self.matches.run.as_mut().filter(|r| {
            r.phase == MatchPhase::Playing
                && r.turn.is_none()
                && r.komi_pending.is_none()
                && r.komi_in_flight.is_none()
                && r.komi_awaiting.is_empty()
        }) else {
            return;
        };
        if r.values.kind != GameKind::Genmove {
            return;
        }
        let participant = &mut r.sides[side_index(r.first_is_black, side)];
        let seat = participant.reservation;
        let time_left = participant.clock.as_mut().and_then(crate::play::EngineClock::claim);
        let request = r.next_request;
        r.next_request += 1;
        let turn = Turn {
            request,
            game: r.game,
            seat,
            doc: r.doc,
            node: target.node,
            stamp: target.record.node(target.node).stamp,
            side,
            started: Instant::now(),
        };
        if self
            .engines
            .genmove(seat, request, target, side, time_left, !r.settings.ponder)
        {
            r.turn = Some(turn);
        } else {
            self.match_end(MatchEnd::Retired, None);
        }
    }
    pub(super) fn match_event(&mut self, event: RuntimeEvent) -> Option<RuntimeEvent> {
        let owned = match &event {
            RuntimeEvent::GameReply { game, .. }
            | RuntimeEvent::GameReleased { game, .. }
            | RuntimeEvent::Genmove { game, .. } => self
                .matches
                .run
                .as_ref()
                .is_some_and(|r| r.sides.iter().any(|p| p.reservation == *game)),
            _ => false,
        };
        match event {
            RuntimeEvent::Ready { instance } => {
                self.matches.awaiting_exit.retain(|id| *id != instance);
                self.match_setup();
                Some(RuntimeEvent::Ready { instance })
            }
            RuntimeEvent::GameReply {
                game,
                command,
                ok,
                text,
            } if owned => {
                self.match_reply(game, command, ok, text);
                None
            }
            RuntimeEvent::Genmove {
                game,
                request,
                doc,
                node,
                stamp,
                reply,
            } if owned => {
                self.match_genmove(game, request, doc, node, stamp, reply);
                self.engines.game_move_dropped(game, request);
                None
            }
            RuntimeEvent::GameReleased { game, failure } if owned => {
                let r = self.matches.run.as_mut().unwrap();
                let index = r.sides.iter().position(|p| p.reservation == game)?;
                let p = &mut r.sides[index];
                if p.released {
                    return None;
                }
                p.released = true;
                if r.phase == MatchPhase::Starting {
                    let key = p.start_failure.unwrap_or(if p.setup { "matchClosed" } else { "matchNotLoaded" });
                    self.matches.notices.push(participant_notice(key, index, &p.entry_name));
                }
                if let Some(failure) = failure {
                    r.stop_batch = true;
                    // The parameter transaction reports its own failures, including a lost
                    // process. Only a failed handback of this seat belongs to the outcome.
                    if p.restoring || (failure != LeaseFailure::TransportClosed && (p.rules.modified || !p.restore.is_empty())) {
                        if let Some(outcome) = &mut r.outcome {
                            outcome.unrestored.push((index as u8 + 1, p.entry_name.clone()));
                        }
                    }
                }
                if !matches!(r.phase, MatchPhase::Ending | MatchPhase::BetweenGames) {
                    self.match_end(MatchEnd::Retired, None);
                }
                self.match_retirement();
                None
            }
            // A participant that ends retires the match and is restarted or replaced after it; like
            // Java (`Leelaz.finishTerminatedReaderIncarnation`, participant recovery HANDLED) its
            // end is logged, not shown as an engine failure.
            RuntimeEvent::Failed(f) => {
                if f.foreground && (self.matches.awaiting_exit.contains(&f.instance)
                    || self.matches.run.as_ref().is_some_and(|r| r.sides.iter().any(|p| p.instance == f.instance)))
                {
                    self.matches.foreground_failure = self.engines.foreground_failure_reason().map(|(_, number, _)| number);
                }
                if let Some(at) = self.matches.awaiting_exit.iter().position(|id| *id == f.instance) {
                    self.matches.awaiting_exit.swap_remove(at);
                    if !self.matches.run.as_ref().is_some_and(|r| r.sides.iter().any(|p| p.instance == f.instance)) {
                        self.log(true, format!("match participant {} exited after release", f.instance));
                        return None;
                    }
                }
                let Some(r) = self.matches.run.as_mut() else {
                    return Some(RuntimeEvent::Failed(f));
                };
                let Some(p) = r.sides.iter_mut().find(|p| p.instance == f.instance) else {
                    return Some(RuntimeEvent::Failed(f));
                };
                let reason = start_failure(&f);
                if r.phase == MatchPhase::Starting && !p.released {
                    p.start_failure = Some(reason);
                }
                r.failed.push((f.profile_id, f.foreground));
                self.log(true, format!("match participant {} failed: {reason}", f.instance));
                None
            }
            event => Some(event),
        }
    }
    fn match_reply(&mut self, seat: u64, command: u64, ok: bool, text: String) {
        let Some(r) = &mut self.matches.run else { return };
        if let Some(at) = r.komi_awaiting.iter().position(|c| *c == (seat, command)) {
            r.komi_awaiting.remove(at);
            if !ok {
                self.match_end(MatchEnd::Retired, None);
                // EngineManager.java:7728–7756 retires both possibly modified participants.
                let instances = self
                    .matches
                    .run
                    .as_ref()
                    .map(|run| run.sides.each_ref().map(|p| p.instance));
                if let Some(instances) = instances {
                    for instance in instances {
                        self.engines.terminate(instance);
                    }
                    self.drain_engine_events();
                }
                return;
            }
            if r.komi_awaiting.is_empty() {
                if let Some(komi) = r.komi_in_flight.take() {
                    self.apply_komi(komi);
                }
                self.match_apply_pending_komi();
                self.match_params_proceed();
                self.sync_engine();
                self.match_dispatch();
            }
            return;
        }
        let Some(p) = r.sides.iter_mut().find(|p| p.reservation == seat) else {
            return;
        };
        if let Some(at) = p.awaiting.iter().position(|c| *c == command) {
            p.awaiting.remove(at);
        }
        if self.match_params_reply(seat, command, ok, &text) {
            if self.matches.run.as_ref().is_some_and(|r| r.phase == MatchPhase::Ending) {
                self.match_release();
            } else {
                self.match_setup();
            }
            return;
        }
        let Some(r) = &mut self.matches.run else { return };
        let ending = r.phase == MatchPhase::Ending;
        let Some(index) = r.sides.iter().position(|p| p.reservation == seat) else {
            return;
        };
        let p = &mut r.sides[index];
        let mut rejected = "matchSetupRejected";
        let mut snapshot = false;
        let mut rules_reply = false;
        let mut snapshot_failed = false;
        if let Some(at) = p.captures.iter().position(|(c, _)| *c == command) {
            let (_, name) = p.captures.remove(at);
            match name.as_str() {
                "rules" | "setRules" | "verifyRules" => {
                    use rules::{RulesReason, RulesStatus};
                    rules_reply = true;
                    let set = name == "setRules";
                    let read = (ok && !set)
                        .then(|| crate::engine::rules::KataRules::parse(&text))
                        .flatten();
                    // What the engine had before the overlay is what its handback sets again,
                    // also when the game ended while the answer was on its way.
                    if name == "rules" {
                        p.rules.original = read.clone();
                    }
                    // Leelaz.completeEngineRulesCommand: a refused command fails the side's rules
                    // operation, an unreadable answer is an invalid readback, an answer is
                    // observed. The game is decided once both sides have answered everything
                    // (match_setup); a game already ending decides nothing.
                    if !ending {
                        match (ok, set, read) {
                            (false, true, _) => p.rules.fail(RulesStatus::SetFailed, RulesReason::SetRejected),
                            (false, false, _) => p.rules.fail(RulesStatus::QueryFailed, RulesReason::QueryRejected),
                            (true, false, Some(read)) => p.rules.report(read, name == "rules"),
                            (true, false, None) => p.rules.fail(RulesStatus::QueryFailed, RulesReason::InvalidReadback),
                            (true, true, _) => {}
                        }
                    }
                }
                "timeSettings" => rejected = "matchTimeRejected",
                "snapshotPda" | "snapshotWrn" => {
                    snapshot = true;
                    let value = ok
                        .then(|| text.trim().parse::<f64>().ok())
                        .flatten()
                        .filter(|value| value.is_finite());
                    snapshot_failed = value.is_none();
                    if name == "snapshotPda" {
                        p.pda = value;
                    } else {
                        p.wrn = value;
                    }
                }
                _ => {}
            }
        }
        if !ok && !snapshot && !rules_reply && !ending {
            if r.phase == MatchPhase::Starting {
                self.matches.notices.push(participant_notice(rejected, index, &p.entry_name));
            }
            self.match_end(MatchEnd::Retired, None);
            return;
        }
        if snapshot_failed {
            self.log(
                true,
                "engine does not report the match comment parameter; omitting its unknown value".into(),
            );
        }
        if ending {
            self.match_release();
        } else {
            self.match_setup();
        }
    }
    fn match_genmove(&mut self, seat: u64, request: u64, doc: u64, node: NodeId, stamp: u64, reply: GenmoveReply) {
        let Some(r) = &mut self.matches.run else { return };
        let Some(turn) = r.turn.take_if(|t| t.seat == seat && t.request == request) else {
            return;
        };
        if !matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused)
            || turn.game != r.game
            || turn.doc != doc
            || doc != self.doc.id
            || node != self.cursor
            || node != turn.node
            || stamp != turn.stamp
            || self.doc.record.node(node).stamp != stamp
        {
            return;
        }
        let n = side_index(r.first_is_black, turn.side);
        r.sides[n].seconds += turn.started.elapsed().as_secs_f64();
        if let Some(clock) = &mut r.sides[n].clock {
            clock.elapse((turn.started.elapsed().as_millis() / 10) as u64);
        }
        let evaluation = self.store.get(&self.doc.record, node).cloned();
        if let Some(evaluation) = evaluation {
            self.matches.run.as_mut().unwrap().sides[n].visits += evaluation.visits as f64;
            self.match_record_analysis(&evaluation, turn.started.elapsed());
        }
        // Leelaz.parseLineForGenmovePk checks resign before the move-count/full-board guards.
        if matches!(reply, GenmoveReply::Resign) {
            self.match_end(MatchEnd::Resigned, Some(turn.side.opposite()));
            return;
        }
        if self.match_rule_ended() {
            return;
        }
        if self.doc.record.node(node).move_number > self.match_max_moves() {
            self.match_end(MatchEnd::MaxMoves, None);
            return;
        }
        match reply {
            GenmoveReply::Move(point) => self.match_commit(Some(point), turn.side, Some((seat, request))),
            GenmoveReply::Pass => self.match_commit(None, turn.side, Some((seat, request))),
            GenmoveReply::Resign => self.match_end(MatchEnd::Resigned, Some(turn.side.opposite())),
            GenmoveReply::Failed(_) => self.match_end(MatchEnd::Retired, None),
        }
        self.match_apply_pending_komi();
    }
    fn match_max_moves(&self) -> u32 {
        let r = self.matches.run.as_ref().unwrap();
        if r.values.max_moves_enabled && r.values.max_moves > 0 {
            r.values.max_moves
        } else {
            u32::from(self.doc.record.size.width) * u32::from(self.doc.record.size.height) * 2
        }
    }

    /// The record's rules ended the game at the current node (a Gomoku five, its maker wins; a
    /// full board or two passes in a row, a draw): the game ends so. Whether it did. Java ended a
    /// full no-capture board as out of moves.
    fn match_rule_ended(&mut self) -> bool {
        let Some((result, _)) = self.rule_end() else { return false };
        let (end, winner, draw) = match result {
            RuleResult::Win { winner } => (MatchEnd::Five, Some(winner), None),
            RuleResult::Draw { reason } => (MatchEnd::Draw, None, Some(reason)),
        };
        self.matches.run.as_mut().unwrap().draw = draw;
        self.match_end(end, winner);
        true
    }
    /// Two passes in a row end a Go game by counting; on a Gomoku record the rules make them a
    /// draw ([`Self::match_rule_ended`]).
    fn match_double_pass(&self) -> bool {
        let rec = &self.doc.record;
        rec.game_type() == GameType::Go
            && matches!(rec.node(self.cursor).kind, NodeKind::Pass { .. })
            && rec.parent(self.cursor).is_some_and(|p| matches!(rec.node(p).kind, NodeKind::Pass { .. }))
    }
    fn match_commit(&mut self, point: Option<Point>, side: Stone, request: Option<(u64, u64)>) {
        // The black engine chose a 禁手点 (its rules are not the record's): nothing is played and
        // the game ends without a result.
        if let Some(forbidden) = point.and_then(|p| self.forbidden_move(side, p)) {
            self.log(true, format!("the black engine chose a forbidden point: {forbidden:?}"));
            self.matches.run.as_mut().unwrap().forbidden = Some(forbidden);
            self.match_end(MatchEnd::ForbiddenMove, None);
            return;
        }
        let edit = match point {
            Some(point) => DocumentEdit::Play {
                at: self.cursor,
                color: side,
                point,
                alternate: false,
                rules: self.play_rules(),
            },
            None => DocumentEdit::Pass {
                at: self.cursor,
                color: side,
            },
        };
        let Some(node) = self.apply_edit(edit).ok().and_then(|a| a.node) else {
            self.match_end(MatchEnd::Retired, None);
            return;
        };
        self.cursor = node;
        self.engines.want(None, false);
        if let Some((seat, request)) = request {
            self.engine_move_committed(seat, request, self.doc.record.node(node).stamp);
        }
        if self.sounds_on() {
            self.sounds.push(super::step_sound(&self.doc.record, node));
        }
        if self.match_rule_ended() {
            return;
        }
        if self.match_double_pass() {
            self.match_end(MatchEnd::DoublePass, None);
            return;
        }
        self.match_foreground();
        self.sync_engine();
        self.match_dispatch();
    }
    pub(super) fn match_after_manual(&mut self) {
        if self.match_rule_ended() {
            return;
        }
        if self.match_double_pass() {
            self.match_end(MatchEnd::DoublePass, None);
        } else {
            self.match_foreground();
            self.sync_engine();
        }
    }
    pub(super) fn match_wants_analysis(&self, node: NodeId) -> bool {
        node == self.cursor
            && !self.analysis_hold
            && self.matches.run.as_ref().is_some_and(|r| {
                r.values.kind == GameKind::Analysis
                    && r.phase == MatchPhase::Playing
                    && r.komi_pending.is_none()
                    && r.komi_in_flight.is_none()
                    && r.komi_awaiting.is_empty()
                    && !self.match_params_blocked()
            })
    }
    pub(super) fn match_analysis(&mut self, result: &NodeAnalysisView, elapsed: Duration) {
        if !self.match_wants_analysis(result.node) {
            return;
        }
        let moves = self.doc.record.node(self.cursor).move_number;
        if moves > self.match_max_moves() {
            self.match_end(MatchEnd::MaxMoves, None);
            return;
        }
        let Some(best) = result.candidates.first() else { return };
        let side = self.match_side();
        let cursor = self.cursor;
        let r = self.matches.run.as_mut().unwrap();
        let carried = if r.move_time.0 == cursor { r.move_time.1 } else { Duration::ZERO };
        r.move_time = (cursor, carried, elapsed);
        let elapsed = carried + elapsed;
        let n = side_index(r.first_is_black, side);
        let v = &r.values;
        let seconds = if n == 0 { v.first_seconds } else { v.second_seconds };
        let visits = if n == 0 { v.first_visits } else { v.second_visits };
        let first = if n == 0 {
            v.first_move_visits
        } else {
            v.second_move_visits
        };
        if !(r.play_now
            || (v.time_enabled && seconds > 0.0 && elapsed.as_secs_f64() >= seconds)
            || (v.visits_enabled && visits > 0 && result.visits >= u64::from(visits))
            || (v.first_move_visits_enabled && first > 0 && best.visits >= u64::from(first)))
        {
            return;
        }
        r.play_now = false;
        let policy = if n == 0 {
            r.settings.first_resign
        } else {
            r.settings.second_resign
        };
        let p = &mut r.sides[n];
        p.seconds += elapsed.as_secs_f64();
        p.visits += result.visits as f64;
        if best.winrate < policy.winrate && moves > policy.min_move {
            p.resign_count += 1;
        } else {
            p.resign_count = 0;
        }
        let resign_now =
            p.resign_count >= policy.consecutive_moves && best.winrate < policy.winrate && moves > policy.min_move;
        let random = r.values.random_moves_enabled && moves <= r.values.random_moves;
        let diff = r.values.random_winrate_diff;
        let check = r.settings.check_random_visits;
        let percent = r.settings.random_visits_percent;
        self.match_record_analysis(result, elapsed);
        if resign_now {
            self.match_end(MatchEnd::Resigned, Some(side.opposite()));
            return;
        }
        // Leelaz.randomBestmove: the first candidate is unconditional; others compare with
        // the maximum visits across all candidates, not necessarily the first candidate's visits.
        let max_visits = if random && check {
            result
                .candidates
                .iter()
                .map(|candidate| candidate.visits)
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        let eligible = |candidate: &&CandidateView| {
            std::ptr::eq(*candidate, best)
                || (best.winrate - candidate.winrate <= diff
                    && (!check || candidate.visits as f64 >= max_visits as f64 * percent / 100.0))
        };
        let chosen = if random {
            let count = result.candidates.iter().filter(eligible).count();
            if count == 0 {
                best
            } else {
                result
                    .candidates
                    .iter()
                    .filter(eligible)
                    .nth(self.match_random(count))
                    .unwrap()
            }
        } else {
            best
        };
        self.match_commit(chosen.point, side, None);
    }
    fn match_end(&mut self, end: MatchEnd, winner: Option<Stone>) {
        let Some(r) = self.matches.run.as_mut() else { return };
        if r.phase == MatchPhase::BetweenGames {
            if end == MatchEnd::UserStopped {
                self.match_finish_batch();
            }
            return;
        }
        if r.phase == MatchPhase::Ending {
            return;
        }
        let started = r.phase != MatchPhase::Starting;
        // The game's 本局规则 (EngineGameModule.freezeRecordOnCurrentHistoryLocked and
        // onOwnerStartFailed): a played game's are complete, on its document as well; a start
        // failing after its rules were decided keeps that decision; one ending before keeps what
        // the engines answered as failed, an answer still waiting for its readback included, or
        // nothing when none answered (Java went on showing 正在检查本局规则 after such a start).
        if started {
            if let Some(live) = self
                .matches
                .rules
                .as_mut()
                .filter(|s| s.phase == rules::RulesPhase::Playing)
            {
                live.phase = rules::RulesPhase::Completed;
            }
            if let Some((_, record)) = self.matches.rules_record.as_mut().filter(|(doc, _)| *doc == r.doc) {
                record.phase = rules::RulesPhase::Completed;
            }
        } else if let Some(live) = self.matches.rules.as_mut() {
            match live.phase {
                rules::RulesPhase::Playing => live.phase = rules::RulesPhase::Failed,
                rules::RulesPhase::Preparing => {
                    let answered = r.sides.iter().any(|p| p.rules.answered());
                    self.matches.rules = answered
                        .then(|| rules::RulesSnapshot::of(r, rules::RulesPhase::Failed, false))
                        .flatten();
                }
                _ => {}
            }
        }
        self.match_params_cut(end);
        let r = self.matches.run.as_mut().unwrap();
        r.phase = MatchPhase::Ending;
        r.handing_back = false;
        r.setup_deadline = Some(Instant::now() + MATCH_RETIRE);
        r.turn = None;
        r.komi_pending = None;
        r.komi_in_flight = None;
        r.komi_awaiting.clear();
        // A refused 禁手点 or 引擎类别 would recur with the same engines: the batch stops with the game.
        let unfinished =
            matches!(end, MatchEnd::UserStopped | MatchEnd::Retired | MatchEnd::ForbiddenMove | MatchEnd::CategoryMismatch);
        if unfinished {
            r.stop_batch = true;
        }
        let result = match (end, winner) {
            (MatchEnd::Draw, _) => "0".to_string(),
            (MatchEnd::Five, Some(side)) => format!("{}+", if side == Stone::Black { "B" } else { "W" }),
            (_, Some(side)) => format!("{}+R", if side == Stone::Black { "B" } else { "W" }),
            (_, None) => String::new(),
        };
        if started && !unfinished {
            r.completed += 1;
            let score = &mut r.score;
            score.total_seconds += r.sides.iter().map(|p| p.seconds).sum::<f64>();
            for (n, p) in r.sides.iter().enumerate() {
                r.total_seconds[n] += p.seconds;
            }
            score.first_visits += r.sides[0].visits;
            score.second_visits += r.sides[1].visits;
            record_outcome(score, end, winner, r.first_is_black);
            if let Some(opening) = r.opening.filter(|_| matches!(end, MatchEnd::Resigned | MatchEnd::Five | MatchEnd::Draw)) {
                let at = r
                    .opening_scores
                    .iter()
                    .position(|(i, _)| *i == opening as u32)
                    .unwrap_or_else(|| {
                        r.opening_scores.push((opening as u32, MatchScoreView::default()));
                        r.opening_scores.len() - 1
                    });
                if matches!(end, MatchEnd::Resigned | MatchEnd::Five | MatchEnd::Draw) {
                    record_outcome(&mut r.opening_scores[at].1, end, winner, r.first_is_black);
                }
            }
        }
        r.outcome = Some(MatchOutcomeView {
            game: r.game,
            ordinal: r.ordinal,
            games_dir: self
                .storage
                .save_dir
                .parent()
                .unwrap_or(Path::new("."))
                .join("EngineGames")
                .to_string_lossy()
                .into_owned(),
            batch: r.values.batch_enabled,
            end,
            started,
            winner,
            result: result.clone(),
            batch_finished: r.stop_batch || r.ordinal >= r.limit,
            score: r.score.clone(),
            saved_paths: Vec::new(),
            saved_record: r.saved_record,
            unrestored: Vec::new(),
            forbidden: r.forbidden.take(),
            category_stop: r.category_stop.take(),
            draw: r.draw.take(),
        });
        for p in &r.sides {
            self.engines.cancel_genmove(p.reservation);
        }
        let save = started && !unfinished && (r.values.auto_save || r.values.batch_enabled);
        // A start that never played leaves no engine game (EngineManager.java:5310); a played
        // game keeps the marks with its scoring side (`changeEngIcoForEndPk`, 15801-15805).
        let r = self.matches.run.as_ref().unwrap();
        self.pk_board = started.then(|| (r.doc, self.match_score_side(r)));
        let _ = self.edit_document(DocumentEdit::SetResult { result });
        let _ = self.edit_document(DocumentEdit::SetAsMain { node: self.cursor });
        if save {
            self.match_record_totals();
            self.match_save(end, winner);
        }
        self.paused = true;
        // A match that never played leaves the 死活分析 it was asked for in, with its record.
        if !self.step_back() {
            self.sync_engine();
        }
        self.match_release();
    }
    fn match_release(&mut self) {
        let Some(r) = self.matches.run.as_mut().filter(|r| r.phase == MatchPhase::Ending) else {
            return;
        };
        // Java restores the batch's breadth and aggressiveness once the batch ends, before its
        // engines are given back; the games of a batch keep them in between. A batch stopped
        // while a game was already giving its engines back restores them once they are back
        // (`match_finish_batch`).
        let mut stop = Vec::new();
        if (r.stop_batch || r.ordinal >= r.limit) && !r.handing_back {
            let Some(failed) = self.match_params_restored() else {
                // Each restore command has its own answer limit.
                if let Some(r) = self.matches.run.as_mut() {
                    r.setup_deadline = None;
                }
                return;
            };
            stop = failed;
        }
        let Some(r) = self.matches.run.as_mut() else { return };
        r.handing_back = true;
        r.setup_deadline.get_or_insert_with(|| Instant::now() + MATCH_RETIRE);
        // EngineManager.restoreMatchRulesBeforeRelease: an engine the game's rules were sent to
        // gets its own rules back, read back to be sure, whichever way the game ended; one whose
        // own rules are unknown cannot be given back as usable.
        let seats: Vec<_> = r
            .sides
            .iter_mut()
            .filter(|p| !p.released && p.awaiting.is_empty() && !stop.contains(&p.instance))
            .map(|p| {
                let (mut restore, original, unknown) = match p.rules.handback() {
                    rules::RulesHandback::Untouched => (Vec::new(), None, false),
                    rules::RulesHandback::Restore(original) => (
                        vec![format!("kata-set-rules {}", original.to_gtp_argument())],
                        Some(original.clone()),
                        false,
                    ),
                    rules::RulesHandback::Unknown => (Vec::new(), None, true),
                };
                restore.extend(p.restore.iter().cloned());
                p.restoring = unknown || !restore.is_empty();
                (p.reservation, restore, original, unknown)
            })
            .collect();
        for (seat, restore, original, unknown) in seats {
            if unknown {
                self.engines.game_mark_restore_failed(seat);
            }
                let instance = self.engines.game_instance(seat);
            self.engines.release_game_verified(seat, &restore, original);
                // Capture before the next input: the reader may already have removed the
                // instance by the time the queued release is delivered ahead of its EOF.
                if let Some(id) = instance.filter(|_| self.engines.game_instance(seat).is_none()) {
                    self.matches.awaiting_exit.retain(|id| self.engines.phase(*id).is_some());
                    self.matches.awaiting_exit.push(id);
                }
        }
        // An engine that may still hold a game value is stopped rather than reused as if restored.
        if !stop.is_empty() {
            for instance in stop {
                self.engines.terminate(instance);
            }
            self.drain_engine_events();
        }
        self.match_retirement();
    }
    fn match_retirement(&mut self) {
        // Both readers can exit while the parameter transaction still owns an unanswered
        // write. Its deadline will complete the transaction and call match_release again.
        if self.match_params_restoring() {
            return;
        }
        let Some(r) = self.matches.run.as_mut() else { return };
        if r.phase == MatchPhase::BetweenGames && (r.stop_batch || r.ordinal >= r.limit) {
            self.match_finish_batch();
            return;
        }
        if r.phase != MatchPhase::Ending || !r.sides.iter().all(|p| p.released) {
            return;
        }
        // Handback proceeds independently. Only publish the result and advance
        // the batch once this game's writes have all answered.
        if r.image_pending || r.sgf_ticket.is_some() || r.summary_ticket.is_some() {
            r.setup_deadline = None;
            return;
        }
        let batch_finished = r.stop_batch || r.ordinal >= r.limit;
        // A batch closed between games has no game outcome left to report.
        if let Some(mut outcome) = r.outcome.take() {
            outcome.saved_record = r.saved_record;
            outcome.batch_finished = batch_finished;
            self.matches.outcome = Some(outcome);
        }
        if batch_finished {
            self.match_finish_batch();
        } else {
            r.phase = MatchPhase::BetweenGames;
            r.next_game = Some(Instant::now() + Duration::from_millis(1));
        }
    }
    /// The batch is over. Its engines are given back already; when they still hold values of the
    /// batch (it ended after its last game handed them back), they are taken again for the
    /// parameter restore first.
    fn match_finish_batch(&mut self) {
        if !self.match_params_dirty() {
            self.match_closed();
            return;
        }
        let Some(r) = self.matches.run.as_mut() else { return };
        r.phase = MatchPhase::Ending;
        r.handing_back = false;
        r.stop_batch = true;
        r.next_game = None;
        r.setup_deadline = Some(Instant::now() + MATCH_RETIRE);
        for p in &mut r.sides {
            // A process that cannot be taken keeps no seat; the restore reports it.
            if let Ok(seat) = self.engines.reserve_game_instance(p.instance) {
                p.reservation = seat;
                p.released = false;
                p.awaiting.clear();
                p.captures.clear();
                p.restore.clear();
                // Its rules were given back with the last game: this release gives back only the
                // parameters.
                p.rules.modified = false;
            }
        }
        self.match_release();
    }
    /// The match is over and retired: participants that ended during it start again, synced to
    /// the position then current when one held the foreground seat. An entry that played itself
    /// keeps one process, the foreground one when it is there.
    fn match_closed(&mut self) {
        let Some(run) = self.matches.run.take() else { return };
        // All writes have answered. Taking the run is the one closing edge shared by
        // normal finishes, interruptions and stops between games (no outcome).
        if run.save_failures != MatchSaveFailures::default() {
            let mut notice = MatchNotice::new("matchSaveFailures");
            notice.save_failures = Some((run.game, run.save_failures));
            self.matches.notices.push(notice);
        }
        let [first, second] = &run.sides;
        if first.profile == second.profile
            && self.engines.phase(first.instance).is_some()
            && self.engines.phase(second.instance).is_some()
        {
            let extra = if self.engines.foreground() == Some(second.instance) { first } else { second };
            self.engines.terminate(extra.instance);
        }
        for (profile, foreground) in run.failed {
            self.restart_participant(&profile, foreground);
        }
        self.sync_engine();
    }
    pub(super) fn match_deadline(&self) -> Option<Instant> {
        let run = self.matches.run.as_ref()?;
        run.next_game
            .into_iter()
            .chain(run.setup_deadline)
            .chain(self.match_params_deadline())
            .min()
    }
    pub(super) fn match_tick(&mut self, now: Instant) -> bool {
        if self.match_params_tick(now) {
            return true;
        }
        let expired = self
            .matches
            .run
            .as_ref()
            .is_some_and(|run| run.setup_deadline.is_some_and(|deadline| now >= deadline));
        if expired {
            let starting = self
                .matches
                .run
                .as_ref()
                .is_some_and(|run| run.phase == MatchPhase::Starting);
            if starting {
                // An unanswered rules command times out that side's operation (Leelaz
                // EngineRulesOperation), and the start fails with the rules time-out message.
                use rules::{RulesReason, RulesStatus};
                let run = self.matches.run.as_mut().unwrap();
                let mut timed_out = None;
                for (index, p) in run.sides.iter_mut().enumerate() {
                    let waits = |role: &str| p.captures.iter().any(|(_, name)| name == role);
                    let failure = if waits("rules") || (waits("verifyRules") && !waits("setRules")) {
                        Some((RulesStatus::QueryFailed, RulesReason::QueryTimeout))
                    } else if waits("setRules") {
                        Some((RulesStatus::SetFailed, RulesReason::SetTimeout))
                    } else {
                        None
                    };
                    if let Some((status, reason)) = failure.filter(|_| p.rules.status == RulesStatus::Pending) {
                        p.rules.fail(status, reason);
                        timed_out.get_or_insert(index);
                    }
                }
                let notice = if let Some(index) = timed_out {
                    participant_notice("MatchRules.failed.timeout", index, &run.sides[index].entry_name)
                } else if let Some((index, p)) = run.sides.iter().enumerate().find(|(_, p)| !p.setup || !p.awaiting.is_empty()) {
                    let key = if p.setup { "matchTimeout" } else { "matchLoadTimeout" };
                    participant_notice(key, index, &p.entry_name)
                } else {
                    MatchNotice::new("matchTimeout")
                };
                self.matches.notices.push(notice);
                self.match_end(MatchEnd::Retired, None);
            }
            // Seats still owing answers are given up as unrestored. A restore of the batch's
            // parameters the end started goes first, one command at a time with its own answer
            // limits: it gives every captured process its values back or reports and stops it,
            // and the seats are given back after it (Java `restoreOriginals`).
            if !self.match_params_restoring() {
                if let Some(run) = self.matches.run.as_mut() {
                    run.setup_deadline = None;
                    let seats = run.sides.each_ref().map(|participant| participant.reservation);
                    for seat in seats {
                        self.engines.abandon_game(seat);
                    }
                }
            }
            self.drain_engine_events();
            return true;
        }
        let Some(r) = self
            .matches
            .run
            .as_mut()
            .filter(|r| r.phase == MatchPhase::BetweenGames && r.next_game.is_some_and(|d| now >= d))
        else {
            return false;
        };
        r.ordinal += 1;
        if r.library.is_some() && !r.settings.sgf_start && !r.settings.sgf_random {
            // An 开局库 in order: the second game of each opening exchanges colours.
            r.first_is_black = r.ordinal % 2 == 1;
        } else if r.values.exchange_colors {
            r.first_is_black = !r.first_is_black;
        }
        self.matches.next += 1;
        r.game = self.matches.next;
        r.phase = MatchPhase::Starting;
        r.next_game = None;
        r.setup_deadline = Some(now + MATCH_STARTUP);
        for (index, p) in r.sides.iter_mut().enumerate() {
            let Ok(seat) = self.engines.reserve_game_instance(p.instance) else {
                self.matches.notices.push(participant_notice("matchUnavailable", index, &p.entry_name));
                self.match_end(MatchEnd::Retired, None);
                return true;
            };
            p.reservation = seat;
            p.setup = false;
            p.start_failure = None;
            p.restoring = false;
            p.awaiting.clear();
            p.captures.clear();
            p.restore.clear();
            p.released = false;
            p.resign_count = 0;
            p.rules = rules::SideRules::default();
            p.seconds = 0.0;
            p.visits = 0.0;
        }
        r.previous = [None, None];
        r.recorded = None;
        r.move_time = (ROOT, Duration::ZERO, Duration::ZERO);
        self.match_prepare_board();
        self.match_rules_publish(rules::RulesPhase::Preparing, false);
        self.match_setup();
        true
    }
    /// SetKomi during a game: a Go game's engines take the new komi between moves. A Gomoku game
    /// has no komi (its engines take the 和棋归属, which goes to them as it changes).
    pub(super) fn match_revise_komi(&mut self, value: f64) -> bool {
        let Some(r) = self
            .matches
            .run
            .as_mut()
            .filter(|r| r.go && matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused))
        else {
            return false;
        };
        r.komi_pending = Some(value);
        self.sync_engine();
        self.match_apply_pending_komi();
        true
    }
    fn match_apply_pending_komi(&mut self) {
        let Some(r) = self.matches.run.as_mut().filter(|r| {
            r.turn.is_none()
                && r.komi_in_flight.is_none()
                && matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused)
        }) else {
            return;
        };
        let Some(komi) = r.komi_pending.take() else { return };
        r.komi_in_flight = Some(komi);
        for p in &r.sides {
            if let Some(command) = self.engines.game_send(p.reservation, &format!("komi {komi}")) {
                r.komi_awaiting.push((p.reservation, command));
            }
        }
    }
    /// `SetKataPDA.kataGoPdaEngineGameParticipantOrPrimary`: during an engine game (playing or
    /// paused) the first participant that is a `KataGoPda`, whichever engine is in front.
    pub(super) fn match_pda_participant(&self) -> Option<InstanceId> {
        let r = self.matches.run.as_ref().filter(|r| matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused))?;
        r.sides.iter().map(|p| p.instance).find(|&id| self.engines.is_kata_go_pda(id))
    }
    /// The name of `rules` (a preset name or JSON, as the settings hold them) in the display
    /// language: their engine-game rules choice's (`MatchRuleOption.displayName`), else 自定义.
    fn match_rules_name(&self, rules: &str) -> String {
        self.match_text(
            crate::engine::rules::KataRules::parse(rules)
                .as_ref()
                .map_or("NewEngineGameDialog.matchRules.custom", crate::engine::rules::KataRules::match_name_key),
        )
    }
    pub(super) fn match_view(&self) -> Option<MatchView> {
        let r = self.matches.run.as_ref()?;
        let thinking = matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused).then(|| self.match_side());
        let rules_unverified = r
            .sides
            .iter()
            .enumerate()
            .filter(|(_, p)| r.go && p.rules.unsupported_confirmation())
            .map(|(index, p)| {
                let identity = if index == 0 {
                    &r.settings.first
                } else {
                    &r.settings.second
                };
                MatchRulesUnverified {
                    name: p.name.clone(),
                    commands: identity.commands.clone(),
                    side: Some(if (index == 0) == r.first_is_black {
                        Stone::Black
                    } else {
                        Stone::White
                    }),
                    reason_key: "MatchRules.unconfirmed".into(),
                }
            })
            .collect();
        Some(MatchView {
            id: r.id,
            game: r.game,
            phase: r.phase,
            kind: r.values.kind,
            batch: r.values.batch_enabled,
            ordinal: r.ordinal,
            batch_limit: r.limit,
            completed_games: r.completed,
            first_engine: self.match_entry_index(&r.sides[0].profile),
            second_engine: self.match_entry_index(&r.sides[1].profile),
            first_name: r.sides[0].name.clone(),
            second_name: r.sides[1].name.clone(),
            first_is_black: r.first_is_black,
            score: r.score.clone(),
            thinking_side: thinking,
            thinking_engine: thinking.map(|side| self.match_entry_index(&r.sides[side_index(r.first_is_black, side)].profile)),
            manual_moves: r.manual,
            can_play_now: r.phase == MatchPhase::Playing && r.values.kind == GameKind::Analysis,
            can_toggle_manual: thinking.is_some() && r.values.kind == GameKind::Analysis,
            can_resign: thinking.is_some(),
            rules: r.settings.rules.clone(),
            rules_consent_required: r.phase == MatchPhase::Starting
                && r.sides.iter().all(|p| p.setup && p.awaiting.is_empty())
                && !r.rules_consent
                && r.rules_admission() == rules::Admission::Unverified,
            rules_unverified,
            rules_target_name: r.rules_target_name.clone(),
            opening_index: r.opening.map(|i| i as u32),
            elapsed_seconds: r.started.elapsed().as_secs_f64(),
            move_clock: self.match_move_clock(r),
            parameters: self.match_params_view(),
        })
    }
    /// A game of the match is on in the open document (`EngineGameSnapshot.playing()`).
    fn match_game_on(&self) -> Option<&Run> {
        self.matches
            .run
            .as_ref()
            .filter(|r| r.doc == self.doc.id && matches!(r.phase, MatchPhase::Playing | MatchPhase::Paused))
    }
    /// The comment pane while a game is on (LizzieFrame.setComment's engine-game branch): with
    /// 显示上一手选点 the previous position's recorded comment; else the game's summary of the
    /// current search, the position's own comment, or with 记录选点信息到评论中 the previous
    /// position's summary, whose move time the pane replaces by the live one.
    pub(super) fn match_comment_pane(&self) -> Option<String> {
        let r = self.match_game_on()?;
        let rec = &self.doc.record;
        let parent = rec.parent(self.cursor);
        if self.config.matches.show_previous_bestmoves {
            if let Some(parent) = parent {
                return Some(rec.node(parent).comment.clone());
            }
        }
        if let Some(result) = self.store.get(rec, self.cursor) {
            return Some(self.match_comment_text(r, result));
        }
        let own = &rec.node(self.cursor).comment;
        if !own.is_empty() {
            return Some(own.clone());
        }
        let previous = parent.filter(|_| self.config.record.append_winrate_to_comment).map(|parent| {
            match &r.recorded {
                Some((doc, node, text)) if *doc == self.doc.id && *node == parent => text.clone(),
                _ => rec.node(parent).comment.clone(),
            }
        });
        Some(previous.unwrap_or_default())
    }
    /// The move being decided, timed as its record takes it (`SGFParser.appendTime`): a genmove
    /// turn from its request; an analysis game's current search with the time parameter
    /// revisions took from it, held while the position is not searched. Not while 显示上一手选点
    /// shows the previous position's comment.
    fn match_move_clock(&self, r: &Run) -> Option<MatchMoveClockView> {
        self.match_game_on()?;
        if self.config.matches.show_previous_bestmoves {
            return None;
        }
        let (side, elapsed, running) = match r.values.kind {
            GameKind::Genmove => {
                let turn = r.turn.as_ref().filter(|t| t.doc == r.doc && t.node == self.cursor)?;
                (turn.side, turn.started.elapsed(), true)
            }
            GameKind::Analysis => {
                let (node, carried, _) = r.move_time;
                let carried = if node == self.cursor { carried } else { Duration::ZERO };
                let (search, running) = self.match_search_time();
                (self.match_side(), carried + search, running)
            }
        };
        Some(MatchMoveClockView {
            side,
            elapsed_ms: elapsed.as_millis() as u64,
            running,
        })
    }
    /// An analysis game's search of the move being decided, as its results' `elapsed` counts it:
    /// since the foreground engine began searching the position, or while it does not, the latest
    /// result's. Whether it searches now.
    fn match_search_time(&self) -> (Duration, bool) {
        let search = self
            .match_wants_analysis(self.cursor)
            .then(|| self.engines.search_started(self.doc.id, self.cursor))
            .flatten();
        match (search, &self.matches.run) {
            (Some(started), _) => (started.elapsed(), true),
            (None, Some(r)) if r.move_time.0 == self.cursor => (r.move_time.2, false),
            _ => (Duration::ZERO, false),
        }
    }
    pub(super) fn take_match_outcome(
        &mut self,
    ) -> (
        Option<MatchOutcomeView>,
        Vec<MatchNotice>,
        Option<MatchWinrateImageRequest>,
    ) {
        (
            self.matches.outcome.take(),
            std::mem::take(&mut self.matches.notices),
            self.matches.image.take(),
        )
    }
    pub(super) fn match_outcome_copy(
        &self,
    ) -> (
        Option<MatchOutcomeView>,
        Vec<MatchNotice>,
        Option<MatchWinrateImageRequest>,
    ) {
        (
            self.matches.outcome.clone(),
            self.matches.notices.clone(),
            self.matches.image.clone(),
        )
    }
    pub fn match_winrate_path(&self, game: u64) -> Option<PathBuf> {
        self.matches
            .image_write
            .as_ref()
            .filter(|r| r.game == game)
            .map(|r| PathBuf::from(&r.path))
    }
    pub(super) fn take_match_saves(&mut self) -> Vec<SaveJob> {
        std::mem::take(&mut self.matches.jobs)
    }
    pub(super) fn match_save_finished(&mut self, ticket: u64, path: &str, written: bool) -> bool {
        let Some(r) = &mut self.matches.run else { return false };
        if r.sgf_ticket == Some(ticket) {
            r.sgf_ticket = None;
            if written {
                r.saved_record = true;
                if let Some(outcome) = &mut r.outcome {
                    outcome.saved_paths.push(path.to_owned());
                }
            } else {
                r.save_failures.unsaved_records += 1;
            }
        } else if r.summary_ticket == Some(ticket) {
            r.summary_ticket = None;
            // Each summary replaces the previous one with the complete score.
            r.save_failures.summary_failed = !written;
        } else {
            return false;
        }
        self.match_retirement();
        true
    }
    fn match_save(&mut self, end: MatchEnd, winner: Option<Stone>) {
        let r = self.matches.run.as_ref().unwrap();
        let black = side_index(r.first_is_black, Stone::Black);
        let names = (&r.sides[black].name, &r.sides[1 - black].name);
        let prefix = if r.values.batch_enabled {
            format!(
                "{}_{}",
                r.ordinal
                    + if r.values.start_number_enabled {
                        r.values.start_number.saturating_sub(1)
                    } else {
                        0
                    },
                r.opening.map_or_else(String::new, |i| format!(
                    "{}{}_",
                    super::exporting::java_text(self.active_language, "EngineGameInfo.openingSGFindex"),
                    i
                ))
            )
        } else {
            String::new()
        };
        let text = |key| self.match_text(key);
        let result = match end {
            MatchEnd::DoublePass => text("EngineManager.doublePassFileName"),
            MatchEnd::MaxMoves => text("EngineManager.outOfMoveFileName"),
            MatchEnd::Draw => format!("_{}", text("EngineGameInfo.gomokuDraw")),
            _ => {
                let side = winner.unwrap();
                format!(
                    "_{}({}){}",
                    text(if side == Stone::Black {
                        "Leelaz.black"
                    } else {
                        "Leelaz.white"
                    }),
                    if side == Stone::Black { names.0 } else { names.1 },
                    text("Leelaz.win")
                )
            }
        };
        let name = format!(
            "{prefix}{}({})_vs_{}({}){result}_{}",
            text("Leelaz.black"),
            names.0,
            text("Leelaz.white"),
            names.1,
            chrono::Local::now().format("%Y%m%d%H%M%S")
        );
        let path = r.folder.join(format!("{}.sgf", safe(&name)));
        let image = r.values.save_winrate;
        let batch = r.values.batch_enabled;
        let game = r.game;
        let summary_path = r.folder.join(format!("{}{}.txt", text("Leelaz.result"), r.timestamp));
        let summary = self.match_summary();
        let clean = !self.doc.unsaved();
        let mut job = self.begin_save(&path.to_string_lossy(), &self.record_application());
        if clean {
            self.doc.saved_revision = Some(self.doc.revision);
        }
        job.create_parent = true;
        let r = self.matches.run.as_mut().unwrap();
        r.sgf_ticket = Some(job.ticket);
        self.matches.jobs.push(job);
        if image {
            let request = MatchWinrateImageRequest {
                game,
                path: path.with_extension("png").to_string_lossy().into_owned(),
            };
            r.image_pending = true;
            self.matches.image = Some(request.clone());
            self.matches.image_write = Some(request);
        }
        if batch {
            let mut job = self.begin_save(&summary_path.to_string_lossy(), &self.record_application());
            job.text = summary;
            job.create_parent = true;
            self.matches.run.as_mut().unwrap().summary_ticket = Some(job.ticket);
            self.matches.jobs.push(job);
        }
    }
}
