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
fn command_key(profile: &EngineProfile, roots: &[PathBuf]) -> (String, Option<PathBuf>) {
    if profile.ssh.is_some() || profile.cloud.is_some() {
        return (fingerprint(profile.command.trim()), None);
    }
    let parts = split_command(profile.command.trim());
    if profile.is_remote_managed() {
        return (fingerprint(serde_json::to_vec(&parts).expect("client arguments")), None);
    }
    let Some(mut launch) = prepare_launch_parts(parts, roots) else { return (String::new(), None) };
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
        let Some((_, inline)) = launch_file_option(&launch.program, arg) else { continue };
        if let Some(value) = inline {
            let start = arg.len() - value.len();
            let mut path = value.to_owned();
            normalize(&mut path);
            arg.replace_range(start.., &path);
        } else if let Some(path) = args.next() { normalize(path); }
    }
    let directory = launch.working_dir.map(|dir| dir.components().collect::<PathBuf>());
    let key = fingerprint(serde_json::to_vec(&(launch.program, launch.args, directory.as_deref().map(Path::to_string_lossy)))
        .expect("launch arguments"));
    (key, directory)
}

pub(super) struct Plan {
    pub rows: Vec<JavaEngineRow>,
    pub origins: HashMap<u32, JavaEngineOrigin>,
}

struct Candidate<'a> {
    profile: &'a EngineProfile,
    position: u32,
    command: String,
    directory: Option<PathBuf>,
    local: bool,
}

fn display_command(command: &str) -> String {
    if uses_password_wrapper(command) { REDACTED.into() } else { sanitize(command) }
}

// Compare nested tuning profiles and GTP parameters by leaf. Never serialize an entire
// object into the preview: unchanged fields and private account data do not belong there.
fn settings_diff(source: &serde_json::Value, target: &serde_json::Value, path: &str, sides: &mut [Vec<String>; 2]) {
    use serde_json::Value;
    if source == target { return; }
    if source.is_object() || target.is_object() {
        fn keys(value: &Value) -> impl Iterator<Item = &String> { value.as_object().into_iter().flat_map(|o| o.keys()) }
        let names: std::collections::BTreeSet<_> = keys(source).chain(keys(target)).collect();
        for key in names {
            let field = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            // A credential field can contain an entire object. Do not descend past
            // that boundary or expose any of its values, even in a nested profile.
            if crate::sanitize::private_field(key) {
                if source[key] != target[key] {
                    for side in sides.iter_mut() { side.push(REDACTED.into()); }
                }
            } else {
                settings_diff(&source[key], &target[key], &field, sides);
            }
        }
        return;
    }
    if source.is_array() || target.is_array() {
        let len = |v: &Value| v.as_array().map_or(0, Vec::len);
        for i in 0..len(source).max(len(target)) {
            settings_diff(&source[i], &target[i], &format!("{path}[{i}]"), sides);
        }
        return;
    }
    for (side, value) in sides.iter_mut().zip([source, target]) {
        let shown = match value {
            Value::Null => continue,
            Value::String(s) => display_command(s),
            _ => value.to_string(),
        };
        side.push(sanitize(&format!("{}={shown}", path.strip_prefix("profile.").unwrap_or(path))));
    }
}

fn changed_settings<T: serde::Serialize>(source: &Option<T>, target: &Option<T>) -> (String, String) {
    let mut sides = [Vec::new(), Vec::new()];
    settings_diff(&serde_json::json!(source), &serde_json::json!(target), "", &mut sides);
    (sides[0].join("\n"), sides[1].join("\n"))
}

fn connection(p: &EngineProfile) -> String {
    if let Some(ssh) = &p.ssh {
        format!("SSH {}\n{}", sanitize(&ssh.account()).replace(['\r', '\n'], " "), if ssh.use_key { "key" } else { "password" })
    } else if let Some(cloud) = &p.cloud {
        format!("{:?}", cloud.provider)
    } else { String::new() }
}

impl Candidate<'_> {
    fn compare(&self, profile: &EngineProfile, origin: &JavaEngineOrigin, previous: Option<&JavaEngineOrigin>,
        append_name: &str, directory: Option<&Path>) -> Option<JavaEngineConflict> {
        let target = self.profile;
        let same_name = !profile.name.trim().is_empty() && target.name.trim() == profile.name.trim();
        let prior = previous.filter(|old| old.source == origin.source && match (&old.entry, &origin.entry) {
            (Some(a), Some(b)) => a == b,
            // A repair changes the launch, not the Java entry it came from.
            _ => old.name == origin.name && (old.command == origin.command
                || old.original.is_some() && old.original == origin.original),
        });
        let same_command = self.command == origin.command || prior.is_some_and(|old| {
            old.command == origin.command && old.rewritten.as_ref() == Some(&self.command)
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
        let mut values = Vec::new();
        for &field in &differences {
            let (source, old) = match field {
                Diff::Initial => (display_command(&profile.initial_command), display_command(&target.initial_command)),
                Diff::Threads => changed_settings(&profile.thread_policy, &target.thread_policy),
                Diff::Gtp => changed_settings(&profile.gtp_configuration, &target.gtp_configuration),
                Diff::Connection => (connection(profile), connection(target)),
                Diff::Managed => {
                    let package = |p: &EngineProfile| p.managed.as_ref().map(|m| sanitize(&m.asset_id)).unwrap_or_default();
                    (package(profile), package(target))
                }
                Diff::Preload => (profile.preload.to_string(), target.preload.to_string()),
                Diff::Category if profile.takes_reported_category() != target.takes_reported_category() =>
                    (profile.takes_reported_category().to_string(), target.takes_reported_category().to_string()),
                Diff::Command if directory != self.directory.as_deref() => {
                    let show = |path: Option<&Path>| path.map(|p| sanitize(&p.to_string_lossy())).unwrap_or_default();
                    (show(directory), show(self.directory.as_deref()))
                }
                _ => continue,
            };
            values.push((field, source, old));
        }
        Some(JavaEngineConflict {
            target_id: self.local.then(|| target.id.clone()), position: self.position,
            name: sanitize(&target.name), category: target.engine_category(),
            command: display_command(&target.command), source_name: sanitize(&profile.name),
            source_category: profile.engine_category(), values,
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
    let mut candidates: Vec<_> = settings.engines.iter().enumerate().map(|(i, profile)| {
        let (command, directory) = command_key(profile, roots);
        Candidate { profile, position: i as u32 + 1, command, directory, local: true }
    }).collect();
    for (row, profile) in rows.iter_mut().zip(&batch.profiles) {
        let Some(profile) = profile else { continue };
        let name = profile.name.trim();
        let (command, directory) = command_key(profile, roots);
        let origin = JavaEngineOrigin {
            source: source.clone(), entry: batch.entry_ids[row.index as usize].as_ref().map(fingerprint),
            name: fingerprint(name), command, original: Some(fingerprint(batch.originals[row.index as usize].trim())),
            renamed: None, rewritten: None, receipt: None,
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
            if let Some(mut conflict) = other.compare(profile, &origin, previous, &row.append_name, directory.as_deref()) {
                conflict.occupied = other.local && busy(id);
                if other.local && namesakes.contains(other.profile.name.trim()) {
                    conflict.replacement_name.clone_from(&row.append_name);
                }
                row.conflicts.push(conflict);
            }
        }
        if !row.conflicts.is_empty() { row.skip = Some(JavaEngineSkip::Conflict); }
        candidates.push(Candidate { profile, position: row.index + 1, command: origin.command.clone(), directory, local: false });
        origins.insert(row.index, origin);
    }
    Plan { rows, origins }
}

pub(in crate::workbench) fn record_full(settings: &mut EngineSettings, candidate: &crate::java_import::Candidate,
    roots: &[PathBuf], receipt: Option<&str>) {
    let directory = candidate.source.config_dir.canonicalize().unwrap_or_else(|_| candidate.source.config_dir.clone());
    let source = fingerprint(directory.as_os_str().as_encoded_bytes());
    for entry in candidate.mapped.engines.iter().flatten() {
        let original = &entry.profile;
        let Some(profile) = settings.engines.iter().find(|p| p.id == original.id) else { continue };
        // Credential-bearing commands are not comparison keys, even in hashed form.
        if entry.credential || uses_password_wrapper(&original.command) || sanitize(&original.command) != original.command {
            if let Some(id) = receipt.filter(|_| original.command != profile.command) {
                settings.java_file_receipts.insert(profile.id.clone(), id.to_owned());
            }
            continue;
        }
        let mut origin = JavaEngineOrigin {
            source: source.clone(), entry: entry.source_id.as_deref().map(fingerprint), name: fingerprint(original.name.trim()),
            command: command_key(original, roots).0, original: Some(fingerprint(entry.original.trim())),
            renamed: None, rewritten: None, receipt: receipt.map(str::to_owned),
        };
        record_rewrite(&mut origin, profile, roots);
        settings.java_origins.insert(profile.id.clone(), origin);
    }
}
pub(super) fn record_rewrite(origin: &mut JavaEngineOrigin, profile: &EngineProfile, roots: &[PathBuf]) {
    let (command, _) = command_key(profile, roots);
    if command != origin.command { origin.rewritten = Some(command); }
}

pub(super) fn record(settings: &mut EngineSettings, profile: &EngineProfile, mut origin: JavaEngineOrigin) {
    let final_name = fingerprint(profile.name.trim());
    if origin.name != final_name { origin.renamed = Some(final_name); }
    settings.java_file_receipts.remove(&profile.id);
    settings.java_origins.insert(profile.id.clone(), origin);
}
