use super::*;
use std::sync::{Arc, Mutex};

// No general settings save can replace this file. The writer lock is acquired only
// outside the workbench; a newer write fences jobs not yet scheduled, even on exit.
#[derive(Default)]
pub(in crate::workbench) struct CapturePreferences {
    pub(super) settings: BoardCaptureSettings,
    writer: Arc<Mutex<u64>>,
    revision: u64,
    pending: Option<CaptureSave>,
    pub(super) failed: bool,
    pub(super) unsaved_denial: bool,
    closing: bool,
}

#[derive(Clone)]
pub struct CaptureSave {
    file: PathBuf,
    writer: Arc<Mutex<u64>>,
    revision: u64,
    settings: BoardCaptureSettings,
    target: Option<HelperId>,
    mode: Mode,
    session: u64,
}

impl CaptureSave {
    pub fn write(&self) -> std::io::Result<()> {
        let mut latest = self.writer.lock().unwrap();
        if self.revision <= *latest { return Ok(()); }
        *latest = self.revision;
        std::fs::create_dir_all(self.file.parent().unwrap())?;
        crate::formats::write_file_atomic(&self.file, &serde_json::to_vec(&self.settings)?)
    }
}

impl CapturePreferences {
    pub(in crate::workbench) fn load(storage: &crate::settings::Storage) -> Self {
        let settings = std::fs::read(storage.config_dir.join("board-capture.json")).ok()
            .and_then(|b| serde_json::from_slice::<BoardCaptureSettings>(&b).ok())
            .filter(|s| s.valid()).unwrap_or_default();
        Self { settings, ..Self::default() }
    }

    pub(super) fn saving(&self) -> bool { self.pending.is_some() }
}

impl Workbench {
    fn queue_capture(&mut self, settings: BoardCaptureSettings, mode: Mode, session: u64) {
        let prefs = &mut self.capture;
        prefs.revision += 1;
        prefs.failed = false;
        prefs.pending = Some(CaptureSave {
            file: self.storage.config_dir.join("board-capture.json"),
            writer: prefs.writer.clone(), revision: prefs.revision,
            settings, target: self.readboard.helper.as_ref().map(|h| h.id), mode, session,
        });
    }

    /// Snapshot only. The shell writes after releasing the workbench lock.
    pub fn capture_save(&self) -> Option<CaptureSave> {
        self.capture.pending.clone()
    }

    /// A new revocation always wins, even over an already running settings write.
    pub fn finish_capture_save(&mut self, save: CaptureSave, saved: bool) -> Option<CaptureSave> {
        if self.capture.closing || self.capture.revision != save.revision { return None; }
        self.capture.pending = None;
        self.capture.failed = !saved;
        if !saved { return None; }
        let same = self.readboard.helper.as_ref().map(|h| h.id) == save.target;
        if !same && self.capture.settings.consent != CaptureConsent::Allowed && save.settings.consent == CaptureConsent::Allowed {
            self.capture.settings.consent = CaptureConsent::Denied;
            self.capture.unsaved_denial = true;
            self.queue_capture(self.capture.settings, Mode::Off, 0);
            return self.capture_save();
        }
        let changed = self.capture.settings != save.settings;
        self.capture.settings = save.settings;
        self.capture.unsaved_denial = false;
        if changed {
            let mode = if !same {
                if save.settings.consent == CaptureConsent::Allowed { Mode::Normal } else { Mode::Off }
            } else if save.mode == Mode::All && !self.readboard.helper.as_ref().is_some_and(|h| h.history.view.session == save.session) {
                Mode::Normal
            } else { save.mode };
            self.send_capture(mode, save.settings);
        }
        None
    }

    /// Fence in-flight jobs and retry an unsaved refusal without relying on a general settings save.
    pub fn close_capture(&mut self) -> Option<CaptureSave> {
        self.capture.closing = true;
        if self.capture.saving() || self.capture.unsaved_denial {
            let mut settings = self.capture.pending.as_ref().map_or(self.capture.settings, |p| p.settings);
            if self.capture.settings.consent != CaptureConsent::Allowed && settings.consent == CaptureConsent::Allowed {
                settings = self.capture.settings;
            }
            self.queue_capture(settings, Mode::Off, 0);
            self.capture.pending.take()
        } else { None }
    }

    pub(super) fn capture_command(&mut self, connection: Option<String>, process: String, generation: u64, session: u64, action: CaptureAction)
        -> Result<CommandResult, crate::api::ApiError>
    {
        use CaptureAction::*;
        if self.capture.closing || self.readboard.kind != Some(HelperKind::Native) {
            return Ok(CommandResult::Unchanged);
        }
        let mut settings = self.capture.settings;
        // Refusal is a host preference, not a command to the instance that showed the prompt.
        if action == Revoke {
            settings.consent = CaptureConsent::Denied;
            self.capture.settings = settings;
            self.capture.unsaved_denial = true;
            self.send_capture(Mode::Off, settings);
            self.queue_capture(settings, Mode::Off, 0);
            return Ok(CommandResult::Done);
        }
        let Some(h) = self.readboard.helper.as_ref() else { return Ok(CommandResult::Unchanged) };
        let view = h.history.view;
        if self.capture.saving() || connection != Some(h.id.to_string())
            || process != h.logging.process_session_id().unwrap_or_default()
            || generation == 0 || generation != view.generation || view.clearing {
            return Ok(CommandResult::Unchanged);
        }
        let allowed = settings.consent == CaptureConsent::Allowed;
        let mode = match action {
            Dismiss if settings.consent == CaptureConsent::Ask => {
                settings.consent = CaptureConsent::Dismissed;
                Mode::Off
            }
            Allow if !allowed => {
                settings.consent = CaptureConsent::Allowed;
                Mode::Normal
            }
            Boost if allowed && view.state == crate::api::CaptureState::Normal && session != 0 && session == view.session => Mode::All,
            Normal if allowed => Mode::Normal,
            Clear => Mode::Clear,
            Limits { mib, days } => {
                settings.mib = mib;
                settings.days = days;
                if !settings.valid() { return Ok(CommandResult::Unchanged); }
                if !allowed || h.history.mode == Mode::Off { Mode::Off }
                else if view.boosted && session != 0 && session == view.session { Mode::All }
                else { Mode::Normal }
            }
            _ => return Ok(CommandResult::Unchanged),
        };
        if settings == self.capture.settings { self.send_capture(mode, settings); }
        else { self.queue_capture(settings, mode, session); }
        Ok(CommandResult::Done)
    }
}
