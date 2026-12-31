//! The Java settings import as an application operation: preview, confirmation, one write of
//! this product's settings, and putting them into effect.
//!
//! Reading the Java files ([`crate::java_import::read`]) happens off the workbench (the adapter
//! reads on a worker thread); the workbench keeps the read candidate as the preview the user is
//! looking at. Applying it writes `config.json` and `persist.json` as one change (a failure leaves
//! both as they were and the settings in memory unchanged), then restarts the engines with the
//! imported engine list and start-up choice. The Java files are never written.
//!
//! Java 存档与读档 slots the user chose are added after this product's own slots in the same
//! change: they are written first and taken back if the settings cannot be written. This
//! product's automatic slot and the open record are never touched.
//!
//! Java's theme folders are written into this product's themes folder in the same change: each
//! is staged aside and moved in, and on failure the replaced folders are moved back.
//!
//! Copying the Java engine files ([`crate::java_import::engine_files`]) runs before applying, off
//! the workbench: [`Workbench::java_engine_copy`] gives the job, the adapter runs it with progress
//! and a stop ([`Workbench::cancel_java_engine_copy`]) and hands the staged copies back
//! ([`Workbench::finish_java_engine_copy`]). Applying the preview moves them into place with the
//! settings, the engine commands using the copies; a failure takes them back out.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::Workbench;
use crate::api::{
    ApiError, EngineScope, ErrorKind, ImportPreviewView, ImportReportView, ImportStatus, ImportTarget, JavaEngineFiles,
    JavaImportCopyView, JavaImportView, RecoveryImport,
};
use crate::java_import::engine_files::{self, CopyPlan, Staged};
use crate::java_import::{slots, Candidate, CONFIG_FILE};
use crate::recovery::SlotWrite;
use crate::resources::{ResourceError, ResourceResult};
use crate::sanitize::sanitize;
use crate::settings::{GuideImport, OnboardingSource, PvVisitsMode};

/// Refusal: the preview was replaced or already applied.
pub const IMPORT_STALE: &str = "product.importStale";
/// Refusal: the import would replace settings chosen in this product, and that was not confirmed.
pub const IMPORT_NEEDS_REPLACE: &str = "product.importNeedsReplace";
/// Refusal: the copy of the engine files was stopped; nothing was imported.
pub const IMPORT_COPY_STOPPED: &str = "product.importCopyStopped";

/// The copy of the Java engine files running for an import: its stop and its progress.
pub(super) struct EngineCopy {
    pub(super) preview: u64,
    pub(super) cancel: Arc<AtomicBool>,
    pub(super) view: JavaImportCopyView,
}

/// Keep the candidate and the off-thread plan inseparable across the adapter boundary.
pub struct PreparedJavaImport {
    candidate: Candidate,
    plan: std::io::Result<CopyPlan>,
}

/// A worker result belongs to exactly the selection whose files it inspected.
pub struct PreparedJavaFiles {
    preview: u64,
    credentials: Vec<u32>,
    revision: u64,
    plan: std::io::Result<CopyPlan>,
}

/// Copying the Java engine files of a preview, to run off the workbench
/// ([`Workbench::java_engine_copy`]).
pub struct EngineCopyJob {
    pub preview: u64,
    plan: CopyPlan,
    cancel: Arc<AtomicBool>,
}

impl EngineCopyJob {
    /// Copies into the staging folder, calling `progress(done, total)` as bytes are written; give
    /// the result to [`Workbench::finish_java_engine_copy`].
    pub fn run(self, progress: impl FnMut(u64, u64)) -> ResourceResult<Staged> {
        let mut progress = progress;
        self.run_named(|_, done, total| progress(done, total))
    }

    pub fn run_named(self, progress: impl FnMut(&str, u64, u64)) -> ResourceResult<Staged> {
        let mut staged = self.plan.stage_named(&self.cancel, progress)?;
        staged.job = Some(self.cancel);
        Ok(staged)
    }
}

fn copy_refused(error: &std::io::Error) -> ApiError {
    let message = error.to_string();
    if message.starts_with("product.") { return ApiError::new(ErrorKind::InvalidArgument, message); }
    ApiError::new(ErrorKind::Io, format!("copying the engine files failed: {message}"))
}

impl Workbench {
    /// Java's conventional work directories (see [`crate::java_import::conventional_dirs`]); those
    /// holding a `config.txt` are offered in the import dialog.
    pub fn set_java_import_locations(&mut self, dirs: Vec<std::path::PathBuf>) {
        let mut found: Vec<String> = Vec::new();
        for d in dirs {
            let shown = d.to_string_lossy().into_owned();
            if d.join(CONFIG_FILE).is_file() && !found.contains(&shown) {
                found.push(shown);
            }
        }
        self.java_candidates = found;
    }

    pub(super) fn java_import_view(&self) -> JavaImportView {
        JavaImportView {
            candidates: self.java_candidates.clone(),
            guide: self.config.guide_import.clone(),
            rules_imported: self.java_rules_imported,
            copy: self.java_copy.as_ref().map(|c| c.view.clone()),
        }
    }

    /// The Java engines (Java index and engine id) of `candidate` an import with the credentials of
    /// `copy_credentials` keeps, and the customized local 精析 command when it uses Java files.
    fn kept_engines(candidate: &Candidate, copy_credentials: &[u32]) -> Vec<(usize, String)> {
        let mapped = candidate.mapped.engines.as_deref().unwrap_or_default();
        let analysis = candidate
            .engine_files
            .uses_java_folders(engine_files::ANALYSIS_COMMAND)
            .then(|| (engine_files::ANALYSIS_COMMAND, engine_files::ANALYSIS_COMMAND_ID.to_string()));
        candidate
            .engines_after(copy_credentials)
            .iter()
            .filter(|e| e.status == ImportStatus::Imported)
            .filter_map(|e| mapped.iter().find(|m| m.java_index == e.index as usize).map(|m| (m.java_index, m.profile.id.clone())))
            .chain(analysis)
            .collect()
    }

    /// The desktop runs this with the Java read on its worker, not under the workbench lock.
    pub(super) fn java_config_inputs(&self, preview: u64, choices: Vec<String>) -> engine_files::ConfigInputs {
        engine_files::ConfigInputs::new(&self.config, self.resources.store().root(), self.engines.roots(), preview, choices)
    }

    pub fn initial_java_configs(&self) -> engine_files::ConfigInputs {
        self.java_config_inputs(self.next_preview + 1, Vec::new())
    }

    pub fn prepare_java_import(candidate: Candidate, store: &crate::resources::ResourceStore, inputs: engine_files::ConfigInputs) -> PreparedJavaImport {
        let plan = Self::plan_files(&candidate.engine_files, &Self::kept_engines(&candidate, &[]), store, inputs);
        PreparedJavaImport { candidate, plan }
    }

    pub(super) fn plan_files(files: &engine_files::EngineFiles, entries: &[(usize, String)], store: &crate::resources::ResourceStore,
        inputs: engine_files::ConfigInputs) -> std::io::Result<CopyPlan> {
        let catalog = crate::resources::Catalog::embedded().map_err(std::io::Error::other)?;
        engine_files::plan_with_configs(files, entries, store, &catalog, inputs)
    }

    /// Choose representatives only after consent. A declined program directory must not
    /// determine another engine's model name, dependency tree or history, even for equal bytes.
    pub fn java_file_selection(&mut self, preview: u64, credentials: Vec<u32>, configs: Vec<String>) -> Option<impl FnOnce() -> PreparedJavaFiles + use<>> {
        let (_, candidate) = self.java_preview.as_ref().filter(|(id, _)| *id == preview && self.java_copy.is_none())?;
        let entries = Self::kept_engines(candidate, &credentials);
        let files = candidate.engine_files.clone();
        let store = self.resource_store();
        let inputs = self.java_config_inputs(preview, configs);
        self.next_engine_plan += 1;
        let revision = self.next_engine_plan;
        self.java_plan = None;
        Some(move || PreparedJavaFiles { preview, credentials, revision, plan: Self::plan_files(&files, &entries, &store, inputs) })
    }

    pub fn finish_java_file_selection(&mut self, prepared: PreparedJavaFiles) -> crate::api::CommandResult {
        use crate::api::CommandResult;
        let PreparedJavaFiles { preview, credentials, revision, plan } = prepared;
        if revision != self.next_engine_plan { return CommandResult::Refused { message_key: IMPORT_STALE.into() }; }
        let Some((_, candidate)) = self.java_preview.as_ref().filter(|(id, _)| *id == preview && self.java_copy.is_none()) else {
            return CommandResult::Refused { message_key: IMPORT_STALE.into() };
        };
        let mut engines = candidate.engines_after(&credentials);
        let analysis_files = candidate.engine_files.describe(&mut engines, plan.as_ref().ok());
        let result = CommandResult::JavaImportFiles {
            revision,
            files: engines.into_iter().map(|e| e.files).collect(), analysis_files,
            bytes: plan.as_ref().ok().filter(|p| !p.is_empty()).map(|p| p.bytes),
            error: plan.as_ref().err().map(|e| sanitize(&e.to_string())),
            uncopied_error: self.check_passwords(candidate, &credentials, None).err().map(|e| e.message),
        };
        self.java_plan = Some(plan);
        self.java_file_revision = Some(revision);
        result
    }

    pub fn java_files_current(&self, preview: u64, revision: Option<u64>, credentials: &[u32]) -> bool {
        let Some((_, candidate)) = self.java_preview.as_ref().filter(|(id, _)| *id == preview) else { return false };
        revision == self.java_file_revision && self.java_plan.as_ref().is_some_and(|p| p.as_ref().is_ok_and(|p|
            p.matches(&Self::kept_engines(candidate, credentials)) && p.resolved() && p.current_configs(&self.config)))
    }

    /// Starts copying the Java engine files of preview `preview` for the engines the credentials
    /// of `copy_credentials` keep: the job to run off the workbench, or `None` when the preview is
    /// not current or none of those engines uses files in the Java folders.
    pub fn java_engine_copy(&mut self, preview: u64, copy_credentials: &[u32]) -> Result<Option<EngineCopyJob>, ApiError> {
        let Some((_, candidate)) = self.java_preview.as_ref().filter(|(id, _)| *id == preview) else { return Ok(None) };
        if self.java_copy.is_some() || self.java_engine_files.is_some() {
            return Err(ApiError::new(ErrorKind::Unavailable, "another engine copy is in progress"));
        }
        let entries = Self::kept_engines(candidate, copy_credentials);
        let plan = self.java_plan.as_ref().ok_or_else(|| ApiError::new(ErrorKind::Unavailable, IMPORT_STALE))?.as_ref()
            .map_err(copy_refused)?;
        let plan = if plan.matches(&entries) {
            plan.clone()
        } else {
            // Non-desktop callers can submit a selection directly without a UI refresh.
            Self::plan_files(&candidate.engine_files, &entries, self.resources.store(), self.java_config_inputs(preview, Vec::new()))
                .map_err(|e| copy_refused(&e))?
        };
        if !plan.resolved() || !plan.current_configs(&self.config) { return Err(ApiError::new(ErrorKind::Unavailable, IMPORT_STALE)); }
        if plan.is_empty() {
            return Ok(None);
        }
        self.guard_java_saves = true;
        Ok(Some(self.start_java_copy(preview, None, plan)))
    }

    pub(super) fn start_java_copy(&mut self, preview: u64, selection: Option<u64>, plan: CopyPlan) -> EngineCopyJob {
        let cancel = selection.and_then(|plan| self.java_engines.as_ref()?.stop_flag(plan))
            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        self.java_copy = Some(EngineCopy {
            preview,
            cancel: cancel.clone(),
            view: JavaImportCopyView { plan: selection, object: String::new(), bytes: 0, total: plan.bytes, cancelling: false },
        });
        EngineCopyJob { preview, plan, cancel }
    }

    /// Progress of the running copy; whether the view changed.
    pub fn java_engine_copy_progress(&mut self, preview: u64, plan: Option<u64>, object: &str, bytes: u64) -> bool {
        let Some(copy) = self.java_copy.as_mut().filter(|c| c.preview == preview && c.view.plan == plan && !c.view.cancelling) else { return false };
        let changed = copy.view.bytes != bytes || copy.view.object != object;
        if copy.view.object != object { object.clone_into(&mut copy.view.object); }
        copy.view.bytes = bytes;
        changed
    }

    /// Stops the running copy; whether one was running.
    pub fn cancel_java_engine_copy(&mut self) -> bool {
        self.cancel_copy(None)
    }

    pub fn cancel_selected_engine_copy(&mut self, plan: u64) -> bool {
        if self.cancel_copy(Some(plan)) { return true; }
        // A close/stop can reach the adapter before the queued submission starts.
        self.java_engines.as_mut().is_some_and(|preview| preview.cancel_pending(plan))
    }

    fn cancel_copy(&mut self, plan: Option<u64>) -> bool {
        let Some(copy) = self.java_copy.as_mut().filter(|c| c.view.plan == plan) else { return false };
        copy.cancel.store(true, Ordering::Release);
        copy.view.cancelling = true;
        true
    }

    /// Ends the copy with its result: the staged files wait for the import of `preview` (they
    /// are dropped if that preview is no longer current). `Ok(false)` when the copy was stopped,
    /// even once it had copied everything, `Err` when it failed; either way nothing was kept and
    /// the preview can be applied again.
    pub fn finish_java_engine_copy(&mut self, preview: u64, staged: ResourceResult<Staged>) -> Result<bool, ApiError> {
        if self.java_preview.as_ref().is_none_or(|(id, _)| *id != preview) { return Ok(false); }
        self.finish_copy(preview, None, staged)
    }

    pub fn finish_selected_engine_copy(&mut self, plan: u64, staged: ResourceResult<Staged>) -> Result<bool, ApiError> {
        self.finish_copy(self.next_preview, Some(plan), staged)
    }

    fn finish_copy(&mut self, preview: u64, plan: Option<u64>, staged: ResourceResult<Staged>) -> Result<bool, ApiError> {
        let Some(copy) = self.java_copy.as_ref().filter(|c| c.preview == preview && c.view.plan == plan) else { return Ok(false) };
        if self.java_engine_files.is_some() || staged.as_ref().is_ok_and(|s| s.job.as_ref().is_none_or(|job| !Arc::ptr_eq(job, &copy.cancel))) {
            return Ok(false);
        }
        let running = self.java_copy.take().expect("checked copy");
        let stopped = running.cancel.load(Ordering::Acquire);
        match staged {
            // A stop that came after the copy's last check: the staged files are dropped too.
            Ok(_) if stopped => Ok(false),
            Ok(staged) => {
                self.java_engine_files = Some((preview, staged));
                self.java_copy = Some(running);
                Ok(true)
            }
            Err(ResourceError::Cancelled) => Ok(false),
            Err(e) => {
                let detail = sanitize(&e.to_string());
                self.log(true, format!("java import: copying the engine files failed: {detail}"));
                if plan.is_some() {
                    self.settings_before_write(false)?;
                    return Err(ApiError::new(ErrorKind::Io, format!("product.importCopyError\n{detail}")));
                }
                Err(ApiError::new(ErrorKind::Io, format!("copying the engine files failed: {detail}")))
            }
        }
    }

    /// A credential adapter failed before applying the staged copy. Keep the preview usable.
    pub fn discard_java_engine_copy(&mut self, preview: u64) {
        self.end_selected_engine_import(preview);
        if self.java_engine_files.as_ref().is_some_and(|(id, _)| *id == preview) {
            self.java_engine_files = None;
            self.java_copy = None;
        }
    }

    /// Called only after the user has agreed to exit. Invalidate a queued submission as
    /// well as a running copy, including a completed stage awaiting its source re-read.
    pub fn stop_java_import_for_exit(&mut self) {
        self.stop_previous_java_copy();
        self.java_engines = None;
        self.java_preview = None;
        self.java_plan = None;
        self.java_request += 1;
    }

    /// A legacy layout migration writes both files. Defer it as a unit when closing
    /// during a cancelled import, rather than modifying settings on an aborted batch.
    pub fn layout_upgrade_pending(&self) -> bool { self.layouts_unsaved.get() }
    pub(super) fn stop_previous_java_copy(&mut self) {
        if let Some(copy) = self.java_copy.take() { copy.cancel.store(true, Ordering::Release); }
        self.java_engine_files = None;
    }

    /// Keeps a read Java configuration as the preview the user is looking at (replacing any
    /// earlier one) and describes what importing it would do. Nothing is written.
    pub fn preview_java_import(&mut self, candidate: Candidate) -> ImportPreviewView {
        let prepared = Self::prepare_java_import(candidate, self.resources.store(), self.initial_java_configs());
        self.preview_prepared_java_import(prepared)
    }

    pub fn preview_prepared_java_import(&mut self, prepared: PreparedJavaImport) -> ImportPreviewView {
        self.java_request += 1;
        let PreparedJavaImport { mut candidate, plan } = prepared;
        candidate.mapped.settle_theme_folders(&self.storage);
        self.java_engines = None;
        self.stop_previous_java_copy();
        self.next_preview += 1;
        let id = self.next_preview;
        let engine_copy_bytes = plan.as_ref().ok().filter(|p| !p.is_empty()).map(|p| p.bytes);
        let engine_copy_error = plan.as_ref().err().map(|e| sanitize(&e.to_string()));
        let mut engines = candidate.engines_after(&[]);
        let analysis_files = candidate.engine_files.describe(&mut engines, plan.as_ref().ok());
        // Keep the credential switches available even though those files are not yet in scope.
        for (view, original) in engines.iter_mut().zip(&candidate.engines) {
            view.status = original.status;
            view.reason = original.reason;
        }
        self.java_plan = Some(plan);
        self.java_file_revision = None;
        let view = ImportPreviewView {
            id,
            config_file: candidate.config_file.to_string_lossy().into_owned(),
            persist_file: candidate
                .persist_file
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            program_dir: candidate
                .source
                .program_dir
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            program_dir_for_credentials: candidate.program_dir_for_credentials,
            // As confirming every credential would import them; the report shows the choice made.
            items: candidate.items_after(&candidate.credential_engines(), true, true),
            engines,
            commentary_credential: candidate.commentary_credential.clone(),
            analysis_ssh_credential: candidate.analysis_ssh_credential(),
            contribution_credential: candidate.contribution_credential(),
            quick_link_credential: candidate.mapped.quick_link_credential,
            cloud_credentials: candidate.cloud_credentials.clone(),
            replaces: self.java_import_preview_replaces(&candidate),
            replaced_themes: crate::appearance::replaced_themes(&self.storage, &candidate.mapped.themes),
            // As choosing the slots would import them; the report shows the choice made.
            recovery: slots::after(&candidate.slots, true),
            engine_copy_bytes,
            engine_copy_error,
            analysis_files,
            program_dir_refused: candidate.source.refused_program_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
        };
        self.java_preview = Some((id, candidate));
        view
    }

    /// Non-secret plan for the adapter's independently confirmed API-key copy. A stale preview
    /// exposes nothing and cannot authorize a credential read.
    pub fn java_commentary_import(&self, preview: u64) -> Option<(crate::java_import::JavaSource, crate::api::ImportCommentaryCredential)> {
        let (id, candidate) = self.java_preview.as_ref()?;
        if *id != preview { return None; }
        Some((candidate.source.clone(), candidate.commentary_credential.clone()?))
    }

    /// Non-secret cloud source-read plan. Each credential still needs separate adapter consent;
    /// a stale preview cannot authorize a source or native-store credential read.
    pub fn java_cloud_import(&self, preview: u64) -> Option<(crate::java_import::JavaSource, crate::cloud::CloudSettings, crate::java_import::CloudImportCredentials)> {
        let (id, candidate) = self.java_preview.as_ref()?;
        if *id != preview { return None; }
        Some((candidate.source.clone(), candidate.mapped.cloud.clone()?, candidate.cloud_credentials.clone()?))
    }

    /// Stages effective preferences only after the shell's independently confirmed credential
    /// persistence. This changes the prospective atomic import, never live settings or secrets.
    pub fn stage_java_cloud_preferences(&mut self, preview: u64, remember_token: bool, remember_password: bool) -> bool {
        let Some((id, candidate)) = &mut self.java_preview else { return false; };
        if *id != preview { return false; }
        let Some(settings) = &mut candidate.mapped.cloud else { return false; };
        settings.remember_token = remember_token;
        settings.remember_password = remember_password;
        true
    }

    /// The SSH passwords preview `preview` would bring over, by account, for the adapter to
    /// remember once the import is applied: those of the engines in `copy_credentials`, 精析设置's
    /// 远程引擎 when `analysis` and 跑谱贡献's 远程SSH when `contribution`. A stale preview gives
    /// nothing.
    pub fn java_ssh_passwords(&self, preview: u64, copy_credentials: &[u32], analysis: bool, contribution: bool) -> Vec<(String, String)> {
        match &self.java_preview {
            Some((id, candidate)) if *id == preview => candidate.ssh_passwords(copy_credentials, analysis, contribution),
            _ => Vec::new(),
        }
    }

    /// The 跑谱贡献 account, password and custom command preview `preview` would bring over when
    /// `copy` is confirmed, for the adapter to keep in the credential storage. A stale preview
    /// gives nothing.
    pub fn java_contribution_credentials(&self, preview: u64, copy: bool) -> Option<crate::java_import::ContributionCredentials> {
        match &self.java_preview {
            Some((id, candidate)) if *id == preview => candidate.contribution_credentials(copy),
            _ => None,
        }
    }

    /// Called only after a separately confirmed Java credential was written to the native store.
    /// Imported settings may legitimately have a blank model, so this changes no connection data.
    pub fn remember_imported_commentary_key(&mut self) -> Result<(), ApiError> {
        self.commit_config(|config| config.commentary.remember_api_key = true)
    }

    /// An allowed iKataGo password moves to the credential store by the command finally saved:
    /// where that names no user, or could not be recognized or started with it, nothing is written.
    fn check_passwords(&self, candidate: &Candidate, copy_credentials: &[u32], staged: Option<&Staged>) -> Result<(), ApiError> {
        let files = candidate.engine_files.of(&Self::kept_engines(candidate, copy_credentials));
        match files.password_blocked(staged.map(Staged::plan), self.engines.roots()) {
            Some(reason) => Err(ApiError::new(ErrorKind::InvalidArgument, reason)),
            None => Ok(()),
        }
    }

    /// The refusal [`Self::apply_java_import`] would give for a password that could not be kept,
    /// for the adapter to ask before it stores any credential of the import.
    pub fn check_java_import_passwords(&self, preview: u64, copy_credentials: &[u32]) -> Result<(), ApiError> {
        let Some((_, candidate)) = self.java_preview.as_ref().filter(|(id, _)| *id == preview) else { return Ok(()) };
        self.check_passwords(candidate, copy_credentials, self.java_engine_files.as_ref().filter(|(id, _)| *id == preview).map(|(_, staged)| staged))
    }

    /// Imports preview `preview`. `copy_credentials` are the Java engine indexes whose credentials
    /// the user agreed to copy, `copy_contribution` the choice to copy the 跑谱贡献 account and
    /// `copy_quick_links` the choice to copy 快速启动 commands carrying credentials; `replace`
    /// confirms replacing settings chosen in this product; `recovery` is the choice to import the
    /// Java slots.
    /// `Ok(Err(key))` is a refusal with nothing changed; `Err` a failed write with nothing changed.
    pub fn apply_java_import(
        &mut self,
        preview: u64,
        copy_credentials: &[u32],
        copy_contribution: bool,
        copy_quick_links: bool,
        replace: bool,
        recovery: Option<&RecoveryImport>,
    ) -> Result<Result<ImportReportView, &'static str>, ApiError> {
        if (self.java_copy.is_some() && self.java_engine_files.is_none()) || self.java_preview.as_ref().is_none_or(|(id, _)| *id != preview) {
            return Ok(Err(IMPORT_STALE));
        }
        // Engine files copied for this preview; dropping them (a refusal, a failure) removes them.
        let staged = self.java_engine_files.take().filter(|(id, _)| *id == preview).map(|(_, staged)| staged);
        if self.java_copy.take().is_some_and(|copy| copy.cancel.load(Ordering::Acquire)) {
            return Ok(Err(IMPORT_COPY_STOPPED));
        }
        // Applying ends and restarts every engine: refused while Web 试下, a GMA hand or a running
        // contribution holds the foreground engine, as their own shutdown refusals are.
        if let Some(key) = self.foreground_lifecycle_held() {
            return Ok(Err(key));
        }
        let (id, candidate) = self.java_preview.take().expect("current preview checked above");
        if staged.as_ref().is_some_and(|s| !s.current_configs(&self.config) || !s.matches(&Self::kept_engines(&candidate, copy_credentials))) {
            self.java_preview = Some((id, candidate));
            return Ok(Err(IMPORT_STALE));
        }
        // Settings may have changed since the preview was made; checked for the credentials
        // actually chosen, as they decide which engines are written.
        if !replace && (staged.as_ref().is_some_and(Staged::restores) || !self.java_import_replaces(&candidate, copy_credentials).is_empty()) {
            self.java_preview = Some((id, candidate));
            return Ok(Err(IMPORT_NEEDS_REPLACE));
        }
        if let Err(refused) = self.check_passwords(&candidate, copy_credentials, staged.as_ref()) {
            self.java_preview = Some((id, candidate));
            return Err(refused);
        }
        // The copied engine files go in place first: the engine commands name where they are.
        let copied = match staged.map(|staged| staged.commit(self.resources.store(), self.resources.catalog())).transpose() {
            Ok(copied) => copied,
            Err(e) => {
                self.java_preview = Some((id, candidate));
                return Err(ApiError::new(ErrorKind::Io, format!("putting the copied engine files in place failed: {e}")));
            }
        };
        let mapped = match &copied {
            Some(copied) => {
                let mut mapped = candidate.mapped.clone();
                for m in mapped.engines.iter_mut().flatten() {
                    if let Some(command) = copied.rewrite(m.java_index, &m.profile.command) {
                        m.profile.command = command;
                    }
                }
                if let Some(command) = mapped.analysis_command.as_deref().and_then(|c| copied.rewrite(engine_files::ANALYSIS_COMMAND, c)) {
                    mapped.analysis_command = Some(command);
                }
                // A remembered 引擎对战 side names its engine by command (and name): it follows that
                // engine's copy, so the side still finds the engine.
                let original = &candidate.mapped;
                for side in mapped.matches.iter_mut() {
                    let Some(name_field) = side.field.strip_suffix(".commands").map(|s| format!("{s}.name")) else { continue };
                    let Some(command) = side.value.as_str() else { continue };
                    let name = original.matches.iter().find(|v| v.field == name_field).and_then(|v| v.value.as_str());
                    let same_command = || original.engines.iter().flatten().filter(|m| m.profile.command == command);
                    let engine = same_command().find(|m| Some(m.profile.name.as_str()) == name).or_else(|| same_command().next());
                    if let Some(rewritten) = engine.and_then(|m| copied.rewrite(m.java_index, command)) {
                        side.value = rewritten.into();
                    }
                }
                std::borrow::Cow::Owned(mapped)
            }
            None => std::borrow::Cow::Borrowed(&candidate.mapped),
        };
        let (mut config, persisted) =
            mapped.apply(&self.config, &self.persisted, copy_credentials, copy_contribution, copy_quick_links, self.active_language);
        let receipt = copied.as_ref().map(|c| c.receipt.as_str());
        super::importing_engines::conflicts::record_full(&mut config.engine, &self.config.engine.java_origins, &candidate, self.engines.roots(), receipt);
        if candidate.mapped.analysis_command.is_some() {
            config.engine.java_analysis_receipt = receipt.map(str::to_owned);
        }
        // The report names the copied engines with the commands they now have.
        // One that still names an original (a certificate) keeps depending on the Java folders.
        let all_copied = |index| copied.as_ref().is_some_and(|c| c.copied(index) && !c.keeps_originals(index));
        let copied_commands: Vec<(usize, String, bool)> = match &copied {
            Some(copied) => mapped.engines.iter().flatten().filter(|m| copied.copied(m.java_index))
                .map(|m| (m.java_index, sanitize(&m.profile.command), all_copied(m.java_index))).collect(),
            None => Vec::new(),
        };
        let analysis_java_files = if all_copied(engine_files::ANALYSIS_COMMAND) {
            JavaEngineFiles::Copied
        } else if candidate.engine_files.uses_java_folders(engine_files::ANALYSIS_COMMAND) {
            JavaEngineFiles::InJavaFolders
        } else {
            JavaEngineFiles::Elsewhere
        };
        drop(mapped);
        let images = match crate::appearance::capture_external_images(&self.storage, &mut config.appearance, Some(&mut config.appearance_defaults)) {
            Ok(images) => images,
            Err(e) => {
                self.java_preview = Some((id, candidate));
                return Err(ApiError::new(ErrorKind::Io, format!("importing appearance images failed: {e}")));
            }
        };
        let models = match crate::strength::copy_java_models(
            &candidate.source.config_dir.join("strength-models"),
            &self.strength_dir("strength-models"),
        ) {
            Ok(models) => models,
            Err(e) => {
                self.java_preview = Some((id, candidate));
                return Err(ApiError::new(ErrorKind::Io, format!("importing the strength models failed: {e}")));
            }
        };
        let themes = match crate::appearance::install_themes(&self.storage, &candidate.mapped.themes) {
            Ok(themes) => themes,
            Err(e) => {
                self.java_preview = Some((id, candidate));
                return Err(ApiError::new(ErrorKind::Io, format!("importing the theme folders failed: {e}")));
            }
        };
        // The theme the import selects shows, though deleting it once hid it.
        let shown = match crate::appearance::show_hidden_theme(&self.storage, &config.appearance.theme) {
            Ok(shown) => shown,
            Err(e) => {
                self.java_preview = Some((id, candidate));
                return Err(ApiError::new(ErrorKind::Io, format!("showing the imported theme failed: {e}")));
            }
        };
        // After "重置界面位置" the persist file stays deleted until the next start
        // (`Config.deletePersist`), except for what the user imports: each import is written over
        // what earlier imports of this session wrote there (the defaults at first), without the
        // placement that was reset.
        let persist_write = match &self.persist_reset {
            Some(written) => {
                let imported = candidate.mapped.persisted_after(written);
                (imported != *written).then_some(imported)
            }
            None => (persisted != self.persisted).then(|| persisted.clone()),
        };
        let chosen: Vec<&slots::JavaSlot> = match recovery {
            Some(_) => candidate.slots.iter().filter(|s| s.importable()).collect(),
            None => Vec::new(),
        };
        let auto_name = recovery.map_or("", |r| r.auto_slot_name.as_str());
        let metas: Vec<_> = chosen.iter().map(|s| s.meta(auto_name)).collect();
        let writes: Vec<SlotWrite> = chosen
            .iter()
            .zip(&metas)
            .map(|(s, meta)| SlotWrite {
                meta: meta.clone(),
                sgf: s.record.as_deref().unwrap_or_default(),
                png: s.png.as_deref(),
            })
            .collect();
        let added = match self.recovery.append_all(&writes) {
            Ok(n) => n,
            Err(e) => {
                self.java_preview = Some((id, candidate));
                return Err(ApiError::new(
                    ErrorKind::Io,
                    format!("importing the saved games failed: {e}"),
                ));
            }
        };
        // Passwords copied into iKataGo commands move to the credential store before the imported
        // settings are written: the settings file never holds them.
        let moved = crate::engine::ikatago::migrate(&mut config, self.engines.ikatago_passwords());
        // An engine imported again as another engine is no longer the analysis command's entry.
        let untied = self.analysis_source_untie(&mut config);
        let items = candidate.items_after(copy_credentials, copy_contribution, copy_quick_links);
        let imported = |target| items.iter().any(|i| i.status == ImportStatus::Imported && i.target == Some(target));
        let rules = imported(ImportTarget::KataRules) || imported(ImportTarget::AutoLoadKataRules);
        config.imported_in_guide(OnboardingSource::Full, |config| GuideImport {
            engine_ids: if candidate.mapped.engines.is_some() {
                config.engine.engines.iter().map(|e| e.id.clone()).collect()
            } else {
                Vec::new()
            },
            // A stored rule string alone does not select 不指定 when auto-load was already off.
            rules: rules && (candidate.mapped.auto_load_kata_rules.is_some() || config.engine.auto_load_kata_rules),
            rules_configured: rules,
            graph: candidate.mapped.display.iter().any(|v| matches!(v.field, "winrateLine" | "scoreLeadLine")),
            perspective: imported(ImportTarget::WinrateAlwaysBlack),
        });
        let saved = if copied.is_some() {
            self.write_settings_locked(&config, persist_write.as_ref())
        } else {
            self.save_settings_files(&config, persist_write.as_ref())
        };
        if let Err(e) = saved {
            // Nothing changed; the same preview can be tried again. The store gets back what it
            // held, so the entries in force start as before.
            moved.undo(self.engines.ikatago_passwords());
            if added > 0 {
                self.recovery.remove_last(added);
            }
            self.java_preview = Some((id, candidate));
            return Err(e);
        }
        if let (Some(written), Some(imported)) = (self.persist_reset.as_mut(), persist_write) {
            *written = imported;
        }
        images.keep();
        models.keep();
        self.java_plan = None;
        let mut engines = candidate.engines_after(copy_credentials);
        let analysis_files = if let Some(mut copied) = copied {
            copied.complete_configs(&config);
            let files = copied.describe(&mut engines);
            copied.keep();
            files
        } else {
            candidate.engine_files.describe(&mut engines, None)
        };
        if themes.keep() | shown.keep() {
            self.theme_files_revision = self.theme_files_revision.wrapping_add(1);
        }
        self.strength_reload_models();

        let previous_analysis = self.config.engine.analysis.clone();
        let previous_update = self.config.update;
        self.config = config;
        self.refresh_probe_exclusions();
        if untied {
            self.analysis_source_untied();
        }
        self.reload_appearance_theme();
        self.logging_replaced();
        self.readboard_settings_changed();
        self.update_settings_replaced(previous_update);
        self.sync_route_proxy();
        self.persisted = persisted;
        self.analysis_settings_changed(&previous_analysis);
        self.engines.set_pv_visits(self.config.display.pv_visits != PvVisitsMode::Off);
        // The imported engine list, start-up choice and Kata形势 take over, as after a start
        // (none starts while the first-use guide is in progress: its end starts them).
        self.estimate = super::information::EstimateSession::starting(self.config.display.kata_estimate);
        // 超级鹰眼 and Kata形势 imported as shown stay off on a record whose 棋类 cannot use them.
        self.end_unavailable_features();
        self.shutdown_engines(EngineScope::All);
        self.start_engines_outside_guide();
        self.quick_start_untied();

        for e in engines.iter_mut().filter(|e| e.status == ImportStatus::Imported) {
            if let Some((_, command, all)) = copied_commands.iter().find(|(i, ..)| *i == e.index as usize) {
                if *all { e.java_files = JavaEngineFiles::Copied; }
                e.command = command.clone();
            }
        }
        self.java_rules_imported = Some(rules);
        let recovery = slots::after(&candidate.slots, recovery.is_some());
        Ok(Ok(ImportReportView {
            config_file: candidate.config_file.to_string_lossy().into_owned(),
            items,
            engines,
            analysis_java_files,
            analysis_files,
            restart_required: self.config.ui.language.resolve(self.system_language) != self.active_language
                || self.config.appearance.frame_font_size != self.active_frame_font_size,
            recovery,
        }))
    }

    pub(super) fn log_java_configs<'a>(&mut self, files: impl Iterator<Item = &'a crate::api::ImportFileView>) {
        let mut logged = std::collections::BTreeSet::new();
        for history in files.filter_map(|file| file.config.as_ref()) {
            if !logged.insert(&history.identity) { continue; }
            for version in &history.versions {
                let users: Vec<_> = version.users.iter().map(|u| if u.is_empty() { "analysis" } else { u.as_str() }).collect();
                self.log(false, format!("Java config {:?}: {}; users {}", version.change, version.path, users.join(", ")));
            }
        }
    }

    /// Where each file of an imported command is used from now on.
    pub(super) fn log_java_files(&mut self, prefix: &str, files: &[crate::api::ImportFileView]) {
        for file in files {
            self.log(false, format!("{prefix}: {:?} {} -> {}", file.kind, file.source, file.destination.as_deref().unwrap_or("original")));
        }
    }

    /// Writes an import's report to the log (帮助 > 诊断与日志): the totals, then what happened to
    /// each Java setting, engine and saved game; the report window shows only what needs the
    /// user's attention. The adapter calls it with the report as the user gets it, once the
    /// credentials it copies are settled, so the log and the report say the same.
    pub fn log_java_import(&mut self, report: &ImportReportView) {
        let ImportReportView { items, engines, recovery, .. } = report;
        let count = |s: ImportStatus| items.iter().filter(|i| i.status == s).count();
        self.log(
            false,
            format!(
                "java import from {}: {} imported, {} incompatible, {} not migrated; engines {} of {}; saved games {} of {}",
                std::path::Path::new(&report.config_file).parent().unwrap_or(std::path::Path::new("")).display(),
                count(ImportStatus::Imported),
                count(ImportStatus::Incompatible),
                count(ImportStatus::NotMigrated),
                engines.iter().filter(|e| e.status == ImportStatus::Imported).count(),
                engines.len(),
                recovery.iter().filter(|s| s.status == ImportStatus::Imported).count(),
                recovery.len(),
            ),
        );
        for i in items {
            let mut line = format!("java import item {}: {:?}", i.key, i.status);
            if let Some(target) = i.target { line += &format!(", target {target:?}"); }
            if let Some(reason) = i.reason { line += &format!(", reason {reason:?}"); }
            if let Some(value) = &i.value { line += &format!(", value {value}"); }
            if let Some(detail) = &i.detail { line += &format!(", detail {detail}"); }
            self.log(false, line);
        }
        for e in engines {
            let prefix = format!("java import engine {}", e.index + 1);
            let mut line = format!("{prefix} {}: {:?}", e.name, e.status);
            if e.java_files != JavaEngineFiles::Elsewhere { line += &format!(", files {:?}", e.java_files); }
            if e.java_app_missing { line += ", missing from a LizzieYzy Next (Java) app"; }
            if let Some(reason) = e.reason { line += &format!(", reason {reason:?}"); }
            if !e.problems.is_empty() { line += &format!(", problems {:?}", e.problems); }
            if !e.unmigrated_fields.is_empty() { line += &format!(", not migrated {}", e.unmigrated_fields.join(" ")); }
            if !e.incompatible_fields.is_empty() { line += &format!(", incompatible {}", e.incompatible_fields.join(" ")); }
            self.log(false, line);
            self.log_java_files(&prefix, &e.files);
        }
        self.log_java_configs(engines.iter().flat_map(|engine| &engine.files).chain(&report.analysis_files));
        if report.analysis_java_files != JavaEngineFiles::Elsewhere {
            self.log(false, format!("java import analysis command: files {:?}", report.analysis_java_files));
        }
        self.log_java_files("java import analysis command", &report.analysis_files);
        for s in recovery {
            let mut line = format!("java import saved game {} {} {}: {:?}", s.key, s.name, s.time, s.status);
            if let Some(reason) = s.reason { line += &format!(", reason {reason:?}"); }
            if let Some(detail) = &s.detail { line += &format!(", detail {detail}"); }
            self.log(false, line);
        }
    }

    /// Settings of this product the candidate would change with the credentials in
    /// `copy_credentials` (see [`crate::java_import::Mapped::replaces`]), and this product's
    /// themes its theme folders would replace. While the first-use guide has not passed its import
    /// step, the settings written so far hold nothing of the user's to protect.
    fn java_import_replaces(&self, candidate: &Candidate, copy_credentials: &[u32]) -> Vec<crate::api::ImportTarget> {
        let has_settings = self.storage.config_file.exists() && !self.config.onboarding.before_engine();
        let mut out = candidate.mapped.replaces(&self.config, &self.persisted, has_settings, copy_credentials, self.active_language);
        if !crate::appearance::replaced_themes(&self.storage, &candidate.mapped.themes).is_empty() {
            out.push(crate::api::ImportTarget::Themes);
        }
        out
    }

    /// What the preview offers to replace: the credentials are chosen after it, so everything
    /// copying none or all of them would replace (any other choice keeps a subset of the
    /// engines, so it changes the same settings).
    fn java_import_preview_replaces(&self, candidate: &Candidate) -> Vec<crate::api::ImportTarget> {
        let mut out = self.java_import_replaces(candidate, &candidate.credential_engines());
        for target in self.java_import_replaces(candidate, &[]) {
            if !out.contains(&target) {
                out.push(target);
            }
        }
        out
    }
}
