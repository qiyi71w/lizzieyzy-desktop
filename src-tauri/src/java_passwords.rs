//! Engine-only imports require durable storage. Hold the draft and session locks through
//! the settings write; a failed write must never promote a session password to disk.
use crate::{contribution, ikatago, ssh, secrets::{case_kept_account, Store}};
use lizzie_core::api::{ApiError, ErrorKind, JavaCredentialKind as Kind};
use lizzie_core::workbench::{JavaPasswordStore, PasswordSnapshot, PasswordWrite, Workbench, IMPORT_STALE};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(test)]
mod tests;

fn unavailable() -> ApiError { ApiError::new(ErrorKind::Unavailable, "product.jei_store") }

/// Before a full import is applied: the SSH and 跑谱贡献 credentials the user allowed are put in
/// place, so that the imported engines find them when they start. An import known to be refused
/// stores none: taking one back cannot restore a session password as such.
pub(crate) fn stage_full_import(workbench: &Mutex<Workbench>, ssh: &ssh::Adapter, contribution: &contribution::Adapter,
    preview: u64, engines: &[u32], analysis: bool, contribution_too: bool)
    -> Result<(ssh::StagedPasswords, contribution::StagedContribution), ApiError> {
    let (passwords, credentials) = {
        let wb = workbench.lock().unwrap();
        wb.check_java_import_passwords(preview, engines)?;
        (wb.java_ssh_passwords(preview, engines, analysis, contribution_too), wb.java_contribution_credentials(preview, contribution_too))
    };
    Ok((ssh.stage_import(passwords), contribution.stage_import(credentials)))
}

pub(crate) struct Layer<'a> {
    kind: &'static str,
    store: &'a Store,
    drafts: MutexGuard<'a, HashMap<String, Option<String>>>,
    session: MutexGuard<'a, HashMap<String, String>>,
}

impl<'a> Layer<'a> {
    pub(crate) fn lock(kind: &'static str, store: &'a Store, drafts: &'a Mutex<HashMap<String, Option<String>>>,
        session: &'a Mutex<HashMap<String, String>>) -> Self {
        Self { kind, store, drafts: drafts.lock().unwrap(), session: session.lock().unwrap() }
    }

    fn snapshot(&self, account: &str) -> Result<PasswordSnapshot, ApiError> {
        if self.drafts.contains_key(account) || !self.store.available() { return Err(unavailable()); }
        let stored = self.store.read(self.kind, &case_kept_account(account)).map_err(|_| unavailable())?;
        Ok(PasswordSnapshot { stored, session: self.session.get(account).cloned() })
    }

    fn restore(&self, account: &str, before: Option<&str>) -> std::io::Result<()> {
        match before {
            Some(value) => self.store.write(self.kind, account, value),
            None => self.store.delete(self.kind, account),
        }
    }
}

pub(crate) struct Accounts {
    ssh: Arc<ssh::Adapter>,
    ika: Arc<ikatago::Adapter>,
}

impl Accounts {
    pub(crate) fn new(ssh: Arc<ssh::Adapter>, ika: Arc<ikatago::Adapter>) -> Self { Self { ssh, ika } }

    fn layer(&self, kind: Kind) -> Layer<'_> {
        match kind { Kind::Ssh => self.ssh.import_accounts(), Kind::Ikatago => self.ika.import_accounts() }
    }
}

impl JavaPasswordStore for Accounts {
    fn snapshot(&self, kind: Kind, account: &str) -> Result<PasswordSnapshot, ApiError> {
        self.layer(kind).snapshot(account)
    }

    fn session_when_unreadable(&self, kind: Kind, account: &str) -> bool {
        let layer = self.layer(kind);
        !layer.drafts.contains_key(account) && layer.session.contains_key(account)
    }

    fn commit(&self, writes: &[PasswordWrite<'_>], save: &mut dyn FnMut() -> Result<(), ApiError>) -> Result<(), ApiError> {
        let mut ssh = self.layer(Kind::Ssh);
        let mut ika = self.layer(Kind::Ikatago);
        let layer = |kind| if kind == Kind::Ssh { &ssh } else { &ika };
        let mut unique = HashSet::new();
        let mut changes = Vec::new();
        for write in writes {
            let target = layer(write.kind);
            if target.snapshot(write.account)? != *write.before {
                return Err(ApiError::new(ErrorKind::InvalidArgument, IMPORT_STALE));
            }
            if unique.insert((write.kind, write.account)) && write.before.stored.as_deref() != Some(write.value) {
                changes.push((target, case_kept_account(write.account), write));
            }
        }
        let mut attempted = 0;
        let result = changes.iter().try_for_each(|(target, key, write)| {
            // Store::write verifies by reading back. Even an error can mean the put succeeded.
            attempted += 1;
            target.store.write(target.kind, key, write.value).map_err(|_| unavailable())
        }).and_then(|_| save());
        if let Err(error) = result {
            let mut failed = false;
            for (target, key, write) in changes[..attempted].iter().rev() {
                let previous = write.before.stored.as_deref();
                if let Ok(now) = target.store.read(target.kind, key) {
                    if now.as_deref() == previous { continue; }
                    if now.as_deref() != Some(write.value) { failed = true; continue; }
                }
                failed |= target.restore(key, previous).is_err();
            }
            return Err(if failed { ApiError::new(ErrorKind::Io, "product.jei_restore") } else { error });
        }
        // Until the settings are durable the session map was never changed, even transiently.
        for write in writes {
            let target = if write.kind == Kind::Ssh { &mut ssh } else { &mut ika };
            target.session.remove(write.account);
        }
        Ok(())
    }
}
