//! Append only. Full import has a separate preview and commit because replacing settings,
//! moving credentials and restarting engines are not part of this operation.
use super::{settings_error, EngineCopyJob, Workbench, IMPORT_COPY_STOPPED, IMPORT_STALE, SETTINGS_SAVE_FAILED};
use crate::settings::{self, resource_paths::PathForm, Config};
use crate::api::{ApiError, CommandResult, ErrorKind, JavaEngineRow, JavaEngineSkip, JavaEnginesPreview};
use crate::java_import::engine_files::CopyPlan;
use crate::sanitize::sanitize;
use std::sync::atomic::Ordering;
use crate::engine::profile::{new_profile_id, EngineProfile, EngineSettings};
use crate::java_import::{EngineBatch, JavaSource};
use std::collections::HashSet;

pub(super) struct Preview {
    batch: EngineBatch,
    targets: Vec<EngineProfile>,
    copy: Option<(u64, CopyPlan)>,
}

impl Preview {
    pub(super) fn cancel_pending(&mut self, plan: u64) -> bool {
        self.copy.take_if(|(revision, _)| *revision == plan).is_some()
    }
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
        rows.get(i as usize).is_some_and(|row| row.index == i && row.skip.is_none())
    })).then_some(chosen)
}

const OTHER_CATALOG: &str = "product.jei_reopen";

impl Workbench {
    pub fn preview_java_engines(&mut self, batch: EngineBatch) -> JavaEnginesPreview {
        self.refresh_java_engines(batch, None)
    }

    /// Reserve the read before dispatch to the worker. A late read cannot replace a newer preview.
    pub fn begin_java_preview(&mut self) -> u64 {
        self.stop_previous_java_copy();
        self.next_engine_plan += 1;
        if let Some(preview) = &mut self.java_engines { preview.copy = None; }
        self.java_request += 1;
        self.java_request
    }

    pub fn java_preview_current(&self, request: u64) -> bool { self.java_request == request }

    pub fn refresh_java_engines(&mut self, batch: EngineBatch, previous: Option<u64>) -> JavaEnginesPreview {
        self.java_request += 1;
        let mut rows = plan(&batch, &self.config.engine.engines);
        if let Some(old) = self.java_engines.as_ref().filter(|p| previous == Some(self.next_preview) && batch.source == p.batch.source) {
            for (row, profile) in rows.iter_mut().zip(&batch.profiles) {
                let Some(profile) = profile else { continue };
                // Match the original profile, not the display name, position or a redacted command.
                let mut matches = old.batch.profiles.iter().enumerate().filter(|(_, p)| p.as_ref() == Some(profile));
                let first = matches.next();
                if matches.next().is_none() { row.previous_index = first.map(|(i, _)| i as u32); }
            }
        }
        batch.engine_files.describe_selected(&mut rows, None);
        self.java_preview = None;
        self.java_plan = None;
        self.stop_previous_java_copy();
        self.next_preview += 1;
        let preview = JavaEnginesPreview {
            id: self.next_preview,
            rows,
            program_dir_refused: batch.source.refused_program_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
        };
        self.java_engines = Some(Preview { batch, targets: self.config.engine.engines.clone(), copy: None });
        preview
    }

    /// The adapter re-reads this source off the workbench lock, never a path submitted with a selection.
    pub fn java_engine_source(&self, id: u64) -> Option<&JavaSource> {
        self.java_engines.as_ref().filter(|_| self.next_preview == id).map(|p| &p.batch.source)
    }

    pub fn java_engine_selection(&mut self, id: u64, selected: &[u32]) -> Option<impl FnOnce() -> PreparedSelection + use<>> {
        let preview = self.java_engines.as_mut().filter(|_| id == self.next_preview && self.java_copy.is_none())?;
        let rows = plan(&preview.batch, &preview.targets);
        let selected = selection(&rows, selected)?;
        let entries: Vec<_> = rows.iter().filter(|r| selected.contains(&r.index)).map(|r| (r.index as usize, String::new())).collect();
        self.next_engine_plan += 1;
        let revision = self.next_engine_plan;
        preview.copy = None;
        let files = preview.batch.engine_files.clone();
        let store = self.resource_store();
        Some(move || PreparedSelection { preview: id, revision, selected, plan: Self::plan_files(&files, &entries, &store) })
    }

    pub fn finish_java_engine_selection(&mut self, prepared: PreparedSelection) -> CommandResult {
        let PreparedSelection { preview: id, revision, selected, plan: result } = prepared;
        let Some(preview) = self.java_engines.as_mut().filter(|_| id == self.next_preview && revision == self.next_engine_plan) else {
            return CommandResult::Refused { message_key: IMPORT_STALE.into() };
        };
        let mut rows = plan(&preview.batch, &preview.targets);
        for row in &mut rows {
            if !selected.contains(&row.index) { row.skip.get_or_insert(JavaEngineSkip::Unselected); }
        }
        preview.batch.engine_files.describe_selected(&mut rows, result.as_ref().ok());
        let bytes = result.as_ref().ok().filter(|p| !p.is_empty()).map(|p| p.bytes);
        let error = result.as_ref().err().map(|e| sanitize(&e.to_string()));
        preview.copy = result.ok().filter(|p| !p.is_empty()).map(|p| (revision, p));
        CommandResult::JavaEnginesPlan { plan: revision, rows, bytes, error }
    }

    /// A plan is single use, even on failure: re-planning allocates a fresh cancellation identity.
    pub fn selected_engine_copy(&mut self, id: u64, revision: u64, selected: &[u32]) -> Option<EngineCopyJob> {
        let preview = self.java_engines.as_mut().filter(|p| id == self.next_preview && self.java_copy.is_none()
            && p.targets == self.config.engine.engines)?;
        let (token, files) = preview.copy.as_ref()?;
        if revision != *token || !files.entries.iter().map(|e| e.0 as u32).eq(selected.iter().copied()) { return None; }
        let (_, plan) = preview.copy.take()?;
        Some(self.start_java_copy(id, Some(revision), plan))
    }

    // A fresh preview in a stale window is still based on that window's old engine list.
    // Check the actual list, without startup's recovery writes or a second source of defaults.
    pub(super) fn check_saved_engines(&mut self) -> Result<bool, ApiError> {
        self.settings_file_writable()?;
        let expected = &self.config.engine.engines;
        let Some(bytes) = settings::read_previous(&self.storage.config_file)
            .map_err(|e| settings_error(SETTINGS_SAVE_FAILED, e))? else {
            return if expected.is_empty() { Ok(true) } else {
                Err(settings_error(SETTINGS_SAVE_FAILED, std::io::ErrorKind::NotFound))
            };
        };
        let mut saved: Config = serde_json::from_slice(&bytes).map_err(|e| settings_error(SETTINGS_SAVE_FAILED, e))?;
        saved.convert_resource_paths(&self.storage.resources_dir, PathForm::Actual);
        EngineSettings::group(&mut saved.engine.engines, saved.engine.category_order);
        // A running engine may have just reported its category. That change is saved later,
        // and can change board size and group order, not the identity of the entry.
        if self.config_unsaved.get() {
            for entry in &mut saved.engine.engines {
                if !entry.takes_reported_category() { continue; }
                if let Some(choice) = expected.iter().find(|e| e.id == entry.id).and_then(|e| e.category)
                    .filter(|c| c.source.is_reported()) {
                    entry.set_category(choice);
                }
            }
            EngineSettings::group(&mut saved.engine.engines, saved.engine.category_order);
        }
        if saved.engine.engines == *expected { return Ok(true); }
        self.settings_file_fault = Some(ApiError::new(ErrorKind::Io, OTHER_CATALOG));
        Ok(false)
    }

    pub fn apply_java_engines(
        &mut self, id: u64, selected: &[u32], copy_plan: Option<u64>, current: EngineBatch,
    ) -> Result<Result<Vec<JavaEngineRow>, &'static str>, ApiError> {
        let Some(preview) = &self.java_engines else { return Ok(Err(IMPORT_STALE)) };
        if id != self.next_preview || self.java_copy.as_ref().and_then(|c| c.view.plan) != copy_plan
            || self.java_engine_files.is_some() != copy_plan.is_some() {
            return Ok(Err(IMPORT_STALE));
        }
        let staged = self.java_engine_files.take().map(|(_, staged)| staged);
        if self.java_copy.take().is_some_and(|copy| copy.cancel.load(Ordering::Acquire)) { return Ok(Err(IMPORT_COPY_STOPPED)); }
        if current != preview.batch || self.config.engine.engines != preview.targets || selected.is_empty() {
            return Ok(Err(IMPORT_STALE));
        }
        let mut rows = plan(&current, &preview.targets);
        let Some(chosen) = selection(&rows, selected) else { return Ok(Err(IMPORT_STALE)) };
        let mut next = self.config.clone();
        let engines = &mut next.engine.engines;
        for (row, profile) in rows.iter_mut().zip(current.profiles) {
            if !chosen.contains(&row.index) {
                row.skip.get_or_insert(JavaEngineSkip::Unselected);
                continue;
            }
            let mut profile = profile.expect("eligible engine");
            profile.id = new_profile_id(engines);
            row.added_id = Some(profile.id.clone());
            engines.push(profile);
        }
        let copied = if let Some(mut files) = staged {
            let entries = rows.iter().filter_map(|r| Some((r.index as usize, r.added_id.clone()?))).collect();
            if !files.bind_entries(entries) { return Ok(Err(IMPORT_STALE)); }
            Some(files.commit(self.resources.store(), self.resources.catalog()))
        } else {
            None
        };
        // A competing import may also have taken a planned destination. Compare the saved list
        // even on placement failure. The successful placement keeps its lock until settings commit.
        let first_new = preview.targets.len();
        if !self.check_saved_engines()? { return Ok(Err(OTHER_CATALOG)); }
        let copied = copied.transpose()
            .map_err(|e| ApiError::new(ErrorKind::Io, format!("product.importCopyError\n{}", sanitize(&e.to_string()))))?;
        if let Some(placed) = &copied {
            placed.describe_selected(&mut rows);
            for (row, profile) in rows.iter_mut().filter(|r| r.added_id.is_some()).zip(&mut engines[first_new..]) {
                if let Some(command) = placed.rewrite(row.index as usize, &profile.command) {
                    row.command = sanitize(&command);
                    profile.command = command;
                }
            }
        } else {
            current.engine_files.describe_selected(&mut rows, None);
        }
        EngineSettings::group(engines, next.engine.category_order);
        // Unlike a catalog edit, this cannot change a running entry or an analysis tie. Commit
        // only config.json, without migrating unrelated credentials or evaluating engine startup.
        self.write_config(&next)?;
        if let Some(files) = copied { files.keep(); }
        self.config = next;
        self.refresh_probe_exclusions();
        self.java_engines = None;
        let bytes = rows.iter().map(|r| r.copied_bytes).sum::<u64>();
        let reused = rows.iter().map(|r| r.reused_files).sum::<u32>();
        let dependent = rows.iter().filter(|r| r.added_id.is_some() && r.depends_on_java).count();
        self.log(false, format!("Java engines: {} added, {} skipped; {bytes} bytes, {reused} reused, {dependent} require Java folders", chosen.len(), rows.len() - chosen.len()));
        for row in &rows {
            let result = match row.skip {
                Some(reason) => format!("skipped: {reason:?}"),
                None if row.depends_on_java => "added; requires Java folders".into(),
                None => "added".into(),
            };
            self.log(false, format!("Java engine {} {:?}: {result}; {} bytes, {} reused", row.index + 1, row.name, row.copied_bytes, row.reused_files));
            for file in &row.files {
                self.log(false, format!("Java engine {}: {:?} {} -> {}", row.index + 1, file.kind, file.source, file.destination.as_deref().unwrap_or("original")));
            }
        }
        Ok(Ok(rows))
    }
}

fn plan(batch: &EngineBatch, existing: &[EngineProfile]) -> Vec<JavaEngineRow> {
    let mut rows = batch.rows.clone();
    let mut names = HashSet::new();
    let mut commands = HashSet::new();
    for profile in existing {
        names.insert(profile.name.trim());
        commands.insert(profile.command.trim());
    }
    for (row, profile) in rows.iter_mut().zip(&batch.profiles) {
        let Some(profile) = profile else { continue };
        let name = profile.name.trim();
        let command = profile.command.trim();
        if (!name.is_empty() && names.contains(name)) || commands.contains(command) {
            row.skip = Some(JavaEngineSkip::Conflict);
        } else {
            names.insert(name);
            commands.insert(command);
        }
    }
    rows
}
