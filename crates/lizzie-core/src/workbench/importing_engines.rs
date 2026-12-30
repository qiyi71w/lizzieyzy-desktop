//! Append only. Full import has a separate preview and commit because replacing settings,
//! moving credentials and restarting engines are not part of this operation.
use super::{Workbench, IMPORT_STALE};
use crate::api::{ApiError, JavaEngineRow, JavaEngineSkip, JavaEnginesPreview};
use crate::engine::profile::{new_profile_id, EngineProfile, EngineSettings};
use crate::java_import::{EngineBatch, JavaSource};
use crate::settings::{GuideImport, OnboardingSource};
use std::collections::HashSet;

pub(super) struct Preview {
    batch: EngineBatch,
    targets: Vec<EngineProfile>,
}

impl Workbench {
    pub fn preview_java_engines(&mut self, batch: EngineBatch) -> JavaEnginesPreview {
        self.java_preview = None;
        self.java_plan = None;
        self.stop_previous_java_copy();
        self.next_preview += 1;
        let preview = JavaEnginesPreview {
            id: self.next_preview,
            rows: plan(&batch, &self.config.engine.engines),
            program_dir_refused: batch.source.refused_program_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
        };
        self.java_engines = Some(Preview { batch, targets: self.config.engine.engines.clone() });
        preview
    }

    /// The adapter re-reads this source off the workbench lock, never a path submitted with a selection.
    pub fn java_engine_source(&self, id: u64) -> Option<&JavaSource> {
        self.java_engines.as_ref().filter(|_| self.next_preview == id).map(|p| &p.batch.source)
    }

    pub fn apply_java_engines(
        &mut self, id: u64, selected: &[u32], current: EngineBatch,
    ) -> Result<Result<Vec<JavaEngineRow>, &'static str>, ApiError> {
        let Some(preview) = &self.java_engines else { return Ok(Err(IMPORT_STALE)) };
        if self.java_copy.is_some() || id != self.next_preview || current != preview.batch || self.config.engine.engines != preview.targets {
            return Ok(Err(IMPORT_STALE));
        }
        let mut rows = plan(&current, &preview.targets);
        let chosen: HashSet<_> = selected.iter().copied().collect();
        if chosen.is_empty() || chosen.len() != selected.len() || chosen.iter().any(|&i| {
            rows.get(i as usize).is_none_or(|row| row.index != i || row.skip.is_some())
        }) {
            return Ok(Err(IMPORT_STALE));
        }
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
        EngineSettings::group(engines, next.engine.category_order);
        next.imported_in_guide(OnboardingSource::Engines, |_| GuideImport {
            engine_ids: rows.iter().filter_map(|row| row.added_id.clone()).collect(),
            ..GuideImport::default()
        });
        // Unlike a catalog edit, this cannot change a running entry or an analysis tie. Commit
        // only config.json, without migrating unrelated credentials or evaluating engine startup.
        self.write_config(&next)?;
        self.config = next;
        self.refresh_probe_exclusions();
        self.java_engines = None;
        self.log(false, format!("Java engines: {} added, {} skipped", chosen.len(), rows.len() - chosen.len()));
        for row in &rows {
            let result = match row.skip {
                Some(reason) => format!("skipped: {reason:?}"),
                None if row.depends_on_java => "added; requires Java folders".into(),
                None => "added".into(),
            };
            self.log(false, format!("Java engine {} {:?}: {result}", row.index + 1, row.name));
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
