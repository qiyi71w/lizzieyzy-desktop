//! The UI gets account names and preview-scoped receipts, never password values.
use super::{Preview, Workbench, IMPORT_STALE};
use crate::api::{ApiError, CommandResult, ErrorKind, JavaCredentialConsent, JavaCredentialKind as Kind,
    JavaCredentialResult as Outcome, JavaCredentialView, JavaEngineChoice, JavaEngineRow};
use crate::engine::{ikatago, ssh::SshSettings};
use crate::java_import::EngineBatch;
use crate::settings::Config;
use std::collections::HashMap;

pub const UNAVAILABLE: &str = "product.jei_store";

/// Both layers are part of a credential's identity. A read failure is not absence.
#[derive(PartialEq)]
pub struct PasswordSnapshot {
    pub stored: Option<String>,
    pub session: Option<String>,
}

impl PasswordSnapshot {
    fn exists(&self) -> bool { self.stored.is_some() || self.session.is_some() }
}

pub struct PasswordWrite<'a> {
    pub kind: Kind,
    pub account: &'a str,
    pub value: &'a str,
    pub before: &'a PasswordSnapshot,
}

pub trait JavaPasswordStore: Send + Sync {
    fn snapshot(&self, kind: Kind, account: &str) -> Result<PasswordSnapshot, ApiError>;
    /// An adapter with an independent session cache may still know the active
    /// value's lifetime when persistent storage cannot be inspected.
    fn session_when_unreadable(&self, _kind: Kind, _account: &str) -> bool { false }
    /// Check every snapshot, stage the batch, then save while the accounts are still reserved.
    /// Restore both layers on any error, including failure of the settings write.
    fn commit(&self, writes: &[PasswordWrite<'_>], save: &mut dyn FnMut() -> Result<(), ApiError>) -> Result<(), ApiError>;
}

pub(super) struct Approval {
    choice: JavaEngineChoice,
    kind: Kind,
    before: PasswordSnapshot,
}

impl Approval {
    // Repair preserves source order. Only carry a receipt across an edit to another entry.
    pub(super) fn still_valid(&self, old: &EngineBatch, before: &[JavaEngineRow], batch: &EngineBatch,
        rows: &[JavaEngineRow], store: &dyn JavaPasswordStore) -> bool {
        let index = self.choice.index;
        let i = index as usize;
        let Some(row) = rows.get(i) else { return false };
        if batch.profiles[i].is_none() || batch.profiles[i] != old.profiles[i]
            || !batch.same_credentials(index, old, index) || !batch.same_local_origin(i, old, i)
            || row.credentials != before[i].credentials { return false; }
        if let Some(id) = &self.choice.replace_id {
            if !row.conflicts.iter().any(|c| !c.occupied && c.target_id.as_ref() == Some(id)) { return false; }
        }
        row.credentials.iter().find(|c| c.kind == self.kind && c.available).is_some_and(|view| {
            store.snapshot(self.kind, &view.account).is_ok_and(|current| current == self.before)
        })
    }
}

fn ssh_uses(ssh: &SshSettings, account: &str) -> bool {
    !ssh.use_key && ssh.account() == account
}

fn uses(command: &str, ssh: Option<&SshSettings>, credential: &JavaCredentialView) -> bool {
    match credential.kind {
        Kind::Ssh => ssh.is_some_and(|s| ssh_uses(s, &credential.account)),
        Kind::Ikatago => ikatago::parse(command).and_then(|c| c.user_name().map(|u| u.trim() == credential.account)).unwrap_or(false),
    }
}

fn impacts(config: &Config, batch: &EngineBatch, index: u32, view: &mut JavaCredentialView) {
    view.local = config.engine.engines.iter().enumerate().filter(|(_, p)| uses(&p.command, p.ssh.as_ref(), view))
        .map(|(i, p)| (i as u32 + 1, crate::java_import::shown_name(&p.name))).collect();
    view.batch = batch.rows.iter().filter(|r| r.index != index && batch.profiles[r.index as usize].is_some()
        && r.credentials.iter().any(|c| c.kind == view.kind && c.account == view.account)).map(|r| r.index).collect();
    let analysis = &config.analysis_engine;
    view.analysis = uses(&analysis.command, analysis.use_ssh.then_some(&analysis.ssh), view);
    let contribution = &config.contribution;
    view.contribution = view.kind == Kind::Ssh && contribution.remote && ssh_uses(&contribution.ssh, &view.account);
}

pub(super) fn describe(config: &Config, batch: &EngineBatch, rows: &mut [JavaEngineRow]) {
    for row in rows {
        for view in &mut row.credentials { impacts(config, batch, row.index, view); }
    }
}

/// A failed migration can leave an old password in a launch command. A later startup
/// would migrate that value over the newly authorized one. Change only the draft for
/// accounts we are about to write, including exact match-side references to old entries.
pub(super) fn use_shared_passwords(before: &Config, next: &mut Config, writes: &[PasswordWrite<'_>]) -> Result<(), &'static str> {
    if !writes.iter().any(|w| w.kind == Kind::Ikatago) { return Ok(()); }
    let saved = |line: &str, remote| {
        let Some(command) = ikatago::parse(line).filter(|c| !c.is_saved()) else { return Ok(None) };
        let Some(user) = command.user_name() else { return Ok(None) };
        let Some(write) = writes.iter().find(|w| w.kind == Kind::Ikatago && w.account == user.trim()) else { return Ok(None) };
        if !command.separable(remote) { return Err("product.jei_unsafeShared"); }
        Ok(Some((command.saved(), write.account)))
    };
    // Before grouping, replacements still occupy their original positions. A legacy
    // match without an entry id resolves by command, including the new file paths.
    for (old, entry) in before.engine.engines.iter().zip(&mut next.engine.engines) {
        let Some((saved, user)) = saved(&old.command, old.ssh.is_some())? else { continue };
        let linked = if entry.command == old.command {
            entry.command = saved;
            &entry.command
        } else if ikatago::parse(&entry.command).is_some_and(|c| c.is_saved() && c.user_name() == Some(user)) {
            &entry.command
        } else {
            &saved
        };
        for side in [&mut next.matches.first, &mut next.matches.second] {
            if side.commands == old.command { side.commands.clone_from(linked); }
        }
    }
    let analysis = &mut next.analysis_engine;
    if let Some((command, _)) = saved(&analysis.command, analysis.use_ssh)? { analysis.command = command; }
    Ok(())
}

impl Workbench {
    pub fn set_java_password_store(&mut self, store: std::sync::Arc<dyn JavaPasswordStore>) {
        self.java_password_store = Some(store);
    }

    pub fn check_java_credential(&mut self, id: u64, choice: JavaEngineChoice, kind: Kind) -> Result<CommandResult, ApiError> {
        let stale = || ApiError::new(ErrorKind::InvalidArgument, IMPORT_STALE);
        let preview = self.java_engines.as_mut().filter(|p| id == self.next_preview && p.current()
            && self.java_copy.is_none() && p.targets == self.config.engine.engines).ok_or_else(stale)?;
        let row = preview.plan.rows.get(choice.index as usize).filter(|r| r.index == choice.index
            && preview.batch.profiles[r.index as usize].is_some()).ok_or_else(stale)?;
        if let Some(target) = &choice.replace_id {
            if !row.conflicts.iter().any(|c| !c.occupied && c.target_id.as_ref() == Some(target)) { return Err(stale()); }
        }
        let view = row.credentials.iter().find(|c| c.kind == kind && c.available).ok_or_else(stale)?;
        preview.approvals.retain(|_, a| a.choice.index != choice.index || a.kind != kind);
        let store = self.java_password_store.as_ref().ok_or_else(|| ApiError::new(ErrorKind::Unavailable, UNAVAILABLE))?;
        let before = store.snapshot(kind, &view.account)?;
        let overwrite = before.exists();
        self.next_java_approval += 1;
        let token = self.next_java_approval;
        preview.approvals.insert(token, Approval { choice, kind, before });
        Ok(CommandResult::JavaCredentialChecked { token, overwrite })
    }

    pub fn revoke_java_credential(&mut self, id: u64, token: u64) {
        if let Some(p) = self.java_engines.as_mut().filter(|_| id == self.next_preview) { p.approvals.remove(&token); }
    }
}

impl Preview {
    pub(super) fn authorized<'a>(&'a self, config: &Config, selected: &[JavaEngineChoice], grants: &[JavaCredentialConsent])
        -> Result<Vec<PasswordWrite<'a>>, &'static str> {
        let mut writes = Vec::new();
        let mut accounts = HashMap::new();
        for grant in grants {
            let approval = self.approvals.get(&grant.token).ok_or(IMPORT_STALE)?;
            let index = approval.choice.index;
            if !selected.contains(&approval.choice) { return Err(IMPORT_STALE); }
            let kind = approval.kind;
            let view = self.plan.rows[index as usize].credentials.iter().find(|v| v.kind == kind).ok_or(IMPORT_STALE)?;
            let mut current = view.clone();
            impacts(config, &self.batch, index, &mut current);
            if current != *view { return Err(IMPORT_STALE); }
            if !grant.shared && (approval.before.exists() || !view.local.is_empty() || !view.batch.is_empty()
                || view.analysis || view.contribution) { return Err("product.jei_sharedRequired"); }
            let value = self.batch.passwords.get(&(index, kind)).ok_or(IMPORT_STALE)?;
            if let Some((previous, token)) = accounts.insert((kind, &view.account), (value, grant.token)) {
                if token == grant.token { return Err(IMPORT_STALE); }
                if previous != value { return Err("product.jei_different"); }
            }
            writes.push(PasswordWrite { kind, account: &view.account, before: &approval.before, value });
        }
        Ok(writes)
    }

    pub(super) fn report(&self, rows: &mut [JavaEngineRow], grants: &[JavaCredentialConsent], store: Option<&dyn JavaPasswordStore>) {
        for row in rows.iter_mut().filter(|r| r.skip.is_none()) {
            for view in &mut row.credentials {
                let copied = |index| grants.iter().any(|g| {
                    let a = &self.approvals[&g.token];
                    a.choice.index == index && a.kind == view.kind
                });
                view.result = Some(if copied(row.index) { Outcome::Copied }
                    else if view.batch.iter().copied().any(copied) { Outcome::Shared }
                    else { match store.and_then(|s| s.snapshot(view.kind, &view.account).ok()) {
                        Some(password) => match (password.session, password.stored) {
                            (Some(_), None) => Outcome::SessionOnly,
                            (Some(now), Some(saved)) if now != saved => Outcome::SessionOverride,
                            (_, Some(_)) => Outcome::Existing,
                            (None, None) => Outcome::Missing,
                        },
                        None if store.is_some_and(|s| s.session_when_unreadable(view.kind, &view.account)) => Outcome::SessionUnverified,
                        None => Outcome::Unavailable,
                    }});
            }
        }
    }
}
