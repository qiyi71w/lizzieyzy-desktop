//! 帮助 › 诊断与日志: the saved diagnostic switches and the 完整日志 session
//! (`DiagnosticsDialog.applyCurrentPlan`, `startFullTraceFromUi`, `stopFullTraceFromUi`).

use super::Workbench;
use crate::api::{ApiError, ErrorKind};
use crate::diagnostics::{Diagnostics, LoggingSettings, TraceScope};

impl Workbench {
    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// 应用: 诊断记录, the modules and the scope preference take effect at once and are saved.
    /// A running 完整日志 session keeps its scopes.
    pub fn set_logging(&mut self, settings: LoggingSettings) -> Result<bool, ApiError> {
        let settings = settings.normalized();
        if settings == self.config.logging {
            return Ok(false);
        }
        let module = crate::diagnostics::DiagnosticModule::ReadBoardYike;
        let changed = settings.records(module) != self.config.logging.records(module);
        self.commit_config(|c| c.logging = settings.clone())?;
        self.engines.split_diagnostics();
        self.diagnostics.apply_and_record(&settings);
        if changed { self.readboard_policy(); }
        Ok(true)
    }

    /// The saved switches changed elsewhere (a Java import).
    pub(super) fn logging_replaced(&mut self) {
        self.engines.split_diagnostics();
        self.diagnostics.apply_and_record(&self.config.logging);
        self.readboard_policy();
    }

    /// 完整日志 on or off. Turning it on starts a session for `scopes` (none chosen means all,
    /// like the dialog), saving them as the preference first; without `scopes` the saved
    /// preference is used. A running session is left as it is: its scopes change only after it
    /// stops. Off ends the session (停止完整日志).
    pub fn set_full_trace(&mut self, enabled: bool, scopes: Option<Vec<TraceScope>>) -> Result<bool, ApiError> {
        if !enabled {
            if self.diagnostics.full_trace().contains(&TraceScope::EngineGtp) {
                self.engines.split_diagnostics();
            }
            let stopped = self.diagnostics.stop_full_trace();
            if stopped {
                self.log(false, crate::diagnostics::journal::Notice::TraceStopped);
            }
            return Ok(stopped);
        }
        if !self.diagnostics.full_trace().is_empty() {
            return Ok(false);
        }
        let scopes = match scopes {
            Some(chosen) => {
                let chosen = if chosen.is_empty() { TraceScope::ALL.to_vec() } else { chosen };
                let next = LoggingSettings { preferred_full_trace_scopes: chosen, ..self.config.logging.clone() };
                self.set_logging(next)?;
                self.config.logging.preferred_full_trace_scopes.clone()
            }
            None => self.config.logging.preferred_full_trace_scopes.clone(),
        };
        if scopes.is_empty() || scopes.contains(&TraceScope::EngineGtp) {
            self.engines.split_diagnostics();
        }
        self.diagnostics
            .start_full_trace(&scopes)
            .map_err(|e| ApiError::new(ErrorKind::Io, format!("full trace: {e}")))?;
        if scopes.is_empty() || scopes.contains(&TraceScope::ReadBoardYike) {
            self.readboard_link();
        }
        self.log(false, crate::diagnostics::journal::Notice::TraceStarted);
        Ok(true)
    }
}
