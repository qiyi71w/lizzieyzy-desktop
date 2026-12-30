//! Comparison uses the original launch arguments, never their display redaction. Only the
//! local catalog id can be a replacement target. A Java id is a hint within one source.
use crate::api::{JavaEngineConflict, JavaEngineDifference as Diff, JavaEngineRow, JavaEngineSkip};
use crate::engine::command_line::launch_file_option;
use crate::engine::gtp::{prepare_launch_parts, split_command};
use crate::engine::profile::{EngineProfile, EngineSettings, JavaEngineOrigin};
use crate::java_import::{uses_password_wrapper, EngineBatch};
use crate::sanitize::{sanitize, REDACTED};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn fingerprint(value: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(value))
}

// Local execution consumes an argument vector; an SSH command is sent verbatim.
fn command_key(profile: &EngineProfile, roots: &[PathBuf]) -> String {
    if profile.ssh.is_some() || profile.cloud.is_some() {
        return fingerprint(profile.command.trim());
    }
    let parts = split_command(profile.command.trim());
    if profile.is_remote_managed() {
        return fingerprint(serde_json::to_vec(&parts).expect("client arguments"));
    }
    let Some(mut launch) = prepare_launch_parts(parts, roots) else { return String::new() };
    // Normalize redundant path components in file arguments only. Other arguments may
    // be literal text; do not fold symlinks or resolve parent directories by spelling.
    let normalize = |value: &mut String| {
        let path = Path::new(value);
        if path.is_absolute() {
            *value = path.components().collect::<PathBuf>().to_string_lossy().into_owned();
        }
    };
    normalize(&mut launch.program);
    let mut args = launch.args.iter_mut();
    while let Some(arg) = args.next() {
        let Some((_, inline)) = launch_file_option(arg) else { continue };
        if let Some(value) = inline {
            let start = arg.len() - value.len();
            let mut path = value.to_owned();
            normalize(&mut path);
            arg.replace_range(start.., &path);
        } else if let Some(path) = args.next() { normalize(path); }
    }
    fingerprint(serde_json::to_vec(&(launch.program, launch.args)).expect("launch arguments"))
}

pub(super) struct Plan {
    pub rows: Vec<JavaEngineRow>,
    pub origins: HashMap<u32, JavaEngineOrigin>,
}

struct Candidate<'a> {
    profile: &'a EngineProfile,
    position: u32,
    command: String,
    local: bool,
}

impl Candidate<'_> {
    fn compare(&self, profile: &EngineProfile, origin: &JavaEngineOrigin, previous: Option<&JavaEngineOrigin>,
        append_name: &str) -> Option<JavaEngineConflict> {
        let target = self.profile;
        let same_command = self.command == origin.command;
        let same_name = !profile.name.trim().is_empty() && target.name.trim() == profile.name.trim();
        let prior = previous.filter(|old| old.source == origin.source && match (&old.entry, &origin.entry) {
            (Some(a), Some(b)) => a == b,
            _ => old.command == origin.command && old.name == origin.name,
        });
        if !same_name && !same_command && prior.is_none() { return None; }
        let renamed = prior.is_some_and(|old| old.name == origin.name
            && old.renamed.as_ref().is_some_and(|name| *name == fingerprint(target.name.trim())));
        let mut differences = Vec::new();
        if !renamed && profile.name.trim() != target.name.trim() { differences.push(Diff::Name); }
        if !same_command { differences.push(Diff::Command); }
        if profile.ssh != target.ssh || profile.cloud != target.cloud { differences.push(Diff::Connection); }
        if profile.initial_command != target.initial_command { differences.push(Diff::Initial); }
        if (profile.width, profile.height) != (target.width, target.height) { differences.push(Diff::Board); }
        if profile.komi != target.komi { differences.push(Diff::Komi); }
        if profile.engine_category() != target.engine_category() || profile.takes_reported_category() != target.takes_reported_category() {
            differences.push(Diff::Category);
        }
        if profile.thread_policy != target.thread_policy { differences.push(Diff::Threads); }
        if profile.gtp_configuration != target.gtp_configuration { differences.push(Diff::Gtp); }
        if profile.preload != target.preload { differences.push(Diff::Preload); }
        if profile.managed != target.managed { differences.push(Diff::Managed); }
        Some(JavaEngineConflict {
            target_id: self.local.then(|| target.id.clone()), position: self.position,
            name: sanitize(&target.name), category: target.engine_category(),
            command: if uses_password_wrapper(&target.command) { REDACTED.into() } else { sanitize(&target.command) },
            board: [target.width, target.height], komi: target.komi,
            previous_import: prior.is_some(), occupied: false, differences,
            replacement_name: if same_name || renamed { sanitize(&target.name) } else { append_name.to_owned() },
        })
    }
}

pub(super) fn plan(batch: &EngineBatch, settings: &EngineSettings, roots: &[PathBuf], busy: impl Fn(&str) -> bool) -> Plan {
    let mut rows = batch.rows.clone();
    let mut origins = HashMap::new();
    let source = fingerprint(batch.directory.as_os_str().as_encoded_bytes());
    // Reserve names in source order. Unchecking one row never silently changes another's name.
    let mut names = HashSet::new();
    let mut namesakes = HashSet::new();
    for local in &settings.engines {
        let name = local.name.trim();
        if !names.insert(name.to_owned()) { namesakes.insert(name); }
    }
    let original_names: HashSet<_> = batch.profiles.iter().flatten().map(|p| p.name.trim()).collect();
    let mut candidates: Vec<_> = settings.engines.iter().enumerate().map(|(i, profile)| Candidate {
        profile, position: i as u32 + 1, command: command_key(profile, roots), local: true,
    }).collect();
    for (row, profile) in rows.iter_mut().zip(&batch.profiles) {
        let Some(profile) = profile else { continue };
        let name = profile.name.trim();
        let origin = JavaEngineOrigin {
            source: source.clone(), entry: batch.entry_ids[row.index as usize].as_ref().map(fingerprint),
            name: fingerprint(name), command: command_key(profile, roots), renamed: None,
        };
        let mut suffix = 2;
        while !name.is_empty() && ((suffix > 2 && original_names.contains(row.append_name.as_str()))
            || !names.insert(row.append_name.trim().to_owned())) {
            row.append_name = format!("{name} ({suffix})");
            suffix += 1;
        }
        for other in &candidates {
            let id = &other.profile.id;
            let previous = if other.local { settings.java_origins.get(id) } else { None };
            if let Some(mut conflict) = other.compare(profile, &origin, previous, &row.append_name) {
                conflict.occupied = other.local && busy(id);
                if other.local && namesakes.contains(other.profile.name.trim()) {
                    conflict.replacement_name.clone_from(&row.append_name);
                }
                row.conflicts.push(conflict);
            }
        }
        if !row.conflicts.is_empty() { row.skip = Some(JavaEngineSkip::Conflict); }
        candidates.push(Candidate { profile, position: row.index + 1, command: origin.command.clone(), local: false });
        origins.insert(row.index, origin);
    }
    Plan { rows, origins }
}

pub(super) fn record(settings: &mut EngineSettings, profile: &EngineProfile, mut origin: JavaEngineOrigin) {
    let final_name = fingerprint(profile.name.trim());
    if origin.name != final_name { origin.renamed = Some(final_name); }
    settings.java_origins.insert(profile.id.clone(), origin);
}
