//! Engine-only import merges with the live settings, without restarting any process.
pub(super) mod conflicts;
pub(super) mod consent;
use crate::api::JavaCredentialConsent;

use super::{EngineCopyJob, Workbench, IMPORT_COPY_STOPPED, IMPORT_NEEDS_REPLACE, IMPORT_STALE};
use crate::api::{ApiError, CommandResult, ErrorKind, ImportFailure, JavaEngineChoice, JavaEngineRepair, JavaEngineRow, JavaEngineSkip, JavaEnginesPreview};
use crate::engine::dialect::{CategoryChoice, CategorySource};
use crate::java_import::engine_files::{password_blocked, CopyPlan, ImportLock};
use crate::sanitize::sanitize;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use crate::engine::profile::{new_profile_id, EngineProfile, EngineSettings};
use crate::java_import::{read_engines, EngineBatch, JavaSource, RepairFailure};
use crate::settings::{GuideImport, OnboardingSource};
use std::collections::{HashMap, HashSet};

const OCCUPIED: &str = "product.jei_busy";

pub(super) struct Preview {
    batch: std::sync::Arc<EngineBatch>,
    targets: Vec<EngineProfile>,
    plan: conflicts::Plan,
    copy: Option<(u64, CopyPlan)>,
    pending: Option<(u64, HashSet<u32>)>,
    active: Option<(u64, Arc<AtomicBool>)>,
    approvals: HashMap<u64, consent::Approval>,
    standing: Standing,
}

#[derive(Clone, Copy, PartialEq)]
enum Standing {
    Current,
    /// Its own source is being read again, or could not be. Nothing can be submitted or
    /// authorized with it, but the draft can still ask for the same source once more.
    Rereading,
    /// Another preview was requested. A late retry must not bring this one back.
    Superseded,
}

impl Preview {
    fn current(&self) -> bool { self.standing == Standing::Current }

    pub(super) fn cancel_pending(&mut self, plan: u64) -> bool {
        if let Some((_, stop)) = self.active.as_ref().filter(|(id, _)| *id == plan) {
            stop.store(true, Ordering::Release);
            return true;
        }
        if self.pending.take_if(|(id, _)| *id == plan).is_none() { return false; }
        self.copy = None;
        true
    }

    pub(super) fn stop_flag(&self, plan: u64) -> Option<Arc<AtomicBool>> {
        self.active.as_ref().filter(|(id, _)| *id == plan).map(|(_, stop)| stop.clone())
    }
}
pub struct PreparedRepair {
    preview: u64,
    request: u64,
    after: Result<EngineBatch, RepairFailure>,
}

pub struct PreparedSelection {
    preview: u64,
    revision: u64,
    selected: HashSet<u32>,
    plan: std::io::Result<CopyPlan>,
}

fn selection(rows: &[JavaEngineRow], selected: &[u32]) -> Option<HashSet<u32>> {
    let chosen: HashSet<_> = selected.iter().copied().collect();
    (chosen.len() == selected.len() && chosen.iter().all(|&i| {
        rows.get(i as usize).is_some_and(|row| row.index == i && (row.can_keep_missing || matches!(row.skip, None | Some(JavaEngineSkip::Conflict))))
    })).then_some(chosen)
}

pub(super) const OTHER_SETTINGS: &str = "product.jei_reopen";

impl Workbench {
    pub fn preview_java_engines(&mut self, batch: EngineBatch) -> JavaEnginesPreview {
        self.refresh_java_engines(batch, None)
    }

    /// Reserve the read before dispatch to the worker. A late read cannot replace a newer preview.
    pub fn begin_java_preview(&mut self) -> u64 { self.reserve_java_read(Standing::Superseded) }

    /// Reserve another read of the source behind preview `id`, with the repairs in its draft.
    /// Its plan and authorizations end here. The same request can follow a failed read, until
    /// a different preview is requested. `requested` only confirms what the form still shows.
    pub fn begin_java_engine_reread(&mut self, id: u64, requested: &JavaSource) -> Option<(u64, JavaSource)> {
        let source = &self.java_engines.as_ref().filter(|p| self.next_preview == id && p.standing != Standing::Superseded)?.batch.source;
        if source.config_dir != requested.config_dir || source.program_dir != requested.program_dir
            || source.refused_program_dir != requested.refused_program_dir { return None; }
        let source = source.clone();
        Some((self.reserve_java_read(Standing::Rereading), source))
    }

    fn reserve_java_read(&mut self, standing: Standing) -> u64 {
        self.stop_previous_java_copy();
        self.next_engine_plan += 1;
        if let Some(preview) = &mut self.java_engines {
            preview.copy = None;
            preview.pending = None;
            preview.standing = standing;
            preview.approvals.clear();
        }
        self.java_request += 1;
        self.java_request
    }

    pub fn java_preview_current(&self, request: u64) -> bool { self.java_request == request }

    pub fn refresh_java_engines(&mut self, batch: EngineBatch, previous: Option<u64>) -> JavaEnginesPreview {
        self.set_engine_preview(batch, previous, false)
    }

    /// Parse and inspect paths on the import worker. Both the old preview and the new
    /// reading must still describe the same source before carrying over any choices.
    pub fn java_engine_repair(&mut self, preview: u64, repair: JavaEngineRepair, own: Vec<std::path::PathBuf>)
        -> Option<impl FnOnce() -> Result<PreparedRepair, ImportFailure> + use<>> {
        if self.java_copy.is_some() { return None; }
        let current = self.java_engines.as_mut().filter(|p| self.next_preview == preview && p.current() && p.active.is_none())?;
        let batch = current.batch.clone();
        current.copy = None;
        current.pending = None;
        self.next_engine_plan += 1;
        self.java_request += 1;
        let request = self.java_request;
        Some(move || {
            let after = if read_engines(&batch.source)? != *batch {
                Err(RepairFailure::Stale)
            } else {
                match batch.repaired_source(repair, &own) {
                    Ok(source) => {
                        let after = read_engines(&source)?;
                        (batch.engine_files.same_settings(&after.engine_files) && batch.directory == after.directory && after.source == source)
                            .then_some(after).ok_or(RepairFailure::Stale)
                    }
                    Err(reason) => Err(reason),
                }
            };
            Ok(PreparedRepair { preview, request, after })
        })
    }

    pub fn finish_java_engine_repair(&mut self, prepared: PreparedRepair) -> CommandResult {
        let PreparedRepair { preview, request, after } = prepared;
        let stale = || CommandResult::Refused { message_key: IMPORT_STALE.into() };
        if !self.java_preview_current(request) || preview != self.next_preview || self.java_copy.is_some()
            || !self.java_engines.as_ref().is_some_and(|p| p.current() && p.active.is_none() && p.targets == self.config.engine.engines) {
            return stale();
        }
        match after {
            Ok(batch) => CommandResult::JavaEnginesPreview { preview: self.set_engine_preview(batch, Some(preview), true) },
            Err(RepairFailure::InvalidRoots { old, new }) => CommandResult::JavaEngineInvalidRoots { old, new },
            Err(RepairFailure::Unchanged) => CommandResult::Unchanged,
            Err(RepairFailure::Stale) => stale(),
        }
    }

    fn set_engine_preview(&mut self, batch: EngineBatch, previous: Option<u64>, repaired: bool) -> JavaEnginesPreview {
        self.java_request += 1;
        let mut plan = conflicts::plan(&batch, &self.config.engine, self.engines.roots(), |id| self.import_target_busy(id));
        let rows = &mut plan.rows;
        if repaired {
            // A checked row stays checked after an intentional path change. The source
            // entries and target catalog were just checked; conflicts are freshly computed.
            for row in rows.iter_mut() { row.previous_index = Some(row.index); }
        } else if let Some(old) = self.java_engines.as_ref().filter(|p| previous == Some(self.next_preview)
            && batch.directory == p.batch.directory && batch.source.config_dir == p.batch.source.config_dir
            && batch.source.program_dir == p.batch.source.program_dir) {
            for (row, profile) in rows.iter_mut().zip(&batch.profiles) {
                let Some(profile) = profile else { continue };
                // Match the original profile, not the display name, position or a redacted command.
                let mut matches = old.batch.profiles.iter().enumerate().filter(|(i, p)| p.as_ref() == Some(profile)
                    && old.batch.entries[*i].id == batch.entries[row.index as usize].id
                    && batch.same_local_origin(row.index as usize, &old.batch, *i));
                let first = matches.next();
                if matches.next().is_none() {
                    row.previous_index = first.filter(|(i, _)| batch.engine_files.same_targets(
                        row.index as usize, &old.batch.engine_files, *i,
                    ) && batch.same_credentials(row.index, &old.batch, *i as u32)).map(|(i, _)| i as u32);
                }
            }
        }
        batch.engine_files.describe_selected(rows, None);
        consent::describe(&self.config, &batch, rows);
        self.java_preview = None;
        self.java_plan = None;
        self.stop_previous_java_copy();
        self.next_preview += 1;
        let mut approvals = HashMap::new();
        let mut renewed = Vec::new();
        if repaired {
            if let (Some(old), Some(store)) = (&mut self.java_engines, &self.java_password_store) {
                for (token, approval) in old.approvals.drain() {
                    if approval.still_valid(&old.batch, &old.plan.rows, &batch, &plan.rows, store.as_ref()) {
                        self.next_java_approval += 1;
                        approvals.insert(self.next_java_approval, approval);
                        renewed.push((token, self.next_java_approval));
                    }
                }
            }
        }
        let preview = JavaEnginesPreview {
            id: self.next_preview, renewed,
            rows: plan.rows.clone(),
            program_dir_refused: batch.source.refused_program_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
        };
        self.java_engines = Some(Preview { batch: batch.into(), plan, copy: None, pending: None, active: None, targets: self.config.engine.engines.clone(),
            approvals, standing: Standing::Current });
        preview
    }

    /// The adapter re-reads this source off the workbench lock, never a path submitted with a selection.
    pub fn java_engine_source(&self, id: u64) -> Option<&JavaSource> {
        self.java_engines.as_ref().filter(|p| self.next_preview == id && p.current()).map(|p| &p.batch.source)
    }

    fn import_target_busy(&self, id: &str) -> bool {
        self.engines.instance_of(id).is_some() || self.match_uses(|p| p.id == id)
            || self.analysis_uses_entry(id) || self.benchmarking_entry(id) || self.coach_uses_entry(id)
    }

    pub fn java_engine_selection(&mut self, id: u64, selected: &[u32], configs: Vec<String>) -> Option<impl FnOnce() -> PreparedSelection + use<>> {
        let preview = self.java_engines.as_mut().filter(|p| id == self.next_preview && p.current() && self.java_copy.is_none() && p.active.is_none())?;
        let rows = &preview.plan.rows;
        let selected = selection(rows, selected)?;
        let entries: Vec<_> = rows.iter().filter(|r| selected.contains(&r.index)).map(|r| (r.index as usize, String::new())).collect();
        self.next_engine_plan += 1;
        let revision = self.next_engine_plan;
        preview.copy = None;
        preview.pending = None;
        let files = preview.batch.engine_files.clone();
        let store = self.resource_store();
        let inputs = self.java_config_inputs(id, configs);
        Some(move || PreparedSelection { preview: id, revision, selected, plan: Self::plan_files(&files, &entries, &store, inputs) })
    }

    pub fn finish_java_engine_selection(&mut self, prepared: PreparedSelection) -> CommandResult {
        let PreparedSelection { preview: id, revision, selected, plan: result } = prepared;
        let Some(preview) = self.java_engines.as_mut().filter(|_| id == self.next_preview && revision == self.next_engine_plan) else {
            return CommandResult::Refused { message_key: IMPORT_STALE.into() };
        };
        let mut rows = preview.plan.rows.clone();
        for row in &mut rows {
            if selected.contains(&row.index) { row.skip = None; }
            else { row.skip.get_or_insert(JavaEngineSkip::Unselected); }
        }
        preview.batch.engine_files.describe_selected(&mut rows, result.as_ref().ok());
        let bytes = result.as_ref().ok().filter(|p| !p.is_empty()).map(|p| p.bytes);
        let error = result.as_ref().err().map(|e| sanitize(&e.to_string()));
        preview.copy = result.ok().filter(|p| !p.is_empty()).map(|p| (revision, p));
        preview.pending = Some((revision, selected));
        CommandResult::JavaEnginesPlan { plan: revision, rows, bytes, error }
    }

    /// Claim this desktop submission once, even when files stay at their original locations.
    /// The host can request a stop without taking the workbench or credential locks.
    /// From here on this session may lose to another window without ever reaching a copy or
    /// an apply (a stop, an unreadable source), so its later saves must compare the file first.
    pub fn begin_selected_engine_import(&mut self, id: u64, plan: u64, selected: &[JavaEngineChoice]) -> Option<Arc<AtomicBool>> {
        let preview = self.java_engines.as_mut().filter(|p| p.current() && id == self.next_preview && p.active.is_none())?;
        let (revision, indices) = preview.pending.as_ref()?;
        if *revision != plan || indices.len() != selected.len() || !selected.iter().all(|c| indices.contains(&c.index)) { return None; }
        preview.pending = None;
        let stop = Arc::new(AtomicBool::new(false));
        preview.active = Some((plan, stop.clone()));
        self.guard_java_saves = true;
        Some(stop)
    }

    pub(super) fn end_selected_engine_import(&mut self, id: u64) {
        if let Some(p) = self.java_engines.as_mut().filter(|_| id == self.next_preview) {
            if p.active.take().is_some() { p.copy = None; }
        }
    }

    /// A plan is single use, even on failure: re-planning allocates a fresh cancellation identity.
    pub fn selected_engine_copy(&mut self, id: u64, revision: u64, selected: &[u32]) -> Option<EngineCopyJob> {
        let preview = self.java_engines.as_mut().filter(|p| id == self.next_preview && self.java_copy.is_none()
            && p.targets == self.config.engine.engines)?;
        let (token, files) = preview.copy.as_ref()?;
        if revision != *token || !files.resolved() || !files.entries.iter().map(|e| e.0 as u32).eq(selected.iter().copied()) { return None; }
        let (_, plan) = preview.copy.take()?;
        preview.pending = None;
        self.guard_java_saves = true;
        Some(self.start_java_copy(id, Some(revision), plan))
    }

    pub(super) fn lock_java_settings(&self) -> Result<ImportLock, ApiError> {
        ImportLock::for_settings(self.resources.store()).map_err(|e| {
            ApiError::new(ErrorKind::Io, format!("product.importCopyError\n{}", sanitize(&e.to_string())))
        })
    }

    pub fn apply_java_engines(
        &mut self, id: u64, selected: &[JavaEngineChoice], confirmed: bool, copy_plan: Option<u64>, current: EngineBatch,
    ) -> Result<Result<Vec<JavaEngineRow>, &'static str>, ApiError> {
        self.apply_java_engines_with_credentials(id, selected, confirmed, copy_plan, current, &[])
    }

    pub fn apply_java_engines_with_credentials(
        &mut self, id: u64, selected: &[JavaEngineChoice], confirmed: bool, copy_plan: Option<u64>, current: EngineBatch,
        grants: &[JavaCredentialConsent],
    ) -> Result<Result<Vec<JavaEngineRow>, &'static str>, ApiError> {
        let Some(preview) = self.java_engines.as_ref().filter(|p| p.current()) else { return Ok(Err(IMPORT_STALE)) };
        if id != self.next_preview || self.java_copy.as_ref().and_then(|c| c.view.plan) != copy_plan
            || self.java_engine_files.is_some() != copy_plan.is_some() {
            return Ok(Err(IMPORT_STALE));
        }
        self.guard_java_saves = true;
        let staged = self.java_engine_files.take().map(|(_, staged)| staged);
        let copy = self.java_copy.take();
        let stopped = || preview.active.as_ref().is_some_and(|(_, flag)| flag.load(Ordering::Acquire))
            || copy.as_ref().is_some_and(|c| c.cancel.load(Ordering::Acquire));
        if stopped() { return Ok(Err(IMPORT_COPY_STOPPED)); }
        if current != *preview.batch || selected.is_empty() {
            return Ok(Err(IMPORT_STALE));
        }
        let mut chosen = HashMap::new();
        let mut replaced = HashSet::new();
        for choice in selected {
            let Some(row) = preview.plan.rows.get(choice.index as usize) else { return Ok(Err(IMPORT_STALE)) };
            if row.index != choice.index || preview.batch.profiles[choice.index as usize].is_none() {
                return Ok(Err(IMPORT_STALE));
            }
            let target = if let Some(id) = &choice.replace_id {
                let Some(target) = row.conflicts.iter().find(|c| c.target_id.as_ref() == Some(id)) else {
                    return Ok(Err(IMPORT_STALE));
                };
                if id.is_empty() || !replaced.insert(id) || preview.targets.iter().filter(|p| p.id == *id).count() != 1 {
                    return Ok(Err(IMPORT_STALE));
                }
                if target.occupied || self.import_target_busy(id) { return Ok(Err(OCCUPIED)); }
                Some(target)
            } else { None };
            if chosen.insert(choice.index, target).is_some() { return Ok(Err(IMPORT_STALE)); }
        }
        if self.config.engine.engines != preview.targets { return Ok(Err(IMPORT_STALE)); }
        if staged.as_ref().is_some_and(|s| !s.current_configs(&self.config)) { return Ok(Err(IMPORT_STALE)); }
        let missing = chosen.keys().any(|&i| preview.plan.rows[i as usize].can_keep_missing);
        if (!replaced.is_empty() || missing || staged.as_ref().is_some_and(|s| s.restores())) && !confirmed {
            return Ok(Err(IMPORT_NEEDS_REPLACE));
        }
        let writes = match preview.authorized(&self.config, selected, grants) {
            Ok(writes) => writes,
            Err(key) => return Ok(Err(key)),
        };
        let mut rows = preview.plan.rows.clone();
        let mut next = self.config.clone();
        for (row, profile) in rows.iter_mut().zip(current.profiles) {
            let Some(target) = chosen.get(&row.index) else {
                row.skip.get_or_insert(JavaEngineSkip::Unselected);
                continue;
            };
            let mut profile = profile.expect("eligible engine");
            row.skip = None;
            if let Some(target) = target {
                let position = target.position as usize - 1;
                let old = &preview.targets[position];
                profile.id.clone_from(&old.id);
                profile.is_default = old.is_default;
                profile.name.clone_from(&target.replacement_name);
                if old.engine_category() != profile.engine_category() {
                    // Preserve the group, not the previous program's detection result.
                    profile.category = Some(CategoryChoice { category: old.engine_category(), source: CategorySource::User });
                }
                row.replaced_id = Some(profile.id.clone());
            } else {
                profile.id = new_profile_id(&next.engine.engines);
                profile.name.clone_from(&row.append_name);
                row.added_id = Some(profile.id.clone());
            }
            row.name.clone_from(&profile.name);
            row.category = profile.engine_category();
            conflicts::record(&mut next.engine, &profile, preview.plan.origins[row.index as usize].clone());
            if let Some(target) = target { next.engine.engines[target.position as usize - 1] = profile; }
            else { next.engine.engines.push(profile); }
        }
        conflicts::mark_similar(&mut next.engine, &self.config.engine.java_origins, &preview.plan.origins);
        // Checked again on what is about to be saved, before the first write.
        let commands = chosen.keys().filter_map(|&i| Some((i as usize, preview.batch.profiles[i as usize].as_ref()?)))
            .filter(|(_, p)| p.ssh.is_none()).map(|(i, p)| (i, p.command.as_str()));
        if let Some(reason) = password_blocked(commands, |i, command| staged.as_ref()?.rewrite(i, command), self.engines.roots()) {
            return Err(ApiError::new(ErrorKind::InvalidArgument, reason));
        }
        let copied = if let Some(mut files) = staged {
            let entries = rows.iter().filter_map(|r| Some((r.index as usize, r.added_id.as_ref().or(r.replaced_id.as_ref())?.clone()))).collect();
            if !files.bind_entries(entries) { return Ok(Err(IMPORT_STALE)); }
            Some(files.commit(self.resources.store(), self.resources.catalog()))
        } else {
            None
        };
        // A placement collision can itself be a competing import. Check settings even
        // then; if its write comes later, the next ordinary save checks again.
        let _lock = copied.is_none().then(|| self.lock_java_settings()).transpose()?;
        if let Some(error) = &self.settings_file_fault { return Err(error.clone()); }
        if let Err(error) = self.settings_before_write(false) {
            if error.message != OTHER_SETTINGS { return Err(error); }
            self.settings_file_fault = Some(error);
            return Ok(Err(OTHER_SETTINGS));
        }
        let copied = copied.transpose()
            .map_err(|e| ApiError::new(ErrorKind::Io, format!("product.importCopyError\n{}", sanitize(&e.to_string()))))?;
        if let Some(placed) = &copied {
            let mut added = preview.targets.len();
            for row in rows.iter_mut().filter(|r| r.skip.is_none()) {
                let index = if let Some(target) = chosen[&row.index] { target.position as usize - 1 }
                    else { added += 1; added - 1 };
                let profile = &mut next.engine.engines[index];
                if let Some(command) = placed.rewrite(row.index as usize, &profile.command) {
                    row.command = sanitize(&command);
                    profile.command = command;
                    let origin = next.engine.java_origins.get_mut(&profile.id).expect("selected engine origin");
                    conflicts::record_rewrite(origin, profile, self.engines.roots());
                    origin.receipt = Some(placed.receipt.clone());
                }
            }
        } else {
            current.engine_files.describe_selected(&mut rows, None);
        }
        if let Err(key) = consent::use_shared_passwords(&self.config, &mut next, &writes) { return Ok(Err(key)); }
        EngineSettings::group(&mut next.engine.engines, next.engine.category_order);
        next.imported_in_guide(OnboardingSource::Engines, |_| GuideImport {
            engine_ids: rows.iter().filter_map(|row| row.added_id.as_ref().or(row.replaced_id.as_ref())).cloned().collect(),
            ..GuideImport::default()
        });
        // Preserve the customized analysis command itself. An obsolete category tie cannot
        // be inherited by a different program, nor should releasing it start a task here.
        let untied = !replaced.is_empty() && self.analysis_source_untie(&mut next);
        let store = self.java_password_store.as_deref();
        // This is the publication boundary, after any slow credential pre-writes. An
        // error here rolls them back before the staged resource guard is dropped.
        let mut save = || {
            if stopped() { return Err(ApiError::new(ErrorKind::Unavailable, IMPORT_COPY_STOPPED)); }
            self.store_settings(&next, None, None)
        };
        let result = if writes.is_empty() { save() }
            else { store.ok_or_else(|| ApiError::new(ErrorKind::Unavailable, consent::UNAVAILABLE))?.commit(&writes, &mut save) };
        if let Err(error) = result {
            if error.message == IMPORT_COPY_STOPPED { return Ok(Err(IMPORT_COPY_STOPPED)); }
            return Err(error);
        }
        preview.report(&mut rows, grants, store);
        if let Some(mut files) = copied {
            files.complete_configs(&next);
            files.describe_selected(&mut rows);
            files.keep();
            self.log_java_configs(rows.iter().flat_map(|row| &row.files));
        }
        self.config = next;
        if untied { self.clear_analysis_judgment(); }
        self.refresh_probe_exclusions();
        self.java_engines = None;
        let bytes = rows.iter().map(|r| r.copied_bytes).sum::<u64>();
        let reused = rows.iter().map(|r| r.reused_files).sum::<u32>();
        let dependent = rows.iter().filter(|r| r.skip.is_none() && r.depends_on_java).count();
        self.log(false, format!("Java engines: {} added, {} replaced, {} skipped; {bytes} bytes, {reused} reused, {dependent} require Java folders",
            selected.len() - replaced.len(), replaced.len(), rows.len() - selected.len()));
        for row in &rows {
            let result = match row.skip {
                Some(reason) => format!("skipped: {reason:?}"),
                None => {
                    let action = if row.replaced_id.is_some() { "replaced" } else { "added" };
                    let note = if row.depends_on_java { "; requires Java folders; moving or deleting the originals may prevent startup" } else { "" };
                    let repair = if row.can_keep_missing { "; missing files, repair before starting" } else { "" };
                    format!("{action}{note}{repair}")
                }
            };
            self.log(false, format!("Java engine {} {:?}: {result}; {} bytes, {} reused", row.index + 1, row.name, row.copied_bytes, row.reused_files));
            for credential in &row.credentials {
                if let Some(outcome) = credential.result {
                    let lifetime = match outcome {
                        crate::api::JavaCredentialResult::SessionOnly => "; enter it again after restarting",
                        crate::api::JavaCredentialResult::SessionOverride => "; the saved value will be used after restarting",
                        crate::api::JavaCredentialResult::SessionUnverified => "; session ends on exit; check storage and re-enter if needed",
                        _ => "",
                    };
                    self.log(false, format!("Java engine {}: {:?} credential result: {outcome:?}{lifetime}", row.index + 1, credential.kind));
                }
            }
            for file in &row.files {
                self.log(false, format!("Java engine {}: {:?} {} -> {}", row.index + 1, file.kind, file.source, file.destination.as_deref().unwrap_or("original")));
            }
        }
        Ok(Ok(rows))
    }
}
