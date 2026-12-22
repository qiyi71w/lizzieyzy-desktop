//! What the foreground engine's ordinary analysis searches: 强制计算区域 (Java
//! `LizzieFrame.allowcoords` / `avoidcoords`, `Leelaz.analyzeAvoid`) and 选点重点研究
//! (`TrackingAnalysisController`, `Leelaz` move focus).
//!
//! A region restricts the candidates for both colours to (or away from) its points. It belongs to
//! the session, never to the record. One chosen on the board's right-click menu lasts for the
//! request it was sent with: the next ordinary request — another position, or a resume after the
//! analysis stopped — goes without it, unless the region is kept (`isKeepingForce` by a toolbar or
//! Alt selection, or 持续分析/不分析 `isKeepForcing`); a kept region goes with every request. Every
//! region change lets the next live result replace each stored one (`clearBestMovesAfter`), and
//! each position a kept region is sent for its own (`clearbestmoves`).
//!
//! Tracked points belong to one position of one document, one engine instance and the current
//! target and update interval: any change of these ends the tracking (`contextChanged`). A point
//! is taken only while the foreground engine analyses that position for the user: one added while
//! it is paused or stopped by a limit would get no search (`moveFocusCapability` asks
//! `isPondering`). While the foreground engine analyses, each tracked point below the target gets
//! extra search (`focus`) until its candidate reaches the target or stops progressing for 8
//! seconds. Changing only the focus re-sends the same request, which KataGo continues on the same
//! search tree. Pausing ends the extra search and keeps the points; nothing here resumes a paused
//! analysis. A background task borrowing or holding the foreground engine (整盘精析, 闪电分析,
//! 自动快析) only interrupts the extra search: once the engine analyses the tracked position for
//! the user again, the interrupted points are searched extra again, and an engine that kept
//! searching it is sent nothing new.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::Workbench;
use crate::api::{
    ApiError, ErrorKind, FocusView, RegionCommand, RegionView, TrackedPointView, TrackingCommand, TrackingUnavailable,
};
use crate::engine::runtime::{FocusCapability, InstanceId, Phase, RegionCapability, SearchFocus, SearchRegion};
use crate::record::{NodeId, Point};
use crate::settings::{RegionSettings, TrackingSettings};

/// `TrackingAnalysisController.PROGRESS_TIMEOUT_MILLIS`.
const PROGRESS_TIMEOUT: Duration = Duration::from_millis(8000);

/// A document position: document, node and the node's stamp.
type PositionKey = (u64, NodeId, u64);

struct Region {
    allow: bool,
    points: Vec<Point>,
    /// The position the last request with it was for.
    anchor: PositionKey,
    /// Analysis stopped since that request; a resume is a new request.
    interrupted: bool,
    /// The depth the right-click menu sent its request with (1), until the next request.
    first_until: Option<u32>,
    /// Session-scoped move-depth override (e.g. 死活分析 box-only search or 局部研究 depth) that
    /// does not modify the user's global `config.region` defaults.
    override_until: Option<u32>,
    /// The session's analysis means nothing without it ([`SearchRegion::required`]).
    required: bool,
}

/// What tracked points are bound to (`TrackingAnalysisController.Context`).
#[derive(Clone, Copy, PartialEq)]
struct TrackContext {
    position: PositionKey,
    instance: InstanceId,
    komi_bits: u64,
    rules_rev: u64,
    target: u32,
    interval: u32,
}

/// The candidates of the foreground engine's latest analysis line, with the instance and position
/// it searched (`bestMoves`).
struct LiveLine {
    instance: InstanceId,
    position: PositionKey,
    candidates: Vec<(Point, u64)>,
}

#[derive(Default)]
pub(super) struct SearchFlow {
    region: Option<Region>,
    /// `isKeepingForce`: set by a toolbar region button or an Alt selection, cleared by 清除区域.
    keep_selection: bool,
    /// `isKeepForcing`: the right-click 持续分析/不分析 check box.
    keep_forcing: bool,
    context: Option<TrackContext>,
    selected: Vec<Point>,
    active: Vec<Point>,
    /// The foreground engine is lent to a background task: `active` waits for its return, without
    /// the 8 seconds without progress running.
    suspended: bool,
    visits: HashMap<Point, u64>,
    deadlines: HashMap<Point, Instant>,
    /// What a newly tracked point counts at once; a stored result with more visits from an earlier
    /// search does not count.
    live: Option<LiveLine>,
}

impl SearchFlow {
    fn keep(&self) -> bool {
        self.keep_selection || self.keep_forcing
    }

    fn end_tracking(&mut self) {
        self.context = None;
        self.selected.clear();
        self.active.clear();
        self.suspended = false;
        self.visits.clear();
        self.deadlines.clear();
    }

    /// The extra search of every point still below the target ends (`onFocusStopped`).
    fn stop_extra_search(&mut self) {
        self.active.clear();
        self.suspended = false;
        self.deadlines.clear();
    }

    /// The engine lent to a background task is back analysing the tracked position: the
    /// interrupted points get extra search again, each with its 8 seconds, and count the search
    /// they get from now on, not the one the task interrupted.
    fn resume_extra_search(&mut self, now: Instant) {
        self.suspended = false;
        for &point in &self.active {
            self.visits.insert(point, 0);
            self.deadlines.insert(point, now + PROGRESS_TIMEOUT);
        }
    }

    fn deactivate(&mut self, point: Point) {
        self.active.retain(|&p| p != point);
        self.deadlines.remove(&point);
    }

    /// `observeProgress`: the highest visits of each tracked candidate; one reaching the target
    /// stops getting extra search, one still progressing gets another 8 seconds.
    fn observe(&mut self, candidates: &[(Point, u64)]) {
        let Some(target) = self.context.map(|c| u64::from(c.target)) else {
            return;
        };
        let now = Instant::now();
        for &(point, visits) in candidates {
            if !self.selected.contains(&point) {
                continue;
            }
            let previous = self.visits.get(&point).copied().unwrap_or(0);
            self.visits.insert(point, previous.max(visits));
            if !self.active.contains(&point) {
                continue;
            }
            if visits >= target {
                self.deactivate(point);
            } else if visits > previous {
                self.deadlines.insert(point, now + PROGRESS_TIMEOUT);
            }
        }
    }

    /// Counts the live candidates for the points tracked at their position with their instance.
    fn observe_live(&mut self) {
        let Some(live) = self.live.take() else {
            return;
        };
        if self
            .context
            .is_some_and(|c| c.instance == live.instance && c.position == live.position)
        {
            self.observe(&live.candidates);
        }
        self.live = Some(live);
    }
}

impl Workbench {
    fn position_key(&self) -> PositionKey {
        (self.doc.id, self.cursor, self.doc.record.node(self.cursor).stamp)
    }

    /// The points 选点重点研究 tracks at `node` (`DisplaySnapshot.selectedPoints` while it is
    /// current); none elsewhere.
    pub(super) fn tracked_points(&self, node: NodeId) -> &[Point] {
        match self.search.context {
            Some(c) if c.position == (self.doc.id, node, self.doc.record.node(node).stamp) => &self.search.selected,
            _ => &[],
        }
    }

    /// The points a result for `node` keeps beyond 最大候选点数 (`BoardData.tryToLimitMoves`):
    /// those 选点重点研究 tracks and the 优先分析此点 points recorded there.
    pub(super) fn attended_points(&self, node: NodeId) -> Vec<Point> {
        let mut points = self.tracked_points(node).to_vec();
        for &p in self.priority_points_at(node) {
            if !points.contains(&p) {
                points.push(p);
            }
        }
        points
    }

    fn on_board(&self, p: Point) -> bool {
        let size = self.doc.record.size;
        p.x < size.width && p.y < size.height
    }

    fn empty_here(&self, p: Point) -> bool {
        self.doc.record.position(self.cursor).at(p).is_none()
    }

    /// A background task holds the foreground engine (its pause belongs to the task).
    fn foreground_borrowed(&self) -> bool {
        self.quick_holds_foreground() || self.flash_holds_foreground() || self.whole_game_holds_foreground()
    }

    // -------------------------------------------------------------------- the engine's wish

    /// Brings the region and the tracking up to date with the position and what the foreground
    /// engine does, and hands both to the runtime for the next request. Called by `sync_engine`.
    pub(super) fn sync_search(&mut self, analyse: bool) {
        let key = self.position_key();
        let size = self.doc.record.size;
        let keep = self.search.keep();
        if let Some(r) = &mut self.search.region {
            r.points.retain(|p| p.x < size.width && p.y < size.height);
        }
        if self.search.region.as_ref().is_some_and(|r| r.points.is_empty()) {
            self.search.region = None;
        }
        let mut reissued = false;
        if let Some(r) = &mut self.search.region {
            if !analyse {
                r.interrupted = true;
            } else if r.anchor != key || r.interrupted {
                // A new ordinary request (`ponderCurrentPosition`): a kept region goes with it.
                r.anchor = key;
                r.interrupted = false;
                r.first_until = None;
                reissued = true;
            }
        }
        if reissued {
            if keep {
                self.store.invalidate(self.cursor);
                if self.region_required() {
                    self.secondary_store.invalidate(self.cursor);
                }
            } else {
                self.search.region = None;
            }
        }
        let region = self.search.region.as_ref().map(|r| SearchRegion {
            allow: r.allow,
            points: r.points.clone(),
            until_move: r
                .first_until
                .or(r.override_until)
                .unwrap_or_else(|| self.config.region.until_move(r.allow)),
            required: r.required,
        });

        let context = self.tracking_context();
        if self.search.context.is_some() && self.search.context != context {
            self.search.end_tracking();
        }
        if analyse && self.tracking_available() {
            if self.search.suspended {
                self.search.resume_extra_search(Instant::now());
            }
        } else if self.foreground_borrowed() && !self.analysis_stopped_for_user() && !self.search.active.is_empty() {
            self.search.suspended = true;
            self.search.deadlines.clear();
        } else {
            self.search.stop_extra_search();
        }
        // The latest line counts only while its engine still searches this position.
        let foreground = self.engines.foreground();
        if !analyse
            || self
                .search
                .live
                .as_ref()
                .is_some_and(|l| Some(l.instance) != foreground || l.position != key)
        {
            self.search.live = None;
        }
        let focus = match self.search.context {
            Some(c) if !self.search.active.is_empty() && !self.search.suspended => Some(SearchFocus {
                instance: c.instance,
                doc: c.position.0,
                node: c.position.1,
                stamp: c.position.2,
                points: self.search.active.clone(),
            }),
            _ => None,
        };
        self.engines.set_search(region, focus);
    }

    // -------------------------------------------------------------------- 强制计算区域

    /// 强制计算区域 operations. Choosing a region asks for analysis (`analyzeAvoid` makes the
    /// engine ponder), unless a background task holds the foreground engine.
    pub fn region(&mut self, op: RegionCommand) -> Result<bool, ApiError> {
        let check = |wb: &Self, p: Point| {
            if wb.on_board(p) {
                Ok(())
            } else {
                Err(ApiError::new(
                    ErrorKind::InvalidArgument,
                    format!("point {p:?} is off the board"),
                ))
            }
        };
        let key = self.position_key();
        let set = |allow: bool, points: Vec<Point>, first_until: Option<u32>| Region {
            allow,
            points,
            anchor: key,
            interrupted: false,
            first_until,
            override_until: None,
            required: false,
        };
        let points_of = |wb: &Self, allow: bool| -> Vec<Point> {
            wb.search
                .region
                .as_ref()
                .filter(|r| r.allow == allow)
                .map(|r| r.points.clone())
                .unwrap_or_default()
        };
        match op {
            RegionCommand::Select { allow, from, to } => {
                check(self, from)?;
                check(self, to)?;
                // `selectForceAllowAvoid`: column by column, points already chosen once.
                let mut points = points_of(self, allow);
                for x in from.x.min(to.x)..=from.x.max(to.x) {
                    for y in from.y.min(to.y)..=from.y.max(to.y) {
                        let p = Point { x, y };
                        if !points.contains(&p) {
                            points.push(p);
                        }
                    }
                }
                self.search.keep_selection = true;
                self.search.region = Some(set(allow, points, None));
                self.region_chosen();
            }
            RegionCommand::Keep => {
                if self.search.keep_selection {
                    return Ok(false);
                }
                self.search.keep_selection = true;
                return Ok(true);
            }
            RegionCommand::AllowPoint { point } => {
                check(self, point)?;
                let points = if self.empty_here(point) {
                    vec![point]
                } else {
                    points_of(self, true)
                };
                self.search.region = (!points.is_empty()).then(|| set(true, points, Some(1)));
                self.region_chosen();
            }
            RegionCommand::AddAllowPoint { point } => {
                check(self, point)?;
                let mut points = points_of(self, true);
                if self.empty_here(point) && !points.contains(&point) {
                    points.push(point);
                }
                self.search.region = (!points.is_empty()).then(|| set(true, points, Some(1)));
                self.region_chosen();
            }
            RegionCommand::RemoveAllowPoint { point } => {
                check(self, point)?;
                let mut points = points_of(self, true);
                points.retain(|&p| p != point);
                self.search.region = (!points.is_empty()).then(|| set(true, points, Some(1)));
                self.region_chosen();
            }
            RegionCommand::AvoidPoint { point } => {
                check(self, point)?;
                // The engine and the board show only the avoided points from now on.
                let mut points = points_of(self, false);
                if self.empty_here(point) && !points.contains(&point) {
                    points.push(point);
                }
                self.search.region = (!points.is_empty()).then(|| set(false, points, None));
                self.region_chosen();
            }
            RegionCommand::ToggleKeepForcing => {
                self.search.keep_forcing = !self.search.keep_forcing;
            }
            RegionCommand::ClearForcing => {
                // `cancelavoid`: analysis resumes without a region.
                self.search.region = None;
                self.region_chosen();
            }
            RegionCommand::Clear => {
                // 清除区域: the stored results give way only when there was a region.
                if self.search.region.take().is_some() {
                    self.store.invalidate_all();
                }
                self.search.keep_selection = false;
            }
        }
        self.sync_engine();
        Ok(true)
    }

    /// After a region choice: stored results give way to the next live ones and the foreground
    /// engine analyses (unless a background task holds it).
    fn region_chosen(&mut self) {
        self.store.invalidate_all();
        if !self.foreground_borrowed() {
            self.paused = false;
            self.limit_stop = None;
            self.side_hold = None;
        }
    }

    pub fn set_region_settings(&mut self, settings: RegionSettings) -> Result<bool, ApiError> {
        if self.config.region == settings {
            return Ok(false);
        }
        self.commit_config(|c| c.region = settings)?;
        self.sync_engine();
        Ok(true)
    }

    /// Applies a kept `allow` search region owned by the active 死活分析 session, both engines',
    /// without touching the user's persisted `config.region` defaults.
    pub(super) fn set_session_allow_region(&mut self, points: Vec<Point>, until_move: Option<u32>) {
        if points.is_empty() {
            self.clear_session_region();
            return;
        }
        let key = self.position_key();
        self.search.keep_selection = true;
        self.search.keep_forcing = false;
        self.search.region = Some(Region {
            allow: true,
            points,
            anchor: key,
            interrupted: false,
            first_until: None,
            override_until: until_move,
            required: true,
        });
        self.store.invalidate_all();
        self.secondary_store.invalidate_all();
    }

    /// What 试下 keeps to at the shown position, both sides for the given number of moves. It
    /// belongs to the position, so each keeps its results while another is shown.
    pub(super) fn set_trial_region(&mut self, region: Option<(Vec<Point>, u32)>) {
        let anchor = self.position_key();
        self.search.region = region.map(|(points, until)| Region {
            allow: true,
            points,
            anchor,
            interrupted: false,
            first_until: None,
            override_until: Some(until),
            required: true,
        });
    }

    pub(super) fn region_required(&self) -> bool {
        self.search.region.as_ref().is_some_and(|r| r.required)
    }

    /// 双引擎模式's secondary engine runs but cannot be kept to the session's region, so it does
    /// not analyse.
    pub(super) fn secondary_unrestricted(&self) -> bool {
        self.region_required()
            && self.double_engine()
            && self.engines.secondary().is_some_and(|s| {
                self.engines.phase(s) == Some(Phase::Ready) && self.engines.region_capability(s) != RegionCapability::Supported
            })
    }

    /// Clears the active session's search region (used inside 死活分析 without affecting the
    /// pre-session snapshot).
    pub(super) fn clear_session_region(&mut self) {
        if self.search.region.take().is_some() {
            self.store.invalidate_all();
            self.secondary_store.invalidate_all();
        }
        self.search.keep_selection = false;
        self.search.keep_forcing = false;
    }

    // -------------------------------------------------------------------- 选点重点研究

    fn tracking_context(&self) -> Option<TrackContext> {
        Some(TrackContext {
            position: self.position_key(),
            instance: self.engines.foreground()?,
            komi_bits: self.komi.to_bits(),
            rules_rev: self.rules_revision,
            target: self.config.tracking.max_visits.max(1),
            interval: self.config.engine.analysis.interval_centisec.max(1),
        })
    }

    /// The engine side of `canStartTrackingAnalysis`: a started local KataGo in the foreground
    /// whose own probe found `focus`, analysing for the user (not lent to a background task, not
    /// 双引擎模式, not the pure network, not setting up a position).
    fn tracking_available(&self) -> bool {
        let Some(fg) = self.engines.foreground() else {
            return false;
        };
        self.engines.complete(fg)
            && self.engines.is_katago(fg)
            && self.engines.focus_capability(fg) == FocusCapability::Supported
            && self.engines.unrestored(fg).is_none()
            && !self.foreground_borrowed()
            && !self.double_engine()
            && !self.engines.raw_net_active()
            && !self.setup_mode()
            && !self.tsumego_solving()
    }

    /// The user's pause, a time or visit limit's stop, or 分析 黑／白 for the side to move keeps
    /// the foreground engine from analysing this position; resuming the analysis ends each.
    fn analysis_stopped_for_user(&self) -> bool {
        let here = Some((self.doc.id, self.cursor));
        self.paused || self.limit_stop == here || self.side_hold == here
    }

    /// Why no point can be tracked now (`canStartTrackingAnalysis`, `trackingUnavailableKey`):
    /// besides the engine, the foreground engine must be told to analyse this very position, as
    /// a point added otherwise gets no search (`isPondering`). The pause is named only when
    /// resuming the analysis is all it takes.
    fn tracking_unavailable(&self) -> Option<TrackingUnavailable> {
        match self.engines.foreground().map(|fg| self.engines.focus_capability(fg)) {
            Some(FocusCapability::Unsupported) => return Some(TrackingUnavailable::EngineUnsupported),
            Some(FocusCapability::Failed) => return Some(TrackingUnavailable::ProbeFailed),
            _ => {}
        }
        if !self.tracking_available() {
            return Some(TrackingUnavailable::Unavailable);
        }
        if self.engines.wants_analysis(self.doc.id, self.cursor) {
            return None;
        }
        Some(if self.analysis_stopped_for_user() {
            TrackingUnavailable::AnalysisPaused
        } else {
            TrackingUnavailable::Unavailable
        })
    }

    /// A foreground analysis line of `instance` for `position`: it becomes the live candidates and
    /// counts for the points tracked there. Returns whether the line is the tracking's, whose
    /// search's result is shown even over a stored one with more visits (`adoptOrdinaryAnalysis`).
    pub(super) fn tracking_line(
        &mut self,
        instance: InstanceId,
        position: PositionKey,
        candidates: impl Iterator<Item = (Point, u64)>,
    ) -> bool {
        let mut candidates_now = self.search.live.take().map(|l| l.candidates).unwrap_or_default();
        candidates_now.clear();
        candidates_now.extend(candidates);
        self.search.live = Some(LiveLine {
            instance,
            position,
            candidates: candidates_now,
        });
        self.search.observe_live();
        !self.search.selected.is_empty()
            && self
                .search
                .context
                .is_some_and(|c| c.instance == instance && c.position == position)
    }

    /// 评估此点 / 取消评估 / 清除所有评估选点. Returns whether anything changed.
    pub fn tracking(&mut self, op: TrackingCommand) -> Result<bool, ApiError> {
        let shown = |wb: &Self| wb.search.context.is_some_and(|c| c.position == wb.position_key());
        let was_shown = shown(self);
        match op {
            TrackingCommand::Track { point } => {
                if !self.on_board(point) {
                    return Err(ApiError::new(
                        ErrorKind::InvalidArgument,
                        format!("point {point:?} is off the board"),
                    ));
                }
                if self.tracking_unavailable().is_some()
                    || self.search.selected.contains(&point)
                    || !self.empty_here(point)
                    || !self.trackable_in_region(point)
                {
                    return Ok(false);
                }
                let context = self.tracking_context();
                if self.search.context != context {
                    self.search.end_tracking();
                    self.search.context = context;
                }
                self.search.selected.push(point);
                self.search.active.push(point);
                self.search.visits.insert(point, 0);
                self.search.deadlines.insert(point, Instant::now() + PROGRESS_TIMEOUT);
                // The current search's candidates count at once (`beginMoveFocus`).
                self.search.observe_live();
            }
            TrackingCommand::Untrack { point } => {
                if !self.search.selected.contains(&point) {
                    return Ok(false);
                }
                self.search.selected.retain(|&p| p != point);
                self.search.visits.remove(&point);
                self.search.deactivate(point);
                if self.search.selected.is_empty() {
                    self.search.context = None;
                }
            }
            TrackingCommand::Clear => {
                if self.search.selected.is_empty() {
                    return Ok(false);
                }
                self.search.end_tracking();
            }
        }
        // onTrackingDisplayChanged: the shown position's candidates are limited again
        // (`refreshFocusCandidateVisibility`).
        if was_shown || shown(self) {
            let (limit, tracked) = (self.suggestion_limit(), self.attended_points(self.cursor));
            self.store.refocus(self.cursor, limit, &tracked);
        }
        self.sync_engine();
        Ok(true)
    }

    /// `isAvailablePoint`: with a kept region, only its allowed points, or none of its avoided
    /// ones.
    fn trackable_in_region(&self, point: Point) -> bool {
        match &self.search.region {
            Some(r) if self.search.keep() => r.points.contains(&point) == r.allow,
            _ => true,
        }
    }

    pub fn set_tracking_settings(&mut self, settings: TrackingSettings) -> Result<bool, ApiError> {
        let settings = settings.normalized();
        if self.config.tracking == settings {
            return Ok(false);
        }
        self.commit_config(|c| c.tracking = settings)?;
        self.sync_engine();
        Ok(true)
    }

    /// When the next tracked point's 8 seconds without progress end.
    pub(super) fn tracking_deadline(&self) -> Option<Instant> {
        self.search.deadlines.values().min().copied()
    }

    /// Tracked points without progress for 8 seconds stop getting extra search (`onTimeout`).
    pub(super) fn tracking_tick(&mut self, now: Instant) -> bool {
        let expired: Vec<Point> = self
            .search
            .deadlines
            .iter()
            .filter(|(_, &at)| now >= at)
            .map(|(&p, _)| p)
            .collect();
        for &p in &expired {
            self.search.deactivate(p);
        }
        if expired.is_empty() {
            return false;
        }
        self.sync_engine();
        true
    }

    // -------------------------------------------------------------------- projection

    pub(super) fn region_view(&self) -> RegionView {
        // 计算范围 is not a region the user chose.
        let region = self.search.region.as_ref().filter(|_| !self.tsumego_solving() || self.has_applied_frame());
        RegionView {
            allow: region.is_none_or(|r| r.allow),
            points: region.map(|r| r.points.clone()).unwrap_or_default(),
            keep_forcing: self.search.keep_forcing,
        }
    }

    pub(super) fn focus_view(&self) -> FocusView {
        let fg = self.engines.foreground();
        let analysis = self.store.get(&self.doc.record, self.cursor);
        let best = analysis.and_then(|a| a.candidates.iter().min_by_key(|c| c.order));
        let points = self
            .search
            .selected
            .iter()
            .map(|&point| {
                let result = analysis.and_then(|a| a.candidates.iter().find(|c| c.point == Some(point)));
                let rank = best.zip(result).map(|(b, r)| {
                    let score = r.score_lead.zip(b.score_lead).map(|(r, b)| r - b);
                    crate::display::classify(&self.config.display, r.winrate - b.winrate, score)
                });
                TrackedPointView {
                    point,
                    active: self.search.active.contains(&point) && !self.search.suspended,
                    visits: self.search.visits.get(&point).copied().unwrap_or(0),
                    rank,
                }
            })
            .collect();
        FocusView {
            capability: fg.map_or(FocusCapability::Unknown, |f| self.engines.focus_capability(f)),
            unavailable: self.tracking_unavailable(),
            target_visits: self.config.tracking.max_visits,
            points,
            cancellation_pending: fg.is_some_and(|f| {
                self.engines
                    .installed_focus(f)
                    .iter()
                    .any(|p| !self.search.active.contains(p))
            }),
        }
    }
}
