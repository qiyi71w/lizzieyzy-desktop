//! Application flow for engines and analysis: which engine is in the foreground, 双引擎模式's
//! secondary engine, the user's analysis pause, analysis limits, the stored analysis of the open
//! document, and the engine settings. The engine runtime owns processes and protocol; this
//! module decides what the foreground and the secondary engine should do and where their
//! results belong.
//!
//! Results are stored on the node they were requested for, even when the user has moved on
//! (a valid result for another node is history, not noise); only the current node's results are
//! shown as current analysis. Results for a document that is no longer open, or for a komi that
//! no longer applies, are dropped. Each engine's results go to its own store: the secondary
//! engine is never taken for the foreground engine.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use super::Workbench;
use crate::api::{
    AnalysisScope, AnalysisStatus, ApiError, CandidateView, CategoryMismatchView, CommandResult, ConsoleLineKind,
    ConsoleLineView, EngineEntryView, EngineDownView, EngineFailureView, EngineNotice, EngineScope, EngineSettingsView,
    EngineStartupView, EngineState, EngineView, ErrorKind, ForegroundEngineView, HistoryPoint, MismatchReason,
    NodeAnalysisView, RecordFollowedView, RulesPromptView, RulesStatus, SecondaryEngineView, SecondaryView,
    SessionRulesView, ClickReviewView,
};
use crate::browse::Navigation;
use crate::display::{self, BoardOverlayView};
use crate::cloud::WeightScope;
use crate::engine::cloud::CloudProvider;
use crate::engine::dialect::{CategoryChoice, EngineCategory};
use crate::engine::gtp::InfoLine;
use crate::engine::profile::{new_profile_id, AnalysisSettings, EngineProfile, EngineSettings, EngineStartup};
use crate::engine::rules::{KataRules, Recognition, RuleSet};
use crate::engine::cloud::CloudStartFailure;
use crate::engine::diagnosis::diagnose_output;
use crate::engine::ssh::RemoteFailure;
use crate::engine::runtime::{
    Bootstrap, CheckedLaunch, ConsoleKind, DownReason, EngineFailure, EngineInput, InstanceId, LaunchCheck, LeaseAvailability,
    ModelIdentity, ModelLookup, Phase, RulesOutcome, RuntimeEvent, Target, UserCommandError,
};
use crate::record::{BoardSize, DocumentEdit, GameRecord, GameType, GomokuRule, NodeId, NodeKind, Point, Stone, ROOT};
use crate::sanitize::sanitize;
use crate::layout::Format;
use crate::viewpoint::{ShownValues, Viewpoint};

/// Why the analysis cannot be resumed while the foreground engine's 引擎类别 is not the one the
/// open record needs (棋类不符).
pub(super) const CATEGORY_MISMATCH: &str = "product.categoryMismatchPaused";
/// Why the analysis cannot be resumed while the foreground 智子 engine's weight is not for the
/// open record (its rule or size).
pub(super) const WEIGHT_MISMATCH: &str = "product.zhiziWeightMismatchPaused";

/// Why the foreground engine is not lent to the open record's background analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BorrowRefusal {
    /// The runtime does not lend it now ([`Engines::lease_availability`](crate::engine::runtime::Engines::lease_availability)).
    Lease(LeaseAvailability),
    /// Paused for 棋类不符: its search would be of another game; the key says which kind.
    Mismatch(&'static str),
}

impl BorrowRefusal {
    /// The message key a refused manual analysis reports.
    pub(super) fn key(self) -> String {
        match self {
            BorrowRefusal::Lease(availability) => super::flash::reuse_status_key(availability),
            BorrowRefusal::Mismatch(key) => key.to_string(),
        }
    }
}

/// What a rules decision is about: the session rules revision, the foreground engine and the
/// 双引擎模式 secondary engine taking part (`SessionRulesSynchronizer` checks both endpoints).
pub(super) type RulesKey = (u64, InstanceId, Option<InstanceId>);

/// The startup rules a game about to begin on a new board asked the foreground engine for before
/// the board was opened ([`Workbench::ask_rules_ahead`]): the engine, the rules, and the session
/// rules revision they were asked at, which the new board's record takes over.
pub(super) struct RulesAhead {
    fg: InstanceId,
    rules: KataRules,
    rev: u64,
}

/// The rules the open session asks for (`BoardHistoryList.SessionRulesTarget`).
#[derive(Clone, Debug, Default)]
pub(super) enum SessionRules {
    /// No declaration: the engine's own rules are used.
    #[default]
    Unspecified,
    /// A declaration KataGo understands (`raw` is the SGF text; `None` for a manual choice), and
    /// its `kata-set-rules` argument, which the rules panel's confirmation reads in every view.
    Valid { raw: Option<String>, rules: KataRules, json: String },
    /// A declaration that is not usable KataGo rules.
    Invalid { raw: String },
}

/// Analysis stored for the open document (`BoardData` of every node). Each result keeps the
/// stamp of the node it was made for: after an edit only results whose node is still in the
/// record with the same stamp (the same position) count.
#[derive(Default)]
pub(super) struct AnalysisStore {
    doc: u64,
    nodes: HashMap<NodeId, (u64, NodeAnalysisView, Option<InstanceId>)>,
    /// The Kata形势 ownership (`BoardData.estimateArray`), Black-positive: read from a saved
    /// payload, or reported live while ownership was requested.
    ownership: HashMap<NodeId, Vec<f64>>,
    /// What each result was made with (PDA, breadth) and the header slots a read-in one had.
    metadata: HashMap<NodeId, crate::formats::saved_analysis::Metadata>,
    /// Results the next live result replaces even with fewer visits (`BoardData.isChanged`): a
    /// 强制计算区域 changed the search they were made with.
    stale: HashSet<NodeId>,
    /// When each kept candidate's search last grew (`MoveData.lastTimeUnlimitedTime`).
    kept_since: HashMap<NodeId, HashMap<Option<Point>, Instant>>,
    /// Candidates beyond 最大候选点数 that stayed in the node's `bestMoves` because 选点重点研究
    /// tracked them or they were 优先分析此点 points when the result came (`tryToLimitMoves`'
    /// attended and priority points); the board does not draw them for that.
    attended: HashMap<NodeId, Vec<Point>>,
    /// 最大候选点数 (0 = none) each result was limited with when it came or was loaded
    /// (`tryToLimitMoves` splits `bestMoves` then; a later change of the setting does not).
    limits: HashMap<NodeId, usize>,
    /// The nodes [`Self::coverage`] follows (the last [`Self::follow`]).
    followed: HashSet<NodeId>,
    /// Moves on whenever which of the followed nodes have a result with visits may have changed:
    /// a result stored for one of them for another stamp, or with visits where the one before had
    /// none or the other way round, one of them erased; and with every change of the whole store
    /// (reset, results split off or dropped, every record change: [`Self::retain_valid`] follows
    /// each). A count of the followed nodes with a result can be kept until it moves on.
    coverage: u64,
}

/// How long a kept candidate whose visits stopped growing stays kept.
const KEPT_FOR: Duration = Duration::from_secs(3);

impl AnalysisStore {
    pub(super) fn reset(&mut self, doc: u64) {
        self.changed();
        self.doc = doc;
        self.nodes.clear();
        self.ownership.clear();
        self.metadata.clear();
        self.stale.clear();
        self.kept_since.clear();
        self.attended.clear();
        self.limits.clear();
    }

    fn changed(&mut self) {
        self.coverage = self.coverage.wrapping_add(1);
    }

    /// One of the followed nodes may have got or lost its result with visits.
    fn node_changed(&mut self, node: NodeId) {
        if self.followed.contains(&node) {
            self.changed();
        }
    }

    /// Moves on whenever which followed nodes have a result with visits may have changed (see
    /// the field).
    pub(super) fn coverage(&self) -> u64 {
        self.coverage
    }

    /// From now on [`Self::coverage`] follows `nodes` of `rec`; returns how many of them have a
    /// result with visits.
    pub(super) fn follow(&mut self, rec: &GameRecord, nodes: impl Iterator<Item = NodeId>) -> u32 {
        self.followed.clear();
        let mut analyzed = 0u32;
        for node in nodes {
            self.followed.insert(node);
            analyzed += u32::from(self.has_visits(rec, node));
        }
        analyzed
    }

    /// The node has a result with visits.
    pub(super) fn has_visits(&self, rec: &GameRecord, node: NodeId) -> bool {
        self.get(rec, node).is_some_and(|a| a.visits > 0)
    }

    pub(super) fn get(&self, rec: &GameRecord, node: NodeId) -> Option<&NodeAnalysisView> {
        let (stamp, view, _) = self.nodes.get(&node)?;
        (rec.contains(node) && rec.node(node).stamp == *stamp).then_some(view)
    }

    pub(super) fn ownership(&self, rec: &GameRecord, node: NodeId) -> Option<&Vec<f64>> {
        self.get(rec, node)?;
        self.ownership.get(&node)
    }

    /// Replaces the node's result and its ownership (none when the result has none).
    pub(super) fn insert(&mut self, node: NodeId, stamp: u64, view: NodeAnalysisView, ownership: Option<Vec<f64>>) {
        let after = (stamp, view.visits > 0);
        let before = self.nodes.insert(node, (stamp, view, None)).map(|(s, v, _)| (s, v.visits > 0));
        if before != Some(after) {
            self.node_changed(node);
        }
        self.metadata.remove(&node);
        self.stale.remove(&node);
        match ownership {
            Some(o) => self.ownership.insert(node, o),
            None => self.ownership.remove(&node),
        };
    }

    /// The ownership a weaker result brings to the node's stored result (`OWNERSHIP_ONLY`): the
    /// result and what it was made with stay as they are.
    pub(super) fn backfill_ownership(&mut self, node: NodeId, ownership: Vec<f64>) {
        if self.nodes.contains_key(&node) {
            self.ownership.insert(node, ownership);
        }
    }

    /// `AnalysisAdoption.OWNERSHIP_ONLY`: a live result the cache keeps out still brings its
    /// ownership to the stored result when it searched less (or the two are not comparable) or
    /// the stored result has none. KataGo restarts its search when ownership is first asked for,
    /// so Kata形势 turned on gets the estimate before the new search passes the stored one.
    pub(super) fn adopt_ownership(&mut self, rec: &GameRecord, node: NodeId, result: &NodeAnalysisView, ownership: Vec<f64>) {
        let Some(old) = self.get(rec, node) else { return };
        let less = match (result.root_visits, old.root_visits) {
            (Some(n), Some(o)) => n < o,
            (None, Some(_)) => true,
            _ => result.visits < old.visits,
        };
        if less || !self.ownership.contains_key(&node) {
            self.ownership.insert(node, ownership);
        }
    }

    /// An engine's new result for the node (`BoardData.tryToSetBestMoves`): beyond `limit`
    /// candidates (0 = none) the one just past it stays a candidate while it was one of the node's
    /// previous candidates and is still searched, and so do `tracked` points (选点重点研究 and
    /// 优先分析此点, `tryToLimitMoves`); the others are not. Results are in candidate order.
    pub(super) fn update(
        &mut self,
        node: NodeId,
        stamp: u64,
        mut view: NodeAnalysisView,
        ownership: Option<Vec<f64>>,
        limit: usize,
        tracked: &[Point],
    ) {
        let previous = self.nodes.get(&node).filter(|(s, _, _)| *s == stamp).map(|(_, v, _)| v);
        let since = self.kept_since.remove(&node).unwrap_or_default();
        let mut kept = HashMap::new();
        let mut attended = Vec::new();
        if limit > 0 && view.candidates.len() > limit {
            let now = Instant::now();
            // The previous candidates as the estimate and the tables saw them (`bestMoves`).
            let last: Vec<&CandidateView> = previous.map_or_else(Vec::new, |p| {
                p.candidates.iter().enumerate().filter(|(i, c)| *i < limit || c.kept).map(|(_, c)| c).collect()
            });
            for c in &view.candidates[limit..] {
                if let Some(p) = c.point.filter(|p| tracked.contains(p)) {
                    attended.push(p);
                }
                let mut keep = None;
                if (c.order as usize) < limit + 1 {
                    for (s, before) in last.iter().enumerate().take(limit + 1) {
                        if (s >= limit && !before.kept) || c.point != before.point {
                            continue;
                        }
                        let time = since.get(&before.point).copied();
                        if c.visits > before.visits || !before.kept {
                            keep = Some(now);
                        } else if let Some(t) = time.filter(|t| now.duration_since(*t) < KEPT_FOR) {
                            keep = Some(t);
                        }
                    }
                }
                if let Some(t) = keep {
                    kept.insert(c.point, t);
                }
            }
        }
        for c in &mut view.candidates {
            c.kept = kept.contains_key(&c.point);
        }
        self.insert(node, stamp, view, ownership);
        self.limits.insert(node, limit);
        if !kept.is_empty() {
            self.kept_since.insert(node, kept);
        }
        if attended.is_empty() {
            self.attended.remove(&node);
        } else {
            self.attended.insert(node, attended);
        }
    }

    /// The points [`Self::update`] kept beyond the limit because they were tracked.
    pub(super) fn attended(&self, node: NodeId) -> &[Point] {
        self.attended.get(&node).map_or(&[], Vec::as_slice)
    }

    /// The 最大候选点数 (0 = none) the node's result was limited with: candidates past it are
    /// the node's `bestMovesOutOfRange` unless [kept](CandidateView::kept) or [attended](Self::attended).
    pub(super) fn limit(&self, node: NodeId) -> usize {
        self.limits.get(&node).copied().unwrap_or(0)
    }

    /// `refreshFocusCandidateVisibility` after the tracked points changed: the node's result is
    /// limited again with no previous one, so nothing stays kept and only the points tracked now
    /// stay beyond `limit`.
    pub(super) fn refocus(&mut self, node: NodeId, limit: usize, tracked: &[Point]) {
        let Some((_, view, _)) = self.nodes.get_mut(&node) else {
            return;
        };
        for c in &mut view.candidates {
            c.kept = false;
        }
        self.kept_since.remove(&node);
        self.limits.insert(node, limit);
        let attended: Vec<Point> = match limit {
            0 => Vec::new(),
            _ => view.candidates.iter().skip(limit).filter_map(|c| c.point.filter(|p| tracked.contains(p))).collect(),
        };
        if attended.is_empty() {
            self.attended.remove(&node);
        } else {
            self.attended.insert(node, attended);
        }
    }

    /// Drops results whose node was removed or edited.
    pub(super) fn retain_valid(&mut self, rec: &GameRecord) {
        self.changed();
        self.nodes
            .retain(|&node, (stamp, _, _)| rec.contains(node) && rec.node(node).stamp == *stamp);
        let nodes = &self.nodes;
        self.ownership.retain(|node, _| nodes.contains_key(node));
        self.metadata.retain(|node, _| nodes.contains_key(node));
        self.stale.retain(|node| nodes.contains_key(node));
        self.kept_since.retain(|node, _| nodes.contains_key(node));
        self.attended.retain(|node, _| nodes.contains_key(node));
        self.limits.retain(|node, _| nodes.contains_key(node));
    }

    /// `clearBestMovesAfter(start)`: every stored result gives way to the next live one.
    pub(super) fn invalidate_all(&mut self) {
        self.stale = self.nodes.keys().copied().collect();
    }

    /// `clearbestmoves`: the node's stored result gives way to the next live one.
    pub(super) fn invalidate(&mut self, node: NodeId) {
        if self.nodes.contains_key(&node) {
            self.stale.insert(node);
        }
    }

    pub(in crate::workbench) fn is_stale(&self, node: NodeId) -> bool {
        self.stale.contains(&node)
    }

    /// Whether `result` takes the place of the node's stored result (`BoardData`'s Lizzie
    /// cache): with the cache on only when there is none, it was marked to give way, it was
    /// made with another PDA than `pda`, the one of the new result's engine
    /// (`cachedPda != engine.pda`), or the new search went further; with the cache off always.
    pub(super) fn takes_place(&self, rec: &GameRecord, node: NodeId, result: &NodeAnalysisView, cache: bool, pda: f64) -> bool {
        !cache
            || self.is_stale(node)
            || self.pda(node) != pda
            || self.get(rec, node).is_none_or(|old| more_visits(result, old))
    }

    /// A live result just stored was made with PDA `pda` and breadth `wrn` (`BoardData.pda`,
    /// `wrn`/`wrnKnown`; `None` when unknown): it is saved with them.
    pub(super) fn made_with(&mut self, node: NodeId, pda: f64, wrn: Option<f64>) {
        if (pda != 0.0 || wrn.is_some()) && self.nodes.contains_key(&node) {
            let metadata = crate::formats::saved_analysis::Metadata {
                pda,
                wrn,
                header_slots: 0,
                stdev_slot: None,
            };
            self.metadata.insert(node, metadata);
        }
    }

    /// `clearBestMovesInfomation`: the node's analysis is gone; it is neither shown nor saved.
    pub(super) fn erase(&mut self, node: NodeId) {
        self.node_changed(node);
        self.nodes.remove(&node);
        self.ownership.remove(&node);
        self.metadata.remove(&node);
        self.stale.remove(&node);
        self.kept_since.remove(&node);
        self.attended.remove(&node);
        self.limits.remove(&node);
    }

    /// The results of `nodes` (and what goes with them), moved out into a store of their own;
    /// [`Self::rejoin`] takes them back when those nodes are in the record again.
    pub(super) fn split_off(&mut self, nodes: &[NodeId]) -> AnalysisStore {
        fn take<V>(from: &mut HashMap<NodeId, V>, to: &mut HashMap<NodeId, V>, node: NodeId) {
            if let Some(v) = from.remove(&node) {
                to.insert(node, v);
            }
        }
        let mut part = AnalysisStore { doc: self.doc, ..AnalysisStore::default() };
        self.changed();
        for &node in nodes {
            take(&mut self.nodes, &mut part.nodes, node);
            take(&mut self.ownership, &mut part.ownership, node);
            take(&mut self.metadata, &mut part.metadata, node);
            take(&mut self.kept_since, &mut part.kept_since, node);
            take(&mut self.attended, &mut part.attended, node);
            take(&mut self.limits, &mut part.limits, node);
            if self.stale.remove(&node) {
                part.stale.insert(node);
            }
        }
        part
    }

    /// Takes back the results [`Self::split_off`] moved out of this document's store. Node ids
    /// are never handed out twice, so nothing stored meanwhile is for the same nodes; results
    /// whose node is not in `rec` with the same stamp stay out.
    pub(super) fn rejoin(&mut self, part: AnalysisStore, rec: &GameRecord) {
        if part.doc != self.doc {
            return;
        }
        self.nodes.extend(part.nodes);
        self.ownership.extend(part.ownership);
        self.metadata.extend(part.metadata);
        self.stale.extend(part.stale);
        self.kept_since.extend(part.kept_since);
        self.attended.extend(part.attended);
        self.limits.extend(part.limits);
        self.retain_valid(rec);
    }

    /// Every result moved out with the record it is for, another document's; [`Self::put_back`]
    /// takes them back with that record.
    pub(super) fn take_out(&mut self) -> AnalysisStore {
        let emptied = AnalysisStore { doc: self.doc, coverage: self.coverage, ..AnalysisStore::default() };
        let taken = std::mem::replace(self, emptied);
        self.changed();
        taken
    }

    /// The results `kept` holds instead of the ones here, for the record opened again.
    pub(super) fn put_back(&mut self, kept: AnalysisStore) {
        *self = AnalysisStore { doc: self.doc, coverage: self.coverage, ..kept };
        self.changed();
    }

    /// Every node of `rec` took a new stamp for the same position: the results follow.
    pub(super) fn restamp(&mut self, rec: &GameRecord) {
        for (&node, (stamp, _, _)) in &mut self.nodes {
            *stamp = rec.node(node).stamp;
        }
    }

    /// `clearBestMovesInfomationAfter(start)`: every node's analysis is gone.
    pub(super) fn erase_all(&mut self) {
        self.reset(self.doc);
    }

    pub(super) fn doc(&self) -> u64 {
        self.doc
    }

    pub(super) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Some result carries a KataGo score (`Board.isContainsKataData`).
    pub(super) fn has_scores(&self) -> bool {
        self.nodes.values().any(|(_, v, _)| v.score_lead.is_some())
    }

    pub(super) fn pda(&self, node: NodeId) -> f64 {
        self.metadata.get(&node).map_or(0.0, |m| m.pda)
    }

    /// The breadth the node's result was made with; `None` when unknown.
    pub(super) fn wrn(&self, node: NodeId) -> Option<f64> {
        self.metadata.get(&node).and_then(|m| m.wrn)
    }

    pub(super) fn payload(&self, rec: &GameRecord, node: NodeId) -> Option<String> {
        let a = self.get(rec, node)?;
        Some(crate::formats::saved_analysis::write(a, rec.size, rec.game_type(),
            self.metadata.get(&node).copied().unwrap_or_default(), self.ownership(rec, node)))
    }

    /// The analysis saved under `tags` in every node of `rec`. Secondary-engine tags keep every
    /// candidate (`parseAnalysisInfoForDetachedNode` reads them with 361, SGFParser.java:4825-4830);
    /// variations follow 变化长度 for both, as Java's `captureVariationTokens`.
    pub(super) fn load(
        &mut self,
        rec: &GameRecord,
        tags: [&str; 2],
        settings: &AnalysisSettings,
        no_sugg_circle: bool,
    ) {
        let secondary = tags == crate::formats::saved_analysis::SECONDARY;
        let limit = if settings.limit_max_suggestion > 0 && !no_sugg_circle && !secondary {
            settings.limit_max_suggestion as usize
        } else { 0 };
        let max = if limit > 0 { limit } else { 361 };
        let mut pending = vec![ROOT];
        while let Some(id) = pending.pop() {
            let node = rec.node(id);
            pending.extend(node.children.iter().copied());
            if let Some(p) = crate::formats::saved_analysis::load(
                &node.properties,
                tags,
                id,
                rec.size,
                node.to_play,
                rec.info.komi,
                rec.game_type(),
                max,
                settings.limit_branch_length,
            ) {
                self.insert(id, node.stamp, p.view, p.ownership);
                self.metadata.insert(id, p.metadata);
                self.limits.insert(id, limit);
            }
        }
    }
}

/// A line for the application log.
pub struct LogLine {
    pub warn: bool,
    pub text: String,
}

/// KataGo ownership of the side to move, Black-positive and rounded to thousandths (the
/// painters use it as an alpha of at most 255 levels).
fn black_ownership(values: Vec<f64>, to_play: Stone) -> Vec<f64> {
    let sign = if to_play == Stone::Black { 1.0 } else { -1.0 };
    values.into_iter().map(|v| (v * sign * 1000.0).round() / 1000.0 + 0.0).collect()
}

/// A reported line as a stored result and its Black-positive ownership.
pub(super) fn node_analysis(
    node: NodeId,
    to_play: Stone,
    komi: f64,
    engine: String,
    line: InfoLine,
) -> Option<(NodeAnalysisView, Option<Vec<f64>>)> {
    let best = line.candidates.first()?;
    let (winrate, score_lead, score_stdev, draw_rate) = (best.winrate, best.score_lead, best.score_stdev, best.draw_rate);
    let visits = line.candidates.iter().map(|c| c.visits).sum();
    let ownership = line.ownership.map(|o| black_ownership(o, to_play));
    let view = NodeAnalysisView {
        ko_threats: Vec::new(),
        node,
        engine,
        to_play,
        visits,
        root_visits: line.root_visits,
        winrate,
        score_lead,
        score_stdev,
        draw_rate,
        komi,
        candidates: line
            .candidates
            .into_iter()
            .map(|c| CandidateView {
                point: c.point,
                visits: c.visits,
                allocation_visits: c.allocation_visits,
                winrate: c.winrate,
                score_lead: c.score_lead,
                score_stdev: c.score_stdev,
                draw_rate: c.draw_rate,
                prior: c.prior,
                lcb: c.lcb,
                order: c.order,
                pv: c.pv,
                pv_visits: c.pv_visits,
                pv_captures: Vec::new(),
                shown: ShownValues::default(),
                side_to_move: ShownValues::default(),
                ownership: c.ownership.map(|o| black_ownership(o, to_play)),
                kept: false,
            })
            .collect(),
        black: ShownValues::default(),
    };
    Some((view, ownership))
}

/// Plays every candidate's variation out from `node` of `record` (`Branch`, at most `limit`
/// moves; 0 = the whole variation): what each move captures under the record's 棋类规则. Whether
/// the board removes them (变化图中去掉死子, `removeDeadChainInVariation`) is the drawing's choice,
/// so a kept (frozen) preview follows that setting at once (`withSimulation`).
pub(super) fn fill_pv_captures(result: &mut NodeAnalysisView, record: &GameRecord, node: NodeId, limit: u32) {
    let (base, rules) = (record.position(node), record.rules());
    for c in &mut result.candidates {
        c.pv_captures = display::pv_captures(&base, rules, result.to_play, &c.pv, limit);
    }
}

/// `BoardData.adoptOrdinaryAnalysis` with the cache on: a result replaces the stored one only
/// with more visits (root visits when both report them).
fn more_visits(new: &NodeAnalysisView, old: &NodeAnalysisView) -> bool {
    match (new.root_visits, old.root_visits) {
        (Some(n), Some(o)) => n > o,
        _ => new.visits > old.visits,
    }
}

impl Workbench {
    // -------------------------------------------------------------------- start-up and exit

    /// Starts the engine chosen for start-up (`autoload-*`) and the preloaded engines.
    pub fn start_engines(&mut self) {
        if self.config.engine.startup == EngineStartup::Empty {
            return;
        }
        let requested = self.config.engine.startup_index();
        // Java resolveStartupSelection: a forgotten login changes this launch only, not the
        // saved provider/default/last selection. Custom WebSocket profiles need no account login.
        let fallback = requested.filter(|&index| {
            !self.cloud_authenticated && self.config.engine.engines[index].cloud.as_ref()
                .is_some_and(|launch| launch.provider == crate::engine::cloud::CloudProvider::Zhizi)
        }).and_then(|_| self.first_usable_local_engine());
        let startup = fallback.or(requested);
        let settings = &self.config.engine;
        let preload: Vec<usize> = settings
            .engines
            .iter()
            .enumerate()
            .filter(|(i, e)| e.preload && Some(*i) != startup)
            .map(|(i, _)| i)
            .collect();
        if let Some(i) = startup {
            let _ = self.switch_engine_inner(i as u32, fallback.is_none(), true);
            // The record the program starts with follows its engine without a word.
            if let Some(follow) = &mut self.follow_engine {
                follow.2 = false;
            }
        }
        for i in preload {
            let profile = self.config.engine.engines[i].clone();
            if let Err(f) = self.engines.start(&profile, self.bootstrap(&profile)) {
                self.engine_failed(*f);
            }
        }
    }

    /// [`Self::start_engines`] at the program's start and after an import, except while the
    /// first-use guide is in progress (its own import, a start after a language restart or a quit
    /// midway): no engine starts then, and the guide's end starts them ([`Self::set_onboarding`]).
    pub fn start_engines_outside_guide(&mut self) {
        if !matches!(self.config.onboarding, crate::settings::Onboarding::InProgress { .. }) {
            self.start_engines();
        }
    }

    /// Exit: every engine is ended (quit, then killed after the grace period) and the batch with
    /// them, so a read still in flight starts nothing. The platform adapter waits for the
    /// processes outside the workbench lock.
    pub fn end_engines(&mut self) {
        self.contribution_end_for_exit();
        self.fox_stop();
        self.batch_shutdown();
        self.shutdown_strength();
        self.engines.terminate_all();
    }

    pub fn console_seq(&self) -> u64 {
        self.engines.console_seq()
    }

    pub fn take_logs(&mut self) -> Vec<LogLine> {
        std::mem::take(&mut self.logs)
    }

    pub(super) fn log(&mut self, warn: bool, text: String) {
        self.logs.push(LogLine { warn, text });
    }

    // -------------------------------------------------------------------- the engines' wishes

    /// The session rules the engines are given: the record's valid declaration, unless overridden.
    pub(super) fn target_rules(&self) -> Option<&KataRules> {
        match &self.session_rules {
            SessionRules::Valid { rules, .. } if !self.rules_overridden() => Some(rules),
            _ => None,
        }
    }

    pub(super) fn analysis_target(&self) -> Target {
        Target {
            doc: self.doc.id,
            node: self.cursor,
            record: self.doc.record.clone(),
            komi: self.komi,
            draw_bias: self.draw_bias,
            rules: if self.match_active() { self.match_rules() } else { self.target_rules().cloned() },
            rules_rev: self.rules_revision,
        }
    }

    /// The position the foreground engine is given: 批量分析's record while it runs there, else
    /// the browsing position.
    pub(super) fn foreground_target(&self) -> Target {
        if self.auto_analysis_holds_foreground() {
            if let Some(target) = self.batch_target() {
                return target;
            }
        }
        self.analysis_target()
    }

    /// 双引擎模式 is shown: the secondary engine analyses with the foreground engine.
    pub(super) fn double_engine(&self) -> bool {
        self.format() == Format::DoubleEngine
    }

    /// The secondary engine whose rules take part: 双引擎模式 with a secondary engine that has
    /// started up (one still loading does not hold back the foreground engine) and plays the
    /// record's game (one of another 引擎类别 only stops itself).
    fn rules_secondary(&self) -> Option<InstanceId> {
        self.engines.secondary().filter(|&s| {
            self.double_engine() && self.engines.phase(s) == Some(Phase::Ready) && !self.category_mismatch(Some(s))
        })
    }

    fn rules_key(&self) -> Option<RulesKey> {
        Some((self.rules_revision, self.engines.foreground()?, self.rules_secondary()))
    }

    /// The user chose to analyse this session with the engines' current rules.
    pub(super) fn rules_overridden(&self) -> bool {
        self.rules_key().is_some_and(|key| self.rules_override == Some(key))
    }

    /// `SessionRulesSynchronizer.permitsOrdinaryAnalysis`: no declared rules, an explicit
    /// continue, or the foreground engine and a taking-part secondary engine both confirmed
    /// exactly the declared rules.
    pub(super) fn rules_permit_analysis(&self) -> bool {
        let Some((_, fg, secondary)) = self.rules_key() else {
            return true;
        };
        match &self.session_rules {
            SessionRules::Unspecified => true,
            _ if self.rules_overridden() => true,
            SessionRules::Valid { rules, .. } => [Some(fg), secondary]
                .into_iter()
                .flatten()
                .all(|id| self.engines.rules_outcome(id, rules, self.rules_revision) == RulesOutcome::Confirmed),
            SessionRules::Invalid { .. } => false,
        }
    }

    /// Asks once per (rules target, engines) when the declared rules cannot be applied
    /// (`offerContinueAfterRulesFailure` / `requestLifecycleRulesOverride`); a secondary engine
    /// that cannot apply them asks too (`rulesFailure = mirrorRules`). An engine of another
    /// 引擎类别 than the record needs does not analyse it anyway (棋类不符 says so).
    fn check_rules_prompt(&mut self) {
        let Some(key @ (_, fg, secondary)) = self.rules_key() else {
            return;
        };
        if self.engines.phase(fg) != Some(Phase::Ready) || self.rules_permit_analysis() || self.category_mismatch(Some(fg)) {
            return;
        }
        if self.rules_prompted == Some(key) {
            return;
        }
        let komi = self.komi;
        let name = |rules: &KataRules| Recognition::of(rules, komi).caption_key();
        let (declared, target_key, failure, engine) = match &self.session_rules {
            SessionRules::Invalid { raw } => (Some(raw.clone()), None, "INVALID_DECLARATION", fg),
            SessionRules::Valid { raw, rules, .. } => {
                let failed = [Some(fg), secondary].into_iter().flatten().find_map(|id| {
                    match self.engines.rules_outcome(id, rules, self.rules_revision) {
                        RulesOutcome::Failed(f) => Some((id, f)),
                        _ => None,
                    }
                });
                match failed {
                    Some((id, f)) => (raw.clone(), Some(name(rules)), f, id),
                    None => return,
                }
            }
            SessionRules::Unspecified => return,
        };
        self.rules_prompted = Some(key);
        self.next_prompt += 1;
        self.pending_prompt = Some((self.next_prompt, key));
        // An AI 陪练 start waiting on a question this one replaces waits on this one.
        if let Some(held) = &mut self.human_sl.held {
            held.prompt = self.next_prompt;
        }
        self.rules_prompt = Some(RulesPromptView {
            prompt: self.next_prompt,
            declared,
            target_key,
            observed_key: self.engines.confirmed_rules(engine).map(name),
            secondary: engine != fg,
            failure: failure.to_string(),
        });
    }

    /// YES: analyse with the engines' current rules for this target and engines. NO: pause; for
    /// an automatically restarted engine still being restored, its restore fails instead. An AI
    /// 陪练 start waiting on the question goes on after a YES or says why not. Whether anything
    /// changed.
    pub fn answer_rules_prompt(&mut self, prompt: u64, accept: bool) -> bool {
        let key = self.pending_prompt.take_if(|(id, _)| *id == prompt).map(|(_, key)| key);
        // Not when another document, rules or engine came since the question.
        let answered = key.is_some() && key == self.rules_key();
        if answered {
            if accept {
                self.rules_override = key;
            } else if !self.restart_rules_declined() {
                self.paused = true;
            }
            self.sync_engine();
        }
        self.human_sl_rules_answered(prompt, answered, accept) || answered
    }

    /// Asks about the session rules the engines could not take once more, also after a NO, unless
    /// the question is still open: AI 陪练 from the current position starts only once they are
    /// settled.
    pub(super) fn ask_rules_again(&mut self) {
        if self.pending_prompt.is_none() {
            self.rules_prompted = None;
            self.check_rules_prompt();
        }
    }

    /// Publishes the session rules of a newly adopted document: an SGF's root `RU`
    /// (`publishExternalRules`); other formats declare none, nor does a Gomoku record, whose `RU`
    /// is its 五子棋规则.
    pub(super) fn publish_record_rules(&mut self, declared: Option<&str>) {
        let declared = declared.filter(|_| self.doc.record.game_type() == GameType::Go);
        self.session_rules = match declared {
            None => SessionRules::Unspecified,
            Some(raw) => match KataRules::parse(raw).filter(KataRules::has_required_fields) {
                Some(rules) => SessionRules::Valid {
                    raw: Some(raw.to_string()),
                    json: rules.to_gtp_argument(),
                    rules,
                },
                None => SessionRules::Invalid { raw: raw.to_string() },
            },
        };
        self.rules_revision = self.issue_rules_revision();
        self.pending_prompt = None;
    }

    /// A session rules revision no session rules had before.
    pub(super) fn issue_rules_revision(&mut self) -> u64 {
        self.rules_issued += 1;
        self.rules_issued
    }

    /// A new game begins on the open record (新对局, 清空棋盘, 摆成新局面, AI 陪练 on a new board): it
    /// declares no rules yet. With 启动时自动应用 on and a ready KataGo in the foreground, the engine
    /// is set to the startup rules again: they are the session rules, sent and confirmed as any
    /// are (rules it does not take ask the 规则不可用 question), and what it answers decides the
    /// record's 棋谱规则 ([`Self::settle_new_game_rules`]). Otherwise the engine keeps the rules it
    /// has, and the ones a KataGo in the foreground reported are the record's 棋谱规则. Java leaves
    /// the engine's rules as the game before left them.
    pub(super) fn begin_new_game_rules(&mut self) {
        self.begin_new_game_rules_asked(None);
    }

    /// [`Self::begin_new_game_rules`] for a game that asked the engine for the startup rules
    /// before its board was opened ([`Self::ask_rules_ahead`]): what the engine answered `ahead`
    /// is the answer for this record, so nothing is sent again.
    fn begin_new_game_rules_asked(&mut self, ahead: Option<RulesAhead>) {
        self.publish_record_rules(None);
        self.new_game_rules = None;
        let Some(fg) = self.rules_katago() else {
            return;
        };
        match self.new_game_startup_rules() {
            Some(rules) => {
                if let Some(ahead) = ahead.filter(|a| a.fg == fg && a.rules == rules) {
                    self.rules_revision = ahead.rev;
                }
                self.session_rules = SessionRules::Valid { raw: None, json: rules.to_gtp_argument(), rules };
                self.new_game_rules = Some((self.doc.id, self.rules_revision));
            }
            None => {
                if let Some(rules) = self.engines.confirmed_rules(fg).cloned() {
                    self.declare_rules(rules);
                }
            }
        }
    }

    /// A game is about to begin on a new board that is opened only when it begins, so that the
    /// open record stays while the start can still be given up (AI 陪练). The foreground engine
    /// is asked for what the new board would ask it ([`Self::begin_new_game_rules`]) ahead of
    /// it: while the caller keeps the returned request wished for ([`Self::rules_ahead_target`]),
    /// the engine is sent the startup rules and answers them ([`Self::rules_ahead_outcome`]),
    /// and the board opened with the request ([`Self::open_new_board_asked`]) takes the answer
    /// as its own. `None`: the new board will set no engine to startup rules, or its engine has
    /// confirmed them already.
    pub(super) fn ask_rules_ahead(&mut self) -> Option<RulesAhead> {
        let rules = self.new_game_startup_rules()?;
        let fg = self.rules_katago()?;
        let ahead = RulesAhead { fg, rules, rev: self.issue_rules_revision() };
        (self.rules_ahead_outcome(&ahead) != RulesOutcome::Confirmed).then_some(ahead)
    }

    /// The open position as the foreground engine holds it while it is asked for `ahead`.
    pub(super) fn rules_ahead_target(&self, ahead: &RulesAhead) -> Target {
        Target { rules: Some(ahead.rules.clone()), rules_rev: ahead.rev, ..self.analysis_target() }
    }

    /// How the engine answered `ahead`; another engine in the foreground since has not.
    pub(super) fn rules_ahead_outcome(&self, ahead: &RulesAhead) -> RulesOutcome {
        if self.engines.foreground() != Some(ahead.fg) {
            return RulesOutcome::Failed("ENGINE_UNAVAILABLE");
        }
        self.engines.rules_outcome(ahead.fg, &ahead.rules, ahead.rev)
    }

    /// Whether the foreground engine is still the one asked in `ahead` and already holds rules
    /// semantically equivalent to `ahead`'s target rules.
    pub(super) fn rules_ahead_matches_engine(&self, ahead: &RulesAhead) -> bool {
        self.engines.foreground() == Some(ahead.fg)
            && self.engines.confirmed_rules(ahead.fg) == Some(&ahead.rules)
    }

    /// The game stops waiting for the engine's answer to `ahead`: the engine did not confirm the
    /// startup rules ([`Engines::give_up_rules`]).
    pub(super) fn give_up_rules_ahead(&mut self, ahead: &RulesAhead) {
        self.engines.give_up_rules(ahead.fg, &ahead.rules, ahead.rev);
    }

    /// [`Self::open_new_board`] for the game that asked `ahead`.
    pub(super) fn open_new_board_asked(&mut self, size: BoardSize, ahead: RulesAhead) {
        self.reopen_empty_board(size, false);
        self.begin_new_game_rules_asked(Some(ahead));
    }

    /// The foreground engine when the open record is a Go record and it is a KataGo of its
    /// 引擎类别: the engine whose rules a game without declared rules takes as its 棋谱规则.
    fn rules_katago(&self) -> Option<InstanceId> {
        let go = self.doc.record.game_type() == GameType::Go;
        self.engines.foreground().filter(|&f| go && self.engines.is_katago(f) && !self.category_mismatch(Some(f)))
    }

    /// The startup rules a new game beginning now sets the foreground engine to
    /// ([`Self::begin_new_game_rules`]): 启动时自动应用 is on, they are whole, and a KataGo is ready
    /// in the foreground.
    pub(super) fn new_game_startup_rules(&self) -> Option<KataRules> {
        let fg = self.rules_katago()?;
        KataRules::startup(&self.config.engine)
            .filter(|rules| rules.has_required_fields() && self.engines.phase(fg) == Some(Phase::Ready))
    }

    /// An empty board made before its engine ran is a new game too: the board the program starts
    /// with, and the board made for an engine entry of another size that is still starting
    /// ([`Self::switch_engine_inner`]). The engine in the foreground when one is first ready
    /// there decides its 棋谱规则: a KataGo's are the rules it reports (the startup rules it
    /// confirmed with 启动时自动应用 on), also when moves were played on the board meanwhile;
    /// with any other engine the board has none, and no engine chosen later gives it any.
    /// Nothing is sent for it. Another record, or rules declared for it otherwise, end the wait.
    fn settle_awaited_engine_rules(&mut self) {
        let Some(doc) = self.awaits_engine_rules else {
            return;
        };
        let declared = self.doc.record.info.rules.as_deref().is_some_and(|r| !r.is_empty());
        if doc != self.doc.id || declared || !matches!(self.session_rules, SessionRules::Unspecified) {
            self.awaits_engine_rules = None;
            return;
        }
        if self.engines.foreground().and_then(|f| self.engines.phase(f)) != Some(Phase::Ready) {
            return;
        }
        self.awaits_engine_rules = None;
        if let Some(rules) = self.rules_katago().and_then(|f| self.engines.confirmed_rules(f)).cloned() {
            self.declare_rules(rules);
        }
    }

    /// The foreground engine answered the startup rules a new game set it to
    /// ([`Self::begin_new_game_rules`]): the rules it confirmed, else the ones it reports now,
    /// are the record's 棋谱规则. Other session rules or another record since then end the wait.
    fn settle_new_game_rules(&mut self) {
        let Some((doc, rev)) = self.new_game_rules else {
            return;
        };
        let rules = match &self.session_rules {
            SessionRules::Valid { rules, .. } if doc == self.doc.id && rev == self.rules_revision => rules.clone(),
            _ => {
                self.new_game_rules = None;
                return;
            }
        };
        let Some(fg) = self.engines.foreground() else {
            return;
        };
        let taken = match self.engines.rules_outcome(fg, &rules, rev) {
            RulesOutcome::Pending => return,
            RulesOutcome::Confirmed => Some(rules),
            RulesOutcome::Failed(_) => self.engines.confirmed_rules(fg).cloned(),
        };
        self.new_game_rules = None;
        if let Some(rules) = taken {
            self.declare_rules(rules);
        }
    }

    /// The wait of [`Self::settle_new_game_rules`] ends without an answer: the record's 棋谱规则
    /// are whatever is declared for it from now on.
    pub(super) fn end_new_game_rules_wait(&mut self) {
        self.new_game_rules = None;
    }

    /// `rules` become the open record's 棋谱规则 ([`DocumentEdit::SetRules`]).
    pub(super) fn declare_rules(&mut self, rules: KataRules) {
        let _ = self.apply_edit(DocumentEdit::SetRules { rules });
    }

    /// Carries a Go record's declared 棋谱规则 onto a newly replayed board (人机续弈重放) and
    /// publishes them as the session rules, preserving an earlier override for the same engine.
    pub(super) fn carry_record_rules(&mut self, rules: String, read: Option<String>, overridden: bool) {
        let _ = self.apply_edit(DocumentEdit::CarryRules { rules: rules.clone(), read });
        self.publish_record_rules(Some(&rules));
        if overridden {
            self.rules_override = self.rules_key();
        }
    }

    /// Tells the runtime what the foreground and the secondary engine should do now. Both hold
    /// the browsing position; the secondary engine analyses only in 双引擎模式 and only while the
    /// foreground engine may (the user's pause and a foreground limit stop it too, as Java
    /// mirrors the primary engine's commands), and stops alone at its own limit. While
    /// 综合设置 holds analysis, a 搜索线程数 restore runs, or 起始局面设置模式 is active,
    /// neither engine analyses, in every mode. A waiting analysis engine warm-up decides again on
    /// the changed state.
    pub(super) fn sync_engine(&mut self) {
        self.reconcile_reading();
        self.clear_stale_tsumego_reference();
        self.sync_engine_wishes();
        self.settle_new_game_rules();
        self.settle_awaited_engine_rules();
        self.human_sl_rules_wait_over(false);
    }

    fn sync_engine_wishes(&mut self) {
        self.warmup_review();
        self.flash_withdraw_unwritten();
        let hold = self.analysis_hold || self.search_threads_restoring();
        if self.fox_holds_engine() || self.fox_owns_board() {
            self.engines.want_secondary(None, false);
            self.engines.want(None, false);
            return;
        }
        if let Some(analyse) = self.human_sl_analyse() {
            self.engines.want_secondary(None, false);
            // The engine of a game about to begin on a new board is asked for the startup rules
            // first: it holds the open board for that, without analysing.
            let ahead = self.human_sl_rules_ahead().map(|ahead| self.rules_ahead_target(ahead));
            match ahead {
                Some(target) => self.engines.want(Some(target), false),
                None if analyse => self.engines.want(Some(self.analysis_target()), !hold),
                None => self.engines.want(None, false),
            }
            self.check_rules_prompt();
            return;
        }
        let here = (self.doc.id, self.cursor);
        // Java resumes after a limit stop once the position changes.
        if self.limit_stop.is_some_and(|l| l != here) {
            self.limit_stop = None;
        }
        if self.secondary_limit_stop.is_some_and(|l| l != here) {
            self.secondary_limit_stop = None;
        }
        if self.empty_board_resumed.is_some_and(|l| l != here) {
            self.empty_board_resumed = None;
        }
        if self.side_hold.is_some_and(|l| l != here) {
            self.side_hold = None;
        }
        // Setup and problem editing keep both engines idle, apart from an explicitly scoped
        // foreground reference of the unframed original.
        if self.setup_mode() || self.tsumego_editing() {
            self.sync_search(false);
            self.engines.want_secondary(None, false);
            let reference = self.scoped_reference_target().cloned();
            let analyse = reference.is_some()
                && self.limit_stop.is_none()
                && !hold
                && !self.benchmark_running()
                && !self.quick_holds_foreground()
                && self.reference_rules_confirmed();
            if reference.is_none() && self.tsumego_editing() {
                // AI 读棋 and 本机验证 need the engine on the record's rules, also one started here.
                self.engines.want_rules(self.analysis_target());
            } else {
                self.engines.want(reference, analyse);
            }
            return;
        }
        // 批量分析 analyses its own record with the foreground engine (the user's pause stops it,
        // as Java's ponder toggle does); the secondary engine stays idle meanwhile. The open
        // record's region and tracking are its own: they are interrupted, not sent with the
        // batch record's searches.
        if self.auto_analysis_holds_foreground() {
            let analyse = !hold && !self.paused && !self.benchmark_running() && !self.quick_holds_foreground();
            self.sync_search(false);
            self.engines.set_search(None, None);
            self.engines.want_secondary(None, false);
            self.engines.want(Some(self.foreground_target()), analyse);
            return;
        }
        if let Some(analyse) = self.match_analyse() {
            self.engines.want_secondary(None, false);
            if !self.match_foreground_current() {
                self.engines.want(None, false);
                return;
            }
            self.engines.want(Some(self.analysis_target()), analyse && !hold);
            return;
        }
        // A game decides whether its engine analyses; the secondary engine stays idle.
        if let Some(analyse) = self.play_analyse() {
            let analyse = analyse && !hold && !self.benchmark_running() && self.rules_permit_analysis();
            self.engines.want_secondary(None, false);
            self.engines.want(Some(self.analysis_target()), analyse);
            self.check_rules_prompt();
            return;
        }
        // A running quick analysis leaves the foreground engine idle until it ends; a ReadBoard
        // GMA hand keeps it following the position without analysing (its moves come from
        // `kata-genmove_analyze`), as does the engine's own pondering after a hand. Armed GMA
        // alone does not stop the analysis. An engine of another 引擎类别 than the record needs
        // (棋类不符) follows the position without analysing.
        let gma_holds = self.gma_holds_analysis();
        let free = !hold
            && !self.benchmark_running()
            && !self.quick_holds_foreground()
            && !self.flash_holds_foreground()
            && !self.whole_game_holds_foreground()
            && !self.batch_holds_foreground()
            && !gma_holds
            && !self.category_mismatch(self.engines.foreground());
        let reference = self.active_tsumego_reference();
        let reference_search = free && self.limit_stop.is_none() && reference.is_some() && self.reference_rules_confirmed();
        let foreground_only = reference.is_some_and(|reference| reference.foreground_only);
        let scoped = reference.and_then(|reference| reference.scoped_target.clone());
        let ordinary = free && self.side_hold.is_none() && self.rules_permit_analysis();
        let analyse = ordinary && !self.paused && self.limit_stop.is_none();
        // Turning Kata形势 on searches this position for its estimate even while the user's
        // pause or a limit stops the analysis; the search stops again once it has arrived.
        let fetch = self.estimate_fetch_here() && ordinary && !self.engines.raw_net_active();
        let target = self.analysis_target();
        self.sync_search(analyse || reference_search);
        if self.double_engine() {
            // The secondary engine of another 引擎类别 alone stops.
            let secondary = self.secondary_limit_stop.is_none() && !self.category_mismatch(self.engines.secondary());
            self.engines.want_secondary(Some(target.clone()), analyse && secondary && !foreground_only);
        } else {
            self.engines.want_secondary(None, false);
        }
        if let Some(scoped) = scoped {
            self.engines.want(Some(scoped), reference_search || fetch);
        } else {
            self.engines.want(Some(target), analyse || fetch || reference_search);
        }
        self.check_rules_prompt();
    }

    pub(super) fn bootstrap(&self, profile: &EngineProfile) -> Bootstrap {
        let s = &self.config.engine;
        let rules = KataRules::startup(s);
        let _ = profile;
        let p = &s.kata_params;
        Bootstrap {
            komi: self.komi,
            game_type: self.doc.record.game_type(),
            draw_bias: self.draw_bias,
            rules,
            pda: p.auto_load_pda_value.filter(|_| p.auto_load_pda),
            wrn: p.auto_load_wrn_value.filter(|_| p.auto_load_wrn),
            pda_side: Some(p.pda_side),
            leela_options: s.leela_options.auto_loaded(),
            custom_pda: s.custom_pda.clone(),
        }
    }

    /// Whether the open game is still a new empty game: no moves, no setup and not read from a
    /// record (`shouldApplyInitialEngineKomiToCurrentGame`, `boardEmpty`).
    fn game_is_empty(&self) -> bool {
        let rec = &self.doc.record;
        self.doc.format.is_none() && !rec.has_children_of_root() && rec.node(ROOT).setup.is_empty()
    }

    /// `Board.reopenOnlyBoard` / `clear`: a new empty game of `size` and of the open record's
    /// 棋类 and 五子棋规则 replaces the open one (see [`Self::reopen_empty_game`]).
    pub(super) fn reopen_empty_board(&mut self, size: BoardSize, engine_game: bool) {
        let (game_type, rule) = (self.doc.record.game_type(), self.doc.record.gomoku_rule());
        self.reopen_empty_game(game_type, rule, size, engine_game);
    }

    /// A new game on a new empty board of `size`, of the open record's 棋类 and 五子棋规则
    /// ([`Self::open_new_game`]).
    pub(super) fn open_new_board(&mut self, size: BoardSize) {
        let (game_type, rule) = (self.doc.record.game_type(), self.doc.record.gomoku_rule());
        self.open_new_game(game_type, rule, size);
    }

    /// A new game begins on a new empty record of `game_type` (with `rule`) and `size`, which
    /// replaces the open one ([`Self::reopen_empty_game`]), under a new game's rules
    /// ([`Self::begin_new_game_rules`]). An engine game's board and a board that only carries
    /// another game (人机续弈's replayed moves, 跑谱's games) are not new games in this sense.
    pub(super) fn open_new_game(&mut self, game_type: GameType, rule: GomokuRule, size: BoardSize) {
        self.reopen_empty_game(game_type, rule, size, false);
        self.begin_new_game_rules();
    }

    /// A new empty game of `game_type` (with `rule`) and `size` replaces the open one; a running
    /// game ends first. A clear that is not an engine game's own also ends a 在线同步 follow, its
    /// first game included (`clearBoardState(false)` → `urlSgfStopSyncAction`,
    /// Board.java:5493-5525).
    pub(super) fn reopen_empty_game(&mut self, game_type: GameType, rule: GomokuRule, size: BoardSize, engine_game: bool) {
        self.play_document_closing();
        if !engine_game {
            self.online_stop();
        }
        let id = self.next_doc;
        self.next_doc += 1;
        self.made = Some((self.doc.id, id));
        self.doc = super::Document {
            id,
            record: Arc::new(GameRecord::empty_game(game_type, rule, size, self.komi)),
            format: None,
            path: None,
            revision: 0,
            saved_revision: None,
            origin_name: None,
        };
        self.cursor = ROOT;
        self.sounds.clear();
        self.quick_cancel();
        self.flash_document_closing();
        self.auto_analysis_document_replaced();
        self.whole_game_document_closing();
        self.reset_analysis();
        self.reset_editing();
        self.publish_record_rules(None);
        self.readboard_history_overwritten();
    }

    // -------------------------------------------------------------------- engine operations

    /// Engine menu `[n] name`: the engine becomes the foreground engine; a running instance (kept
    /// or preloaded) is reused. The previous one keeps running with fast engine change. Starts of
    /// a chosen foreground engine go through [`switch_engine_inner`](Self::switch_engine_inner),
    /// so none starts during setup mode (`EngineManager.setupModeActive`).
    pub fn switch_engine(&mut self, index: u32) -> Result<bool, ApiError> {
        self.switch_engine_with(index, true)
    }

    /// The engine failure dialog's retry ([`Command::RetryEngine`](crate::api::Command)): engine
    /// `index` comes to the foreground seat as [`switch_engine`](Self::switch_engine) brings it,
    /// but as a retry of that entry, so its 切换到此引擎时显示Kata形势 does not apply.
    pub fn retry_engine(&mut self, index: u32) -> Result<bool, ApiError> {
        self.switch_engine_with(index, false)
    }

    /// [`switch_engine`](Self::switch_engine) that may apply the entry's 切换到此引擎时显示Kata形势
    /// (`estimate_on_switch`) or not: a restart or retry of an entry, or a game's engine, does not.
    pub(super) fn switch_engine_with(&mut self, index: u32, estimate_on_switch: bool) -> Result<bool, ApiError> {
        if self.fox_owns_board() || self.fox_holds_engine() { return Err(ApiError::new(ErrorKind::Unavailable, "Fox.conflict")); }
        if let Some(key) = self.foreground_lifecycle_held() { return Err(ApiError::new(ErrorKind::Unavailable, key)); }
        self.switch_engine_inner(index, true, estimate_on_switch)
    }

    /// What keeps the foreground engine from a switch, restart or restart of all engines, also one
    /// that does not come through `game_gate` (远程算力, resource setup, tuning, settings import):
    /// Java's switch first takes `reserveEngineLifecycle` (EngineManager.java:12232-12235,
    /// 14386-14426), which Web 试下 and a GMA hand or its restore refuse
    /// (Leelaz.java:15156-15160), as does a running contribution (EngineManager.java:11524-11527).
    /// Returns the refusal's message key.
    pub(super) fn foreground_lifecycle_held(&self) -> Option<&'static str> {
        if self.web_trial_active() {
            Some("AnalysisSettings.reuseStatus.application_exclusive_mode")
        } else if self.readboard.gma.reserved() {
            Some("AnalysisSettings.reuseStatus.existing_lease")
        } else if self.contribution_active() {
            Some(super::contribution::CONTRIBUTING)
        } else {
            None
        }
    }

    /// What keeps the secondary engine from being restarted or replaced, also when the request
    /// does not come through `game_gate` (tuning) or was admitted just before a 试下 began. Java
    /// takes a lifecycle reservation for each (`reStartEngine2`, EngineManager.java:4718-4752;
    /// `switchEngine(index, false)`, 11416-11474; a thread-policy reload, Leelaz.java:24215 and
    /// 2134-2137), which a Web 试下 refuses (Leelaz.java:15190-15198). Closing it takes none.
    /// Returns the refusal's message key.
    pub(super) fn secondary_lifecycle_held(&self) -> Option<&'static str> {
        self.web_trial_active().then_some(super::web_board::ENGINE_LEASED)
    }

    /// `estimate_on_switch`: the entry's 切换到此引擎时显示Kata形势 applies when another entry
    /// than the last foreground one comes to the seat.
    fn switch_engine_inner(&mut self, index: u32, remember_selection: bool, estimate_on_switch: bool) -> Result<bool, ApiError> {
        let Some(profile) = self.config.engine.engines.get(index as usize).cloned() else {
            return Err(ApiError::new(ErrorKind::InvalidArgument, format!("no engine {index}")));
        };
        if self.setup_mode() {
            // Changed: the notice is part of the next view.
            self.engine_notice = Some(EngineNotice::SetupModeActive);
            return Ok(true);
        }
        let current = self
            .engines
            .foreground()
            .and_then(|f| self.engines.profile_of(f))
            .map(|p| p.id.clone());
        if current.as_deref() == Some(profile.id.as_str()) {
            return Ok(false);
        }
        if self.double_engine() && self.secondary_profile().as_deref() == Some(profile.id.as_str()) {
            // `rejectSameEngineSelection`: the notice is part of the next view.
            self.engine_notice = Some(EngineNotice::SameEngine);
            return Ok(true);
        }
        // An engine's board size applies to a new empty game (`reopenOnlyBoard`). An entry known
        // to be of another 引擎类别 changes the empty game once its engine is ready, game and size
        // together ([`Self::follow_engine_ready`]).
        let size = BoardSize {
            width: profile.width,
            height: profile.height,
        };
        let other_game = profile.category.is_some_and(|c| c.category != EngineCategory::of_record(&self.doc.record));
        let resized = !self.tsumego_active() && self.game_is_empty() && size != self.doc.record.size && !other_game;
        if resized {
            self.reopen_empty_board(size, false);
        }
        let board = self.doc.id;
        // The engine's komi (`engine_komi`) becomes the game komi unless the user chose it
        // (`targetKomi`): for a running engine once any empty-board category follow settles, for a
        // new one when it is ready and the game is still an empty Go game. A Gomoku record has no
        // komi, so an engine's 新局贴目 never enters the Go session komi for it.
        let target_komi = if self.komi_changed { self.komi } else { self.engine_komi(&profile) };
        self.start_komi = None;
        self.auto_analysis_abandon();
        self.quick_engine_changed();
        let reused = self.engines.instance_of(&profile.id);
        let instance = match reused {
            Some(i) => i,
            None => match self.engines.start(&profile, self.bootstrap(&profile)) {
                Ok(i) => {
                    self.log(
                        false,
                        format!("engine start [{}] {}", profile.name, sanitize(&profile.command)),
                    );
                    if !self.tsumego_active() {
                        self.start_komi = Some((i, target_komi));
                    }
                    i
                }
                Err(f) => {
                    self.engines.foreground_launch_failed(&profile, &f);
                    self.engine_failed(*f);
                    return Ok(true);
                }
            },
        };
        let keep = self.config.engine.analysis.fast_engine_change;
        self.limit_stop = None;
        self.limit_tip_shown = false;
        self.empty_board_resumed = None;
        // A process kept running (fast engine change, preload) may hold an older 激进度 side.
        self.engines.sync_pda_side(instance, self.config.engine.kata_params.pda_side);
        let arrived = self.engines.last_foreground_profile() != Some(profile.id.as_str());
        self.engines.set_foreground(Some(instance), keep);
        // An empty record follows the engine's 引擎类别 once it is ready, at once when it is
        // (never mutating a 死活分析 session's board size, game type or komi).
        if !self.tsumego_active() {
            self.follow_engine = Some((instance, self.doc.id, true));
            if self.engines.phase(instance) == Some(Phase::Ready) {
                self.follow_engine_ready(instance);
            }
            if reused.is_some()
                && self.doc.record.game_type() == GameType::Go
                && profile.category.is_none_or(|c| c.category.is_go())
            {
                self.apply_komi(target_komi);
            }
        }
        // The board made for this engine is a new game under its rules, now that it is in front:
        // a running engine's as for any new game, a starting engine's once it is ready.
        if resized && self.doc.id == board {
            if self.engines.phase(instance) == Some(Phase::Ready) {
                self.begin_new_game_rules();
            } else {
                self.awaits_engine_rules = Some(board);
            }
        }
        self.estimate.auto_open =
            (estimate_on_switch && arrived && profile.kata_estimate_on_switch).then_some(instance);
        self.estimate_auto_open();
        if remember_selection && self.config.engine.startup == EngineStartup::Last {
            let id = profile.id.clone();
            let _ = self.commit_config(|c| c.engine.last_engine = Some(id));
        }
        self.sync_engine();
        self.drain_engine_events();
        Ok(true)
    }

    /// "重启当前引擎". An engine that ended and was not started again is still the current engine
    /// (Java keeps `Lizzie.leelaz` and restarts `currentEngineNo`).
    pub fn restart_engine(&mut self) -> Result<bool, ApiError> {
        if self.fox_owns_board() || self.fox_holds_engine() { return Err(ApiError::new(ErrorKind::Unavailable, "Fox.conflict")); }
        if let Some(key) = self.foreground_lifecycle_held() { return Err(ApiError::new(ErrorKind::Unavailable, key)); }
        if self.setup_mode() {
            self.engine_notice = Some(EngineNotice::SetupModeActive);
            return Ok(true);
        }
        let fg = self.engines.foreground();
        let id = match fg {
            Some(fg) => self.engines.profile_of(fg).map(|p| p.id.clone()),
            None => self.engines.foreground_failure().map(|p| p.id.clone()),
        };
        let Some(id) = id else {
            return Ok(false);
        };
        self.quick_engine_changed();
        self.auto_analysis_abandon();
        if let Some(fg) = fg {
            self.engines.retire(fg);
        }
        let Some(index) = self.config.engine.index_of(&id) else {
            return Ok(true);
        };
        self.switch_engine_with(index as u32, false)
    }

    /// "关闭当前引擎" / "关闭当前以外引擎" / "关闭所有引擎".
    pub fn shutdown_engines(&mut self, scope: EngineScope) -> bool {
        if self.fox_owns_board() || self.fox_holds_engine() { return false; }
        let fg = self.engines.foreground();
        let targets: Vec<InstanceId> = self
            .engines
            .running()
            .into_iter()
            .map(|(id, _, _)| id)
            .filter(|&id| match scope {
                EngineScope::Current => Some(id) == fg,
                EngineScope::Others => Some(id) != fg,
                EngineScope::All => true,
            })
            .collect();
        if fg.is_some_and(|f| targets.contains(&f)) {
            self.auto_analysis_abandon();
            self.quick_engine_changed();
        }
        for id in &targets {
            self.engines.retire(*id);
        }
        self.drain_engine_events();
        !targets.is_empty()
    }

    /// The profile id of the secondary engine.
    fn secondary_profile(&self) -> Option<String> {
        self.engines
            .secondary()
            .and_then(|s| self.engines.profile_of(s))
            .map(|p| p.id.clone())
    }


    /// Secondary engine menu `[n] name` (`switchEngine(index, false)`): only in 双引擎模式, never
    /// the foreground engine (`rejectSameEngineSelection`). A running instance (kept or
    /// preloaded) is reused; a new one starts with the game komi (`targetKomi = frame.komi`).
    /// The previous secondary engine keeps running with fast engine change, and is chosen again
    /// if the new one fails while starting (`rollbackSecondaryEngineSelection`).
    pub fn switch_secondary_engine(&mut self, index: u32) -> Result<bool, ApiError> {
        let Some(profile) = self.config.engine.engines.get(index as usize) else {
            return Err(ApiError::new(ErrorKind::InvalidArgument, format!("no engine {index}")));
        };
        if !self.double_engine() || self.secondary_profile().as_deref() == Some(profile.id.as_str()) {
            return Ok(false);
        }
        // `submitEngineSwitchIfAvailable` refuses every engine switch during setup mode, the
        // secondary one included (a restart of the chosen one is not refused).
        if self.setup_mode() {
            self.engine_notice = Some(EngineNotice::SetupModeActive);
            return Ok(true);
        }
        let foreground = self
            .engines
            .foreground()
            .and_then(|f| self.engines.profile_of(f))
            .map(|p| p.id.clone());
        if foreground.as_deref() == Some(profile.id.as_str()) {
            self.engine_notice = Some(EngineNotice::SameEngine);
            return Ok(true);
        }
        if let Some(key) = self.secondary_lifecycle_held() { return Err(ApiError::new(ErrorKind::Unavailable, key)); }
        self.seat_secondary(index);
        self.sync_engine();
        Ok(true)
    }

    /// Makes engine `index` (a listed engine other than the foreground one) the secondary
    /// engine: a running instance is reused, a new one started; a failed start leaves the seat
    /// as it was.
    fn seat_secondary(&mut self, index: u32) {
        let profile = self.config.engine.engines[index as usize].clone();
        let instance = match self.engines.instance_of(&profile.id) {
            Some(i) => i,
            None => match self.engines.start(&profile, self.bootstrap(&profile)) {
                Ok(i) => {
                    self.log(
                        false,
                        format!(
                            "secondary engine start [{}] {}",
                            profile.name,
                            sanitize(&profile.command)
                        ),
                    );
                    i
                }
                Err(mut f) => {
                    f.secondary = true;
                    self.engine_failed(*f);
                    return;
                }
            },
        };
        let keep = self.config.engine.analysis.fast_engine_change;
        self.secondary_fallback = match self.engines.secondary() {
            Some(p) if keep && self.engines.phase(instance) != Some(Phase::Ready) => Some((instance, p)),
            _ => None,
        };
        self.secondary_limit_stop = None;
        self.secondary_limit_tip_shown = false;
        self.engines.set_secondary(Some(instance), keep);
    }

    /// Secondary engine menu > "重启当前引擎" (`reStartEngine2`): a new process of the same
    /// engine, synced to the current position.
    pub fn restart_secondary_engine(&mut self) -> Result<bool, ApiError> {
        let Some(secondary) = self.engines.secondary() else {
            return Ok(false);
        };
        let Some(id) = self.secondary_profile() else {
            return Ok(false);
        };
        if let Some(key) = self.secondary_lifecycle_held() { return Err(ApiError::new(ErrorKind::Unavailable, key)); }
        self.engines.terminate(secondary);
        self.secondary_fallback = None;
        if let Some(index) = self.config.engine.index_of(&id) {
            self.seat_secondary(index as u32);
        }
        self.sync_engine();
        Ok(true)
    }

    /// Secondary engine menu > "关闭当前引擎" (`killThisEngines2`): the process ends and no
    /// secondary engine is chosen; its stored results stay.
    pub fn shutdown_secondary_engine(&mut self) -> bool {
        let Some(secondary) = self.engines.secondary() else {
            return false;
        };
        self.engines.terminate(secondary);
        self.secondary_fallback = None;
        self.sync_engine();
        true
    }

    /// User pause / resume (`togglePonderMannul`). Resuming also restarts an analysis a limit
    /// stopped. Never written to disk. A pause stops a waiting analysis engine warm-up
    /// (`cancelLoadedGameQuickAnalysisForUserPause`).
    pub fn toggle_analysis(&mut self) -> Result<bool, ApiError> {
        if self.fox_owns_board() || self.fox_holds_engine() { return Err(ApiError::new(ErrorKind::Unavailable, "Fox.conflict")); }
        self.readboard_user_toggled_analysis();
        let toggled = self.toggle_pause_state();
        if self.paused {
            self.warmup_stop();
        }
        toggled
    }

    /// 综合设置 opened (`held`) or closed: Java's `togglePonder` around the modal dialog. No
    /// engine analyses while held; nothing else changes, so a game, an engine match, 自动分析 and
    /// the user's own pause are as they were once released. Returns whether it changed.
    pub fn hold_analysis(&mut self, held: bool) -> bool {
        if self.analysis_hold == held {
            return false;
        }
        self.analysis_hold = held;
        self.sync_engine();
        true
    }

    fn toggle_pause_state(&mut self) -> Result<bool, ApiError> {
        // Space during a game ends it (`togglePonderMannul` → `stopAiPlayingAndPolicy`).
        if self.game_active() {
            return Ok(self.game(crate::api::GameCommand::End)? == crate::api::CommandResult::Done);
        }
        if self.auto_analysis_toggle_pause() { return Ok(true); }
        if self.quick_toggle_pause() || self.flash_toggle_pause() || self.whole_game_toggle_pause() || self.batch_toggle_pause() {
            self.limit_stop = None;
            self.secondary_limit_stop = None;
            self.side_hold = None;
            self.sync_engine();
            return Ok(true);
        }
        if self.engines.foreground().is_none() {
            // Java retries the unavailable primary engine; when that is the entry that failed,
            // it is a retry, not a switch. With 默认引擎 at start-up that is the open record's
            // category's default engine.
            let startup = match self.config.engine.startup {
                EngineStartup::Default => self.record_default_index(),
                _ => self.config.engine.startup_index(),
            };
            if let Some(i) = startup.or_else(|| self.record_default_index()) {
                let failed = self.engines.foreground_failure().map(|p| p.id.as_str());
                let retry = failed.is_some() && failed == self.config.engine.engines.get(i).map(|p| p.id.as_str());
                return self.switch_engine_with(i as u32, !retry);
            }
            return Ok(false);
        }
        if self.active_tsumego_reference().is_some() && (self.tsumego_editing() || self.paused) {
            self.clear_tsumego_reference();
            self.sync_engine();
            return Ok(true);
        }
        if self.setup_mode() || self.tsumego_editing() {
            return Ok(false);
        }
        // A position 分析 黑 / 白 holds resumes like a limit stop (`togglePonder` with
        // `underPonder` ponders).
        let running = !self.paused && self.limit_stop.is_none() && self.side_hold.is_none();
        // 棋类不符 holds the analysis until the engine and the record match.
        if let Some(key) = self.mismatch_key(self.engines.foreground()) {
            return Err(ApiError::new(ErrorKind::Unavailable, key));
        }
        self.clear_tsumego_reference();
        self.paused = running;
        if !running && self.benchmark_running() {
            self.stop_benchmark();
        }
        // Resuming after a stop on the empty board searches on (`ponder` sets
        // `outOfPlayoutsLimit` after `stopByPlayouts`).
        if !self.paused && (self.limit_stop.is_some() || self.secondary_limit_stop.is_some()) && self.at_empty_board() {
            self.empty_board_resumed = Some((self.doc.id, self.cursor));
        }
        self.limit_stop = None;
        self.secondary_limit_stop = None;
        self.side_hold = None;
        self.sync_engine();
        Ok(true)
    }

    /// GLOSSARY 默认引擎 while no engine runs: the default engine of the 引擎类别 the open record
    /// needs (the Go category's when that one has no entry).
    pub(super) fn record_default_index(&self) -> Option<usize> {
        self.config.engine.default_index_for(EngineCategory::of_record(&self.doc.record))
    }

    /// Java enables pondering when H is turned on; switching H off resumes the same analysis
    /// path as an ordinary resume, including limits and session-rules handling.
    pub fn toggle_raw_net(&mut self) -> bool {
        if self.setup_mode() || self.tsumego_editing() {
            return false;
        }
        if !self.engines.toggle_raw_net(self.double_engine()) {
            return false;
        }
        self.paused = false;
        self.limit_stop = None;
        self.secondary_limit_stop = None;
        self.side_hold = None;
        self.sync_engine();
        true
    }

    pub fn stop_raw_net(&mut self) -> bool {
        if self.setup_mode() || self.tsumego_editing() {
            return false;
        }
        if !self.engines.stop_raw_net() { return false; }
        self.paused = false;
        self.limit_stop = None;
        self.secondary_limit_stop = None;
        self.side_hold = None;
        self.sync_engine();
        true
    }

    /// 分析 黑 / 白 (`chkAnalyzeBlack` / `chkAnalyzeWhite`, Menu.java:9754-9793): session only.
    /// When the changed side is to move now and ordinary analysis runs or waits for it, analysis
    /// starts or stops here at once (`ponder` / `nameCmdfornoponder`); otherwise the choice
    /// counts from the user's next move or browsing step.
    pub fn set_analyze_sides(&mut self, black: bool, white: bool) -> bool {
        if (black, white) == (self.analyze_black, self.analyze_white) {
            return false;
        }
        let changed = match self.doc.record.node(self.cursor).to_play {
            Stone::Black => black != self.analyze_black,
            Stone::White => white != self.analyze_white,
        };
        self.analyze_black = black;
        self.analyze_white = white;
        if changed && !self.paused && self.limit_stop.is_none() && self.side_choice_applies() {
            self.hold_for_side(self.cursor);
            self.sync_engine();
        }
        true
    }

    /// Ordinary analysis, the one 分析 黑 / 白 decides about: not a game, an engine match, AI
    /// 陪练 or any 自动分析 run (`isPlayingAgainstLeelaz`, `isAutoAna`).
    fn side_choice_applies(&self) -> bool {
        self.play_analyse().is_none()
            && self.match_analyse().is_none()
            && self.human_sl_analyse().is_none()
            && !self.auto_analysis_running()
    }

    /// Before the user's move or browsing step lands on `node`: running ordinary analysis waits
    /// there when the side to move at `node` is not analysed; a paused one stays paused.
    pub(super) fn hold_for_side(&mut self, node: NodeId) {
        let analysed = match self.doc.record.node(node).to_play {
            Stone::Black => self.analyze_black,
            Stone::White => self.analyze_white,
        };
        self.side_hold = (!analysed && !self.paused && self.side_choice_applies()).then_some((self.doc.id, node));
    }

    pub(super) fn raw_net_view(&self) -> Option<crate::engine::raw_net::RawNetView> {
        self.engines.raw_net_view(&self.analysis_target())
    }

    /// Drops every stored result of both engines for a new document or analysis context.
    pub(super) fn reset_analysis(&mut self) {
        self.store.reset(self.doc.id);
        self.secondary_store.reset(self.doc.id);
    }

    /// Java's `clearBestMovesAfter(start)` for a changed analysis context (komi, manual rules):
    /// the secondary engine's results only go in 双引擎模式; otherwise they are kept and saved.
    pub(super) fn clear_best_moves(&mut self) {
        self.store.reset(self.doc.id);
        if self.double_engine() {
            self.secondary_store.reset(self.doc.id);
        }
    }

    /// The open record's 棋类 or 五子棋规则 changed (`SetGameType`, `ApplyGomokuRules`, or an undo or
    /// redo that brings back a record of another one), or an undo or redo brought back a record
    /// with other 棋谱规则: every stored result was made under the other game or rules, so both
    /// stores drop theirs whatever the layout (the secondary store is saved and shown in any
    /// layout); a search still under way under it no longer counts; and the session rules are the
    /// record's own again, as when it was opened.
    pub(super) fn game_rules_changed(&mut self) {
        self.store.reset(self.doc.id);
        self.secondary_store.reset(self.doc.id);
        let declared = self.doc.record.info.rules.clone();
        self.publish_record_rules(declared.as_deref());
    }

    /// The stores a 清除 menu item applies to: the secondary engine's only in 双引擎模式
    /// (`isDoubleEngineMode`), as for `clearBestMovesAfter`.
    fn cleared_stores(&mut self) -> impl Iterator<Item = &mut AnalysisStore> + '_ {
        let secondary = self.double_engine().then_some(&mut self.secondary_store);
        std::iter::once(&mut self.store).chain(secondary)
    }

    /// 清除Lizzie缓存 (全局 `clearBoardStat`, Shift+A; 此手 `clearbestmoves`): the stored
    /// results in `scope` stay shown and saved, and the next live result replaces them even
    /// when it is weaker. Nothing is sent to an engine and nothing is analysed again. The global
    /// one also ends the document's engine-game and KataGo marks (Board.java:5410-5416,
    /// Menu.java:3540, Input.java:734).
    pub fn clear_analysis_cache(&mut self, scope: AnalysisScope) {
        self.invalidate_analysis(scope);
        if scope == AnalysisScope::All {
            self.pk_board = None;
            self.kata_board = None;
        }
    }

    /// The stored results in `scope` give way to the next live result, even a weaker one.
    pub(super) fn invalidate_analysis(&mut self, scope: AnalysisScope) {
        let cursor = self.cursor;
        for store in self.cleared_stores() {
            match scope {
                AnalysisScope::All => store.invalidate_all(),
                AnalysisScope::Current => store.invalidate(cursor),
            }
        }
    }

    /// 清除分析信息 (全局 `clearBestMovesInfomationAfter(start)`, 此手
    /// `clearBestMovesInfomation`): the analysis in `scope` is gone from the board, the tables
    /// and the saved record, then the current move is refreshed ([`Self::refresh_current_move`]).
    pub fn clear_analysis_info(&mut self, scope: AnalysisScope) {
        let cursor = self.cursor;
        self.set_scoped_reference_result(None, None);
        for store in self.cleared_stores() {
            match scope {
                AnalysisScope::All => store.erase_all(),
                AnalysisScope::Current => store.erase(cursor),
            }
        }
        self.refresh_current_move();
    }

    /// `refreshCurrentMove` (重算当前局面): the current move's stored result gives way to the
    /// next live one, and the foreground engine, with the secondary one in 双引擎模式 (Java
    /// mirrors the commands to it), drops its search cache (`clear_cache`, only when it lists
    /// the command) and, if it is analysing, searches this move again.
    pub fn refresh_current_move(&mut self) {
        self.invalidate_analysis(AnalysisScope::Current);
        let secondary = self.double_engine().then(|| self.engines.secondary()).flatten();
        for id in self.engines.foreground().into_iter().chain(secondary) {
            self.engines.refresh_analysis(id);
        }
    }

    /// Drops both engines' results whose node was removed or edited.
    pub(super) fn retain_valid_analysis(&mut self) {
        self.store.retain_valid(&self.doc.record);
        self.secondary_store.retain_valid(&self.doc.record);
    }

    /// The game komi chosen by the user (toolbar field, console `komi`): recorded in the game,
    /// sent to the engine, and engine profiles no longer change it (`GameInfo.changeKomi`) — not
    /// even a starting engine's, which Java would still apply once it is ready.
    pub fn set_komi(&mut self, komi: f64) -> Result<bool, ApiError> {
        if self.fox_owns_board() || self.fox_holds_engine() { return Err(ApiError::new(ErrorKind::Unavailable, "Fox.conflict")); }
        if self.whole_game_active() {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "WholeGameAnalysis.conflict.analysis"));
        }
        if !komi.is_finite() {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "komi"));
        }
        if self.match_active() { return Ok(self.match_revise_komi(komi)); }
        self.komi_changed = true;
        self.start_komi = None;
        if !self.apply_komi(komi) {
            return Ok(false);
        }
        self.sync_engine();
        Ok(true)
    }

    /// 和棋归属: the session's draw bias, held to −10…+10. It stays with the session (no record
    /// carries it and nothing saves it), so a restart starts again at 0. A changed value goes to
    /// the engines at once. Whether it changed.
    pub fn set_draw_bias(&mut self, value: i32) -> bool {
        let value = value.clamp(-10, 10) as i8;
        let changed = value != self.draw_bias;
        self.draw_bias = value;
        if changed {
            self.sync_engine();
        }
        changed
    }

    /// The engine of entry `profile` reported its 引擎类别 on its first start: the entry keeps it
    /// unless it has one already (the user's choice is never replaced), and a Gomoku or Caro entry
    /// still at the default 19×19 becomes 15×15. The entry moves to its category's group.
    ///
    /// The settings file is written once the engine is ready (or failed, or the application
    /// exits), not here: the report arrives while the engine is still starting, and a write here
    /// (which waits for the disk) would hold back the engine's start-up sync behind it.
    fn engine_category_reported(&mut self, profile: &str, choice: CategoryChoice) {
        let Some(i) = self.config.engine.engines.iter().position(|p| p.id == profile && p.category.is_none()) else {
            return;
        };
        let entry = &mut self.config.engine.engines[i];
        entry.category = Some(choice);
        if !choice.category.is_go() && (entry.width, entry.height) == (19, 19) {
            (entry.width, entry.height) = (15, 15);
        }
        EngineSettings::group(&mut self.config.engine.engines);
        self.config_unsaved.set(true);
        // Its engine is spoken to in its category from now on: whether it may analyse the open
        // record is decided before it is ready to.
        self.sync_engine();
    }

    /// Writes the settings when they hold a change not written yet (an engine's reported
    /// category, [`Self::engine_category_reported`]).
    fn save_unsaved_config(&mut self) {
        if self.config_unsaved.replace(false) {
            if let Err(e) = self.save_config() {
                self.log(true, format!("engine category not saved: {}", e.message));
            }
        }
    }

    /// The 引擎类别 engine `id` is known to have: its entry's, or Go once it is ready without one
    /// (an engine that reports no rules is a Go engine); `None` while it may still report one.
    pub(super) fn known_category(&self, id: InstanceId) -> Option<EngineCategory> {
        let profile = self.engines.profile_of(id)?;
        profile
            .category
            .map(|c| c.category)
            .or_else(|| (self.engines.phase(id) == Some(Phase::Ready)).then_some(EngineCategory::Go))
    }

    /// 棋类不符: engine `id` is known to be of another 引擎类别 than the open record needs, or it is
    /// a 智子 engine whose weight is known not to be for the record ([`Self::weight_mismatch`]).
    /// It does not analyse the record until they match; the record stays as it is.
    pub(super) fn category_mismatch(&self, id: Option<InstanceId>) -> bool {
        id.is_some_and(|id| {
            self.known_category(id).is_some_and(|category| category != EngineCategory::of_record(&self.doc.record))
                || self.weight_mismatch(id).is_some()
        })
    }

    /// Why engine `id` holds its analysis ([`Self::category_mismatch`]): another 引擎类别, else a
    /// 智子 weight not for the record.
    pub(super) fn mismatch_reason(&self, id: Option<InstanceId>) -> Option<MismatchReason> {
        let id = id.filter(|&id| self.category_mismatch(Some(id)))?;
        let record = EngineCategory::of_record(&self.doc.record);
        Some(match self.known_category(id) {
            Some(category) if category != record => MismatchReason::Category,
            _ => MismatchReason::Weight,
        })
    }

    /// The message key of [`Self::mismatch_reason`].
    pub(super) fn mismatch_key(&self, id: Option<InstanceId>) -> Option<&'static str> {
        self.mismatch_reason(id).map(|reason| match reason {
            MismatchReason::Category => CATEGORY_MISMATCH,
            MismatchReason::Weight => WEIGHT_MISMATCH,
        })
    }

    /// Whether the foreground engine is lent to search the open record for automatic quick
    /// analysis, 闪电分析 and 整盘精析: the runtime lends it, and it is not held for 棋类不符
    /// ([`Self::borrow_mismatch`]). Batch analysis borrows for records of their own 棋类 and asks
    /// the runtime alone.
    pub(super) fn borrow_availability(&self) -> Result<(), BorrowRefusal> {
        match self.engines.lease_availability() {
            LeaseAvailability::Available => self.borrow_mismatch().map_err(BorrowRefusal::Mismatch),
            other => Err(BorrowRefusal::Lease(other)),
        }
    }

    /// The foreground engine is held for 棋类不符, so a search of it would be of another game:
    /// checked before it is borrowed and again before each search while it is (a rule changed
    /// meanwhile). `Err` holds the reason's key.
    pub(super) fn borrow_mismatch(&self) -> Result<(), &'static str> {
        match self.mismatch_key(self.engines.foreground()) {
            Some(key) => Err(key),
            None => Ok(()),
        }
    }

    /// Borrows the foreground engine for the open record ([`Self::borrow_availability`]).
    pub(super) fn begin_borrow(&mut self) -> Result<u64, BorrowRefusal> {
        self.borrow_availability()?;
        self.engines.begin_lease().map_err(BorrowRefusal::Lease)
    }

    /// Starts a search of the borrowed foreground engine for the open record (整盘速览's own
    /// protocol when `overview`): every borrowed search of automatic quick analysis, 闪电分析 and
    /// 整盘精析 goes through here. `Err`: held for 棋类不符 ([`Self::borrow_mismatch`]), nothing
    /// searched; `Ok(false)`: the runtime did not start it.
    pub(super) fn borrowed_search(
        &mut self,
        lease: u64,
        target: &Target,
        visits: u64,
        rules: Option<&str>,
        overview: bool,
    ) -> Result<bool, &'static str> {
        self.borrow_mismatch()?;
        Ok(if overview {
            self.engines.lease_overview_search(lease, target, visits, rules)
        } else {
            self.engines.lease_search(lease, target, visits, rules)
        })
    }

    /// The weight of 智子 engine `id` and its scope, when this program knows the weight.
    fn zhizi_weight(&self, id: InstanceId) -> Option<(&str, WeightScope)> {
        let launch = self.engines.profile_of(id)?.cloud.as_ref().filter(|c| c.provider == CloudProvider::Zhizi)?;
        let weight = crate::cloud::kata_weight(&launch.args);
        Some((weight, crate::cloud::weight_scope(weight)?))
    }

    /// The weight of 智子 engine `id` when it is known not to be for the open record (another
    /// game, rule or board size). A weight this program does not know is never in the way.
    pub(super) fn weight_mismatch(&self, id: InstanceId) -> Option<&str> {
        self.zhizi_weight(id).filter(|(_, scope)| !scope.fits(&self.doc.record)).map(|(weight, _)| weight)
    }

    /// An empty record follows engine `instance` (chosen as the foreground engine while that
    /// record was open) now that it is ready and still the foreground engine: another 引擎类别 makes
    /// it that category's game (a Gomoku engine's current rule, Caro for a Caro engine, a Go
    /// record for a Go engine), and it takes the entry's board size as it is now (an entry first
    /// identified as Gomoku has just become 15×15). A record changed meanwhile (a move, another
    /// record) stays. Returns whether the record changed.
    fn follow_engine_ready(&mut self, instance: InstanceId) -> bool {
        let Some((_, doc, told)) = self.follow_engine.take_if(|(i, _, _)| *i == instance) else {
            return false;
        };
        if doc != self.doc.id || !self.game_is_empty() || self.engines.foreground() != Some(instance) {
            return false;
        }
        let (Some(category), Some(profile)) = (self.known_category(instance), self.engines.profile_of(instance)) else {
            return false;
        };
        let Some(entry) = self.config.engine.index_of(&profile.id).map(|i| &self.config.engine.engines[i]) else {
            return false;
        };
        let size = BoardSize { width: entry.width, height: entry.height };
        let record = &self.doc.record;
        let (game_type, rule) = if category == EngineCategory::of_record(record) {
            (record.game_type(), record.gomoku_rule())
        } else {
            match category {
                EngineCategory::Go => (GameType::Go, record.gomoku_rule()),
                EngineCategory::Caro => (GameType::Gomoku, GomokuRule::Caro),
                EngineCategory::Gomoku => {
                    let rule = self.engines.gomoku_rule(instance).or_else(|| self.zhizi_weight(instance)?.1.rule);
                    (GameType::Gomoku, rule.unwrap_or(GomokuRule::Freestyle))
                }
            }
        };
        let followed = game_type != record.game_type() || (game_type == GameType::Gomoku && rule != record.gomoku_rule());
        if !followed && size == record.size {
            return false;
        }
        let engine = self.engines.display_name(instance).unwrap_or_default();
        self.open_new_game(game_type, rule, size);
        if followed && told {
            self.record_followed = Some(RecordFollowedView {
                game_type,
                gomoku_rule: (game_type == GameType::Gomoku).then_some(rule),
                width: size.width,
                height: size.height,
                engine,
            });
        }
        true
    }

    /// Flush pending engine discoveries before shutdown.
    pub fn flush_engine_settings(&mut self) {
        self.save_unsaved_config();
    }

    /// Every komi change of the game: the document records it and the stored analysis of the
    /// game is discarded (`clearBestMovesAfter(start)`).
    pub(super) fn apply_komi(&mut self, komi: f64) -> bool {
        // 局部研究 analyses with a komi of its own and the record keeps the game komi, whichever
        // entry sets it.
        if self.tsumego_studying() {
            return self.tsumego_take_study_komi(komi);
        }
        let recorded = matches!(self.edit_document(DocumentEdit::SetKomi { komi }), Ok(true));
        if !recorded && komi == self.komi {
            return false;
        }
        self.komi = komi;
        self.clear_best_moves();
        self.limit_stop = None;
        true
    }

    /// 规则面板 确定 (`SetKataRules.applySelectedRules`, `RulesQuickSwitch.apply`): KataGo takes
    /// `rules`, and the game `komi` unless it is a handicap game. `rule_set` is the rule set the
    /// panel shows as chosen (these rules and komi). In this order:
    /// 1. The settings are saved: `auto_load` (启动时自动应用), and when it is on the rules as KataGo's
    ///    startup rules and a `rule_set` as the one chosen, its komi as the 新局贴目 of engines that
    ///    follow the rules and the komi of engine games. A failed save changes nothing and reaches
    ///    no engine.
    /// 2. A different komi goes to the game and the engine, before the rules
    ///    (`Runtime::request_rules`).
    /// 3. The rules become the session rules (`publishManualRules`) and go to the engines; the
    ///    views after the answer, [`CommandResult::RulesApplied`], say through `session_rules` how
    ///    the foreground KataGo it names took them, while it is still the foreground engine.
    ///
    /// Refused, as a message key, without a ready KataGo in the foreground, during whole-game
    /// analysis and while the engine is lent to another task; an engine game refuses it first
    /// (`match_gate`).
    pub fn set_kata_rules(
        &mut self,
        rules: &str,
        komi: f64,
        rule_set: Option<&str>,
        auto_load: bool,
    ) -> Result<CommandResult, ApiError> {
        let refused = |key: &str| Ok(CommandResult::Refused { message_key: key.to_string() });
        if self.fox_owns_board() || self.fox_holds_engine() { return refused("Fox.conflict"); }
        let Some(fg) = self
            .engines
            .foreground()
            .filter(|&f| self.engines.phase(f) == Some(Phase::Ready))
        else {
            return refused("LizzieFrame.setParamNoEngineHint");
        };
        if !self.engines.is_katago(fg) {
            return refused("SetKataRules.notKataGoHint");
        }
        if self.whole_game_active() {
            return refused("WholeGameAnalysis.conflict.analysis");
        }
        if self.engines.exclusive_gtp_availability() == LeaseAvailability::ExistingLease {
            return refused("AnalysisSettings.reuseStatus.existing_lease");
        }
        let parsed = KataRules::parse(rules)
            .filter(KataRules::has_required_fields)
            .ok_or_else(|| ApiError::new(ErrorKind::InvalidArgument, format!("not KataGo rules: {rules}")))?;
        if !komi.is_finite() {
            return Err(ApiError::new(ErrorKind::InvalidArgument, "komi"));
        }
        let rule_set = match rule_set {
            None => None,
            Some(id) => Some(
                RuleSet::by_id(id)
                    .filter(|&set| RuleSet::of(&parsed, komi).is_some_and(|s| s.id == set.id))
                    .ok_or_else(|| ApiError::new(ErrorKind::InvalidArgument, format!("not the rule set {id}")))?,
            ),
        };
        self.commit_startup_rules(rules.trim(), rule_set, auto_load)?;
        if self.doc.record.info.handicap == 0 && komi != self.komi {
            self.komi_changed = true;
            self.start_komi = None;
            self.apply_komi(komi);
        }
        // A manual rules choice discards every stored analysis (`clearBestMovesAfter(start)`).
        self.clear_best_moves();
        // They are the record's 棋谱规则 from now on, saved as its `RU`.
        self.declare_rules(parsed.clone());
        self.session_rules = SessionRules::Valid {
            raw: None,
            json: parsed.to_gtp_argument(),
            rules: parsed,
        };
        self.rules_revision = self.issue_rules_revision();
        self.pending_prompt = None;
        self.sync_engine();
        Ok(CommandResult::RulesApplied { after: self.view_seq(), instance: fg })
    }

    /// 初始化设置's 规则 ([`Command::SaveStartupRules`]): the settings part of [`Self::set_kata_rules`]
    /// for a rule set with 启动时自动应用 on, or 启动时自动应用 off for none, with no engine. The
    /// next engine start applies them. Refused like the 规则面板 while 野狐 holds the board.
    pub fn save_startup_rules(&mut self, rule_set: Option<&str>) -> Result<CommandResult, ApiError> {
        if self.fox_owns_board() || self.fox_holds_engine() {
            return Ok(CommandResult::Refused { message_key: "Fox.conflict".into() });
        }
        let before = (self.config.engine.clone(), self.config.matches.komi);
        match rule_set {
            Some(id) => {
                let set = RuleSet::by_id(id).ok_or_else(|| ApiError::new(ErrorKind::InvalidArgument, format!("not a rule set: {id}")))?;
                self.commit_startup_rules(&set.rules().to_gtp_argument(), Some(set), true)?;
            }
            None => self.commit_startup_rules("", None, false)?,
        }
        let changed = before != (self.config.engine.clone(), self.config.matches.komi);
        Ok(if changed { CommandResult::Done } else { CommandResult::Unchanged })
    }

    /// Saves KataGo's startup rules as the 规则面板 does: `auto_load` (启动时自动应用), and when it is
    /// on `rules` as the startup rules and a `rule_set` as the one chosen, its komi as the komi of
    /// engine games. Engines that follow the rules take its komi from the chosen rule set
    /// ([`Self::engine_komi`]). A failed save changes nothing.
    fn commit_startup_rules(&mut self, rules: &str, rule_set: Option<&'static RuleSet>, auto_load: bool) -> Result<(), ApiError> {
        let startup = rules.to_string();
        self.commit_config(|c| {
            c.engine.auto_load_kata_rules = auto_load;
            if !auto_load {
                return;
            }
            c.engine.kata_rules = startup;
            if let Some(set) = rule_set {
                c.engine.rule_set = Some(set.id.to_string());
                c.matches.komi = set.komi;
            }
        })
    }

    /// The rule set `rules` (KataGo rules JSON or a preset name) and `komi` are, by its id, as the
    /// 规则面板 shows it: rule sets with the same rules are told apart by komi. `None` for rules
    /// that are no rule set (自定义).
    pub fn rule_set_of(&self, rules: &str, komi: f64) -> Option<&'static str> {
        RuleSet::of(&KataRules::parse(rules)?, komi).map(|s| s.id)
    }

    /// The 新局贴目 of the engine `profile`: its fixed komi, else the chosen rule set's
    /// (`RulePreset.newGameKomi`) or 7.5.
    pub(super) fn engine_komi(&self, profile: &EngineProfile) -> f64 {
        profile.komi.new_game_komi(self.rules_komi())
    }

    /// The 新局贴目 of engines that follow the rules: the chosen rule set's komi, else 7.5.
    pub(super) fn rules_komi(&self) -> f64 {
        RuleSet::new_game_komi(self.chosen_rule_set())
    }

    /// The 新局贴目 of the foreground engine, if a Go engine runs: of its saved entry, since the
    /// running instance keeps the entry it was started with and a komi change does not restart it.
    /// A Gomoku or Caro engine's entry has no Go komi to contribute.
    pub(super) fn foreground_engine_komi(&self) -> Option<f64> {
        let fg = self.engines.foreground()?;
        if !self.known_category(fg).is_none_or(EngineCategory::is_go) {
            return None;
        }
        let running = self.engines.profile_of(fg)?;
        let saved = self.config.engine.engines.iter().find(|p| p.id == running.id).unwrap_or(running);
        if !saved.category.is_none_or(|c| c.category.is_go()) {
            return None;
        }
        Some(self.engine_komi(saved))
    }

    /// The 新局贴目 of the foreground engine, or of following the rules without one.
    pub(super) fn foreground_new_game_komi(&self) -> f64 {
        self.foreground_engine_komi().unwrap_or_else(|| self.rules_komi())
    }

    /// The rule set chosen last ([`RuleSet::chosen`]), kept between views while the engine
    /// settings stay the same.
    pub(super) fn chosen_rule_set(&self) -> Option<&'static RuleSet> {
        self.chosen_rule_set.get(&self.config.engine)
    }

    /// GtpConsolePane send. Like Java, `komi <v>` sets the game komi (on a Gomoku record, whose
    /// engines' `komi` is the 和棋归属, the draw bias, rounded and held to −10…+10) and `undo`
    /// steps back in the record; other board-changing commands are refused.
    pub fn send_gtp(&mut self, command: &str) -> Result<Option<&'static str>, ApiError> {
        if self.fox_owns_board() || self.fox_holds_engine() {
            let words: Vec<_> = command.split_whitespace().collect();
            if let ["kata-set-param", "playoutDoublingAdvantage", value] = words.as_slice() {
                if let Ok(value) = value.parse() { self.fox_set_pda(value)?; return Ok(None); }
            }
            return Ok(Some("Fox.conflict"));
        }
        let mut words = command.split_whitespace();
        match (words.next(), words.next()) {
            (Some("komi"), Some(v)) => {
                if let Ok(k) = v.parse::<f64>() {
                    if self.doc.record.game_type() != GameType::Go {
                        if k.is_finite() {
                            self.set_draw_bias(k.round() as i32);
                            return Ok(None);
                        }
                    } else {
                        self.set_komi(k)?;
                        return Ok(None);
                    }
                }
            }
            (Some("undo"), None) => {
                self.navigate(Navigation::Back(1));
                return Ok(None);
            }
            _ => {}
        }
        match self.engines.send_user(command, self.double_engine()) {
            Ok(()) => Ok(None),
            Err(UserCommandError::Empty) => Ok(Some("")),
            Err(UserCommandError::NoEngine) => Ok(Some("LizzieFrame.setParamNoEngineHint")),
            Err(UserCommandError::ChangesBoard) => Ok(Some("product.consoleBoardCommand")),
        }
    }

    pub fn console_since(&self, seq: u64) -> Vec<ConsoleLineView> {
        self.engines
            .console_since(seq)
            .into_iter()
            .map(|l| ConsoleLineView {
                seq: l.seq,
                engine: l.engine,
                kind: match l.kind {
                    ConsoleKind::Sent => ConsoleLineKind::Sent,
                    ConsoleKind::Output => ConsoleLineKind::Output,
                    ConsoleKind::Error => ConsoleLineKind::Error,
                },
                text: l.text,
            })
            .collect()
    }

    /// The analysis limit notice (达到分析限制时提示): its own 不再提示 turns it off, 设置's item turns
    /// it back on. Turned back on, the next limit stop shows it again, even in an engine start that
    /// already showed it.
    pub fn set_ponder_limit_tips(&mut self, enabled: bool) -> Result<bool, ApiError> {
        if self.config.engine.analysis.show_ponder_limited_tips == enabled {
            return Ok(false);
        }
        self.commit_config(|c| c.engine.analysis.show_ponder_limited_tips = enabled)?;
        if enabled {
            self.limit_tip_shown = false;
            self.secondary_limit_tip_shown = false;
        }
        Ok(true)
    }

    pub fn set_analysis_settings(&mut self, settings: AnalysisSettings) -> Result<bool, ApiError> {
        if self.config.engine.analysis == settings {
            return Ok(false);
        }
        let previous = self.config.engine.analysis.clone();
        self.commit_config(|c| c.engine.analysis = settings)?;
        self.analysis_settings_changed(&previous);
        Ok(true)
    }

    /// 最大候选点数 as the stored candidates follow it (`tryToLimitMoves`); 0 keeps every one.
    pub(super) fn suggestion_limit(&self) -> usize {
        let limit = self.config.engine.analysis.limit_max_suggestion as usize;
        if self.config.display.no_sugg_circle { 0 } else { limit }
    }

    /// Puts committed analysis settings into effect: the engine update interval, the console's
    /// `always-gtp`, for a new variation length the previews of stored analysis, and for new
    /// limits a search a limit stopped resumes when it is within them now.
    pub(super) fn analysis_settings_changed(&mut self, previous: &AnalysisSettings) {
        let settings = &self.config.engine.analysis;
        self.engines.set_interval(settings.interval_centisec, settings.interval_centisec_ssh);
        self.engines.set_always_gtp(settings.always_gtp);
        let limits = |a: &AnalysisSettings| (a.limit_time, a.max_analyze_time_seconds, a.limit_playout, a.limit_playouts);
        let limits_changed = limits(settings) != limits(previous);
        if settings.limit_branch_length != previous.limit_branch_length {
            self.refresh_pv_captures();
        }
        if limits_changed {
            self.resume_within_limits();
        }
    }

    /// `Menu.reCalculateLeelazPonderingIfOutOfLimit`: the foreground search a time or visit
    /// limit stopped goes on when its visits and the time since it began are within the limits
    /// now. A stop by 空棋盘停止计算 is not a limit's and stays.
    fn resume_within_limits(&mut self) {
        let here = (self.doc.id, self.cursor);
        if self.limit_stop != Some(here) {
            return;
        }
        let Some((visits, began)) = self.limit_search else { return };
        if self.limit_reached(visits, began.elapsed()) {
            return;
        }
        self.limit_stop = None;
        self.limit_search = None;
        self.sync_engine();
    }

    /// The GTP console was shown or hidden (`always-gtp` decides what a hidden one records).
    pub fn set_console_visible(&mut self, visible: bool) {
        self.engines.set_console_visible(visible);
    }

    /// Plays the variations of stored analysis out again under the current length and rules.
    pub(super) fn refresh_pv_captures(&mut self) {
        let length = self.config.engine.analysis.limit_branch_length;
        let record = self.doc.record.clone();
        for (node, (_, result, _)) in self.store.nodes.iter_mut().chain(self.secondary_store.nodes.iter_mut()) {
            fill_pv_captures(result, &record, *node, length);
        }
    }

    /// Engine settings saved (MoreEngines close). New entries get ids, one default at most.
    /// Engines whose launch-relevant fields changed restart; removed ones end. The foreground
    /// and the secondary engine come back in their seats (`updateEnginesWhileMarkedUpdating`).
    pub fn save_engine_settings(
        &mut self,
        engines: Vec<EngineProfile>,
        startup: EngineStartup,
    ) -> Result<bool, ApiError> {
        self.save_engine_settings_with_cloud(engines, startup, None)
    }

    pub(super) fn save_engine_settings_with_cloud(
        &mut self,
        mut engines: Vec<EngineProfile>,
        startup: EngineStartup,
        cloud: Option<crate::cloud::CloudSettings>,
    ) -> Result<bool, ApiError> {
        for i in 0..engines.len() {
            if engines[i].id.is_empty() {
                let id = new_profile_id(&engines);
                engines[i].id = id;
            }
        }
        let paths = self.actual_paths();
        engines.iter_mut().for_each(|engine| paths.engine(engine));
        // Grouped by 引擎类别, one default per category.
        EngineSettings::group(&mut engines);
        let old = self.config.engine.engines.clone();
        if old == engines && self.config.engine.startup == startup && cloud.is_none() {
            return Ok(false);
        }
        let list = engines.clone();
        let unchanged_rest = self.config.engine.startup == startup && cloud.is_none();
        let switching_to_last = startup == EngineStartup::Last && self.config.engine.startup != startup;
        let current = self.engines.last_foreground_profile().filter(|id| switching_to_last && list.iter().any(|e| e.id == *id)).map(str::to_owned);
        self.commit_config(|c| {
            c.engine.engines = list;
            c.engine.startup = startup;
            if let Some(cloud) = cloud {
                c.cloud = cloud;
                c.engine.last_engine = c.engine.engines.iter().find(|p| p.is_default).map(|p| p.id.clone());
            } else if let Some(id) = current {
                c.engine.last_engine = Some(id);
            }
        })?;
        // Only a password typed in place of a saved one: it went to the credential store and the
        // settings are as they were (the next start uses it).
        if unchanged_rest && self.config.engine.engines == old {
            return Ok(false);
        }
        let fg_profile = self
            .engines
            .foreground()
            .and_then(|f| self.engines.profile_of(f))
            .map(|p| p.id.clone());
        let secondary_profile = self.secondary_profile();
        let (mut restart_fg, mut restart_secondary) = (None, None);
        for (instance, id, _) in self.engines.running() {
            // `EngineManager.isSameEngine` also compares the SSH connection; another 引擎类别 is
            // another dialect, which a process speaks from its start.
            let launch = |p: &EngineProfile| {
                (p.command.clone(), p.initial_command.clone(), p.width, p.height, p.ssh.clone(), p.cloud.clone(), p.category)
            };
            let before = old.iter().find(|p| p.id == id).map(launch);
            let after = engines.iter().position(|p| p.id == id);
            let changed = after.is_none() || before != after.map(|a| launch(&engines[a]));
            if changed {
                self.engines.terminate(instance);
                if fg_profile.as_deref() == Some(id.as_str()) {
                    restart_fg = after;
                }
                if secondary_profile.as_deref() == Some(id.as_str()) {
                    restart_secondary = after;
                }
            }
        }
        if let Some(i) = restart_fg {
            self.switch_engine_with(i as u32, false)?;
        }
        if let Some(i) = restart_secondary {
            self.seat_secondary(i as u32);
            self.sync_engine();
        }
        let category_changed = engines.iter().any(|after| {
            old.iter()
                .find(|before| before.id == after.id)
                .is_some_and(|before| before.category != after.category)
        });
        if category_changed {
            self.quick_category_changed();
        }
        // A record held for an entry that is another engine now is tried with the engines as saved.
        self.quick_start_untied();
        Ok(true)
    }

    // -------------------------------------------------------------------- engine output

    /// Output of an engine process. Returns whether the view changed.
    pub fn engine_input(&mut self, instance: InstanceId, input: EngineInput) -> bool {
        self.engine_input_at(instance, input, std::time::Instant::now())
    }

    /// [`Self::engine_input`] read at `now`, the clock [`Self::engine_tick`] is given: a borrowed
    /// search's stall time counts from the last output read, and the training companion's answers
    /// are taken as arriving then.
    pub fn engine_input_at(&mut self, instance: InstanceId, input: EngineInput, now: std::time::Instant) -> bool {
        let expired = self.expire_import(now);
        let events = self.engines.input(instance, input, now);
        let changed = self.engine_events(events, now);
        // A remote compute switch completes with its board sync ([`RuntimeEvent::Synced`]).
        self.cloud_activation_settle();
        changed || expired
    }

    /// Engine starts waiting for an artifact fingerprint check, each handed out once. The
    /// platform runs them off the workbench and reports back through [`Self::finish_launch`].
    pub fn take_launch_checks(&mut self) -> Vec<LaunchCheck> {
        self.engines.take_launch_checks()
    }

    /// Starts the engine a [`LaunchCheck`] was made for, unless it was retired meanwhile.
    /// Returns whether the view changed.
    pub fn finish_launch(&mut self, checked: CheckedLaunch) -> bool {
        let events = self.engines.finish_launch(checked);
        self.engine_events(events, std::time::Instant::now())
    }

    /// Engine starts whose model header is read for the title's B11 speed notice, each handed
    /// out once. The platform reads them off the workbench and reports back through
    /// [`Self::finish_model_lookup`].
    pub fn take_model_lookups(&mut self) -> Vec<ModelLookup> {
        self.engines.take_model_lookups()
    }

    /// Records the model a lookup found, unless its engine was retired meanwhile. Returns
    /// whether the view changed.
    pub fn finish_model_lookup(&mut self, found: ModelIdentity) -> bool {
        self.engines.finish_model_lookup(found)
    }

    /// When timed work is due next: engine protocol timers and quick analysis (see
    /// [`Self::engine_tick`]).
    pub fn engine_timer(&self) -> Option<std::time::Instant> {
        [
            self.engines.next_tick(),
            self.import_timer(),
            self.fox_deadline(),
            self.quick_deadline(),
            self.whole_game_deadline(),
            self.tracking_deadline(),
            self.play_deadline(),
            self.match_deadline(),
            self.human_sl_deadline(),
            self.strength_deadline(),
            self.contribution_deadline(),
            self.readboard_deadline(),
            self.web_trial_deadline(),
            self.online_deadline(),
        ]
            .into_iter()
            .flatten()
            .min()
    }

    /// Advances engine protocol timers and quick analysis; the platform calls it at
    /// [`Self::engine_timer`]. Returns whether the view changed.
    pub fn engine_tick(&mut self, now: std::time::Instant) -> bool {
        let import = self.import_tick(now);
        let events = self.engines.tick(now);
        let engines = self.engine_events(events, now);
        let quick = self.quick_tick(now);
        let whole = self.whole_game_tick(now);
        let tracking = self.tracking_tick(now);
        let play = self.play_tick(now);
        let matches = self.match_tick(now);
        let human_sl = self.human_sl_tick(now);
        let strength = self.strength_tick(now);
        let contribution = self.contribution_tick(now);
        let readboard = self.readboard_tick(now);
        let web_trial = self.web_trial_tick(now);
        let fox = self.fox_tick(now);
        let online = self.online_tick(now);
        import | engines | quick | whole | tracking | play | matches | human_sl | strength | contribution | readboard | web_trial | fox | online
    }

    /// Handles runtime events produced by operations outside engine output.
    pub(super) fn drain_engine_events(&mut self) -> bool {
        let events = self.engines.take_events();
        !events.is_empty() && self.engine_events(events, std::time::Instant::now())
    }

    /// Handles `events`, which happened at `now`.
    pub(super) fn engine_events(&mut self, events: Vec<RuntimeEvent>, now: std::time::Instant) -> bool {
        let mut changed = false;
        for ev in events {
            changed = true;
            // A borrowed search's result is its engine's output whether or not the borrower
            // still stores it.
            if let RuntimeEvent::LeaseResult { lease, .. } = &ev {
                self.restart_lease_produced(*lease);
            }
            let Some(ev) = self
                .search_threads_event(ev)
                .and_then(|ev| self.contribution_event(ev))
                .and_then(|ev| self.gma_event(ev))
                .and_then(|ev| self.fox_event(ev))
                .and_then(|ev| self.match_event(ev))
                .and_then(|ev| self.play_event(ev))
                .and_then(|ev| self.human_sl_event(ev, now))
                .and_then(|ev| self.strength_event(ev))
                .and_then(|ev| self.reading_event(ev))
                .and_then(|ev| self.quick_event(ev))
                .and_then(|ev| self.flash_event(ev))
                .and_then(|ev| self.whole_game_event(ev))
                .and_then(|ev| self.batch_event(ev))
            else {
                continue;
            };
            match ev {
                RuntimeEvent::Ready { instance } => {
                    self.restart_ready(instance);
                    if let Some((name, version, _)) = self.engines.identity(instance) {
                        self.log(false, format!("engine ready: {name} {version}"));
                    }
                    // An empty record follows the engine first: the engine's komi then applies to
                    // the record it now is (Go only; a Gomoku record has no komi).
                    if !self.tsumego_active() && self.follow_engine_ready(instance) {
                        self.sync_engine();
                    }
                    if let Some((_, komi)) = self.start_komi.take_if(|(i, _)| *i == instance) {
                        if !self.tsumego_active() && self.game_is_empty() && self.doc.record.game_type() == GameType::Go {
                            self.apply_komi(komi);
                        }
                    }
                    self.estimate_auto_open();
                    self.readboard_engine_ready(instance);
                    // After its start-up sync went out (see engine_category_reported).
                    self.save_unsaved_config();
                }
                RuntimeEvent::Rules { .. } => {}
                RuntimeEvent::Category { profile, choice, .. } => self.engine_category_reported(&profile, choice),
                RuntimeEvent::Synced { .. } => {}
                RuntimeEvent::RawNet { .. } => {}
                RuntimeEvent::Pondering { .. } => self.foreground_pondered(),
                RuntimeEvent::Failed(mut f) => {
                    self.save_unsaved_config();
                    // A secondary engine that fails while starting gives its seat back to the
                    // one it replaced, when that one still runs.
                    if let Some((_, previous)) = self.secondary_fallback.take_if(|(new, _)| *new == f.instance) {
                        if f.during_startup
                            && self.engines.phase(previous).is_some()
                            && self.engines.secondary().is_none()
                        {
                            self.engines.set_secondary(Some(previous), true);
                        }
                    }
                    if self.restart_on_failure(&mut f) {
                        self.engine_failed(f);
                    }
                }
                RuntimeEvent::Analysis {
                    instance,
                    doc,
                    node,
                    stamp,
                    komi,
                    draw_bias,
                    rules_rev,
                    to_play,
                    engine_name,
                    line,
                    elapsed,
                } => {
                    // Only the foreground and the secondary engine's results count, each in its
                    // own store: a switched-away, preloaded or background engine's late lines
                    // have no effect.
                    let secondary = Some(instance) == self.engines.secondary();
                    if !secondary && Some(instance) != self.engines.foreground() {
                        continue;
                    }
                    if doc != self.doc.id && !secondary {
                        let target = self.scoped_reference_target().filter(|target| {
                            doc == target.doc && node == target.node && stamp == target.record.node(node).stamp
                                && to_play == target.record.node(node).to_play && komi == target.komi
                                && rules_rev == target.rules_rev
                        });
                        if let Some(target) = target {
                            if let Some((mut result, ownership)) = node_analysis(node, to_play, komi, engine_name, line) {
                                let limit = self.config.engine.analysis.limit_branch_length;
                                fill_pv_captures(&mut result, &target.record, node, limit);
                                let visits = result.visits;
                                self.restart_proven(instance);
                                self.engines.analysis_progress_accepted(instance, visits);
                                if ownership.is_some() {
                                    self.estimate_fetched((self.doc.id, node), instance);
                                }
                                self.set_scoped_reference_result(Some(result), ownership);
                                if self.limit_stop.is_none() {
                                    self.check_limits(visits, elapsed);
                                }
                            }
                            continue;
                        }
                    }
                    // A Gomoku record's results belong to the 和棋归属 they were searched with.
                    let session_bias = self.draw_bias;
                    let bias_stale = |rec: &GameRecord| rec.game_type() == GameType::Gomoku && draw_bias != session_bias;
                    // 批量分析's record has its own store and run.
                    if !secondary && Some(doc) == self.batch_doc_id() {
                        if self.batch_record().is_some_and(|r| bias_stale(&r)) {
                            continue;
                        }
                        let progress = line.candidates.iter().map(|c| c.visits).sum();
                        if self.batch_foreground_result(
                            instance,
                            doc,
                            node,
                            stamp,
                            komi,
                            to_play,
                            engine_name,
                            line,
                            elapsed,
                        ) {
                            self.restart_proven(instance);
                            self.engines.analysis_progress_accepted(instance, progress);
                        }
                        continue;
                    }
                    if doc != self.doc.id
                        || komi != self.komi
                        || bias_stale(&self.doc.record)
                        || doc != self.store.doc
                        || rules_rev != self.rules_revision
                        || (!self.match_active() && self.category_mismatch(Some(instance)))
                    {
                        // another document, a komi or rules that no longer apply, or an engine
                        // of another 引擎类别 searching before its category paused it (棋类不符;
                        // an engine game's engines are chosen by the game, ticket 09)
                        continue;
                    }
                    if !self.doc.record.contains(node) || self.doc.record.node(node).stamp != stamp {
                        continue; // the node was removed or edited since the request
                    }
                    let Some((result, ownership)) = node_analysis(node, to_play, komi, engine_name, line) else {
                        continue;
                    };
                    self.restart_proven(instance);
                    let visits = result.visits;
                    self.engines.analysis_progress_accepted(instance, visits);
                    let played = (!secondary && self.play_wants_analysis(node)).then(|| result.clone());
                    let matched = (!secondary && self.match_wants_analysis(node)).then(|| result.clone());
                    let first_visits = result.candidates.first().map_or(0, |c| c.visits);
                    // The foreground engine's line is the current search: 选点重点研究 counts its
                    // candidates, and the tracked position shows its result.
                    let tracked = !secondary
                        && self.tracking_line(
                            instance,
                            (doc, node, stamp),
                            result.candidates.iter().filter_map(|c| Some((c.point?, c.visits))),
                        );
                    // Neither 自动分析 nor the foreground engine in an engine game keeps a stored
                    // result against the current search (`BoardData`'s `protectedCache`).
                    let automatic = !secondary && self.auto_analysis_active();
                    let in_game = !secondary && self.match_active();
                    let shown = self.suggestion_limit();
                    // Attended points belong to the main board's candidates only (`isMain`).
                    let tracked_points = if secondary { Vec::new() } else { self.attended_points(node) };
                    let pda = self.engine_pda(instance);
                    let wrn = self.engine_wrn(instance, &result);
                    // The foreground engine's lead for the shown position (局部研究's 平衡贴目
                    // may wait for it).
                    let lead = match (secondary, result.score_lead) {
                        (false, Some(lead)) if node == self.cursor && result.visits > 0 => Some((lead, result.to_play)),
                        _ => None,
                    };
                    let rec = &self.doc.record;
                    let cache = self.config.engine.analysis.enable_lizzie_cache;
                    let frame_session = self.tsumego_active() && !self.tsumego_studying();
                    let store = if secondary {
                        &mut self.secondary_store
                    } else {
                        &mut self.store
                    };
                    let replace = automatic || in_game || tracked || store.takes_place(rec, node, &result, cache, pda)
                        || (frame_session && !secondary
                            && store.nodes.get(&node).and_then(|(_, _, source)| *source) != Some(instance));
                    let owned = ownership.is_some();
                    if replace {
                        let mut result = result;
                        let limit = self.config.engine.analysis.limit_branch_length;
                        fill_pv_captures(&mut result, rec, node, limit);
                        store.update(node, stamp, result, ownership, shown, &tracked_points);
                        store.nodes.get_mut(&node).unwrap().2 = Some(instance);
                        store.made_with(node, pda, wrn);
                    } else if let Some(ownership) = ownership {
                        store.adopt_ownership(rec, node, &result, ownership);
                    }
                    let running = node == self.cursor
                        && (!self.paused || !secondary && self.active_tsumego_reference().is_some())
                        && !self.setup_mode()
                        && !self.tsumego_editing()
                        && self.limit_stop.is_none()
                        && !self.engines.raw_net_active();
                    if running && !secondary {
                        if automatic { self.auto_analysis_result(node, visits, first_visits, elapsed); }
                        else { self.check_limits(visits, elapsed); }
                    } else if running && self.secondary_limit_stop.is_none() {
                        self.check_secondary_limits(visits, elapsed);
                    }
                    if let Some(result) = played {
                        self.play_analysis(&result, elapsed);
                    }
                    if let Some(result) = matched { self.match_analysis(&result, elapsed); }
                    if owned && !secondary {
                        self.estimate_fetched((doc, node), instance);
                    }
                    if let Some((lead, to_play)) = lead {
                        self.tsumego_lead_arrived(node, lead, to_play);
                    }
                }
                _ => {}
            }
        }
        self.auto_analysis_poll();
        // A foreground engine that ended starts again once the other consequences of its end
        // (a game retired, a lease ended) are applied.
        self.restart_due();
        let changed = self.restart_settle() || changed;
        // A 搜索线程数 step whose process ended, or a restore whose new process became ready.
        let changed = self.search_threads_settle() || changed;
        // A settling GMA hand ends once its engine holds the record's position; the reply that
        // completes that sync need not be an event.
        let changed = self.gma_settle() || changed;
        if changed {
            // Readiness, rules answers and failures can change what the engine should do.
            self.sync_engine();
            self.cloud_activation_settle();
            // GMA's notices, and an auto-play line waiting for GMA to give the engine back.
            self.readboard_after_engine();
        }
        changed
    }

    /// `Leelaz` analysis limits: past the time or visit limit (`limit-playout`, `limit-time`).
    /// A time limit of 0 means 9999 minutes (`Config.java:2153-2155`).
    fn limit_reached(&self, visits: u64, elapsed: std::time::Duration) -> bool {
        let a = &self.config.engine.analysis;
        let limit_seconds = match a.max_analyze_time_seconds {
            0 => 9999 * 60,
            s => u64::from(s),
        };
        let by_visits = a.limit_playout && visits > a.limit_playouts;
        let by_time = a.limit_time && elapsed.as_secs_f64() > limit_seconds as f64;
        by_visits || by_time
    }

    /// The current position is the empty board: the root with no setup stones
    /// (`BoardHistoryList.noStoneBoard`). The root is a snapshot whose setup holds each point in
    /// one list at most, so it holds a stone exactly when it adds one.
    fn at_empty_board(&self) -> bool {
        let setup = &self.doc.record.node(ROOT).setup;
        self.cursor == ROOT && setup.add_black.is_empty() && setup.add_white.is_empty()
    }

    /// 空棋盘停止计算 (`Leelaz.java:7455-7468`): an ordinary analysis of the empty board stops at
    /// its result, once per position until the user resumes it. Like the limits it belongs to,
    /// it never applies to a game, an engine match or 自动分析, whose results do not get here.
    fn stops_at_empty_board(&self) -> bool {
        self.config.engine.analysis.stop_at_empty_board
            && self.empty_board_resumed != Some((self.doc.id, self.cursor))
            && self.at_empty_board()
    }

    /// The foreground engine's limit stops the analysis of this node, the secondary engine's
    /// too (it resumes when the position changes); while turned on, the notice is shown once per
    /// engine start and once more after it is turned back on, never for 空棋盘停止计算.
    fn check_limits(&mut self, visits: u64, elapsed: std::time::Duration) {
        let empty = self.stops_at_empty_board();
        if !empty && !self.limit_reached(visits, elapsed) {
            return;
        }
        self.limit_stop = Some((self.doc.id, self.cursor));
        self.limit_search = if empty { None } else { Instant::now().checked_sub(elapsed).map(|began| (visits, began)) };
        if !empty && self.config.engine.analysis.show_ponder_limited_tips && !self.limit_tip_shown {
            self.limit_tip_shown = true;
            self.engine_notice = Some(EngineNotice::StoppedByLimit);
        }
        self.sync_engine();
    }

    /// The secondary engine's own limit stops only its analysis of this node (Java `leelaz2`
    /// stops itself; the stop is not mirrored back), with the notice once per choice and once
    /// more after it is turned back on.
    fn check_secondary_limits(&mut self, visits: u64, elapsed: std::time::Duration) {
        let empty = self.stops_at_empty_board();
        if !empty && !self.limit_reached(visits, elapsed) {
            return;
        }
        self.secondary_limit_stop = Some((self.doc.id, self.cursor));
        if !empty && self.config.engine.analysis.show_ponder_limited_tips && !self.secondary_limit_tip_shown {
            self.secondary_limit_tip_shown = true;
            self.engine_notice = Some(EngineNotice::StoppedByLimit);
        }
        self.sync_engine();
    }

    /// A failed engine: logged, and reported with the launch command, message and output passed
    /// through the credential sanitizer like Java's failure dialog and copy (`redactSensitiveText`).
    pub(super) fn engine_failed(&mut self, f: EngineFailure) {
        self.log_engine_failure(&f);
        let remote = f.remote.map(masked_remote);
        let cloud = f.cloud.map(masked_cloud);
        // Java diagnoses the output of a start-up attempt only (`EngineStartupDiagnostics`).
        let diagnosis = f
            .diagnosis
            .or_else(|| f.during_startup.then(|| diagnose_output(&f.output)).flatten());
        self.engine_failures.push(EngineFailureView {
            engine_name: f.engine_name,
            command: sanitize(&f.command),
            during_startup: f.during_startup,
            message: sanitize(&f.message),
            output: f.output.iter().map(|l| sanitize(l)).collect(),
            repair: None,
            remote,
            cloud,
            diagnosis,
            profile_id: f.profile_id,
            secondary: f.secondary,
        });
    }

    /// The failure's log line: command, message and the last output lines, sanitized.
    pub(super) fn log_engine_failure(&mut self, f: &EngineFailure) {
        let tail = f.output.iter().rev().take(5).rev().map(|l| sanitize(l)).collect::<Vec<_>>().join(" / ");
        self.log(
            true,
            format!("engine failed [{}] {}: {} | {tail}", f.engine_name, sanitize(&f.command), sanitize(&f.message)),
        );
    }

    // -------------------------------------------------------------------- projection

    /// The foreground KataGo's confirmed rules recognised with the game's komi.
    pub(super) fn foreground_rules(&self) -> Option<Recognition> {
        let fg = self.engines.foreground()?;
        self.engines.confirmed_rules(fg).map(|r| Recognition::of(r, self.komi))
    }

    /// The engine part of the view; `recognised` is [`Self::foreground_rules`] for its caption.
    pub(super) fn engine_view(&self, recognised: Option<Recognition>) -> EngineView {
        let fg = self.engines.foreground();
        let engines = self
            .config
            .engine
            .engines
            .iter()
            .map(|p| EngineEntryView {
                name: p.name.clone(),
                command: sanitize(&p.command),
                state: self
                    .engines
                    .running_profiles()
                    .find(|(_, profile, _)| profile.id == p.id)
                    .map(|(_, _, phase)| match phase {
                        Phase::Starting => EngineState::Loading,
                        Phase::Ready => EngineState::Ready,
                    }),
            })
            .collect();
        let foreground = fg.and_then(|f| {
            let profile = self.engines.profile_of(f)?;
            let index = self.config.engine.index_of(&profile.id)? as u32;
            let (gtp_name, version, _) = self.engines.identity(f)?;
            Some(ForegroundEngineView {
                index,
                instance: f,
                search: self.engines.search(f)?,
                name: self.engines.display_name(f)?,
                gtp_name,
                version,
                katago: self.engines.is_katago(f),
                leela_sai: self.engines.takes_lz_options(f),
                can_analyse: self.engines.can_analyse(f),
                ready: self.engines.foreground_complete(),
                commands: self.engines.known_commands(f),
                b11: self.engines.uses_b11(f),
                startup: self.engines.startup(f).map(|s| EngineStartupView {
                    started_ms: s.since.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
                    line: s.line.map(sanitize),
                    tuning: s.tuning,
                }),
            })
        });
        let rules = fg.and_then(|f| self.engines.confirmed_rules(f));
        let secondary = self.engines.secondary().and_then(|s| {
            let profile = self.engines.profile_of(s)?;
            let here = (self.doc.id, self.cursor);
            Some(SecondaryEngineView {
                index: self.config.engine.index_of(&profile.id)? as u32,
                name: self.engines.display_name(s)?,
                katago: self.engines.is_katago(s),
                can_analyse: self.engines.can_analyse(s),
                ready: self.engines.complete(s),
                analysing: self.engines.analysing_by(s, here.0, here.1),
                stopped_by_limit: self.secondary_limit_stop == Some(here),
                mismatch: self.mismatch_reason(Some(s)),
            })
        });
        let (lease, unrestored) = self.lease_view();
        let analysing = self.scoped_reference_target().map_or_else(
            || self.engines.analysing(self.doc.id, self.cursor),
            |target| self.engines.analysing(target.doc, target.node),
        );
        EngineView {
            engines,
            foreground,
            secondary,
            paused: self.paused,
            analysing,
            stopped_by_limit: self.limit_stop == Some((self.doc.id, self.cursor)),
            status: if self.quick_running() {
                AnalysisStatus::AutoAnalyzing
            } else if analysing {
                AnalysisStatus::Analyzing
            } else {
                AnalysisStatus::Paused
            },
            analyze_black: self.analyze_black,
            analyze_white: self.analyze_white,
            rules_key: recognised.map(|r| r.caption_key().to_string()),
            rules: rules.map(KataRules::to_gtp_argument),
            session_rules: match (&self.session_rules, fg) {
                (SessionRules::Valid { rules, json, .. }, Some(f)) => Some(SessionRulesView {
                    rules: json.clone(),
                    status: match self.engines.rules_outcome(f, rules, self.rules_revision) {
                        RulesOutcome::Confirmed => RulesStatus::Confirmed,
                        RulesOutcome::Pending => RulesStatus::Pending,
                        RulesOutcome::Failed(_) => RulesStatus::Failed,
                    },
                }),
                _ => None,
            },
            console_seq: self.engines.console_seq(),
            lease,
            unrestored,
            down: if fg.is_none() {
                self.engines.foreground_failure_reason().map(|(reason, failure, during_startup)| EngineDownView {
                    failure,
                    during_startup,
                    index: self
                        .engines
                        .foreground_failure()
                        .and_then(|p| self.config.engine.index_of(&p.id))
                        .map(|i| i as u32),
                    reason: match reason.clone() {
                        DownReason::Output { text } => DownReason::Output { text: sanitize(&text) },
                        DownReason::Message { text } => DownReason::Message { text: sanitize(&text) },
                        DownReason::Remote { failure } => DownReason::Remote { failure: masked_remote(failure) },
                        DownReason::Cloud { failure } => DownReason::Cloud { failure: masked_cloud(failure) },
                        other => other,
                    },
                })
            } else {
                None
            },
            kata_params: self.kata_params_view(),
            search_threads: self.search_threads_view(),
            search_threads_operation: self.search_threads_operation_view(),
            custom_pda: self.custom_pda_view(),
            priority_points: self.priority_points_at(self.cursor).to_vec(),
            zhizi: self.zhizi_connection(),
            mismatch: fg.filter(|&f| self.category_mismatch(Some(f))).and_then(|f| {
                let record = EngineCategory::of_record(&self.doc.record);
                let engine = self.known_category(f)?;
                let own = self.engines.profile_of(f).map(|p| p.id.as_str());
                let default = self
                    .config
                    .engine
                    .default_index_of(record)
                    .filter(|&i| Some(self.config.engine.engines[i].id.as_str()) != own);
                Some(CategoryMismatchView {
                    record,
                    engine,
                    default_index: default.map(|i| i as u32),
                    default_name: default.map(|i| self.config.engine.engines[i].name.clone()),
                    weight: self.weight_mismatch(f).filter(|_| engine == record).map(str::to_owned),
                })
            }),
        }
    }

    pub(super) fn engine_settings_view(&self) -> EngineSettingsView {
        let s = &self.config.engine;
        let chosen = self.chosen_rule_set();
        EngineSettingsView {
            engines: s.engines.clone(),
            startup: s.startup,
            analysis: s.analysis.clone(),
            kata_rules: s.kata_rules.clone(),
            auto_load_kata_rules: s.auto_load_kata_rules,
            chosen_rule_set: chosen.map(|set| set.id.to_string()),
            rules_komi: RuleSet::new_game_komi(chosen),
            startup_benchmark: s.startup_benchmark,
            kata_pda: s.kata_pda,
            kata_pda_enabled: s.kata_pda_enabled,
            kata_params: s.kata_params.clone(),
            leela_options: s.leela_options.clone(),
            custom_pda: s.custom_pda.clone(),
        }
    }

    /// The display settings' conversion of the engine's numbers.
    fn viewpoint(&self) -> Viewpoint {
        Viewpoint::from(&self.config.display)
    }

    pub(super) fn current_analysis(&self) -> Option<NodeAnalysisView> {
        if self.fox_owns_board() { return self.fox_display_analysis(); }
        if self.match_active() && self.config.matches.show_previous_bestmoves {
            let node = self.doc.record.parent(self.cursor)?;
            let mut result = self.shown_analysis_at(&self.store, node)?;
            if self.config.matches.previous_bestmove_only {
                let played = match self.doc.record.node(self.cursor).kind {
                    NodeKind::Move { point, .. } => Some(point),
                    _ => None,
                };
                if let Some(index) = played.and_then(|point| result.candidates.iter().position(|candidate| candidate.point == Some(point))) {
                    result.candidates.swap(0, index);
                    result.candidates.truncate(1);
                } else {
                    result.candidates.clear();
                }
            }
            return Some(result);
        }
        if let Some(reference) = self.active_tsumego_reference() {
            if let Some((target, result)) = reference.scoped_target.as_ref().zip(reference.analysis.as_ref()) {
                if !self.engines.foreground_rejected(target.doc, target.node) {
                    let mut shown = self.shown_analysis_value(result);
                    self.project_frame_moves(self.cursor, &mut shown);
                    return Some(shown);
                }
            }
        }
        if self.tsumego_editing() {
            return None;
        }
        if self.tsumego_active() && !self.tsumego_studying() {
            let source = self.store.nodes.get(&self.cursor).and_then(|(_, _, source)| *source)?;
            if self.engines.foreground() != Some(source)
                || self.engines.foreground_rejected(self.doc.id, self.cursor)
            {
                return None;
            }
        }
        self.shown_analysis(&self.store)
    }

    /// `store`'s result for the current node as the displays show it.
    fn shown_analysis(&self, store: &AnalysisStore) -> Option<NodeAnalysisView> {
        self.shown_analysis_at(store, self.cursor)
    }

    pub(super) fn shown_analysis_at(&self, store: &AnalysisStore, node: NodeId) -> Option<NodeAnalysisView> {
        let s = store.get(&self.doc.record, node)?;
        let mut shown = self.shown_analysis_value(s);
        self.project_frame_moves(node, &mut shown);
        Some(shown)
    }

    pub(super) fn shown_analysis_value(&self, s: &NodeAnalysisView) -> NodeAnalysisView {
        // Stored results keep the engine's numbers; what is shown follows the settings now. The
        // komi is the one the result was analysed with (results of another komi are dropped).
        let vp = self.viewpoint();
        // A candidate's own ownership is drawn only while Kata形势 and 按选点显示评估 are on;
        // otherwise it is not copied at all.
        let moves_ownership = self.estimate.state.shown && self.config.display.use_moves_ownership;
        let candidates = s
            .candidates
            .iter()
            .map(|c| CandidateView {
                point: c.point,
                visits: c.visits,
                allocation_visits: c.allocation_visits,
                winrate: c.winrate,
                score_lead: c.score_lead,
                score_stdev: c.score_stdev,
                draw_rate: c.draw_rate,
                prior: c.prior,
                lcb: c.lcb,
                order: c.order,
                pv: c.pv.clone(),
                pv_visits: c.pv_visits.clone(),
                pv_captures: c.pv_captures.clone(),
                shown: vp.candidate(c.winrate, c.score_lead, s.to_play, s.komi),
                side_to_move: vp.side_to_move(c.winrate, c.score_lead, s.to_play, s.komi),
                ownership: if moves_ownership { c.ownership.clone() } else { None },
                kept: c.kept,
            })
            .collect();
        NodeAnalysisView {
            ko_threats: Vec::new(),
            node: s.node,
            engine: s.engine.clone(),
            to_play: s.to_play,
            visits: s.visits,
            root_visits: s.root_visits,
            winrate: s.winrate,
            score_lead: s.score_lead,
            score_stdev: s.score_stdev,
            draw_rate: s.draw_rate,
            komi: s.komi,
            candidates,
            black: vp.black(s.winrate, s.score_lead, s.to_play, s.komi),
        }
    }

    /// 双引擎模式's right board (`boardRenderer2`): the secondary engine's results of the current
    /// node, the marks drawn from them, its pure network and its Kata形势 (`estimateArray2`, the
    /// previous position's until this one has its own).
    pub(super) fn secondary_view(&self) -> Option<SecondaryView> {
        if !self.double_engine() {
            return None;
        }
        let rec = &self.doc.record;
        let store = &self.secondary_store;
        let ownership = self.estimate.state.shown.then(|| {
            store
                .ownership(rec, self.cursor)
                .or_else(|| rec.parent(self.cursor).and_then(|p| store.ownership(rec, p)))
                .cloned()
        });
        Some(SecondaryView {
            analysis: self.shown_analysis(store),
            board: self.overlay(store),
            raw_net: self
                .engines
                .secondary()
                .and_then(|s| self.engines.raw_net_view_of(s, &self.analysis_target())),
            ownership: ownership.flatten(),
            history: self.history_of(store),
        })
    }

    /// The current line (root to the line end) and, off the trunk, the rest of the main trunk.
    pub(super) fn graph_nodes(&self) -> Vec<NodeId> {
        let rec = &self.doc.record;
        let mut nodes = rec.path_to(rec.line_end(self.cursor));
        if !rec.is_main_trunk(self.cursor) {
            let mut line = nodes.clone();
            line.sort_unstable();
            let trunk = rec.path_to(rec.line_end(ROOT));
            nodes.extend(trunk.into_iter().filter(|n| line.binary_search(n).is_err()));
        }
        nodes
    }

    /// Stored results on the current line (root to the line end) and the main trunk.
    pub(super) fn history(&self) -> Vec<HistoryPoint> {
        self.history_of(&self.store)
    }

    fn history_of(&self, store: &AnalysisStore) -> Vec<HistoryPoint> {
        if store.is_empty() {
            return Vec::new();
        }
        self.points_of(store, self.graph_nodes())
    }

    /// `store`'s results of `nodes`, in that order, as the graphs draw them.
    pub(super) fn points_of(&self, store: &AnalysisStore, nodes: Vec<NodeId>) -> Vec<HistoryPoint> {
        let rec = &self.doc.record;
        let vp = self.viewpoint();
        nodes
            .into_iter()
            .filter_map(|n| {
                let a = store.get(rec, n)?;
                Some(HistoryPoint {
                    node: n,
                    move_number: rec.node(n).move_number,
                    to_play: a.to_play,
                    visits: a.visits,
                    winrate: a.winrate,
                    score_lead: a.score_lead,
                    black: vp.black(a.winrate, a.score_lead, a.to_play, a.komi),
                    as_candidate: vp.as_candidate(a.winrate, a.score_lead, a.to_play, a.komi),
                    score_stdev: a.score_stdev,
                    draw_rate: a.draw_rate,
                })
            })
            .collect()
    }

    /// Move numbers, 落子评价 and 下一手 详细 of the current position.
    pub(super) fn board_overlay(&self) -> BoardOverlayView {
        self.overlay(&self.store)
    }

    /// The board marks of the current position, the analysis-based ones from `store`.
    fn overlay(&self, store: &AnalysisStore) -> BoardOverlayView {
        self.overlay_at(store, self.cursor)
    }

    /// The board marks of `node`'s position (the ReadBoard float board shows the main line's end).
    pub(super) fn overlay_at(&self, store: &AnalysisStore, node: NodeId) -> BoardOverlayView {
        let rec = &self.doc.record;
        let s = &self.config.display;
        let path = rec.path_to(node);
        let numbering = display::numbering(rec, &path);
        let analysis = |n: NodeId| store.get(rec, n);
        let rank_override = self.whole_game_results_for_current()
            && std::ptr::eq(store, &self.store)
            && rec.node(node).parent.is_some_and(|n| store.get(rec, n).is_some_and(|a| a.visits > 0));
        let ranks = if rank_override {
            let mut effective = s.clone();
            effective.move_numbers = 0;
            if effective.move_rank < 0 { effective.move_rank = 1; }
            display::rank_marks(rec, &path, &numbering, &effective, analysis)
        } else {
            display::rank_marks(rec, &path, &numbering, s, analysis)
        };
        BoardOverlayView {
            move_numbers: display::number_labels(rec, &path, &numbering, s, self.trial_start()),
            ranks,
            rank_corner: display::shows_ranks(s) && (s.move_rank == 0 || s.move_rank > 1),
            ranks_after_numbers: rank_override,
            // A recorded continuation is not an engine recommendation for a framed problem.
            next_move: if self.has_applied_frame() {
                None
            } else {
                display::next_move_info(rec, node, s, self.config.engine.analysis.limit_branch_length, analysis)
            },
            info_order_sample: display::info_order_sample(s, rec.node(node).to_play, self.komi),
        }
    }

    /// 点击棋子回看 (`Board.setPressStoneInfo`, Board.java:7338-7354): back from the current node,
    /// the latest move played at `point`; the review shows its parent (`mouseOnNode`), that
    /// position's stored analysis and its 落子评价 marks (`BoardRenderer.java:313-326`).
    pub fn click_review(&self, point: Point) -> Option<ClickReviewView> {
        let rec = &self.doc.record;
        let mut node = self.cursor;
        let shown = loop {
            let parent = rec.parent(node)?;
            if matches!(rec.node(node).kind, NodeKind::Move { point: p, .. } if p == point) {
                break parent;
            }
            node = parent;
        };
        let data = rec.node(shown);
        // effectiveMoveRankMarkLimit decides between drawMoveRankMark and drawLastMoveMark; the
        // move numbers setting plays no part there.
        let mut s = self.config.display.clone();
        s.move_numbers = 0;
        let rank_override = self.whole_game_results_for_current()
            && data.parent.is_some_and(|n| self.store.get(rec, n).is_some_and(|a| a.visits > 0));
        if rank_override && s.move_rank < 0 {
            s.move_rank = 1;
        }
        let ranks = (s.move_rank >= 0).then(|| {
            let path = rec.path_to(shown);
            let numbering = display::numbering(rec, &path);
            display::rank_marks(rec, &path, &numbering, &s, |n| self.store.get(rec, n))
        });
        Some(ClickReviewView {
            document: self.doc.id,
            revision: self.doc.revision,
            from: self.cursor,
            node: shown,
            stones: rec.position(shown).stones,
            last_action: super::last_action(data.kind),
            snapshot: data.kind == NodeKind::Snapshot,
            to_play: data.to_play,
            analysis: self.shown_analysis_at(&self.store, shown),
            ranks,
        })
    }
}

/// A remote failure's free text with credentials masked, as the failure dialog shows it.
fn masked_remote(failure: RemoteFailure) -> RemoteFailure {
    match failure {
        RemoteFailure::Connect { detail } => RemoteFailure::Connect { detail: sanitize(&detail) },
        RemoteFailure::Lost { detail } => RemoteFailure::Lost { detail: sanitize(&detail) },
        other => other,
    }
}

/// A 智子 start failure's free text with credentials masked, as the failure dialog shows it.
fn masked_cloud(failure: CloudStartFailure) -> CloudStartFailure {
    match failure {
        CloudStartFailure::Token { key } => CloudStartFailure::Token { key: sanitize(&key) },
        CloudStartFailure::Refused { detail } => CloudStartFailure::Refused { detail: sanitize(&detail) },
        CloudStartFailure::MissingWeight { weight } => CloudStartFailure::MissingWeight { weight: sanitize(&weight) },
        other => other,
    }
}
