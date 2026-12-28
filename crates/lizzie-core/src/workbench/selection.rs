//! A foreground choice belongs to one instance, not to every launch of its saved entry.
//! Move its unfinished work to a replacement only while continuing the same choice.

use super::Workbench;
use crate::engine::runtime::InstanceId;

/// A normal switch remembers the entry after the first sync. A remote-compute switch
/// also preloads analysis once the engine holds the current position, which may have
/// changed during that sync. A temporary seat does neither.
pub(super) struct Selection {
    remember: bool,
    preload: bool,
}

impl Selection {
    pub(super) const TEMPORARY: Self = Self { remember: false, preload: false };
    pub(super) const ENGINE: Self = Self { remember: true, preload: false };
    pub(super) const REMOTE_COMPUTE: Self = Self { remember: true, preload: true };
}

impl Workbench {
    pub(super) fn install_foreground(&mut self, instance: InstanceId, keep: bool, choice: Selection) {
        self.engines.set_foreground(Some(instance), keep);
        self.bind_selection(instance, choice);
    }

    pub(super) fn bind_selection(&mut self, instance: InstanceId, choice: Selection) {
        if choice.preload {
            self.refused_switch = None;
        }
        // Re-selecting the seated engine leaves the same switch in flight. Its pending
        // board sync still guards disconnection and owns the one analysis preload.
        if let Some((_, pending)) = self.selection.as_mut().filter(|(id, _)| *id == instance) {
            pending.remember |= choice.remember;
            pending.preload |= choice.preload;
        } else {
            self.selection = (choice.remember || choice.preload).then_some((instance, choice));
        }
    }

    /// Take before replacing a live instance or deciding whether to reconnect a failed
    /// one. If no replacement is admitted, dropping the choice ends it.
    pub(super) fn take_selection(&mut self, instance: InstanceId) -> Selection {
        self.selection
            .take_if(|(id, _)| *id == instance)
            .filter(|_| self.engines.unrestored(instance).is_none())
            .map_or(Selection::TEMPORARY, |(_, choice)| choice)
    }

    pub(super) fn activating_engine(&self) -> Option<InstanceId> {
        let (id, choice) = self.selection.as_ref()?;
        self.engines.foreground().filter(|fg| fg == id && choice.preload)
    }

    pub(super) fn settle_selection(&mut self) {
        // A reconnected instance can hold the board while its rules are still undecided.
        if self.selection.as_ref().is_some_and(|(id, _)| self.restart_restores(*id)) {
            return;
        }
        let Some((instance, choice)) = &mut self.selection else { return };
        let id = *instance;
        let refused = self.engines.sync_refused(id) && !self.engines.complete(id);
        if self.engines.foreground() != Some(id) || self.engines.unrestored(id).is_some() || refused {
            if choice.preload {
                self.refused_switch = Some(id);
            }
            self.selection = None;
            return;
        }
        if !self.engines.complete(id) {
            return;
        }
        let remember = std::mem::take(&mut choice.remember);
        let preload = choice.preload && self.engines.holds_wish(id);
        if !choice.preload || preload {
            self.selection = None;
        }
        if remember {
            let Some(profile) = self.engines.profile_of(id) else { return };
            let settings = &self.config.engine;
            if settings.last_engine.as_ref() != Some(&profile.id) && settings.index_of(&profile.id).is_some() {
                let entry = profile.id.clone();
                let _ = self.commit_config(|c| c.engine.last_engine = Some(entry));
            }
        }
        if preload {
            self.preload_analysis_engine();
        }
    }
}
