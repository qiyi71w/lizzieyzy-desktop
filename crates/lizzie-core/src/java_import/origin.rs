//! What tells the entries of one Java engine list apart. Both kinds of import read it here,
//! before any path is resolved or repaired, so that each recognizes the other's entries.
use super::selection::{private, sensitive};
use super::*;
use crate::engine::ikatago;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// One entry as Java lists it, free of credentials.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// The Java id, where no other entry of the list has it.
    pub id: Option<String>,
    pub name: String,
    /// The command as Java wrote it, an iKataGo password only as its placeholder. `None` when it
    /// or the name holds a credential.
    pub original: Option<String>,
    /// Unlike that of every other entry of the list. `None` when the entry holds a credential
    /// that cannot be left out.
    pub fingerprint: Option<String>,
}

type Content = Option<[u8; 32]>;

/// The entry, and the content [`number`] makes its fingerprint from: every setting an edit in
/// Java can change, but not its id nor Java's startup choices.
pub(super) fn read(id: Option<String>, raw: &Map<String, Value>, profile: &EngineProfile) -> (Entry, Content) {
    let written = raw.get("command").map(shown).unwrap_or_default();
    let command = match ikatago::parse(&written) {
        Some(client) => client.separable(profile.ssh.is_some()).then(|| client.saved()),
        None => (!sensitive(&written)).then(|| written.trim().to_owned()),
    };
    let name = profile.name.trim();
    let original = command.filter(|_| sanitize(&profile.name) == profile.name);
    let content = original.as_ref().and_then(|command| {
        let ssh = match &profile.ssh {
            Some(ssh) => {
                let key = if ssh.use_key { ssh.key_path.as_str() } else { "" };
                if sensitive(&ssh.account()) || sensitive(key) || sensitive(&ssh.port)
                    || ssh.host.contains('@') || ssh.account().contains(char::is_control) { return None; }
                Some((&ssh.host, &ssh.port, &ssh.user, ssh.use_key, key))
            }
            None => None,
        };
        let gtp = profile.gtp_configuration.as_ref();
        if profile.cloud.is_some() || sensitive(&profile.initial_command) || gtp.is_some_and(|g| sensitive(&g.protocol)) {
            return None;
        }
        let public = |value: Value| match value {
            Value::Object(fields) => fields.into_iter().filter(|(key, value)| !private(key, value)).collect(),
            _ => Map::new(),
        };
        let threads = profile.thread_policy.as_ref().map(|policy| public(serde_json::json!(policy)));
        let gtp = gtp.map(|g| (&g.protocol, public(serde_json::json!(g.profile))));
        let category = raw.get("category").filter(|value| !private("category", value));
        let content = serde_json::json!([name, command, profile.initial_command, profile.width, profile.height,
            profile.komi, category, threads, gtp, ssh]);
        Some(Sha256::digest(content.to_string()).into())
    });
    (Entry { id, name: name.to_owned(), original, fingerprint: None }, content)
}

/// Entries alike in every setting are told apart only by their place among each other. The
/// fingerprints of all of them change when their number does.
pub(super) fn number(engines: &mut [MappedEngine], contents: &[Content]) {
    let mut totals = HashMap::new();
    for content in contents.iter().flatten() { *totals.entry(content).or_insert(0u32) += 1; }
    let mut places = HashMap::new();
    for (engine, content) in engines.iter_mut().zip(contents) {
        let Some(content) = content else { continue };
        let place = places.entry(content).or_insert(0u32);
        *place += 1;
        let hash = Sha256::new().chain_update(content).chain_update(place.to_le_bytes()).chain_update(totals[content].to_le_bytes());
        engine.entry.fingerprint = Some(format!("{:x}", hash.finalize()));
    }
}
