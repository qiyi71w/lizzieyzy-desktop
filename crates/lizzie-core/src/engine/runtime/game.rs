//! The foreground engine reserved by a play mode (人机对弈, Java `EngineModeReservation` and the
//! `PLAY_MODE` availability it implies). Unlike the foreground analysis lease the engine keeps
//! following its seat's wish: the game position is the wish, and the game adds its own commands
//! (setup, time, handicap) and engine moves. Answers go to the holder as events; a reservation
//! ends only when the engine confirmed it is restored (`name` after the restore commands) or when
//! the engine is gone.

use std::time::{Duration, Instant};

use super::{
    color_letter, sync_commands, Engines, EngineKind, InstanceId, LeaseFailure, Purpose, Request, RuntimeEvent,
    Target, TargetKey, LEASE_RESTORE,
};
use crate::engine::gtp;
use crate::engine::rules::KataRules;
use crate::record::{Point, Stone};

/// Java `readBoardGmaRestoreResponseTimeoutMillis` (= `FOREGROUND_RELEASE_STOP_TIMEOUT_MILLIS`):
/// how long GMA's restore may wait for the engine.
const GMA_RESTORE: Duration = Duration::from_millis(8000);

/// What an engine answered to its move request.
#[derive(Clone, Debug, PartialEq)]
pub enum GenmoveReply {
    Move(Point),
    Pass,
    Resign,
    /// Refused, or an answer that names no move of this board.
    Failed(String),
}

/// A move asked for and not sent yet (the engine is busy with earlier commands).
struct Wanted {
    request: u64,
    target: Target,
    color: Stone,
    time_left: Option<String>,
    /// `nameCmdfornoponder`: stop thinking once the move is answered (`play-ponder` off).
    stop_after: bool,
}

struct InFlight {
    request: u64,
    gtp: u64,
    key: TargetKey,
    stop_after: bool,
    /// A position command before it was refused: the answer is for no position of the game.
    voided: bool,
}

pub(super) struct GameSeat {
    pub(super) id: u64,
    instance: InstanceId,
    /// One ReadBoard GMA hand (Java `ReadBoardGmaReservation`) rather than a play mode.
    readboard_gma: bool,
    wanted: Option<Wanted>,
    genmove: Option<InFlight>,
    /// The placeholder action an answered move left on the engine board, until the record has it.
    placed: Option<(u64, u64)>,
    /// The `name` that confirms the restore, once releasing.
    releasing: Option<u64>,
    /// The restore commands not answered yet; one refused leaves the engine unrestored.
    restoring: Vec<u64>,
    restore_failed: bool,
    release_answered: bool,
    verify_rules: Option<(u64, KataRules)>,
    deadline: Option<Instant>,
    /// How long the restore may take once the engine answers (Java's foreground restore watchdog;
    /// GMA uses its 8 s restore response limit).
    restore_window: Duration,
    /// Raw acknowledged replay/search owns this board, not ordinary browsing wishes.
    raw: bool,
}

impl GameSeat {
    pub(super) fn readboard_gma(&self) -> bool {
        self.readboard_gma
    }
}

/// A placeholder board action for the engine's own move: matches no node, so a move the record
/// never took is undone by the next sync.
fn placeholder(gtp: u64) -> u64 {
    u64::MAX - gtp
}

impl Engines {
    /// Reserves the foreground engine for a play mode (`beginEngineModeReservation`). Refused
    /// without a foreground engine, while it is lent or unrestored, while another game holds it,
    /// or while ReadBoard GMA holds it.
    pub fn reserve_game(&mut self) -> Result<u64, super::LeaseAvailability> {
        use super::LeaseAvailability as A;
        if !self.games.is_empty() { return Err(A::PlayMode); }
        if self.human_sl { return Err(A::HumanSlGame); }
        if self.readboard_gma { return Err(A::ReadBoardGma); }
        let id = self.foreground.ok_or(A::NoForegroundEngine)?;
        self.reserve_game_instance(id)
    }

    /// Reserves a particular process; different participants hold independent reservations.
    pub fn reserve_game_instance(&mut self, id: InstanceId) -> Result<u64, super::LeaseAvailability> {
        self.reserve_seat(id, false)
    }

    /// Reserves the foreground engine for one ReadBoard GMA hand or for giving GMA's runtime
    /// parameters back (`beginReadBoardGmaSession`): refused without a foreground engine, while it
    /// is unrestored or lent, or while any mode holds it. The GMA hold itself does not refuse it.
    pub fn reserve_readboard_gma(&mut self) -> Result<u64, super::LeaseAvailability> {
        use super::LeaseAvailability as A;
        if !self.games.is_empty() { return Err(A::PlayMode); }
        if self.human_sl { return Err(A::HumanSlGame); }
        let id = self.foreground.ok_or(A::NoForegroundEngine)?;
        self.reserve_seat(id, true)
    }

    fn reserve_seat(&mut self, id: InstanceId, readboard_gma: bool) -> Result<u64, super::LeaseAvailability> {
        use super::LeaseAvailability as A;
        let inst = self.get(id).ok_or(A::NoForegroundEngine)?;
        if self.application_exclusive { return Err(A::ApplicationExclusive); }
        if inst.unrestored.is_some() { return Err(A::EngineStateUnrestored); }
        if self.lease.is_some() { return Err(A::ExistingLease); }
        if self.games.iter().any(|g| g.instance == id) { return Err(A::PlayMode); }
        let game = self.next_lease;
        self.next_lease += 1;
        self.games.push(GameSeat {
            id: game, instance: id, readboard_gma, wanted: None, genmove: None, placed: None,
            releasing: None, restoring: Vec::new(), restore_failed: false, release_answered: false,
            verify_rules: None, deadline: None, raw: false,
            restore_window: if readboard_gma { GMA_RESTORE } else { LEASE_RESTORE },
        });
        Ok(game)
    }

    /// ReadBoard GMA is armed or busy: other modes and leases are refused with
    /// [`LeaseAvailability::ReadBoardGma`](super::LeaseAvailability::ReadBoardGma).
    pub fn set_readboard_gma(&mut self, busy: bool) {
        self.readboard_gma = busy;
    }

    /// Whether instance `id` is reserved by a ReadBoard GMA hand or is giving GMA's state back
    /// (Java refuses an automatic restart while `readBoardGmaReservation` or its restore barrier
    /// exists).
    pub(super) fn readboard_gma_holds(&self, id: InstanceId) -> bool {
        self.games.iter().any(|g| g.instance == id && g.readboard_gma)
    }

    /// Whether instance `id` is held by a raw exclusive GTP session (野狐 AI 直连,
    /// `beginExclusiveGtpSession`), which refuses an automatic restart (Leelaz.java:15224-15227).
    pub(super) fn exclusive_session_holds(&self, id: InstanceId) -> bool {
        self.games.iter().any(|g| g.instance == id && g.raw)
    }

    /// Whether a play mode, a match, HumanSL or ReadBoard GMA holds instance `id`.
    pub(super) fn in_game(&self, id: InstanceId) -> bool {
        self.games.iter().any(|g| g.instance == id)
    }

    /// The instance `game` holds, while it holds one.
    pub fn game_instance(&self, game: u64) -> Option<InstanceId> {
        self.games.iter().find(|g| g.id == game).map(|g| g.instance)
    }

    /// Whether instance `id` listed `command` (`list_commands`).
    pub fn has_command(&self, id: InstanceId, command: &str) -> bool {
        self.get(id).is_some_and(|i| i.has(command))
    }

    /// Whether instance `id` can analyse (Java `!noAnalyze`).
    pub fn can_analyze(&self, id: InstanceId) -> bool {
        self.get(id).is_some_and(|i| i.dialect().is_some())
    }

    /// The name a game records for instance `id` (`oriEnginename`).
    pub fn engine_name(&self, id: InstanceId) -> Option<String> {
        self.get(id).map(|i| i.display_name())
    }

    /// Whether the reservation is being given back (restore not yet confirmed).
    pub fn game_releasing(&self, game: u64) -> bool {
        self.games.iter().any(|g| g.id == game && g.releasing.is_some())
    }

    /// Whether instance `id` is being given back: a play mode's restore in flight, or HumanSL's
    /// foreground recovery (Java `foregroundRestoreSession`).
    pub(super) fn game_restoring(&self, id: InstanceId) -> bool {
        self.games
            .iter()
            .any(|g| g.instance == id && (g.releasing.is_some() || Some(g.id) == self.human_sl_restore))
    }

    /// Whether `game`'s engine is thinking about a move (asked or answering).
    pub fn game_thinking(&self, game: u64) -> bool {
        self.games.iter().any(|g| g.id == game && (g.wanted.is_some() || g.genmove.is_some()))
    }

    /// Sends a command of `game` now; its answer comes back as [`RuntimeEvent::GameReply`].
    pub fn game_send(&mut self, game: u64, command: &str) -> Option<u64> {
        let id = self.game_instance(game).filter(|_| !self.game_releasing(game))?;
        let n = self.send(id, command, Purpose::Game)?;
        self.fence_last(id);
        Some(n)
    }

    /// Cancellable choice-only search: unlike genmove this never changes the engine board or
    /// creates a document move. The reservation holder must explicitly confirm external moves.
    pub fn game_search(&mut self, game: u64, target: Target, color: Stone) -> Option<u64> {
        let id = self.game_instance(game).filter(|_| !self.game_releasing(game))?;
        if !self.has_command(id, "kata-search_analyze_cancellable") { return None; }
        let n = self.game_send(game, &format!("kata-search_analyze_cancellable {} 10", color_letter(color)))?;
        self.get_mut(id)?.requests.push_back((n, Request {
            key: target.key(), to_play: color, size: target.record.size, started: Instant::now(),
        }));
        Some(n)
    }

    /// Invalidates display/search ownership immediately, before the acknowledged stop. Raw
    /// replay is owned by the reservation; discard the ordinary board cache so handback cannot
    /// mistake a protocol position for the browsing position.
    pub fn game_invalidate_search(&mut self, game: u64) {
        if let Some(id) = self.game_instance(game) {
            if let Some(seat) = self.games.iter_mut().find(|g| g.id == game) { seat.raw = true; }
            if let Some(inst) = self.get_mut(id) { inst.requests.clear(); inst.board = None; }
        }
    }

    /// Uses the ordinary document synchronizer for handback, including non-root setup anchors
    /// and rectangular boards. The caller acknowledges every returned command before release.
    pub fn game_restore_position_commands(&mut self, game: u64, target: &Target) -> Option<Vec<String>> {
        let id = self.game_instance(game)?;
        let inst = self.get(id)?;
        let (commands, board) = sync_commands(inst, target);
        self.get_mut(id)?.board = Some(board);
        Some(commands)
    }

    /// An unconfirmed parameter write makes handback fail even if later restore commands ACK.
    pub fn game_mark_restore_failed(&mut self, game: u64) {
        if let Some(seat) = self.games.iter_mut().find(|g| g.id == game) { seat.restore_failed = true; }
    }

    /// Asks `game`'s engine for its move at `target` as `color` (`Leelaz.genmove`), after the
    /// board is synced; `time_left` goes first. Replaces a request not sent yet. The answer comes
    /// back as [`RuntimeEvent::Genmove`] with `request`.
    pub fn genmove(&mut self, game: u64, request: u64, target: Target, color: Stone, time_left: Option<String>, stop_after: bool) -> bool {
        let Some(seat) = self.games.iter_mut().find(|g| g.id == game && g.releasing.is_none()) else {
            return false;
        };
        seat.wanted = Some(Wanted { request, target, color, time_left, stop_after });
        let id = seat.instance;
        self.pump_seat(id);
        true
    }

    /// Forgets a move request not sent yet; one in flight still answers (and is then stale).
    pub fn cancel_genmove(&mut self, game: u64) {
        if let Some(seat) = self.games.iter_mut().find(|g| g.id == game) {
            seat.wanted = None;
        }
    }

    /// The record took the engine's answered move as the node stamped `stamp`: the engine board
    /// holds that node now instead of the placeholder.
    pub fn game_move_committed(&mut self, game: u64, request: u64, stamp: u64) {
        let Some(seat) = self.games.iter_mut().find(|g| g.id == game) else { return };
        let Some((_, mark)) = seat.placed.take_if(|(r, _)| *r == request) else { return };
        let id = seat.instance;
        if let Some(board) = self.get_mut(id).and_then(|i| i.board.as_mut()) {
            if let Some(a) = board.actions.iter_mut().find(|a| **a == mark) {
                *a = stamp;
            }
        }
        self.pump_seat(id);
    }

    /// The record did not take the engine's answered move (a stale answer, an illegal move or
    /// the end of the game): the next sync undoes it on the engine board.
    pub fn game_move_dropped(&mut self, game: u64, request: u64) {
        let Some(seat) = self.games.iter_mut().find(|g| g.id == game) else { return };
        if seat.placed.take_if(|(r, _)| *r == request).is_some() {
            let id = seat.instance;
            self.pump_seat(id);
        }
    }

    /// Gives the engine back: `restore` (commands undoing what the game changed), then `name`;
    /// [`RuntimeEvent::GameReleased`] reports the confirmation, or a restore failure when any of
    /// them is refused (the engine then stays unrestored).
    pub fn release_game(&mut self, game: u64, restore: &[String]) {
        self.begin_game_release(game, restore, None);
    }

    /// Match-only handback: the restored rules must be read back semantically equal to the
    /// captured original (Java EngineManager.restoreMatchRulesSide, 3233–3255).
    pub fn release_game_verified(&mut self, game: u64, restore: &[String], original: Option<KataRules>) {
        self.begin_game_release(game, restore, original);
    }

    fn begin_game_release(&mut self, game: u64, restore: &[String], original: Option<KataRules>) {
        let Some(seat) = self.games.iter_mut().find(|g| g.id == game && g.releasing.is_none()) else { return };
        seat.wanted = None;
        let id = seat.instance;
        let mut restoring = Vec::new();
        for c in restore {
            restoring.extend(self.send(id, c, Purpose::Game));
        }
        let verify_rules = original.and_then(|rules| {
            self.send(id, "kata-get-rules", Purpose::Game).map(|command| {
                restoring.push(command);
                (command, rules)
            })
        });
        let Some(n) = self.send(id, "name", Purpose::Game) else {
            self.games.retain(|g| g.id != game);
            self.pending.push(RuntimeEvent::GameReleased { game, failure: Some(LeaseFailure::TransportClosed) });
            return;
        };
        self.fence_last(id);
        let seat = self.games.iter_mut().find(|g| g.id == game).unwrap();
        seat.releasing = Some(n);
        seat.restoring = restoring;
        seat.verify_rules = verify_rules;
        if seat.genmove.is_none() {
            seat.deadline = Some(Instant::now() + seat.restore_window);
        }
    }

    /// A match setup deadline expired with commands still unanswered. The reservation is
    /// retired as unrestored; late answers cannot make it usable or write into another game.
    pub fn abandon_game(&mut self, game: u64) {
        let Some(at) = self.games.iter().position(|seat| seat.id == game) else { return };
        let seat = self.games.remove(at);
        if let Some(instance) = self.get_mut(seat.instance) {
            instance.unrestored = Some(LeaseFailure::RestoreFailed);
        }
        self.pending.push(RuntimeEvent::GameReleased { game, failure: Some(LeaseFailure::RestoreFailed) });
    }

    /// Ends a reservation whose engine needs nothing given back: a ReadBoard GMA hand whose move
    /// the record took, or whose restore the holder confirmed (the engine holds the wished
    /// position, its parameters answered). Nothing is sent, so the engine keeps pondering
    /// natively (`retainReadBoardGmaNativePonderAfterTerminal`).
    pub fn end_game(&mut self, game: u64) {
        let Some(at) = self.games.iter().position(|seat| seat.id == game && seat.placed.is_none()) else { return };
        let seat = self.games.remove(at);
        self.pump_seat(seat.instance);
    }

    pub(super) fn game_deadline(&self) -> Option<Instant> {
        self.games.iter().filter_map(|g| g.deadline).min()
    }

    /// A restore timeout leaves only that participant unrestored.
    pub(super) fn game_timeout(&mut self, now: Instant, events: &mut Vec<RuntimeEvent>) {
        let mut at = 0;
        while at < self.games.len() {
            if !self.games[at].deadline.is_some_and(|d| now >= d) { at += 1; continue; }
            let seat = self.games.remove(at);
            if let Some(inst) = self.get_mut(seat.instance) { inst.unrestored = Some(LeaseFailure::RestoreFailed); }
            events.push(RuntimeEvent::GameReleased { game: seat.id, failure: Some(LeaseFailure::RestoreFailed) });
        }
    }

    pub(super) fn game_instance_ended(&mut self, id: InstanceId) {
        if let Some(at) = self.games.iter().position(|g| g.instance == id) {
            let seat = self.games.remove(at);
            self.pending.push(RuntimeEvent::GameReleased { game: seat.id, failure: Some(LeaseFailure::TransportClosed) });
        }
    }

    /// The engine's move command, by kind (`Leelaz.genmove`).
    fn genmove_command(&self, id: InstanceId, color: Stone) -> String {
        let inst = self.get(id).unwrap();
        let c = color_letter(color);
        let interval = self.interval_of(inst);
        match inst.kind {
            EngineKind::KataGo if inst.has("kata-genmove_analyze") => {
                let o = self.options_for(inst);
                format!(
                    "kata-genmove_analyze {c} {interval}{}{}{}{}",
                    if inst.supports_root_info() { " rootInfo true" } else { "" },
                    if o.ownership { " ownership true" } else { "" },
                    if o.pv_visits { " pvVisits true" } else { "" },
                    if o.moves_ownership { " movesOwnership true" } else { "" },
                )
            }
            EngineKind::Sayuri if inst.has("genmove_analyze") => format!("genmove_analyze {c} {interval}"),
            EngineKind::Sai | EngineKind::LeelaZero if inst.has("lz-genmove_analyze") => {
                format!("lz-genmove_analyze {c} {interval}")
            }
            _ => format!("genmove {c}"),
        }
    }

    /// `pump_seat` for a reserved instance: an answered move the record has not decided on
    /// holds the engine board as it is; a move to ask for syncs the position, then asks. The
    /// rules the seat is wished to hold go first, and are answered before the move is asked for:
    /// the engine finds it under them. Returns whether the seat's wish waits.
    pub(super) fn game_pump(&mut self, id: InstanceId) -> bool {
        if self.games.iter().any(|g| g.instance == id && g.raw) { return true; }
        if self.games.iter().any(|g| g.instance == id && g.placed.is_some()) {
            return true;
        }
        if !self.games.iter().any(|g| g.instance == id && g.wanted.is_some() && g.genmove.is_none()) {
            return false;
        }
        if let Some((target, _)) = self.wish_of(id).cloned() {
            let first_new = self.get(id).unwrap().next_id;
            self.request_rules(id, &target);
            if self.get(id).unwrap().next_id > first_new {
                self.fence_last(id);
                return true;
            }
        }
        let seat = self.games.iter_mut().find(|g| g.instance == id && g.wanted.is_some() && g.genmove.is_none()).unwrap();
        let w = seat.wanted.take().unwrap();
        let inst = self.get(id).unwrap();
        let (commands, board) = sync_commands(inst, &w.target);
        let key = w.target.key();
        if !commands.is_empty() {
            let i = self.get_mut(id).unwrap();
            i.board = Some(board);
            i.syncing = Some(key);
            for c in commands {
                self.send(id, &c, Purpose::Sync);
            }
        }
        if let Some(t) = &w.time_left {
            self.send(id, t, Purpose::Setup);
        }
        let command = self.genmove_command(id, w.color);
        let Some(n) = self.send(id, &command, Purpose::Genmove) else {
            self.pending.push(RuntimeEvent::Genmove {
                game: self.games.iter().find(|g| g.instance == id).unwrap().id,
                request: w.request,
                doc: key.doc,
                node: key.node,
                stamp: key.stamp,
                reply: GenmoveReply::Failed("engine not writable".into()),
            });
            return true;
        };
        let i = self.get_mut(id).unwrap();
        i.requests.push_back((
            n,
            Request { key, to_play: w.color, size: w.target.record.size, started: Instant::now() },
        ));
        i.fence = Some(n);
        let seat = self.games.iter_mut().find(|g| g.instance == id).unwrap();
        seat.genmove = Some(InFlight { request: w.request, gtp: n, key, stop_after: w.stop_after, voided: false });
        true
    }

    /// The engine refused position command `n` (`play` …): a move asked for behind it would
    /// answer for a board that is not the game's, so the request fails now and its answer is
    /// dropped when it comes (Java `opponentPlayErrorFailsExactGameAndCancelsQueuedNextGenmove`).
    pub(super) fn game_position_refused(&mut self, id: InstanceId, n: u64, text: &str, events: &mut Vec<RuntimeEvent>) {
        let Some(seat) = self.games.iter_mut().find(|g| g.instance == id) else { return };
        let game = seat.id;
        let Some(f) = seat.genmove.as_mut().filter(|f| f.gtp > n && !f.voided) else { return };
        f.voided = true;
        events.push(RuntimeEvent::Genmove {
            game,
            request: f.request,
            doc: f.key.doc,
            node: f.key.node,
            stamp: f.key.stamp,
            reply: GenmoveReply::Failed(format!("position refused: {text}")),
        });
    }

    /// The answer to a game command or move.
    pub(super) fn game_answer(&mut self, id: InstanceId, n: u64, genmove: bool, ok: bool, text: String, events: &mut Vec<RuntimeEvent>) {
        let Some(seat) = self.games.iter_mut().find(|g| g.instance == id) else { return };
        let game = seat.id;
        if genmove {
            let Some(f) = seat.genmove.take_if(|f| f.gtp == n) else { return };
            if seat.releasing.is_some() {
                seat.deadline = Some(Instant::now() + seat.restore_window);
            }
            let inst = self.get_mut(id).unwrap();
            inst.requests.retain(|(r, _)| *r != n);
            if f.voided {
                // The engine played on a board the game no longer knows; the next sync rebuilds it.
                inst.board = None;
                if f.stop_after {
                    let stop = if inst.kind == EngineKind::KataGo { "stop" } else { "name" };
                    self.send(id, stop, Purpose::Setup);
                }
                return;
            }
            let size = inst.board.as_ref().map(|b| b.size);
            let word = text.split_whitespace().last().unwrap_or("").to_string();
            let reply = if !ok {
                GenmoveReply::Failed(text)
            } else if word.eq_ignore_ascii_case("resign") {
                GenmoveReply::Resign
            } else if word.eq_ignore_ascii_case("pass") {
                GenmoveReply::Pass
            } else {
                match size.map(|s| gtp::parse_vertex(s, &word)) {
                    Some(Ok(Some(p))) => GenmoveReply::Move(p),
                    Some(Ok(None)) => GenmoveReply::Pass,
                    _ => GenmoveReply::Failed(text),
                }
            };
            if matches!(reply, GenmoveReply::Move(_) | GenmoveReply::Pass) {
                let mark = placeholder(n);
                if let Some(board) = inst.board.as_mut() {
                    board.actions.push(mark);
                }
                self.games.iter_mut().find(|g| g.instance == id).unwrap().placed = Some((f.request, mark));
            }
            if f.stop_after {
                let stop = if self.get(id).unwrap().kind == EngineKind::KataGo { "stop" } else { "name" };
                self.send(id, stop, Purpose::Setup);
            }
            events.push(RuntimeEvent::Genmove {
                game,
                request: f.request,
                doc: f.key.doc,
                node: f.key.node,
                stamp: f.key.stamp,
                reply,
            });
            return;
        }
        if let Some(at) = seat.restoring.iter().position(|r| *r == n) {
            seat.restoring.remove(at);
            seat.restore_failed |= !ok;
        }
        if let Some((_, expected)) = seat.verify_rules.take_if(|(command, _)| *command == n) {
            let observed = KataRules::parse(&text).filter(KataRules::has_required_fields);
            seat.restore_failed |= !ok || observed.as_ref() != Some(&expected);
        }
        if seat.releasing == Some(n) {
            seat.release_answered = true;
            seat.restore_failed |= !ok;
        }
        if seat.releasing.is_some() && seat.release_answered && seat.restoring.is_empty() {
            let failed = seat.restore_failed;
            let seat = self.games.remove(self.games.iter().position(|g| g.id == game).unwrap());
            let failure = failed.then_some(LeaseFailure::RestoreFailed);
            if failed {
                if let Some(inst) = self.get_mut(seat.instance) {
                    inst.unrestored = failure;
                }
            }
            events.push(RuntimeEvent::GameReleased { game, failure });
            return;
        }
        events.push(RuntimeEvent::GameReply { game, command: n, ok, text });
    }
}
