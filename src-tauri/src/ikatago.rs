//! iKataGo passwords ([`lizzie_core::engine::ikatago`]): kept by `--username` in the system
//! credential storage, apart from SSH passwords, or for this run only where the storage is
//! unavailable. They never reach the settings, the workbench view or the UI.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use lizzie_core::api::SshPasswordState;
use lizzie_core::engine::ikatago::{PasswordPort, StoreUnavailable};

use crate::secrets::{case_kept_account, Store};

const KIND: &str = "ikatago-password";

pub struct Adapter {
    store: Store,
    /// Passwords of this run, by user name, where the system storage could not keep them.
    session: Mutex<HashMap<String, String>>,
    /// User names with a staged password and the password they had before.
    staged: Mutex<HashMap<String, Option<String>>>,
}

impl Adapter {
    pub(crate) fn import_accounts(&self) -> crate::java_passwords::Layer<'_> {
        crate::java_passwords::Layer::lock(KIND, &self.store, &self.staged, &self.session)
    }
    pub fn new(store: Store) -> Arc<Adapter> {
        Arc::new(Adapter {
            store,
            session: Mutex::new(HashMap::new()),
            staged: Mutex::new(HashMap::new()),
        })
    }

    fn stored(&self, user_name: &str) -> Option<String> {
        self.store
            .read(KIND, &case_kept_account(user_name))
            .ok()
            .flatten()
            .filter(|p| !p.is_empty())
    }

    /// Where the password of `user_name` is kept.
    pub fn state(&self, user_name: &str) -> SshPasswordState {
        if self.session.lock().unwrap().contains_key(user_name) {
            SshPasswordState::Session
        } else if self.stored(user_name).is_some() {
            SshPasswordState::Stored
        } else {
            SshPasswordState::None
        }
    }

    /// A scanned password, kept until [`Self::settle`]: the first stage of a user name remembers
    /// the password to put back. An empty password (the field left blank) changes and stages
    /// nothing: the user name keeps the password it has.
    pub fn stage(&self, user_name: &str, password: &str) -> SshPasswordState {
        if password.is_empty() {
            return self.state(user_name);
        }
        let previous = self.read(user_name);
        self.staged
            .lock()
            .unwrap()
            .entry(user_name.to_string())
            .or_insert(previous);
        self.scan_write(user_name, password)
    }

    /// Ends a stage of `user_name`: `keep` once the engine list was saved, else the previous
    /// password comes back.
    pub fn settle(&self, user_name: &str, keep: bool) -> SshPasswordState {
        let staged = self.staged.lock().unwrap().remove(user_name);
        if let (Some(previous), false) = (staged, keep) {
            self.scan_write(user_name, previous.as_deref().unwrap_or(""));
        }
        self.state(user_name)
    }

    /// The application ends: every password still staged (scanned into a draft no save
    /// confirmed) is put back as it was, so the next run reads what was remembered before.
    pub fn unstage_all(&self) {
        let staged: Vec<_> = self.staged.lock().unwrap().drain().collect();
        for (user_name, previous) in staged {
            self.scan_write(&user_name, previous.as_deref().unwrap_or(""));
        }
    }
}

impl PasswordPort for Adapter {
    fn read(&self, user_name: &str) -> Option<String> {
        if let Some(password) = self.session.lock().unwrap().get(user_name) {
            return Some(password.clone());
        }
        self.stored(user_name)
    }

    fn scan_write(&self, user_name: &str, password: &str) -> SshPasswordState {
        let mut session = self.session.lock().unwrap();
        session.remove(user_name);
        let account = case_kept_account(user_name);
        if password.is_empty() {
            let _ = self.store.delete(KIND, &account);
            return SshPasswordState::None;
        }
        match self.store.write(KIND, &account, password) {
            Ok(()) => SshPasswordState::Stored,
            Err(_) => {
                session.insert(user_name.to_string(), password.to_string());
                SshPasswordState::Session
            }
        }
    }

    fn migration_write(&self, user_name: &str, password: &str) -> Result<Option<String>, StoreUnavailable> {
        let account = case_kept_account(user_name);
        // What the storage held, to put back; one it cannot read is not overwritten.
        let previous = self.store.read(KIND, &account).map_err(|_| StoreUnavailable)?;
        self.store.write(KIND, &account, password).map_err(|_| StoreUnavailable)?;
        Ok(previous.filter(|p| !p.is_empty()))
    }

    fn migration_undo(&self, user_name: &str, previous: Option<&str>) {
        let account = case_kept_account(user_name);
        let _ = match previous {
            Some(password) => self.store.write(KIND, &account, password),
            None => self.store.delete(KIND, &account),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::Vault;

    const APP: &str = "ikatago-test";

    fn adapter(vault: Option<Vault>) -> Arc<Adapter> {
        Adapter::new(Store::memory(APP, vault))
    }

    #[test]
    fn a_scanned_password_is_kept_on_save_and_the_previous_one_comes_back_on_cancel() {
        let vault = Vault::default();
        let ikatago = adapter(Some(vault.clone()));
        assert_eq!(ikatago.scan_write("alice", "first"), SshPasswordState::Stored);

        // Cancelled: the scan's password is used meanwhile, then the previous one comes back.
        assert_eq!(ikatago.stage("alice", "second"), SshPasswordState::Stored);
        assert_eq!(ikatago.read("alice").as_deref(), Some("second"));
        // A second scan before the save keeps the first previous password to put back.
        ikatago.stage("alice", "third");
        assert_eq!(ikatago.settle("alice", false), SshPasswordState::Stored);
        assert_eq!(ikatago.read("alice").as_deref(), Some("first"));

        // Saved: the scan's password stays.
        ikatago.stage("alice", "fourth");
        assert_eq!(ikatago.settle("alice", true), SshPasswordState::Stored);
        assert_eq!(ikatago.read("alice").as_deref(), Some("fourth"));
        // The next run reads it from the storage.
        assert_eq!(adapter(Some(vault)).read("alice").as_deref(), Some("fourth"));

        // A user name without a password before has none again after a cancel.
        ikatago.stage("bob", "new");
        assert_eq!(ikatago.settle("bob", false), SshPasswordState::None);
        assert_eq!(ikatago.read("bob"), None);
    }

    #[test]
    fn without_the_storage_a_scan_is_kept_for_this_run_only_and_a_migration_fails() {
        let ikatago = adapter(None);
        assert_eq!(ikatago.stage("alice", "secret"), SshPasswordState::Session);
        assert_eq!(ikatago.settle("alice", true), SshPasswordState::Session);
        assert_eq!(ikatago.read("alice").as_deref(), Some("secret"));
        // Nothing reached a store the next run could read.
        assert_eq!(adapter(None).read("alice"), None);

        // A migration writes to the storage only: it fails and leaves this run's passwords alone.
        assert_eq!(ikatago.migration_write("bob", "moved"), Err(StoreUnavailable));
        assert_eq!(ikatago.read("bob"), None);
        assert_eq!(ikatago.state("bob"), SshPasswordState::None);
        assert_eq!(ikatago.migration_write("alice", "moved"), Err(StoreUnavailable));
        assert_eq!(ikatago.read("alice").as_deref(), Some("secret"));
    }

    #[test]
    fn a_migration_writes_to_the_storage_and_its_undo_puts_back_what_it_held() {
        let vault = Vault::default();
        assert_eq!(adapter(Some(vault.clone())).migration_write("alice", "moved"), Ok(None));
        let next_run = adapter(Some(vault.clone()));
        assert_eq!(next_run.read("alice").as_deref(), Some("moved"));
        assert_eq!(next_run.state("alice"), SshPasswordState::Stored);

        // Undone (the settings could not be written): the storage holds what it held before.
        let ikatago = adapter(Some(vault.clone()));
        let previous = ikatago.migration_write("alice", "newer").unwrap();
        assert_eq!(previous.as_deref(), Some("moved"));
        ikatago.migration_undo("alice", previous.as_deref());
        assert_eq!(adapter(Some(vault.clone())).read("alice").as_deref(), Some("moved"));
        let previous = ikatago.migration_write("bob", "first").unwrap();
        ikatago.migration_undo("bob", previous.as_deref());
        assert_eq!(adapter(Some(vault.clone())).read("bob"), None);

        // This run's password of a user name stays through a migration and its undo.
        let unavailable = adapter(None);
        unavailable.stage("carol", "session-only");
        assert_eq!(unavailable.migration_write("carol", "moved"), Err(StoreUnavailable));
        unavailable.migration_undo("carol", None);
        assert_eq!(unavailable.read("carol").as_deref(), Some("session-only"));
    }

    #[test]
    fn user_names_differing_only_in_case_keep_their_own_stored_passwords() {
        let vault = Vault::default();
        let ikatago = adapter(Some(vault.clone()));
        assert_eq!(ikatago.scan_write("Alice", "upper"), SshPasswordState::Stored);
        assert_eq!(ikatago.scan_write("alice", "lower"), SshPasswordState::Stored);
        // The storage lower-cases account names, as the platform stores do: the next run still
        // reads each user name's own.
        let next_run = adapter(Some(vault));
        assert_eq!(next_run.read("Alice").as_deref(), Some("upper"));
        assert_eq!(next_run.read("alice").as_deref(), Some("lower"));
    }

    #[test]
    fn a_scan_with_an_empty_password_leaves_the_saved_one_as_it_was() {
        for keep in [true, false] {
            let vault = Vault::default();
            let ikatago = adapter(Some(vault.clone()));
            ikatago.scan_write("alice", "saved");
            assert_eq!(ikatago.stage("alice", ""), SshPasswordState::Stored, "the result says where it is kept");
            ikatago.settle("alice", keep);
            assert_eq!(ikatago.read("alice").as_deref(), Some("saved"), "keep = {keep}");
            assert_eq!(adapter(Some(vault)).read("alice").as_deref(), Some("saved"), "keep = {keep}");
        }
    }

    /// What the normal exit path does to the adapter (`RunEvent::Exit` in `lib.rs`).
    fn quit(ikatago: &Adapter) {
        ikatago.unstage_all();
    }

    #[test]
    fn quitting_with_an_unsaved_scan_leaves_the_previous_password_for_the_next_run() {
        let vault = Vault::default();
        let ikatago = adapter(Some(vault.clone()));
        ikatago.scan_write("alice", "old");
        ikatago.stage("alice", "new");
        ikatago.stage("bob", "first");
        // The application's normal exit (`prepare_exit`) with no save in between.
        quit(&ikatago);
        let next_run = adapter(Some(vault.clone()));
        assert_eq!(next_run.read("alice").as_deref(), Some("old"));
        assert_eq!(next_run.read("bob"), None);

        // Saved before quitting: the scanned password stays.
        ikatago.stage("alice", "new");
        ikatago.settle("alice", true);
        quit(&ikatago);
        assert_eq!(adapter(Some(vault)).read("alice").as_deref(), Some("new"));
    }
}
