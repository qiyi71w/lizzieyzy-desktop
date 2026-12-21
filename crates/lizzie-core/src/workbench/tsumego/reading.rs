//! A reading owns one foreground lease. Its reports never enter AnalysisStore.
use super::*;
use crate::api::{ReadingMove, ReadingRanking as Ranking, ReadingStatus as Status, ReadingView};
use crate::engine::gtp::{split_command, InfoLine};
use crate::engine::runtime::{RuntimeEvent, Target};
use crate::tsumego::solver::Ko;
mod position;
use position::{Area, Board};
mod consent;

#[derive(Default)]
pub(in crate::workbench) struct Reading {
    imports: consent::Imports,
    generation: u64,
    last_position: Option<String>,
    current: Option<Round>,
    refusal: Option<(String, Status)>,
    releasing: Option<u64>,
}

struct Round {
    deadline: Option<Instant>,
    key: String,
    lease: Option<u64>,
    status: Status,
    board: Board,
    target: Target,
    line: Option<InfoLine>,
    selected: Option<ReadingMove>,
}

fn count(n: u64) -> u32 {
    n.min(u32::MAX as u64) as u32
}

impl Workbench {
    // Never use a profile name, command, account or full URL as the destination label.

    fn reading_source(&self, id: InstanceId) -> Option<(String, bool)> {
        if self.engines.import_route(id).is_some_and(|route| route.is_empty()) {
            return Some((format!("KataGo #{id}"), false));
        }
        let profile = self.engines.profile_of(id)?;
        if let Some(cloud) = &profile.cloud {
            // The Zhizi socket comes from the account adapter, not the saved custom URL.
            if cloud.provider != crate::engine::cloud::CloudProvider::Custom {
                if let Some(route) = self.engines.import_route(id) {
                    return Some((route, true));
                }
                return None;
            }
            let url = url::Url::parse(&cloud.url).ok()?;
            let host = url.host_str()?;
            return Some((
                format!("{:?} · {host}:{}", cloud.provider, url.port_or_known_default()?),
                true,
            ));
        }
        if profile.ssh.is_some() {
            let route = self.engines.import_route(id)?;
            let host = route.split_once(" · #").map_or(route.as_str(), |(endpoint, _)| endpoint);
            return Some((host.to_owned(), true));
        }
        if let Some(route) = self.engines.import_route(id) {
            return Some((route, true));
        }
        let words = split_command(&profile.command);
        let program = std::path::Path::new(words.first()?).file_stem()?.to_str()?;
        (program.eq_ignore_ascii_case("katago") && words.get(1).is_some_and(|s| s == "gtp"))
            .then(|| (format!("KataGo #{id}"), false))
    }

    // A pure trial root is a setup node, so the record alone cannot test the preceding ko.
    pub(in crate::workbench) fn forbidden_trial_recapture(&self, point: Point, color: Option<Stone>) -> bool {
        if self.cursor != ROOT {
            return false;
        }
        let Some(s) = self
            .tsumego_session
            .as_ref()
            .filter(|s| s.mode == TsumegoMode::Frame && s.phase == TsumegoPhase::Analyzing && s.applied.is_none())
        else {
            return false;
        };
        let Some((prior, pos)) = s.target.root_history() else {
            return false;
        };
        !pos.size.contains(point)
            || self
                .doc
                .record
                .rules()
                .try_play(
                    &pos,
                    Some(&prior.stones),
                    color.unwrap_or(self.doc.record.node(ROOT).to_play),
                    point,
                    self.play_rules(),
                )
                .is_none()
    }

    fn reading_key(&self, s: &TsumegoSession) -> Option<String> {
        if s.mode != TsumegoMode::Frame || s.applied.is_some() {
            return None;
        }
        let id = self.engines.foreground();
        Some(format!(
            "{}:{}:{}:{}:{}:{}:{}:{:?}:{:?}:{}",
            s.id,
            s.problem.revision,
            self.doc.id,
            self.doc.revision,
            self.cursor,
            self.doc.record.node(self.cursor).stamp,
            self.rules_revision,
            (&s.frame, self.rules_overridden(), self.play_rules().allow_suicide),
            id,
            s.origin.komi.to_bits()
        ))
    }

    fn reading_ko(&self, id: InstanceId) -> Option<Ko> {
        if self.rules_overridden() {
            return None;
        }
        let rules = match &self.session_rules {
            SessionRules::Valid { rules, .. } => rules,
            SessionRules::Unspecified => self.engines.confirmed_rules(id)?,
            _ => return None,
        };
        if !rules.reading_safe() {
            return None;
        }
        if rules.field("suicide")?.as_bool()? != self.play_rules().allow_suicide {
            return None;
        }
        match rules.field("ko")?.as_str()? {
            "SIMPLE" => Some(Ko::Simple),
            "POSITIONAL" => Some(Ko::Positional),
            "SITUATIONAL" => Some(Ko::Situational),
            _ => None,
        }
    }

    pub(super) fn reading_view(&self, s: &TsumegoSession) -> Option<ReadingView> {
        let key = self.reading_key(s)?;
        let area = Area::new(s);
        let id = self.engines.foreground();
        let outside = self.cursor != ROOT && area.is_some_and(|bounds| {
            self.doc.record.path_to(self.cursor).into_iter().any(|n| {
                matches!(self.doc.record.node(n).kind, crate::record::NodeKind::Move {point,..} if !bounds.contains(point))
            })
        });
        let source = id.and_then(|i| self.reading_source(i));
        let supported = source.is_some();
        let (source, remote) = source.unwrap_or_default();
        let mut v = ReadingView {
            version: format!("{key}:{}:{}", s.target.generation, self.reading.generation),
            status: Status::Idle,
            source,
            remote,
            from: area.map(|a| a.0),
            to: area.map(|a| a.1),
            to_play: if self.cursor == ROOT {
                Self::problem_turn(s)
            } else {
                self.doc.record.node(self.cursor).to_play
            },
            visits: 0,
            pass: false,
            ranking: Ranking::Ordinary,
            candidates: vec![],
            selected: None,
        };
        if let Some(round) = self.reading.current.as_ref().filter(|r| r.key == key) {
            v.status = round.status;
            if let Some(line) = &round.line {
                v.visits = count(line.root_visits.unwrap_or_default());
                let target = self.target_view(s);
                round
                    .board
                    .project(line, target.as_ref().filter(|_| self.cursor == ROOT), &mut v);
                if !target.is_some_and(|t| t.proof.is_some_and(|p| p.branch.is_some())) {
                    v.selected = round
                        .selected
                        .as_ref()
                        .map(|m| v.candidates.iter().find(|c| c.point == m.point).unwrap_or(m).clone());
                }
            }
        } else {
            if let Some((_, status)) = self.reading.refusal.as_ref().filter(|(k, _)| k == &key) {
                v.status = *status;
                return Some(v);
            }
            v.status = match id {
                _ if outside => Status::Outside,
                None => Status::Offline,
                Some(id) if !supported || !self.engines.reading_capable(id) || self.reading_ko(id).is_none() => {
                    Status::Unsupported
                }
                _ if area.is_none() => Status::NoMoves,
                _ => Status::Idle,
            };
        }
        if id.is_some_and(|id| self.engines.reading_unsupported(id)) {
            v.status = Status::Unsupported;
        }
        if self.reading.releasing.is_some() || id.is_some_and(|i| self.engines.unrestored(i).is_some()) {
            v.status = Status::Restoring;
        } else if matches!(
            v.status,
            Status::Idle | Status::Complete | Status::Stopped | Status::Failed | Status::Empty
        ) && self.borrow_availability().is_err()
        {
            v.status = Status::Busy;
        }
        Some(v)
    }

    fn current_reading(&self, version: &str) -> Option<ReadingView> {
        self.reading_view(self.tsumego_session.as_ref()?)
            .filter(|v| v.version == version)
    }

    pub(super) fn read_position(&mut self, version: &str, confirmed: bool) -> Result<CommandResult, ApiError> {
        self.start_round(version, confirmed, None)
    }

    fn start_round(&mut self, version: &str, confirmed: bool, deadline: Option<Instant>) -> Result<CommandResult, ApiError> {
        let Some(view) = self.current_reading(version) else {
            return Ok(CommandResult::Unchanged);
        };
        if (view.remote && !confirmed)
            || !matches!(
                view.status,
                Status::Idle | Status::Stopped | Status::Complete | Status::Failed | Status::Empty
            )
        {
            return Ok(CommandResult::Unchanged);
        }
        let s = self.tsumego_session.as_ref().unwrap();
        let Some(id) = self.engines.foreground() else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(ko) = self.reading_ko(id) else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(area) = Area::new(s) else {
            return Ok(CommandResult::Unchanged);
        };
        let key = self.reading_key(s).unwrap();
        if !self.engines.reading_capable(id) || self.reading_source(id).is_none() {
            return Ok(CommandResult::Unchanged);
        }
        // Consume this operation's confirmation even when the position cannot be replayed.
        self.reading.generation += 1;
        let (board, mut target) = match Board::prepare(self, s, area, ko) {
            Ok(prepared) => prepared,
            Err(status) => {
                self.reading.refusal = Some((key, status));
                return Ok(CommandResult::Done);
            }
        };
        if deadline.is_some_and(|end| Instant::now() >= end || !self.import_allowed()) {
            return Ok(CommandResult::Unchanged);
        }
        let Ok(lease) = self.begin_borrow() else {
            return Ok(CommandResult::Unchanged);
        };
        if let Some(end) = deadline {
            self.engines.limit_reading(lease, end);
        } else {
            self.resume_import();
        }
        target.doc = self.next_doc;
        self.next_doc += 1;
        self.reading.refusal = None;
        self.reading.current = Some(Round {
            deadline,
            key,
            lease: Some(lease),
            status: Status::Running,
            board,
            target,
            line: None,
            selected: None,
        });
        Ok(CommandResult::Done)
    }

    fn finish_reading(&mut self, status: Status) {
        if let Some(r) = &mut self.reading.current {
            r.status = status;
            if let Some(lease) = r.lease.take() {
                self.reading.releasing = Some(lease);
                self.engines.end_lease(lease);
            }
        }
    }

    pub(super) fn stop_reading(&mut self, version: &str) -> Result<CommandResult, ApiError> {
        if !self
            .current_reading(version)
            .is_some_and(|v| v.status == Status::Running)
        {
            return Ok(CommandResult::Unchanged);
        }
        self.pause_import();
        self.finish_reading(Status::Stopped);
        Ok(CommandResult::Done)
    }

    pub(super) fn choose_reading(
        &mut self,
        version: &str,
        point: Point,
        play: bool,
    ) -> Result<CommandResult, ApiError> {
        let Some(v) = self.current_reading(version) else {
            return Ok(CommandResult::Unchanged);
        };
        let Some(m) = v.candidates.into_iter().chain(v.selected).find(|m| m.point == point) else {
            return Ok(CommandResult::Unchanged);
        };
        let target = self.target_view(self.tsumego_session.as_ref().unwrap()).unwrap();
        if target.picking.is_some()
            || target.proof.as_ref().is_some_and(|p| p.branch.is_some())
            || !self.reading.current.as_ref().is_some_and(|r| r.board.legal(point))
        {
            return Ok(CommandResult::Unchanged);
        }
        if play {
            self.finish_reading(Status::Stopped);
            return self.try_tsumego_move(&target, point);
        }
        self.reading.current.as_mut().unwrap().selected = Some(m);
        self.reading.generation += 1;
        Ok(CommandResult::Done)
    }

    pub(in crate::workbench) fn reconcile_reading(&mut self) {
        self.reconcile_import(Instant::now());
        if self.tsumego_session.is_none() && self.reading.last_position.is_none() {
            return;
        }
        let key = self.tsumego_session.as_ref().and_then(|s| self.reading_key(s));
        if self.reading.last_position != key {
            self.reading.last_position.clone_from(&key);
            self.reading.generation += 1;
        }
        if self
            .reading
            .current
            .as_ref()
            .is_some_and(|r| Some(&r.key) != key.as_ref())
        {
            self.finish_reading(Status::Stopped);
            self.reading.current = None;
        }
        self.reading.refusal.take_if(|(k, _)| Some(&*k) != key.as_ref());
    }

    pub(in crate::workbench) fn reading_event(&mut self, event: RuntimeEvent) -> Option<RuntimeEvent> {
        self.reconcile_reading();
        let active = self.reading.current.as_ref().and_then(|r| r.lease);
        match event {
            RuntimeEvent::LeaseReady { lease } if Some(lease) == active => {
                let ready = self
                    .engines
                    .foreground()
                    .is_some_and(|id| self.engines.reading_capable(id) && self.reading_ko(id).is_some())
                    && self.borrow_mismatch().is_ok();
                let round = self.reading.current.as_ref().unwrap();
                let points = round.board.area.points().collect::<Vec<_>>();
                let rules = round.target.rules.as_ref().map(|r| r.to_gtp_argument());
                if !ready
                    || !self.engines.lease_captured_rules(lease).is_some_and(|raw| {
                        round.target.rules.is_some()
                            || self.engines.foreground().is_some_and(|id| {
                                crate::engine::rules::KataRules::parse(&raw).as_ref()
                                    == self.engines.confirmed_rules(id)
                            })
                    })
                    || !self
                        .engines
                        .lease_reading(lease, &round.target, &points, rules.as_deref())
                {
                    self.finish_reading(Status::Failed);
                }
            }
            RuntimeEvent::LeaseReading { lease, line } if Some(lease) == active => {
                self.reading.current.as_mut().unwrap().line = Some(line);
            }
            RuntimeEvent::LeaseResult { lease, line, .. } if Some(lease) == active => {
                let r = self.reading.current.as_mut().unwrap();
                let any = line
                    .candidates
                    .iter()
                    .any(|c| c.visits > 0 && !c.is_symmetry && c.point.is_some_and(|p| r.board.legal(p)));
                r.line = Some(line);
                self.finish_reading(if any { Status::Complete } else { Status::Empty });
            }
            RuntimeEvent::LeaseSearchFailed { lease } if Some(lease) == active => self.finish_reading(Status::Failed),
            RuntimeEvent::LeaseEnded { lease, failure }
                if Some(lease) == active || self.reading.releasing == Some(lease) =>
            {
                self.reading.releasing = None;
                if let Some(r) = &mut self.reading.current {
                    r.lease = None;
                    if failure.is_some() || Some(lease) == active {
                        r.status = Status::Failed;
                    }
                }
                self.sync_engine();
            }
            other => return Some(other),
        }
        None
    }
}
