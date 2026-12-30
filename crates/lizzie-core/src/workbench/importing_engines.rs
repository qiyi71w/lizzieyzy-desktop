//! Engine-only import merges with the live settings, without restarting any process.
mod conflicts;

use super::{Workbench, IMPORT_NEEDS_REPLACE, IMPORT_STALE};
use crate::api::{ApiError, JavaEngineChoice, JavaEngineRow, JavaEngineSkip, JavaEnginesPreview};
use crate::engine::dialect::{CategoryChoice, CategorySource};
use crate::engine::profile::{new_profile_id, EngineProfile, EngineSettings};
use crate::java_import::{EngineBatch, JavaSource};
use crate::settings::{GuideImport, OnboardingSource};
use std::collections::{HashMap, HashSet};

const OCCUPIED: &str = "product.jei_busy";

pub(super) struct Preview {
    batch: EngineBatch,
    targets: Vec<EngineProfile>,
    plan: conflicts::Plan,
}

impl Workbench {
    pub fn preview_java_engines(&mut self, batch: EngineBatch) -> JavaEnginesPreview {
        self.java_preview = None;
        self.java_plan = None;
        self.stop_previous_java_copy();
        self.next_preview += 1;
        let plan = conflicts::plan(&batch, &self.config.engine, self.engines.roots(), |id| self.import_target_busy(id));
        let preview = JavaEnginesPreview {
            id: self.next_preview,
            rows: plan.rows.clone(),
            program_dir_refused: batch.source.refused_program_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
        };
        self.java_engines = Some(Preview { batch, plan, targets: self.config.engine.engines.clone() });
        preview
    }

    /// The adapter re-reads this source off the workbench lock, never a path submitted with a selection.
    pub fn java_engine_source(&self, id: u64) -> Option<&JavaSource> {
        self.java_engines.as_ref().filter(|_| self.next_preview == id).map(|p| &p.batch.source)
    }

    fn import_target_busy(&self, id: &str) -> bool {
        self.engines.instance_of(id).is_some() || self.match_uses(|p| p.id == id)
            || self.analysis_uses_entry(id) || self.benchmarking_entry(id) || self.coach_uses_entry(id)
    }

    pub fn apply_java_engines(
        &mut self, id: u64, selected: &[JavaEngineChoice], confirmed: bool, current: EngineBatch,
    ) -> Result<Result<Vec<JavaEngineRow>, &'static str>, ApiError> {
        let Some(preview) = &self.java_engines else { return Ok(Err(IMPORT_STALE)) };
        if self.java_copy.is_some() || id != self.next_preview || current != preview.batch || selected.is_empty() {
            return Ok(Err(IMPORT_STALE));
        }
        let mut chosen = HashMap::new();
        let mut replaced = HashSet::new();
        for choice in selected {
            let Some(row) = preview.plan.rows.get(choice.index as usize) else { return Ok(Err(IMPORT_STALE)) };
            if row.index != choice.index || !preview.plan.origins.contains_key(&choice.index) {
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
        if !replaced.is_empty() && !confirmed { return Ok(Err(IMPORT_NEEDS_REPLACE)); }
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
            conflicts::record(&mut next.engine, &profile, preview.plan.origins[&row.index].clone());
            if let Some(target) = target { next.engine.engines[target.position as usize - 1] = profile; }
            else { next.engine.engines.push(profile); }
        }
        EngineSettings::group(&mut next.engine.engines, next.engine.category_order);
        next.imported_in_guide(OnboardingSource::Engines, |_| GuideImport {
            engine_ids: rows.iter().filter_map(|row| row.added_id.as_ref().or(row.replaced_id.as_ref())).cloned().collect(),
            ..GuideImport::default()
        });
        // Preserve the customized analysis command itself. An obsolete category tie cannot
        // be inherited by a different program, nor should releasing it start a task here.
        let untied = !replaced.is_empty() && self.analysis_source_untie(&mut next);
        self.write_config(&next)?;
        self.config = next;
        if untied { self.clear_analysis_judgment(); }
        self.refresh_probe_exclusions();
        self.java_engines = None;
        self.log(false, format!("Java engines: {} added, {} replaced, {} skipped",
            selected.len() - replaced.len(), replaced.len(), rows.len() - selected.len()));
        for row in &rows {
            let result = match row.skip {
                Some(reason) => format!("skipped: {reason:?}"),
                None => {
                    let action = if row.replaced_id.is_some() { "replaced" } else { "added" };
                    let note = if row.depends_on_java { "; requires Java folders" } else { "" };
                    format!("{action}{note}")
                }
            };
            self.log(false, format!("Java engine {} {:?}: {result}", row.index + 1, row.name));
        }
        Ok(Ok(rows))
    }
}
