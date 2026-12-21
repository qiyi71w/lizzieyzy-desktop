//! Analysis information beside the candidates: Kata形势 (the search ownership), each move's
//! result against the analysis of the position it was played in (统计, AI总评分, 问题手) and
//! 终局点目.

use super::analysis::AnalysisStore;
use super::Workbench;
use crate::api::{
    ApiError, ErrorKind, KataEstimateMode, KataEstimateView, MoveChange, MoveEvaluation, ProblemListView,
    ProblemMoveView, ScoreCommand, ScoreView, StatisticsView, WinrateReading,
};
use crate::engine::runtime::InstanceId;
use crate::record::{DocumentEdit, GameRecord, NodeId, NodeKind, Stone, ROOT};
use crate::scoring::Marks;
use crate::availability::Feature;
use crate::settings::{EstimateStyle, KataEstimateState, ProblemListSettings, ProblemSort};

/// Kata形势 this session, beside the user's choice: that is the saved
/// [`DisplaySettings::kata_estimate`](crate::settings::DisplaySettings::kata_estimate), which
/// only [`Workbench::choose_estimate`], a square style that opens it and a settings import write.
#[derive(Clone, Copy, Debug)]
pub(super) struct EstimateSession {
    /// 隐藏 was chosen, or the start began without a board: `.` then shows and hides the boards
    /// instead of turning Kata形势 on and off. Stays set while `.` shows them.
    hidden: bool,
    /// What a watched contribution shows instead of the choice, until the contribution ends or
    /// the user chooses meanwhile.
    watching: Option<KataEstimateState>,
    /// The position (document, node) Kata形势 shown on a board still awaits ownership for, and
    /// the KataGo instance asked for it: that foreground engine searches it even while the
    /// user's pause or a limit stops the analysis, until its first output with ownership (Java
    /// ponders again, `LizzieFrame.java:13681`, and keeps pondering; here the pause or limit stop
    /// stays). Another foreground engine or another position drops it.
    fetch: Option<(u64, NodeId, InstanceId)>,
}

impl EstimateSession {
    /// The session a start or a settings import begins with (`Config.java:1757-1760`).
    pub fn starting(saved: KataEstimateState) -> EstimateSession {
        EstimateSession {
            hidden: saved.hidden(),
            watching: None,
            fetch: None,
        }
    }
}

/// 终局点目 in progress (`LizzieFrame.isInScoreMode`, `Board.boardGroupInfo`).
#[derive(Clone, Debug)]
pub(super) struct Scoring {
    /// Document, node and position stamp the marks belong to.
    at: (u64, NodeId, u64),
    marks: Marks,
    /// Analysis was running when scoring began (`ponderStatusBeforeScore`).
    resume: bool,
}

impl Workbench {
    // -------------------------------------------------------------------- Kata形势

    /// What Kata形势 shows now: the user's choice, or what a watched contribution shows, and off
    /// while the open record's 棋类 cannot use it (the choice stays).
    pub(super) fn estimate_state(&self) -> KataEstimateState {
        let state = self.estimate.watching.unwrap_or(self.config.display.kata_estimate);
        KataEstimateState {
            shown: state.shown && !self.feature_off(Feature::KataEstimate),
            ..state
        }
    }

    /// Whether 隐藏 is in effect now.
    fn estimate_hidden(&self) -> bool {
        self.estimate.hidden && self.estimate.watching.is_none() && !self.feature_off(Feature::KataEstimate)
    }

    /// Tells the runtime whether KataGo should report ownership.
    pub(super) fn apply_estimate(&mut self) {
        self.engines
            .set_ownership(self.estimate_state().shown, self.config.display.use_moves_ownership);
    }

    /// Applies Kata形势 after it was `was` (Java `ponder()` after the menu choice or toggle):
    /// turned on, or brought from 隐藏 onto a board, at a position without ownership, the
    /// foreground KataGo searches it until the estimate arrives, also while the analysis is paused
    /// or stopped by a limit; turned off, that search ends.
    fn estimate_turned(&mut self, was: KataEstimateState) {
        let now = self.estimate_state();
        let drawn = |s: KataEstimateState| s.shown && !s.hidden();
        let mut resync = false;
        if !now.shown {
            resync = self.estimate.fetch.take().is_some();
        } else if !was.shown || (drawn(now) && !drawn(was)) {
            let missing = self.store.ownership(&self.doc.record, self.cursor).is_none();
            let engine = self.engines.foreground().filter(|&f| missing && self.engines.is_katago(f));
            if let Some(engine) = engine {
                self.estimate.fetch = Some((self.doc.id, self.cursor, engine));
                resync = true;
            }
        }
        // A search only for the estimate stops before its request changes; one starts with it.
        if resync && !now.shown {
            self.sync_engine();
        }
        self.apply_estimate();
        if resync && now.shown {
            self.sync_engine();
        }
    }

    /// Engine `instance`'s output for `at` carried ownership: the estimate is fetched.
    pub(super) fn estimate_fetched(&mut self, at: (u64, NodeId), instance: InstanceId) {
        if self.estimate.fetch == Some((at.0, at.1, instance)) {
            self.estimate.fetch = None;
            self.sync_engine();
        }
    }

    /// Whether Kata形势 still fetches the estimate of the current position with the current
    /// foreground engine. Another position drops it (Java's paused engine does not follow
    /// browsing), and so does another foreground engine: the fetch asked that KataGo, and a
    /// replacement, which may never report ownership, does not analyse for it while paused. The
    /// same engine lent and given back still fetches.
    pub(super) fn estimate_fetch_here(&mut self) -> bool {
        let here = (self.doc.id, self.cursor);
        let foreground = self.engines.foreground();
        if self.estimate.fetch.is_some_and(|(doc, node, engine)| (doc, node) != here || foreground != Some(engine)) {
            self.estimate.fetch = None;
        }
        self.estimate.fetch.is_some()
    }

    /// The user's Kata形势 choice, saved at once; a failed write changes nothing.
    fn choose_estimate(&mut self, next: KataEstimateState, hidden: bool) -> Result<(), ApiError> {
        let was = self.estimate_state();
        if next != self.config.display.kata_estimate {
            self.commit_config(|c| c.display.kata_estimate = next)?;
        }
        self.estimate.watching = None;
        self.estimate.hidden = hidden;
        self.estimate_turned(was);
        Ok(())
    }

    /// Kata形势显示 menu (`Menu.java:2231-2348`).
    pub fn set_kata_estimate(&mut self, mode: KataEstimateMode) -> Result<bool, ApiError> {
        let state = |shown, on_main, on_sub| KataEstimateState { shown, on_main, on_sub };
        let saved = self.config.display.kata_estimate;
        let current = self.estimate.watching.unwrap_or(saved);
        let (next, hidden) = match mode {
            KataEstimateMode::Close => (
                KataEstimateState {
                    shown: false,
                    ..current
                },
                false,
            ),
            KataEstimateMode::Hide => (state(true, false, false), true),
            KataEstimateMode::Main => (state(true, true, false), false),
            KataEstimateMode::Sub => (state(true, false, true), false),
            KataEstimateMode::Both => (state(true, true, true), false),
        };
        let changed = (next, hidden) != (current, self.estimate_hidden()) || next != saved;
        self.choose_estimate(next, hidden)?;
        Ok(changed)
    }

    /// `.` and the bottom bar Kata形势 (`LizzieFrame.toggleShowKataEstimate`): only with a KataGo
    /// foreground engine.
    pub fn toggle_kata_estimate(&mut self) -> Result<bool, ApiError> {
        if !self.estimate_engine() {
            return Ok(false);
        }
        self.choose_estimate(self.estimate_toggled(), self.estimate_hidden())?;
        Ok(true)
    }

    fn estimate_engine(&self) -> bool {
        self.engines.foreground().is_some_and(|f| self.engines.is_katago(f))
    }

    /// What `.` turns the state shown now into: 隐藏 toggles the boards, else Kata形势 itself.
    fn estimate_toggled(&self) -> KataEstimateState {
        let s = self.estimate_state();
        if self.estimate_hidden() {
            KataEstimateState {
                on_main: !s.on_main,
                on_sub: !s.on_sub,
                ..s
            }
        } else {
            KataEstimateState {
                shown: !s.shown,
                on_main: true,
                on_sub: s.on_sub || !s.on_main,
            }
        }
    }

    /// The Kata形势 choice display settings about to be saved carry: the one in force, which only
    /// its own commands change, turned on by choosing a square `style` for a KataGo engine
    /// (`Menu.java:2388-2389`).
    pub(super) fn estimate_with_style(&self, style: EstimateStyle) -> KataEstimateState {
        if style != self.config.display.kata_estimate_style
            && !self.estimate_state().shown
            && !self.feature_off(Feature::KataEstimate)
            && self.estimate_engine()
        {
            self.estimate_toggled()
        } else {
            self.config.display.kata_estimate
        }
    }

    /// Puts saved display settings into effect for Kata形势, which was `was`.
    pub(super) fn estimate_settings_changed(&mut self, was: KataEstimateState) {
        if self.config.display.kata_estimate != was {
            self.estimate_turned(was);
        } else {
            self.apply_estimate();
        }
    }

    /// The open record may be of another 棋类: Kata形势 stops on one that cannot use it, with the
    /// search only for the estimate, and shows as chosen again on one that can.
    pub(super) fn estimate_record_changed(&mut self) {
        if self.feature_off(Feature::KataEstimate) && self.estimate.fetch.take().is_some() {
            self.sync_engine();
        }
        self.apply_estimate();
    }

    /// 启用领地 of a starting contribution: Kata形势 shows on a visible board while it is watched.
    pub(super) fn estimate_watch(&mut self) {
        let mut state = self.estimate_state();
        state.shown = true;
        if !state.on_main && !state.on_sub {
            state.on_main = true;
            state.on_sub = true;
        } else if !state.on_main && !self.config.layouts.current().panels.sub_board {
            state.on_main = true;
        }
        self.estimate.watching = Some(state);
        self.apply_estimate();
    }

    /// The contribution ended: the user's choice shows again, also one made meanwhile.
    pub(super) fn estimate_watch_ended(&mut self) {
        if self.estimate.watching.take().is_some() {
            self.apply_estimate();
        }
    }

    pub(super) fn kata_estimate_view(&self) -> KataEstimateView {
        let rec = &self.doc.record;
        // While this position's own estimate is being fetched, nothing else stands in for it.
        let fetching = self.estimate.fetch.is_some_and(|(doc, node, _)| (doc, node) == (self.doc.id, self.cursor));
        let state = self.estimate_state();
        let ownership = state.shown.then(|| {
            // The previous position's estimate until this one has its own (`preEstimateArray`).
            self.store
                .ownership(rec, self.cursor)
                .or_else(|| rec.parent(self.cursor).filter(|_| !fetching).and_then(|p| self.store.ownership(rec, p)))
                .cloned()
        });
        KataEstimateView {
            state,
            hidden: self.estimate_hidden(),
            ownership: ownership.flatten(),
        }
    }

    // -------------------------------------------------------------------- 统计

    /// `Board.isMatchAi` and `updateMovelist` for the move leading to `node`, when the position
    /// it was played in has analysis.
    pub(super) fn evaluation(&self, node: NodeId) -> Option<MoveEvaluation> {
        self.evaluation_of(&self.doc.record, &self.store, node)
    }

    /// [`Self::evaluation`] from `store`'s results for `rec`: the open record with the foreground
    /// engine's or 双引擎模式's secondary engine's results (`updateMovelist2`, `nodeInfo2`), or a
    /// batch record with its own results.
    pub(super) fn evaluation_of(&self, rec: &GameRecord, store: &AnalysisStore, node: NodeId) -> Option<MoveEvaluation> {
        let n = rec.node(node);
        let NodeKind::Move { color, point } = n.kind else {
            return None;
        };
        let before = store.get(rec, n.parent?)?;
        if before.visits == 0 {
            return None;
        }
        let s = &self.config.display;
        let max = before.candidates.iter().map(|c| c.visits).max().unwrap_or(0) as f64;
        let index = before.candidates.iter().position(|c| c.point == Some(point));
        let (mut matched, mut share, mut match_ai, mut best) = (None, 0.0, false, false);
        if let Some(i) = index {
            let ratio = before.candidates[i].visits as f64 / max;
            if ratio * 100.0 >= s.match_ai_percents_playouts && (i as u32) < s.match_ai_moves {
                match_ai = true;
                best = i == 0;
            }
            share = if i == 0 { 1.0 } else { ratio };
            matched = Some(i as u32 + 1);
        }
        // `NodeInfo.analyzed` needs both positions (`previousPlayouts > 0 && playouts > 0`); then
        // the position analysed before the move is its own parent, which `lastWinrateDiff` finds.
        let after = store.get(rec, node).filter(|a| a.visits > 0);
        let change = self.change_of(rec, store, n.parent?, node);
        // The mover's view of a result (`100 - winrate`, `-scoreMean` for the side to move next).
        let mover = |a: &crate::api::NodeAnalysisView| {
            let own = a.to_play == color;
            (
                if own { a.winrate } else { 100.0 - a.winrate },
                a.score_lead.map(|v| if own { v } else { -v }),
            )
        };
        let (best_winrate, best_score) = mover(before);
        let (winrate, score) = after.map(mover).map_or((None, None), |(w, s)| (Some(w), s));
        Some(MoveEvaluation {
            node,
            move_number: n.move_number,
            mover: color,
            point,
            matched,
            share,
            match_ai,
            best,
            analyzed: after.is_some(),
            winrate_change: change.map(|c| c.winrate),
            score_change: change.and_then(|c| c.score),
            winrate,
            score,
            best_winrate,
            best_score,
            visits_before: before.visits,
            visits_after: after.map_or(0, |a| a.visits),
        })
    }

    /// The mover's change from the analysis at `from` to that at `to`, both analysed
    /// (`Board.lastWinrateDiff`, `drawMoveStatistics`).
    pub(super) fn change(&self, from: NodeId, to: NodeId) -> Option<MoveChange> {
        self.change_of(&self.doc.record, &self.store, from, to)
    }

    pub(super) fn change_of(&self, rec: &GameRecord, store: &AnalysisStore, from: NodeId, to: NodeId) -> Option<MoveChange> {
        let before = store.get(rec, from).filter(|a| a.visits > 0)?;
        let after = store.get(rec, to).filter(|a| a.visits > 0)?;
        // `after` is for the side to move after the move, the mover's opponent.
        let opponent = |a: &crate::api::NodeAnalysisView, value: f64, flipped: f64| {
            if a.to_play == after.to_play {
                value
            } else {
                flipped
            }
        };
        Some(MoveChange {
            winrate: opponent(before, before.winrate, 100.0 - before.winrate) - after.winrate,
            score: before
                .score_lead
                .zip(after.score_lead)
                .map(|(b, a)| opponent(before, b, -b) - a),
            // The same for both sides: how the draw rate moved.
            draw_rate: before.draw_rate.zip(after.draw_rate).map(|(b, a)| a - b),
        })
    }

    pub(super) fn statistics(&self) -> StatisticsView {
        if self.store.is_empty() {
            return StatisticsView::default();
        }
        let rec = &self.doc.record;
        let moves: Vec<MoveEvaluation> = self
            .graph_nodes()
            .into_iter()
            .filter_map(|n| self.evaluation(n))
            .collect();
        // AI总评分 (`LizzieFrame.drawCaptured`): the moves up to here and the one played from here.
        let mut counted = rec.path_to(self.cursor);
        counted.extend(rec.main_child(self.cursor));
        counted.sort_unstable();
        let (mut black, mut white) = ((0.0, 0u32), (0.0, 0u32));
        for e in moves.iter().filter(|e| counted.binary_search(&e.node).is_ok()) {
            let side = if e.mover == Stone::Black {
                &mut black
            } else {
                &mut white
            };
            side.0 += e.share;
            side.1 += 1;
        }
        let mean = |(sum, count): (f64, u32)| (count > 0).then(|| sum * 100.0 / count as f64);
        let last_move = rec.parent(self.cursor).and_then(|p| {
            self.change(p, self.cursor)
                .or_else(|| rec.parent(p).and_then(|g| self.change(g, self.cursor)))
        });
        StatisticsView {
            moves,
            ai_score_black: mean(black),
            ai_score_white: mean(white),
            last_move,
            reading: self.winrate_reading(),
        }
    }

    /// Java `WinrateReading.of`: the current node, its parent, then its grandparent; the first
    /// with analysis (visits and a finite win rate) gives Black's win rate, 0–100.
    fn winrate_reading(&self) -> Option<WinrateReading> {
        let rec = &self.doc.record;
        let mut node = Some(self.cursor);
        for _ in 0..3 {
            let at = node?;
            if let Some(a) = self.store.get(rec, at).filter(|a| a.visits > 0 && a.winrate.is_finite()) {
                let black = if a.to_play == Stone::Black { a.winrate } else { 100.0 - a.winrate };
                return Some(WinrateReading { node: at, black: black.clamp(0.0, 100.0), current: at == self.cursor });
            }
            node = rec.parent(at);
        }
        None
    }

    // -------------------------------------------------------------------- 问题手

    /// The marked problem move while the position before it is browsed (`clickbadmove`).
    pub(super) fn problem_mark(&self) -> Option<NodeId> {
        self.problem_mark
            .filter(|&(doc, at, _)| doc == self.doc.id && at == self.cursor)
            .map(|(_, _, node)| node)
    }

    /// `refreshProblemListSnapshot` / `buildProblemMoveEntry`: main-trunk moves from move 2 whose
    /// mover lost at least the threshold of win rate, best moves excepted.
    pub(super) fn problem_list(&self) -> ProblemListView {
        let rec = &self.doc.record;
        let s = &self.config.problems;
        let thresholds = self.config.display.win_loss_thresholds.map(f64::abs);
        let mark = self.problem_mark();
        let current_number = rec.node(self.cursor).move_number;
        let (mut black, mut white, mut analyzed, mut total) = (Vec::new(), Vec::new(), 0, 0);
        for node in rec.path_to(rec.line_end(ROOT)) {
            let n = rec.node(node);
            let NodeKind::Move { color, point } = n.kind else {
                continue;
            };
            let Some(parent) = n.parent.filter(|_| n.move_number > 1) else {
                continue;
            };
            total += 1;
            let analysed = |at| self.store.get(rec, at).filter(|a| a.visits > 0);
            let (Some(before), Some(after)) = (analysed(parent), analysed(node)) else {
                continue;
            };
            analyzed += 1;
            let Some(e) = self.evaluation(node).filter(|e| !e.best) else {
                continue;
            };
            if before.visits < s.playouts_threshold || after.visits < s.playouts_threshold {
                continue;
            }
            let loss = (-e.winrate_change.unwrap_or(0.0)).max(0.0);
            if loss < s.winrate_threshold {
                continue;
            }
            let tier = (1..=5u8)
                .rev()
                .find(|&k| loss >= thresholds[usize::from(k) - 1])
                .unwrap_or(u8::from(loss > 0.0));
            let entry = ProblemMoveView {
                node,
                move_number: n.move_number,
                mover: color,
                point,
                winrate_loss: loss,
                score_loss: e.score_change.map(|c| (-c).max(0.0)),
                playouts: after.visits,
                tier,
                // `isCurrentProblemMove`: by move number, or the marked move one ahead.
                current: current_number == n.move_number || (mark == Some(node) && current_number + 1 == n.move_number),
            };
            if color == Stone::Black {
                black.push(entry);
            } else {
                white.push(entry);
            }
        }
        for list in [&mut black, &mut white] {
            match s.sort {
                ProblemSort::LossDesc => list.sort_by(|a, b| {
                    b.winrate_loss
                        .total_cmp(&a.winrate_loss)
                        .then(a.move_number.cmp(&b.move_number))
                }),
                ProblemSort::MoveAsc => list.sort_by_key(|e| e.move_number),
                ProblemSort::MoveDesc => list.sort_by_key(|e| std::cmp::Reverse(e.move_number)),
            }
        }
        ProblemListView {
            black,
            white,
            analyzed,
            total,
            // `AnalysisEngine.isAnalysisInProgress`: quick and flash analysis share the engine.
            running: self.quick_running() || self.flash_active(),
            mark: mark.and_then(|m| match rec.node(m).kind {
                NodeKind::Move { point, .. } => Some(point),
                _ => None,
            }),
        }
    }

    /// `jumpToProblemMove`: the position before the main-trunk move, with the move marked.
    pub fn jump_to_problem_move(&mut self, node: NodeId) -> Result<bool, ApiError> {
        let rec = &self.doc.record;
        let parent = rec
            .contains(node)
            .then(|| rec.node(node))
            .filter(|n| matches!(n.kind, NodeKind::Move { .. }) && rec.is_main_trunk(node))
            .and_then(|n| n.parent)
            .ok_or_else(|| ApiError::new(ErrorKind::InvalidArgument, format!("no problem move {node}")))?;
        let moved = self.goto_node(parent)?;
        let mark = Some((self.doc.id, parent, node));
        let marked = self.problem_mark != mark;
        self.problem_mark = mark;
        Ok(moved || marked)
    }

    /// The 评论/问题手 page, 黑/白, 问题手排序 and the control bar (`SidebarPanel`, `BlunderListPanel`).
    pub fn set_problem_list(&mut self, settings: ProblemListSettings) -> Result<bool, ApiError> {
        if !settings.winrate_threshold.is_finite() || settings.winrate_threshold < 0.0 {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "problem list threshold"));
        }
        if self.config.problems == settings {
            return Ok(false);
        }
        self.commit_config(|c| c.problems = settings)?;
        Ok(true)
    }

    // -------------------------------------------------------------------- 终局点目

    fn scoring_key(&self) -> (u64, NodeId, u64) {
        (self.doc.id, self.cursor, self.doc.record.node(self.cursor).stamp)
    }

    /// Fresh marks for the current position (`Board.getGroupInfo`).
    fn fresh_marks(&self) -> Marks {
        Marks::new(&self.doc.record.position(self.cursor))
    }

    pub fn score(&mut self, op: ScoreCommand) -> Result<bool, ApiError> {
        match op {
            ScoreCommand::Toggle => {
                if self.scoring.is_some() {
                    self.score_end();
                } else {
                    // `startFinalScore`.
                    let resume = !self.paused && self.engines.foreground().is_some();
                    self.paused = true;
                    self.scoring = Some(Scoring {
                        at: self.scoring_key(),
                        marks: self.fresh_marks(),
                        resume,
                    });
                    self.sync_engine();
                }
                Ok(true)
            }
            ScoreCommand::Point { point } => {
                let key = self.scoring_key();
                let fresh = self.fresh_marks();
                let Some(s) = self.scoring.as_mut() else {
                    return Ok(false);
                };
                if point.x >= fresh.size.width || point.y >= fresh.size.height {
                    return Err(ApiError::new(crate::api::ErrorKind::InvalidArgument, "point"));
                }
                if s.at != key {
                    s.at = key;
                    s.marks = fresh;
                }
                s.marks.toggle(point);
                Ok(true)
            }
            ScoreCommand::Recalculate => {
                let (key, marks) = (self.scoring_key(), self.fresh_marks());
                let Some(s) = self.scoring.as_mut() else {
                    return Ok(false);
                };
                s.at = key;
                s.marks = marks;
                Ok(true)
            }
            ScoreCommand::Confirm => {
                let Some(view) = self.score_view() else {
                    return Ok(false);
                };
                self.edit_document(DocumentEdit::SetResult { result: view.result })
            }
        }
    }

    /// `endFinalScore`: scoring ends and analysis resumes if it ran when scoring began. Nothing
    /// happens outside scoring.
    pub(super) fn score_end(&mut self) {
        let Some(s) = self.scoring.take() else { return };
        if s.resume {
            self.paused = false;
        }
        self.sync_engine();
    }

    /// The count of the current position: the session's marks, or none after the position
    /// changed since they were made.
    pub(super) fn score_view(&self) -> Option<ScoreView> {
        let s = self.scoring.as_ref()?;
        let fresh;
        let marks = if s.at == self.scoring_key() {
            &s.marks
        } else {
            fresh = self.fresh_marks();
            &fresh
        };
        let position = self.doc.record.position(self.cursor);
        let territory = self.config.display.territory_scoring;
        // `ScoreResult.setScore`: the foreground engine's reported rules decide whether the first
        // player to pass wins equal totals (`FirstPassDraw.drawWinner`).
        let draw_winner = self
            .engines
            .foreground()
            .and_then(|f| self.engines.confirmed_rules(f))
            .filter(|r| r.has_button())
            .and_then(|_| crate::scoring::first_passer(&self.doc.record, self.cursor));
        Some(marks.score(
            self.cursor,
            &position,
            self.komi,
            territory,
            self.handicap_bonus(),
            draw_winner,
        ))
    }

    /// White's handicap compensation under KataGo's reported `whiteHandicapBonus`
    /// (`ScoreResult.setScore`) for the handicap stones up to here.
    fn handicap_bonus(&self) -> u32 {
        self.engines
            .foreground()
            .and_then(|f| self.engines.confirmed_rules(f))
            .map_or(0, |r| r.white_handicap_bonus(self.handicap_stones(self.cursor)))
    }

    /// The handicap stones of the game up to `node` (`countBlackHandicapStones`): the Black moves
    /// played before White's first move, with the starting position's Black stones; none when the
    /// starting position has White stones.
    pub(super) fn handicap_stones(&self, node: NodeId) -> u32 {
        let rec = &self.doc.record;
        let mut count = 0u32;
        for n in rec.path_to(node).into_iter().rev() {
            match rec.node(n).kind {
                NodeKind::Move {
                    color: Stone::Black, ..
                } => count += 1,
                NodeKind::Move {
                    color: Stone::White, ..
                }
                | NodeKind::Pass { color: Stone::White } => count = 0,
                _ => {}
            }
        }
        let setup = &rec.node(ROOT).setup;
        if !setup.add_white.is_empty() {
            return 0;
        }
        count + setup.add_black.len() as u32
    }
}
