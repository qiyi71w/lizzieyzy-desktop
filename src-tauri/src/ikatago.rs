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
    /// the password to put back.
    pub fn stage(&self, user_name: &str, password: &str) -> SshPasswordState {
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

    fn migration_write(&self, user_name: &str, password: &str) -> Result<(), StoreUnavailable> {
        self.store
            .write(KIND, &case_kept_account(user_name), password)
            .map_err(|_| StoreUnavailable)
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
    fn a_migration_writes_to_the_storage() {
        let vault = Vault::default();
        assert_eq!(adapter(Some(vault.clone())).migration_write("alice", "moved"), Ok(()));
        let next_run = adapter(Some(vault));
        assert_eq!(next_run.read("alice").as_deref(), Some("moved"));
        assert_eq!(next_run.state("alice"), SshPasswordState::Stored);
    }

    #[test]
    fn user_names_differing_only_in_case_keep_their_own_stored_passwords() {
        let vault = Vault::default();
        let ikatago = adapter(Some(vault.clone()));
        assert_eq!(ikatago.scan_write("Alice", "upper"), SshPasswordState::Stored);
        assert_eq!(ikatago.scan_write("alice", "lower"), SshPasswordState::Stored);
        // The storage lower-cases account names, as the platform stores do: both entries remain,
        // and the next run reads each user name's own.
        assert_eq!(vault.lock().unwrap().len(), 2);
        let next_run = adapter(Some(vault));
        assert_eq!(next_run.read("Alice").as_deref(), Some("upper"));
        assert_eq!(next_run.read("alice").as_deref(), Some("lower"));
    }
}
