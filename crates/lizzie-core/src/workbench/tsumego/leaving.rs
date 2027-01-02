//! Leaving 死活分析, and 回到上一题.
//!
//! What takes the open record's place (another record, a new board, a game, an engine match, AI
//! 陪练) is judged on the record the session set aside, as if there were no session: its questions
//! are about that record, and it may still be refused or fail. So the session only steps aside for
//! it ([`Workbench::leaving_tsumego`]) and goes once something did take the record's place; until
//! then it can be put back as it was. A game, a match and AI 陪练 take it when play begins
//! ([`Workbench::starting_over_tsumego`]). A record that is read leaves the session when it is
//! adopted ([`Workbench::leave_tsumego`]).
//!
//! The problem of a session that goes, or that another problem replaces, becomes 上一题, kept in
//! memory only. A problem that never had a stone and a 局部研究 leave the kept one alone.

use super::*;
use crate::engine::runtime::RulesOutcome;

/// What a kept 试下 or 改题 shows: its document with the position and komi.
pub(super) struct KeptBoard {
    pub(super) doc: Document,
    pub(super) cursor: NodeId,
    pub(super) komi: f64,
    pub(super) komi_changed: bool,
    pub(super) rules_revision: u64,
    pub(super) editing: Editing,
    /// Both engines' results; none when they are to be made again.
    pub(super) analysis: Option<(AnalysisStore, AnalysisStore)>,
}

/// A session that stepped aside: its `origin` holds the session's own state, for the record is in
/// place.
pub(in crate::workbench) struct Aside {
    session: TsumegoSession,
    origin_komi: f64,
    /// The record as it was, when a start that may still fail writes on the one in place.
    record: Option<OriginSnapshot>,
    /// What KataGo was known to hold: results made without declared rules were made under them.
    engine_rules: Option<(InstanceId, KataRules)>,
}

impl Workbench {
    /// The files of the records 死活分析 has set aside.
    pub(in crate::workbench) fn tsumego_paths_aside(&mut self) -> impl Iterator<Item = &mut String> {
        let aside = self.tsumego_aside.as_mut().map(|aside| {
            let Aside { session, record, .. } = &mut **aside;
            (&mut session.origin, record.as_mut())
        });
        let (kept, record) = aside.unzip();
        self.tsumego_session
            .as_mut()
            .map(|session| &mut session.origin)
            .into_iter()
            .chain(kept)
            .chain(record.flatten())
            .filter_map(|origin| origin.doc.path.as_mut())
    }
}

/// 上一题.
pub(in crate::workbench) struct PreviousProblem {
    /// What was shown: the 试下, or 原题面 in 改题.
    shown: KeptTrial,
    editing: bool,
    /// In 改题: the 试下 it was opened from.
    trial: Option<Box<KeptTrial>>,
    proof_threats: [u8; 2],
    /// The game komi of the record it was solved on.
    origin_komi: f64,
}

impl KeptTrial {
    /// Without a wall a problem has the game komi: that of the record now set aside, unless the
    /// user gave it another. A file it was saved to then has other content.
    fn follow_komi(&mut self, from: f64, to: f64) {
        if self.applied.is_none() && self.board.komi == from && from != to {
            self.board.komi = to;
            let _ = self.board.doc.apply(&DocumentEdit::SetKomi { komi: to });
        }
    }
}

impl TsumegoSession {
    /// The problem shown on `board`, taken out of the session.
    pub(super) fn keep(&mut self, board: KeptBoard) -> KeptTrial {
        self.target.stop_picking();
        KeptTrial {
            problem: self.problem.clone(),
            frame: self.frame,
            interior: self.interior.take(),
            applied: self.applied.take(),
            target: std::mem::take(&mut self.target),
            line: self.line,
            board,
        }
    }

    /// The problem as 上一题, taken out of the session; none for one that never had a stone and for
    /// a 局部研究.
    fn previous(&mut self, board: KeptBoard, origin_komi: f64) -> Option<Box<PreviousProblem>> {
        if self.mode != TsumegoMode::Frame || !self.problem.filled {
            return None;
        }
        let mut trial = self.trial.take();
        if let Some(trial) = &mut trial {
            trial.board.analysis = None;
        }
        Some(Box::new(PreviousProblem {
            shown: self.keep(board),
            editing: self.phase == TsumegoPhase::Editing,
            trial,
            proof_threats: self.proof_threats,
            origin_komi,
        }))
    }
}

impl Workbench {
    // ------------------------------------------------------------------ leaving

    /// Whether 回到上一题 has a problem to go back to.
    pub(in crate::workbench) fn has_previous_problem(&self) -> bool {
        self.previous_problem.is_some()
    }

    /// The user's own document: the open one, or the one 死活分析 set aside.
    pub(in crate::workbench) fn own_document(&self) -> &Document {
        self.tsumego_session.as_ref().map_or(&self.doc, |s| &s.origin.doc)
    }

    /// The position of [`Self::own_document`] the board shows, or is to come back to.
    pub(in crate::workbench) fn own_cursor(&self) -> NodeId {
        self.tsumego_session.as_ref().map_or(self.cursor, |s| s.origin.cursor)
    }

    /// The game komi of the user's own record, and whether the user set it.
    pub(in crate::workbench) fn own_komi(&self) -> (f64, bool) {
        self.tsumego_session.as_ref().map_or((self.komi, self.komi_changed), |s| (s.origin.komi, s.origin.komi_changed))
    }

    /// The rule target to restore, unless the record uses the engine's rules.
    pub(in crate::workbench) fn tsumego_origin_rules(&self) -> Option<&KataRules> {
        self.tsumego_session.as_ref()?.origin.target_rules.as_ref()
    }

    /// The problem or 局部研究 at work, for what is asked in it and answered later: the session, and
    /// how often it has put another one in place.
    pub(in crate::workbench) fn tsumego_place(&self) -> Option<(u64, u64)> {
        let waiting = self.tsumego_aside.as_ref().map(|a| &a.session);
        self.tsumego_session.as_ref().or(waiting).map(|s| (s.id, s.turn))
    }

    /// Runs what may replace or change the record. During 死活分析 it runs on the record the session
    /// set aside; the session ends when that happened, and is put back when it did not (a question,
    /// a refusal, a failure).
    pub(in crate::workbench) fn leaving_tsumego(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<CommandResult, ApiError>,
    ) -> Result<CommandResult, ApiError> {
        self.over_tsumego(false, run)
    }

    /// Runs the start of a game, a match or AI 陪练. During 死活分析 the session waits, with the
    /// record as it was, until play begins ([`Self::keep_left_problem`]) or the start came to
    /// nothing ([`Self::step_back`]).
    pub(in crate::workbench) fn starting_over_tsumego(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<CommandResult, ApiError>,
    ) -> Result<CommandResult, ApiError> {
        self.over_tsumego(true, run)
    }

    fn over_tsumego(
        &mut self,
        starts: bool,
        run: impl FnOnce(&mut Self) -> Result<CommandResult, ApiError>,
    ) -> Result<CommandResult, ApiError> {
        let (shown, made, sent) = (self.doc.id, self.made, self.tree_sent_for);
        if !self.step_aside(starts) {
            return run(self);
        }
        let before = (self.doc.id, self.doc.revision);
        let result = run(self);
        // A start may have begun, or come to nothing, already.
        if self.tsumego_aside.is_some() {
            if starts {
                if !(self.game_active() || self.match_active() || self.coach_starting()) {
                    self.step_back();
                }
            } else if (self.doc.id, self.doc.revision) != before {
                self.keep_left_problem();
            } else {
                self.step_back();
            }
        }
        (self.made, self.tree_sent_for) =
            if self.tsumego_active() { (made, sent) } else { (Some((shown, self.doc.id)), None) };
        result
    }

    /// Ends the session, also one that stepped aside, its problem becoming 上一题 and the record
    /// back as it was before. Whether there was one; the caller brings the engines along.
    pub(in crate::workbench) fn leave_tsumego(&mut self) -> bool {
        let shown = self.doc.id;
        if !self.step_aside(false) && self.tsumego_aside.is_none() {
            return false;
        }
        self.keep_left_problem();
        self.sounds.clear();
        self.made = Some((shown, self.doc.id));
        self.tree_sent_for = None;
        true
    }

    /// 返回原谱.
    pub(super) fn tsumego_exit(&mut self) -> CommandResult {
        if !self.tsumego_active() {
            return CommandResult::Unchanged;
        }
        let shown = self.doc.id;
        let board = self.readboard_waiting_board();
        self.leave_tsumego();
        match board {
            // What 棋盘同步工具 asked for meanwhile happens to the record now.
            Some(size) => {
                self.new_board(size);
                self.made = Some((shown, self.doc.id));
            }
            None => self.sync_engine(),
        }
        CommandResult::Done
    }

    /// Puts the record in place and the session aside; whether there was one. `keep`: with the
    /// record kept as it is.
    fn step_aside(&mut self, keep: bool) -> bool {
        let Some(mut session) = self.tsumego_session.take() else {
            return false;
        };
        let origin_komi = session.origin.komi;
        let own = self.set_record_aside();
        let origin = std::mem::replace(&mut session.origin, own);
        let record = keep.then(|| origin.clone());
        let engine_rules =
            self.engines.foreground().and_then(|id| Some((id, self.engines.confirmed_rules(id)?.clone())));
        self.put_record_back(origin);
        self.tsumego_aside = Some(Box::new(Aside { session, origin_komi, record, engine_rules }));
        true
    }

    /// Puts a session that stepped aside back as it was, over the record as it was kept, else as
    /// it is now. Whether there was one. Whatever still gives engines back only delays its
    /// analysis.
    pub(in crate::workbench) fn step_back(&mut self) -> bool {
        let Some(aside) = self.tsumego_aside.take() else {
            return false;
        };
        let mut session = aside.session;
        let replaced = self.doc.id;
        let record = self.set_record_aside();
        let own = std::mem::replace(&mut session.origin, aside.record.unwrap_or(record));
        if own.raw_net == RawNetMode::Off {
            self.engines.stop_raw_net();
        }
        // Its rules were not changed: under their own revision what was verified under them stands.
        self.rules_revision = own.rules.rules_revision;
        self.put_record_back(own);
        let same_rules = aside.engine_rules.is_none_or(|(id, rules)| {
            self.engines.phase(id).is_none() || self.engines.rules_outcome(id, &rules, self.rules_revision) == RulesOutcome::Confirmed
        });
        if !same_rules && self.target_rules().is_none() {
            self.reset_analysis();
        }
        self.tsumego_session = Some(session);
        self.made = Some((replaced, self.doc.id));
        self.tree_sent_for = None;
        self.settle_waiting_proof();
        self.sync_engine();
        true
    }

    /// The record's place was taken: the problem of the session that stepped aside is 上一题.
    pub(in crate::workbench) fn keep_left_problem(&mut self) {
        let Some(aside) = self.tsumego_aside.take() else {
            return;
        };
        self.settle_waiting_proof();
        self.readboard_waiting_board();
        let Aside { mut session, origin_komi, .. } = *aside;
        let own = &mut session.origin;
        let board = KeptBoard {
            doc: own.doc.clone(),
            cursor: own.cursor,
            komi: own.komi,
            komi_changed: own.komi_changed,
            rules_revision: own.rules.rules_revision,
            editing: std::mem::take(&mut own.editing),
            analysis: None,
        };
        if let Some(previous) = session.previous(board, origin_komi) {
            self.previous_problem = Some(previous);
        }
    }

    /// The problem in place becomes 上一题; the caller puts another document there.
    pub(super) fn keep_problem(&mut self) {
        let board = KeptBoard {
            doc: self.doc.clone(),
            cursor: self.cursor,
            komi: self.komi,
            komi_changed: self.komi_changed,
            rules_revision: self.rules_revision,
            editing: std::mem::take(&mut self.editing),
            analysis: None,
        };
        let session = self.tsumego_session.as_mut().expect("active tsumego session");
        session.turn += 1;
        let origin_komi = session.origin.komi;
        if let Some(previous) = session.previous(board, origin_komi) {
            self.previous_problem = Some(previous);
        }
    }

    // ------------------------------------------------------------------ 回到上一题

    /// 回到上一题: in a session the problem in place becomes 上一题 in turn (a 局部研究 is kept to come
    /// back to instead); on a record a session begins.
    pub(super) fn tsumego_previous_problem(&mut self) -> CommandResult {
        if self.previous_problem.is_none() {
            return CommandResult::Unchanged;
        }
        let refusal = if self.tsumego_active() { self.tsumego_engine_moving() } else { self.tsumego_entry_refusal() };
        if let Some(refusal) = refusal {
            return refusal;
        }
        let mut previous = self.previous_problem.take().expect("a previous problem");
        if self.tsumego_studying() {
            self.tsumego_park_study();
        } else if self.tsumego_active() {
            self.keep_problem();
        } else {
            let origin = self.set_record_aside();
            self.tsumego_session = Some(TsumegoSession::new(self.doc.id, origin, previous.shown.problem.clone(), previous.shown.frame));
        }

        let session = self.tsumego_session.as_mut().unwrap();
        // A number no answer about another problem of this session was made for.
        previous.shown.problem.revision = session.problem.revision + 1;
        for kept in [Some(&mut previous.shown), previous.trial.as_deref_mut()].into_iter().flatten() {
            kept.follow_komi(previous.origin_komi, session.origin.komi);
        }
        session.mode = TsumegoMode::Frame;
        session.proof_threats = previous.proof_threats;
        session.trial = previous.trial;
        // A document of its own: nothing still under way for the one it was left in counts here.
        previous.shown.board.doc.id = self.next_doc;
        self.next_doc += 1;
        self.clear_session_region();
        self.priority_points.clear();
        self.priority_engine = None;
        self.priority_at = None;
        self.problem_mark = None;
        self.put_back_trial(previous.shown);
        if previous.editing {
            self.tsumego_session.as_mut().unwrap().phase = TsumegoPhase::Editing;
        } else {
            self.resume_session_analysis();
        }
        self.sync_engine();
        CommandResult::Done
    }
}
