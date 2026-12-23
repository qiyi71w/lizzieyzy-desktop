//! Leaving 死活分析, and 回到上一题.
//!
//! What takes the open record's place (another record, a new board, a game, an engine match, AI
//! 陪练) is judged on the record the session set aside, as if there were no session: its questions
//! are about that record, and it may still be refused or fail. So the session only steps aside for
//! it ([`Workbench::leaving_tsumego`]) and goes once something did take the record's place; until
//! then it can be put back as it was. A record that is read leaves the session when it is adopted
//! ([`Workbench::leave_tsumego`]).
//!
//! The problem of a session that goes, or that another problem replaces, becomes 上一题, kept in
//! memory only. A problem that never had a stone and a 局部研究 leave the kept one alone.

use super::*;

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
    /// user gave it another.
    fn follow_komi(&mut self, from: f64, to: f64) {
        if self.applied.is_none() && self.board.komi == from && from != to {
            self.board.komi = to;
            Arc::make_mut(&mut self.board.doc.record).info.komi = to;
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

    /// Runs what may take the record's place. During 死活分析 it runs on the record the session set
    /// aside; the session ends when the record was replaced, changed or taken by a game, and is
    /// put back when nothing of that happened (a question, a refusal, a failure). AI 陪练 takes the
    /// record only once it is ready ([`Self::keep_left_problem`]): until then the session waits.
    pub(in crate::workbench) fn leaving_tsumego(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<CommandResult, ApiError>,
    ) -> Result<CommandResult, ApiError> {
        let (shown, made, sent) = (self.doc.id, self.made, self.tree_sent_for);
        if !self.step_aside() {
            return run(self);
        }
        let before = (self.doc.id, self.doc.revision);
        let result = run(self);
        if (self.doc.id, self.doc.revision) != before || self.game_active() || self.match_active() {
            self.keep_left_problem();
        } else if self.coach_starting() {
            self.proof.pause();
        } else {
            self.step_back();
            (self.made, self.tree_sent_for) = (made, sent);
            return result;
        }
        self.made = Some((shown, self.doc.id));
        self.tree_sent_for = None;
        result
    }

    /// Ends the session, also one that stepped aside, its problem becoming 上一题 and the record
    /// back as it was before. Whether there was one; the caller brings the engines along.
    pub(in crate::workbench) fn leave_tsumego(&mut self) -> bool {
        let shown = self.doc.id;
        if !self.step_aside() && self.tsumego_aside.is_none() {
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
        if !self.tsumego_active() || !self.leave_tsumego() {
            return CommandResult::Unchanged;
        }
        self.sync_engine();
        CommandResult::Done
    }

    /// Puts the record in place and the session aside; whether there was one.
    fn step_aside(&mut self) -> bool {
        let Some(mut session) = self.tsumego_session.take() else {
            return false;
        };
        let origin_komi = session.origin.komi;
        let own = self.set_record_aside();
        let record = std::mem::replace(&mut session.origin, own);
        self.put_record_back(record);
        self.tsumego_aside = Some(Box::new(Aside { session, origin_komi }));
        true
    }

    /// Puts a session that stepped aside back as it was, over the record as it is now. Whether
    /// there was one.
    pub(in crate::workbench) fn step_back(&mut self) -> bool {
        let Some(aside) = self.tsumego_aside.take() else {
            return false;
        };
        let mut session = aside.session;
        let replaced = self.doc.id;
        let record = self.set_record_aside();
        let own = std::mem::replace(&mut session.origin, record);
        if own.raw_net == RawNetMode::Off {
            self.engines.stop_raw_net();
        }
        self.put_record_back(own);
        self.tsumego_session = Some(session);
        self.made = Some((replaced, self.doc.id));
        self.tree_sent_for = None;
        self.sync_engine();
        true
    }

    /// The record's place was taken: the problem of the session that stepped aside is 上一题.
    pub(in crate::workbench) fn keep_left_problem(&mut self) {
        let Some(aside) = self.tsumego_aside.take() else {
            return;
        };
        let Aside { mut session, origin_komi } = *aside;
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
