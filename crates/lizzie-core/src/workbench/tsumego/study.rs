//! 局部研究 (local study) inside a 死活分析 session.
//!
//! The study works on a copy of the real position the session began on: every stone, the
//! captures and the record's game information stay, and what followed that position in the
//! record becomes the start of the study's own trial tree. The engine's search is confined to
//! the chosen regions through a session-owned `allow` region ([`Workbench::set_session_allow_region`])
//! bound for the study's own move depth, so the user's 强制计算区域 and its default depth are never
//! touched. 平衡贴目 is a komi the engine analyses with while the record keeps the game komi:
//! [`Workbench::komi`](super::super::Workbench) changes, `GameInfo::komi` never does, so saving or
//! keeping the study always writes the original komi.
//!
//! Leaving the study for 死活围墙 keeps it ([`KeptStudy`]): its document, browsing position,
//! komi, pause and both engines' analysis, to be put back as they were.

use std::sync::Arc;

use super::super::analysis::AnalysisStore;
use super::super::{Document, Workbench};
use super::{frame_options, refused, session_frame, RulesContext, TsumegoProblem, TsumegoSession};
use crate::api::{
    ApiError, CommandResult, ErrorKind, RegionCommand, TsumegoBalanceUnavailable, TsumegoMode, TsumegoPhase,
    TsumegoProblemTag, TsumegoStudyRegion, TsumegoStudyView,
};
use crate::engine::runtime::Phase;
use crate::record::{BoardSize, DocumentEdit, GameInfo, GameRecord, NodeId, NodeKind, Point, Position, Stone, ROOT};
use crate::tsumego::{build_frame, FrameOptions, FrameOutcome, MAX_FRAME_KOMI, MIN_WALL_DISTANCE};

/// The deepest move depth (全程).
pub(super) const MAX_STUDY_DEPTH: u32 = 999;

/// Why 平衡贴目 is refused: no engine ready in the foreground, or one that gives no lead.
fn balance_refusal(reason: TsumegoBalanceUnavailable) -> &'static str {
    match reason {
        TsumegoBalanceUnavailable::NoEngine => "product.tsumegoBalanceNoEngine",
        TsumegoBalanceUnavailable::NotKataGo => "product.tsumegoBalanceNotKataGo",
    }
}

/// The position a study starts from and the record it came from.
pub(super) struct StudyStart {
    size: BoardSize,
    stones: Vec<Option<Stone>>,
    to_play: Stone,
    move_number: u32,
    black_captures: u32,
    white_captures: u32,
    info: GameInfo,
    komi_declared: bool,
    /// The record and node whose continuation starts the study's tree (none for a study of
    /// 原题面).
    source: Option<(Arc<GameRecord>, NodeId)>,
    /// The position before the move that reached the start, when one did: the study replays
    /// that move, so the board and the engine know the ko it may have taken.
    before: Option<Position>,
}

impl StudyStart {
    /// The position at `node` of `record`, studied with the game komi `komi`.
    fn of_record(record: &Arc<GameRecord>, node: NodeId, komi: f64) -> Self {
        let position = record.position(node);
        let mut info = record.info.clone();
        info.komi = komi;
        let before = match record.node(node).kind {
            NodeKind::Move { .. } => record.parent(node).map(|p| record.position(p)),
            _ => None,
        };
        Self {
            size: record.size,
            stones: position.stones,
            to_play: record.node(node).to_play,
            move_number: record.node(node).move_number,
            black_captures: position.black_captures,
            white_captures: position.white_captures,
            info,
            komi_declared: record.komi_declared,
            source: Some((record.clone(), node)),
            before,
        }
    }

    /// 原题面 as it stands, studied under the original record's game information.
    fn of_problem(problem: &TsumegoProblem, origin: &GameRecord, komi: f64) -> Self {
        let mut info = origin.info.clone();
        info.komi = komi;
        Self {
            size: problem.size,
            stones: problem.stones.clone(),
            to_play: problem.to_play,
            move_number: 0,
            black_captures: 0,
            white_captures: 0,
            info,
            komi_declared: origin.komi_declared,
            source: None,
            before: None,
        }
    }

    /// The start position as a clean 原题面 at `revision`.
    fn problem(&self, revision: u64) -> TsumegoProblem {
        TsumegoProblem {
            size: self.size,
            stones: self.stones.clone(),
            to_play: self.to_play,
            dirty: false,
            revision,
        }
    }

    /// The study's record with `to_play` to play at its start, and that start. With the record's
    /// own side to play, the start is the move that reached the position, replayed on the
    /// position before it, and the original continuation follows; otherwise (or for a position
    /// no move reached) the root holds the position with its captures.
    fn record(&self, to_play: Stone) -> (GameRecord, NodeId) {
        let mut record = GameRecord::empty(self.size, self.info.komi);
        record.info = self.info.clone();
        record.komi_declared = self.komi_declared;
        let own = to_play == self.to_play;
        let replay = self.source.as_ref().zip(self.before.as_ref()).filter(|_| own);
        let (stones, side, move_number, black_captures, white_captures) = match replay {
            Some(((source, node), before)) => {
                let mover = source.node(*node).kind.action_color().expect("a move reached the start");
                let (b, w) = (before.black_captures, before.white_captures);
                (before.stones.clone(), mover, self.move_number.saturating_sub(1), b, w)
            }
            None => (self.stones.clone(), to_play, self.move_number, self.black_captures, self.white_captures),
        };
        record
            .apply(&DocumentEdit::SyncSnapshot {
                stones,
                to_play: side,
                explicit_to_play: Some(side),
                move_number,
                black_captures,
                white_captures,
                move_numbers: Vec::new(),
                comment: String::new(),
                properties: Vec::new(),
            })
            .expect("a study's start position fits its own board");
        let mut start = ROOT;
        if let Some((source, node)) = self.source.as_ref().filter(|_| own) {
            if replay.is_some() {
                start = record.graft_node(ROOT, source, *node);
                // Its side to play is the study's (起点先手), stated as its `PL`: a first trial
                // move of the other colour, or a trial stone switched, does not change it.
                let start_node = record.node_mut(start);
                start_node.explicit_to_play = Some(start_node.to_play);
            }
            record.graft_children(start, source, *node);
        }
        (record, start)
    }
}

/// 平衡贴目 asked for before the current position had a lead.
struct Balancing {
    /// The analysis was paused when it was asked: it pauses again once the lead arrives.
    resume_pause: bool,
    /// The position it was asked for; a lead of another one ends the wait.
    node: NodeId,
}

/// What 局部研究 holds beyond the shared session.
pub(super) struct LocalStudy {
    start: StudyStart,
    /// The study's start in the record in place (where 切换先手 begins again).
    start_node: NodeId,
    to_play: Stone,
    regions: Vec<TsumegoStudyRegion>,
    depth: u32,
    komi_locked: bool,
    balancing: Option<Balancing>,
}

impl LocalStudy {
    fn new(start: StudyStart, depth: u32) -> Self {
        Self {
            to_play: start.to_play,
            start,
            start_node: ROOT,
            regions: Vec::new(),
            depth,
            komi_locked: false,
            balancing: None,
        }
    }

    /// Every point of the chosen regions, once, in the order they were chosen.
    fn points(&self) -> Vec<Point> {
        let mut points = Vec::new();
        for r in &self.regions {
            for y in r.from.y.min(r.to.y)..=r.from.y.max(r.to.y) {
                for x in r.from.x.min(r.to.x)..=r.from.x.max(r.to.x) {
                    let p = Point { x, y };
                    if p.x < self.start.size.width && p.y < self.start.size.height && !points.contains(&p) {
                        points.push(p);
                    }
                }
            }
        }
        points
    }
}

/// A 局部研究 the session left for 死活围墙, with everything to put back.
pub(super) struct KeptStudy {
    study: LocalStudy,
    /// The session's 原题面 while the study ran: what its size and the next picture go by.
    problem: TsumegoProblem,
    doc: Document,
    cursor: NodeId,
    komi: f64,
    komi_changed: bool,
    rules: RulesContext,
    paused: bool,
    store: AnalysisStore,
    secondary_store: AnalysisStore,
}

/// The komi that brings `lead` (of `to_play`, under `komi`) to zero: to the nearest `x.5`, so the
/// game cannot end in a draw, within the legal komi range.
fn balanced_komi(komi: f64, lead: f64, to_play: Stone) -> f64 {
    let black_lead = if to_play == Stone::Black { lead } else { -lead };
    let limit = MAX_FRAME_KOMI - 0.5;
    ((komi + black_lead - 0.5).round() + 0.5).clamp(-limit, limit)
}

impl Workbench {
    fn study(&self) -> Option<&LocalStudy> {
        self.tsumego_session.as_ref()?.study.as_ref()
    }

    fn study_mut(&mut self) -> Option<&mut LocalStudy> {
        self.tsumego_session.as_mut()?.study.as_mut()
    }

    /// Whether 局部研究 is the session's mode now.
    pub(in crate::workbench) fn tsumego_studying(&self) -> bool {
        self.study().is_some()
    }

    /// Whether 死活分析 owns `node`'s position: the session's root, and in 局部研究 also the
    /// study's start and the record move replayed before it (kept for its ko). Deleting refuses
    /// them, browsing stays below them and a study's edits never change them.
    pub(in crate::workbench) fn tsumego_holds(&self, node: NodeId) -> bool {
        self.tsumego_active()
            && (node == ROOT || self.study().is_some_and(|s| self.doc.record.path_to(s.start_node).contains(&node)))
    }

    /// Where a browsing step to `target` lands in 局部研究: never above the study's start.
    pub(in crate::workbench) fn tsumego_study_floor(&self, target: NodeId) -> NodeId {
        match self.study() {
            Some(study) if target != study.start_node && self.tsumego_holds(target) => study.start_node,
            _ => target,
        }
    }

    /// Whether 局部研究 refuses `edit`: the record's single write path keeps the study's start
    /// position as it is. Refused are edits that remove or rewrite the start or a node above it
    /// (its stones, through the move or setup that placed them, and its side to play), edits that
    /// replace the whole record, and moves or branches added above the start; trial moves from the
    /// start on, comments, marks and game information go through.
    pub(in crate::workbench) fn tsumego_study_refuses(&self, edit: &DocumentEdit) -> bool {
        let Some(start) = self.study().map(|s| s.start_node) else {
            return false;
        };
        let above = |at: NodeId| at != start && self.tsumego_holds(at);
        match *edit {
            DocumentEdit::Remove { node } | DocumentEdit::SetToPlay { node, .. } => self.tsumego_holds(node),
            DocumentEdit::EditStone { at, point, .. } => {
                self.doc.record.stone_origin(at, point).is_some_and(|n| self.tsumego_holds(n))
            }
            DocumentEdit::SetupStone { .. }
            | DocumentEdit::SetupClearAll
            | DocumentEdit::SetupSideToPlay { .. }
            | DocumentEdit::ConvertToStartingPosition { .. }
            | DocumentEdit::ReplaceWithPosition { .. }
            | DocumentEdit::SyncSnapshot { .. }
            | DocumentEdit::SyncMainline { .. }
            | DocumentEdit::Transform(_) => true,
            DocumentEdit::Play { at, .. }
            | DocumentEdit::Pass { at, .. }
            | DocumentEdit::PassBranch { at, .. }
            | DocumentEdit::PlayBranch { at, .. }
            | DocumentEdit::AddBranch { at, .. }
            | DocumentEdit::AddSourceBranch { at, .. }
            | DocumentEdit::EndPlaceholder { at, .. }
            | DocumentEdit::Insert { at, .. }
            | DocumentEdit::AppendSnapshot { at, .. } => above(at),
            _ => false,
        }
    }

    fn balance_unavailable(&self) -> Option<TsumegoBalanceUnavailable> {
        match self.engines.foreground() {
            Some(fg) if self.engines.phase(fg) == Some(Phase::Ready) => {
                (!self.engines.is_katago(fg)).then_some(TsumegoBalanceUnavailable::NotKataGo)
            }
            _ => Some(TsumegoBalanceUnavailable::NoEngine),
        }
    }

    pub(super) fn tsumego_study_view(&self, session: &TsumegoSession) -> Option<TsumegoStudyView> {
        let study = session.study.as_ref()?;
        Some(TsumegoStudyView {
            regions: study.regions.clone(),
            depth: study.depth,
            to_play: study.to_play,
            origin_to_play: study.start.to_play,
            komi: self.komi,
            komi_locked: study.komi_locked,
            balancing: study.balancing.is_some(),
            balance_unavailable: self.balance_unavailable(),
            secondary_unrestricted: self.secondary_unrestricted(),
        })
    }

    // ------------------------------------------------------------------ entering

    /// The study's depth when it starts: the user's 强制计算区域 depth for allowed regions.
    fn default_study_depth(&self) -> u32 {
        self.config.region.until_move(true).clamp(1, MAX_STUDY_DEPTH)
    }

    /// Starts a session in 局部研究 on the current position of the open record.
    pub(super) fn tsumego_begin_study(&mut self) {
        let origin = self.capture_origin_snapshot();
        let start = StudyStart::of_record(&origin.doc.record, origin.cursor, origin.komi);
        let problem = start.problem(0);
        let frame = super::session_frame(self.config.tsumego.frame, start.size);
        let (komi, komi_changed) = (origin.komi, origin.komi_changed);
        self.tsumego_session = Some(TsumegoSession {
            target: Default::default(),
            proof_threats: [0; 2],
            id: self.doc.id,
            origin,
            mode: TsumegoMode::LocalStudy,
            phase: TsumegoPhase::Analyzing,
            problem,
            frame,
            preview: None,
            applied: None,
            line: ROOT,
            trial: None,
            study: Some(LocalStudy::new(start, self.default_study_depth())),
            kept_study: None,
            record_position: true,
        });
        self.install_study(komi, komi_changed);
    }

    /// Puts the study's record (from its start, with its side to play) in place and analyses it.
    fn install_study(&mut self, komi: f64, komi_changed: bool) {
        let study = self.study().expect("active local study");
        let (record, start) = study.start.record(study.to_play);
        self.install_session_document(record, komi, komi_changed);
        self.cursor = start;
        self.study_mut().unwrap().start_node = start;
        self.resume_session_analysis();
        self.apply_study_region();
    }

    /// Hands the study's regions and depth to the engine (no region: the whole board).
    fn apply_study_region(&mut self) {
        let study = self.study().expect("active local study");
        let (points, depth) = (study.points(), study.depth);
        if points.is_empty() {
            self.clear_session_region();
        } else {
            self.set_session_allow_region(points, Some(depth));
        }
        self.sync_engine();
    }

    /// The study's regions or depth changed. What the second engine found under the ones before
    /// is no result of these, and the engine may not analyse with them at all: it goes at once,
    /// and what a stopped search still reports is not taken.
    fn change_study_region(&mut self) {
        if self.region_required() || !self.study().expect("active local study").regions.is_empty() {
            self.secondary_store.erase_all();
            if let Some(secondary) = self.engines.secondary() {
                self.engines.forget_stopped_searches(secondary);
            }
        }
        self.apply_study_region();
    }

    // ------------------------------------------------------------------ regions and depth

    pub(super) fn tsumego_add_study_region(&mut self, from: Point, to: Point) -> Result<CommandResult, ApiError> {
        if !self.tsumego_studying() {
            return Ok(CommandResult::Unchanged);
        }
        let size = self.doc.record.size;
        if !size.contains(from) || !size.contains(to) {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "region off the board"));
        }
        let region = TsumegoStudyRegion {
            from: Point { x: from.x.min(to.x), y: from.y.min(to.y) },
            to: Point { x: from.x.max(to.x), y: from.y.max(to.y) },
        };
        self.study_mut().unwrap().regions.push(region);
        // Choosing a region asks for analysis, as 强制计算区域 does.
        self.resume_session_analysis();
        self.change_study_region();
        Ok(CommandResult::Done)
    }

    pub(super) fn tsumego_undo_study_region(&mut self) -> Result<CommandResult, ApiError> {
        let Some(study) = self.study_mut() else {
            return Ok(CommandResult::Unchanged);
        };
        if study.regions.pop().is_none() {
            return Ok(CommandResult::Unchanged);
        }
        self.change_study_region();
        Ok(CommandResult::Done)
    }

    pub(super) fn tsumego_clear_study_regions(&mut self) -> Result<CommandResult, ApiError> {
        let Some(study) = self.study_mut() else {
            return Ok(CommandResult::Unchanged);
        };
        if study.regions.is_empty() {
            return Ok(CommandResult::Unchanged);
        }
        study.regions.clear();
        self.change_study_region();
        Ok(CommandResult::Done)
    }

    pub(super) fn tsumego_set_study_depth(&mut self, depth: u32) -> Result<CommandResult, ApiError> {
        if !(1..=MAX_STUDY_DEPTH).contains(&depth) {
            return Err(ApiError::new(ErrorKind::InvalidArgument, format!("move depth {depth}")));
        }
        let Some(study) = self.study_mut() else {
            return Ok(CommandResult::Unchanged);
        };
        if study.depth == depth {
            return Ok(CommandResult::Unchanged);
        }
        study.depth = depth;
        self.change_study_region();
        Ok(CommandResult::Done)
    }

    /// 强制计算区域 commands while studying act on the study's regions: an allowed selection is
    /// added, 清除区域 clears them, a single allowed point is added or chosen alone. Avoided
    /// regions and the keep switches have no place in a study.
    pub(super) fn tsumego_study_region_command(&mut self, op: &RegionCommand) -> CommandResult {
        let result = match *op {
            RegionCommand::Select { allow: true, from, to } => self.tsumego_add_study_region(from, to),
            RegionCommand::AddAllowPoint { point } => self.tsumego_add_study_region(point, point),
            RegionCommand::AllowPoint { point } => {
                if let Some(study) = self.study_mut() {
                    study.regions.clear();
                }
                self.tsumego_add_study_region(point, point)
            }
            RegionCommand::Clear | RegionCommand::ClearForcing => self.tsumego_clear_study_regions(),
            _ => Ok(CommandResult::Unchanged),
        };
        result.unwrap_or(CommandResult::Unchanged)
    }

    // ------------------------------------------------------------------ side to play

    pub(super) fn tsumego_flip_study_to_play(&mut self) -> Result<CommandResult, ApiError> {
        let Some(study) = self.study_mut() else {
            return Ok(CommandResult::Unchanged);
        };
        study.to_play = study.to_play.opposite();
        self.end_balancing();
        let start = self.study().unwrap().start_node;
        let variations_reset = !self.doc.record.node(start).children.is_empty();
        let (komi, komi_changed) = (self.komi, self.komi_changed);
        let study = self.study().unwrap();
        let (record, start) = study.start.record(study.to_play);
        self.install_session_document(record, komi, komi_changed);
        self.cursor = start;
        self.study_mut().unwrap().start_node = start;
        self.apply_study_region();
        Ok(CommandResult::TsumegoRestarted { variations_reset })
    }

    // ------------------------------------------------------------------ 平衡贴目

    pub(super) fn tsumego_balance_komi(&mut self) -> Result<CommandResult, ApiError> {
        if !self.tsumego_studying() {
            return Ok(CommandResult::Unchanged);
        }
        if let Some(reason) = self.balance_unavailable() {
            return Ok(refused(balance_refusal(reason)));
        }
        // The lead of the shown position's current search; one the regions or the komi made
        // stale is no lead for this search.
        let cursor = self.cursor;
        let lead = (!self.store.is_stale(cursor))
            .then(|| self.store.get(&self.doc.record, cursor))
            .flatten()
            .filter(|a| a.visits > 0)
            .and_then(|a| Some((a.score_lead?, a.to_play)));
        if let Some((lead, to_play)) = lead {
            self.end_balancing();
            let komi = balanced_komi(self.komi, lead, to_play);
            self.lock_study_komi(komi, true);
            return Ok(CommandResult::TsumegoKomiBalanced { komi });
        }
        // No lead here yet: the engine analyses until the first one arrives. A raw network
        // display stands in for that search, so it ends.
        let paused = self.paused;
        let study = self.study_mut().unwrap();
        match &mut study.balancing {
            Some(waiting) => waiting.node = cursor,
            None => {
                study.balancing = Some(Balancing {
                    resume_pause: paused,
                    node: cursor,
                })
            }
        }
        self.engines.stop_raw_net();
        self.resume_session_analysis();
        self.sync_engine();
        Ok(CommandResult::Done)
    }

    /// The foreground engine's lead for the shown position `node` arrived: a 平衡贴目 waiting for
    /// that position takes it; one asked for another position ends without a komi.
    pub(in crate::workbench) fn tsumego_lead_arrived(&mut self, node: NodeId, lead: f64, to_play: Stone) {
        if !self.study().and_then(|s| s.balancing.as_ref()).is_some_and(|w| w.node == node) {
            self.end_balancing();
            return;
        }
        let komi = balanced_komi(self.komi, lead, to_play);
        self.end_balancing();
        self.lock_study_komi(komi, true);
    }

    pub(super) fn tsumego_cancel_balance(&mut self) -> Result<CommandResult, ApiError> {
        if !self.study().is_some_and(|s| s.balancing.is_some()) {
            return Ok(CommandResult::Unchanged);
        }
        self.end_balancing();
        self.sync_engine();
        Ok(CommandResult::Done)
    }

    /// A waiting 平衡贴目 is dropped; the pause it lifted comes back.
    pub(super) fn end_balancing(&mut self) {
        if let Some(waiting) = self.study_mut().and_then(|s| s.balancing.take()) {
            if waiting.resume_pause {
                self.paused = true;
            }
        }
    }

    pub(super) fn tsumego_set_study_komi(&mut self, komi: f64) -> Result<CommandResult, ApiError> {
        if !komi.is_finite() || komi.abs() > MAX_FRAME_KOMI {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "komi"));
        }
        if !self.tsumego_studying() {
            return Ok(CommandResult::Unchanged);
        }
        self.end_balancing();
        let locked = self.study().unwrap().komi_locked;
        if komi == self.komi && (locked || komi == self.tsumego_origin_komi()) {
            self.sync_engine();
            return Ok(CommandResult::Unchanged);
        }
        self.lock_study_komi(komi, komi != self.tsumego_origin_komi());
        Ok(CommandResult::Done)
    }

    pub(super) fn tsumego_reset_study_komi(&mut self) -> Result<CommandResult, ApiError> {
        if !self.tsumego_studying() {
            return Ok(CommandResult::Unchanged);
        }
        self.end_balancing();
        let origin = self.tsumego_origin_komi();
        if !self.study().unwrap().komi_locked && self.komi == origin {
            self.sync_engine();
            return Ok(CommandResult::Unchanged);
        }
        self.lock_study_komi(origin, false);
        Ok(CommandResult::Done)
    }

    /// A komi set while studying through another entry (the toolbar, 编辑棋局信息, the console,
    /// the rules panel): the study's komi, never the record's. Whether anything changed.
    pub(in crate::workbench) fn tsumego_take_study_komi(&mut self, komi: f64) -> bool {
        self.end_balancing();
        let locked = komi != self.tsumego_origin_komi();
        let changed = komi != self.komi || locked != self.study().is_some_and(|s| s.komi_locked);
        self.lock_study_komi(komi, locked);
        changed
    }

    fn tsumego_origin_komi(&self) -> f64 {
        self.tsumego_session.as_ref().map_or(self.komi, |s| s.origin.komi)
    }

    /// The engine analyses with `komi` from now on, `locked` in place of the game komi (a
    /// balance is locked even when it comes to the game komi); the record's komi stays the
    /// game's. Results made with the previous komi no longer count, the second engine's included
    /// in any layout (outside 双引擎模式 its results are still saved).
    fn lock_study_komi(&mut self, komi: f64, locked: bool) {
        self.study_mut().unwrap().komi_locked = locked;
        if komi != self.komi {
            self.komi = komi;
            self.reset_analysis();
            self.limit_stop = None;
        }
        self.komi_changed = true;
        self.sync_engine();
    }

    // ------------------------------------------------------------------ 局部研究 ↔ 死活围墙

    /// 局部研究 → 死活围墙 (and 隔离为纯净死活题); see [`crate::api::TsumegoCommand::SwitchMode`].
    pub(super) fn tsumego_study_to_frame(&mut self) -> Result<CommandResult, ApiError> {
        if let Some(refusal) = self.tsumego_engine_moving() {
            return Ok(refusal);
        }
        let study = self.study().expect("active local study");
        let record = &self.doc.record;
        let size = record.size;
        let position = record.position(self.cursor);
        let to_play = record.node(self.cursor).to_play;
        let stones = if study.regions.is_empty() {
            // The shown position as a whole, when a frame fits it (an empty board always does).
            let probe = FrameOptions {
                wall_distance: MIN_WALL_DISTANCE,
                ..frame_options(&self.tsumego_session.as_ref().unwrap().frame)
            };
            let empty = position.stones.iter().all(Option::is_none);
            if !empty
                && matches!(
                    build_frame(size, &position.stones, to_play == Stone::Black, &probe),
                    FrameOutcome::AllEdgesTouched { .. }
                )
            {
                return Ok(CommandResult::TsumegoStudyNeedsRegion);
            }
            position.stones
        } else {
            let points = study.points();
            let mut stones = vec![None; size.area()];
            for p in points {
                let i = size.index(p);
                stones[i] = position.stones[i];
            }
            stones
        };

        let session = self.tsumego_session.as_ref().unwrap();
        let problem = TsumegoProblem {
            size,
            stones,
            to_play,
            dirty: session.problem.dirty,
            revision: session.problem.revision + 1,
        };
        self.tsumego_park_study();
        let session = self.tsumego_session.as_mut().unwrap();
        session.mode = TsumegoMode::Frame;
        session.problem = problem;
        let kept = session.kept_study.as_ref().unwrap();
        session.target = if kept.study.regions.is_empty() {
            super::target::Selection::from_record(&kept.doc.record, kept.cursor)
        } else {
            Default::default()
        };
        self.begin_problem();
        Ok(CommandResult::Done)
    }

    /// Keeps the running study, with its document, position, komi, pause and both engines'
    /// analysis, for the session to come back to; the caller puts another document in place.
    pub(super) fn tsumego_park_study(&mut self) {
        self.end_balancing();
        let rules = self.take_rules_context();
        let session = self.tsumego_session.as_mut().expect("active tsumego session");
        let study = session.study.take().expect("active local study");
        session.kept_study = Some(Box::new(KeptStudy {
            study,
            problem: session.problem.clone(),
            doc: self.doc.clone(),
            cursor: self.cursor,
            komi: self.komi,
            komi_changed: self.komi_changed,
            rules,
            paused: self.paused,
            store: std::mem::take(&mut self.store),
            secondary_store: std::mem::take(&mut self.secondary_store),
        }));
    }

    /// 死活围墙 → 局部研究; see [`crate::api::TsumegoCommand::SwitchMode`].
    pub(super) fn tsumego_frame_to_study(&mut self, discard: Option<TsumegoProblemTag>) -> Result<CommandResult, ApiError> {
        let session = self.tsumego_session.as_mut().expect("active tsumego session");
        let back_to_record = session.kept_study.is_some() || session.record_position;
        if back_to_record && session.problem.dirty && discard != Some(session.problem_tag()) {
            return Ok(session.discard_question());
        }
        let depth = self.default_study_depth();
        let session = self.tsumego_session.as_mut().unwrap();
        session.mode = TsumegoMode::LocalStudy;
        session.phase = TsumegoPhase::Analyzing;
        session.preview = None;
        session.applied = None;
        session.trial = None;
        if let Some(kept) = session.kept_study.take() {
            // Back to the study as it was left, with its 原题面 (whatever replaced it was
            // discarded) and the frame settings fitted to its board again.
            let kept = *kept;
            session.problem = TsumegoProblem {
                dirty: false,
                revision: session.problem.revision + 1,
                ..kept.problem
            };
            session.frame = session_frame(session.frame, session.problem.size);
            session.study = Some(kept.study);
            let prev = self.doc.id;
            self.doc = kept.doc;
            self.cursor = kept.cursor;
            self.komi = kept.komi;
            self.komi_changed = kept.komi_changed;
            let analysis_stale = self.restore_rules_context(kept.rules);
            self.paused = kept.paused;
            self.store = kept.store;
            self.secondary_store = kept.secondary_store;
            if analysis_stale {
                self.reset_analysis();
            }
            self.made = Some((prev, self.doc.id));
            self.tree_sent_for = None;
            self.sounds.clear();
            self.editing = super::super::editing::Editing::default();
            self.limit_stop = None;
            self.limit_search = None;
            self.secondary_limit_stop = None;
            self.side_hold = None;
            self.empty_board_resumed = None;
            self.apply_study_region();
            return Ok(CommandResult::Done);
        }
        let origin_komi = session.origin.komi;
        let start = if session.record_position {
            // The record's position again: it is the session's 原题面 from now on, whatever
            // problem (a picture included) the frame held, and the frame fits its board.
            let start = StudyStart::of_record(&session.origin.doc.record, session.origin.cursor, origin_komi);
            session.problem = start.problem(session.problem.revision + 1);
            session.frame = session_frame(session.frame, start.size);
            start
        } else {
            // A problem set up or captured in the session: the study is of it, and it stays
            // the session's problem (unsaved edits still ask before the session ends).
            StudyStart::of_problem(&session.problem, &session.origin.doc.record, origin_komi)
        };
        session.study = Some(LocalStudy::new(start, depth));
        let komi_changed = session.origin.komi_changed;
        self.install_study(origin_komi, komi_changed);
        Ok(CommandResult::Done)
    }

    /// 保留到主棋盘 from 局部研究: the record takes the game komi again, and analysis made with a
    /// 平衡贴目 goes.
    pub(super) fn tsumego_keep_study_komi(&mut self, origin_komi: f64, origin_komi_changed: bool) {
        if self.komi != origin_komi {
            self.komi = origin_komi;
            self.reset_analysis();
        }
        self.komi_changed = origin_komi_changed;
    }
}
