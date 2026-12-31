//! Engine-only reads never inspect themes, slots, credential stores or persisted window state.
use super::*;
use crate::api::{ImportFileKind, JavaEngineReference, JavaCredentialKind, JavaCredentialView, JavaEngineRow, JavaEngineSkip};
use crate::engine::command_line::{launch_file_option, replace_paths};
use crate::engine::gtp::prepare_launch_parts;
use crate::engine::ikatago;
use crate::engine::ssh::is_external_ssh;
use std::collections::HashMap;

mod repair;
pub(super) use repair::Repairs;
use repair::{LocalCommand, Operand};

#[derive(PartialEq)]
pub struct EngineBatch {
    pub(crate) source: JavaSource,
    pub(crate) directory: PathBuf,
    pub(crate) entries: Vec<origin::Entry>,
    pub(crate) rows: Vec<JavaEngineRow>,
    pub(crate) profiles: Vec<Option<EngineProfile>>,
    /// The entries that cannot be imported, for comparing the importable ones with them.
    pub(crate) excluded: Vec<Option<EngineProfile>>,
    // Never serialize this side of the projection. Equality includes even a password-only change.
    pub(crate) passwords: HashMap<(u32, JavaCredentialKind), String>,
    pub(crate) engine_files: engine_files::EngineFiles,
    local: Vec<Option<LocalCommand>>,
    // Bind the preview to the actual files, including links whose spelling did not change.
    files: HashMap<PathBuf, (u64, Option<std::time::SystemTime>)>,
}

impl EngineBatch {
    /// Matching launch parameters alone cannot distinguish a change of password.
    pub(crate) fn same_credentials(&self, index: u32, old: &Self, previous: u32) -> bool {
        let credentials = &self.rows[index as usize].credentials;
        credentials.is_empty() || (self.directory == old.directory
            && self.entries[index as usize].id == old.entries[previous as usize].id
            && credentials == &old.rows[previous as usize].credentials
            && credentials.iter().all(|c| self.passwords.get(&(index, c.kind)) == old.passwords.get(&(previous, c.kind))))
    }
}

/// Read again before applying. Only a non-secret row projection crosses the desktop interface.
pub fn read_engines(source: &JavaSource) -> Result<EngineBatch, ImportFailure> {
    let config_file = source.config_dir.join(CONFIG_FILE);
    let config = read_config(&config_file)?;
    let empty = Map::new();
    let ui = config.get("ui").and_then(Value::as_object).unwrap_or(&empty);
    let leelaz = config.get("leelaz").and_then(Value::as_object).unwrap_or(&empty);
    let mut reader = Reader { source, mapped: Mapped::default(), items: vec![], engines: vec![] };
    let mut handled = Vec::new();
    reader.cloud(leelaz, &mut handled);
    reader.engines(ui, leelaz, &mut handled, None);
    let launch_roots = source.roots();
    let entries = leelaz.get("engine-settings-list").and_then(Value::as_array);
    let mut batch = EngineBatch {
        source: source.clone(), rows: vec![], profiles: vec![], files: HashMap::new(),
        directory: source.config_dir.canonicalize().unwrap_or_else(|_| source.config_dir.clone()),
        entries: Vec::new(),
        excluded: Vec::new(),
        passwords: HashMap::new(),
        engine_files: Default::default(),
        local: vec![],
    };
    let mut remember = |file: &Path| {
        if !batch.files.contains_key(file) {
            if let Ok(info) = file.metadata() {
                batch.files.insert(file.to_owned(), (info.len(), info.modified().ok()));
            }
        }
    };
    remember(&config_file);
    let roots: Vec<_> = std::iter::once(&source.config_dir).chain(source.program_dir.iter())
        .filter_map(|dir| dir.canonicalize().ok()).collect();
    let mut users = repair::Users::default();
    let engines = reader.mapped.engines.unwrap_or_default();
    let identities = repair::identities(&engines, entries);
    batch.source.repairs = Repairs::default();
    for (entry, view) in engines.into_iter().zip(reader.engines) {
        let mut profile = entry.profile;
        // An empty or duplicate Java id may have been filled in by the full-import reader.
        // Neither that generated id nor Java's startup choices belong to an append.
        profile.id.clear();
        profile.preload = false;
        profile.is_default = false;
        let original = entries.and_then(|list| list.get(entry.java_index));
        if let Some(category) = original.and_then(|v| v.get("category")) {
            profile.category = serde_json::from_value(category.clone()).ok();
        }
        let mut problems = view.problems;
        let mut files = Vec::new();
        let mut local = None;
        let mut references = Vec::new();
        let mut credentials = Vec::new();
        let mut offer = |kind, account: String, password: Option<String>| {
            let available = password.as_ref().is_some_and(|p| !p.is_empty());
            if let Some(value) = password.filter(|_| available) {
                batch.passwords.insert((view.index, kind), value);
            }
            credentials.push(JavaCredentialView {
                kind, account, available, local: vec![], batch: vec![], analysis: false, contribution: false, result: None,
            });
        };
        let mut other_client = false;
        // Without a fingerprint the entry holds a credential that cannot be imported apart from it.
        let mut unsafe_command = entry.entry.fingerprint.is_none()
            || profile.thread_policy.as_ref().is_some_and(|policy| private("", &serde_json::json!(policy)));
        if let Some(ssh) = &mut profile.ssh {
            if !ssh.use_key { ssh.key_path.clear(); }
            if !unsafe_command && !ssh.use_key {
                offer(JavaCredentialKind::Ssh, ssh.account(), entry.ssh_password.and_then(|p| p.decrypt()));
            }
        }
        if let Some(ika) = ikatago::parse(&profile.command).filter(|_| !unsafe_command) {
            offer(JavaCredentialKind::Ikatago, ika.user_name().unwrap().to_owned(),
                (!ika.is_saved()).then(|| ika.typed_password().to_owned()));
            profile.command = ika.saved();
        }
        let mut command = if unsafe_command { crate::sanitize::REDACTED.into() } else { sanitize(&profile.command) };
        let summary = if unsafe_command {
            credentials.clear();
            command.clone()
        } else if let Some(ssh) = &profile.ssh {
            if ssh.use_key { files.push(PathBuf::from(&ssh.key_path)); }
            sanitize(&ssh.account())
        } else if is_external_ssh(&command) {
            // Only the client runs here. Even relative arguments may name files on its host.
            remote_summary(&command)
        } else {
            let mut draft = LocalCommand { original: identities[entry.java_index], operands: Vec::new() };
            let edit = source.repairs.matching(&batch.directory, &draft.original);
            let summary = local_files(&mut profile.command, &launch_roots, edit.as_ref(), Some((&mut files, &mut draft.operands)), &mut problems);
            if let Some(edit) = edit { batch.source.repairs.insert(&batch.directory, draft.original, edit); }
            command = sanitize(&profile.command);
            let saved = credentials.iter().any(|c| c.kind == JavaCredentialKind::Ikatago);
            // A repair may name another program. Only the client is started with the password
            // in place of its placeholder; the files stay listed so another can be chosen.
            other_client = saved && !ikatago::takes_saved_password(&profile.command, &launch_roots);
            if other_client { credentials.clear(); }
            unsafe_command = command != profile.command && !saved;
            if !unsafe_command {
                for operand in &mut draft.operands {
                    operand.group = users.register(view.index, &operand.path);
                    references.push(JavaEngineReference {
                        kind: operand.kind, path: sanitize(&operand.path.to_string_lossy()),
                        missing: operand.missing, users: vec![],
                    });
                }
                local = Some(draft);
            }
            sanitize(&summary)
        };
        let skip = if unsafe_command {
            Some(JavaEngineSkip::Credentials)
        } else if other_client {
            Some(JavaEngineSkip::Client)
        } else if !problems.is_empty() || profile.ssh.as_ref().is_some_and(|s| s.host.trim().is_empty() || s.user.trim().is_empty()) {
            Some(JavaEngineSkip::Repair)
        } else { None };
        let can_keep_missing = local.is_some() && !other_client && !problems.is_empty() && problems.iter().all(|p| match p {
            EngineProblem::FileNotFound { path, .. } | EngineProblem::ProgramNotFound { path } => !path.is_empty(),
            _ => false,
        });
        let mut depends_on_java = false;
        for file in files {
            if let Ok(real) = file.canonicalize() {
                depends_on_java |= roots.iter().any(|root| real.starts_with(root) || file.starts_with(root));
                remember(&real);
            }
        }
        batch.rows.push(JavaEngineRow {
            credentials,
            references, can_keep_missing,
            index: view.index, append_name: view.name.clone(), name: view.name, command, summary,
            shared_with: vec![], problems, depends_on_java, skip, added_id: None, replaced_id: None,
            category: profile.engine_category(), conflicts: vec![],
            board: [profile.width, profile.height], komi: profile.komi,
            previous_index: None, files: vec![], copied_bytes: 0, reused_files: 0,
        });
        batch.local.push(local);
        batch.entries.push(entry.entry);
        let importable = skip.is_none() || can_keep_missing;
        let (profile, excluded) = if importable { (Some(profile), None) } else { (None, Some(profile)) };
        batch.profiles.push(profile);
        batch.excluded.push(excluded);
    }
    for (row, local) in batch.rows.iter_mut().zip(&batch.local) {
        let Some(local) = local else { continue };
        for (reference, operand) in row.references.iter_mut().zip(&local.operands) {
            reference.users.extend(users.others(operand.group, row.index));
            row.shared_with.extend(&reference.users);
        }
        row.shared_with.sort_unstable();
        row.shared_with.dedup();
    }
    batch.engine_files = engine_files::survey_local(source, batch.profiles.iter().enumerate().filter_map(|(i, profile)| {
        let p = profile.as_ref()?;
        p.ssh.is_none().then_some((i, p.command.as_str()))
    }));
    Ok(batch)
}

pub(super) fn sensitive(value: &str) -> bool {
    uses_password_wrapper(value) || sanitize(value) != value
        || split_command(value).iter().any(|arg| arg == "--password" || arg.eq_ignore_ascii_case("-pw"))
}

pub(super) fn private(key: &str, value: &Value) -> bool {
    crate::sanitize::private_field(key) || sensitive(key) || match value {
        Value::Object(object) => object.iter().any(|(key, v)| private(key, v)),
        Value::Array(array) => array.iter().any(|v| private("", v)),
        Value::String(s) => sensitive(s),
        _ => false,
    }
}

/// `value` of the field `key` without what [`private`] finds in it.
pub(super) fn public(key: &str, value: &Value) -> Option<Value> {
    if crate::sanitize::private_field(key) || sensitive(key) { return None; }
    Some(match value {
        Value::Object(object) => object.iter().filter_map(|(key, v)| Some((key.clone(), public(key, v)?))).collect(),
        Value::Array(array) => array.iter().filter_map(|v| public("", v)).collect(),
        Value::String(s) if sensitive(s) => return None,
        _ => value.clone(),
    })
}

/// `name` for showing. A name that still holds a credential once sanitized is not shown at all.
pub(crate) fn shown_name(name: &str) -> String {
    let shown = sanitize(name);
    if sensitive(&shown) { crate::sanitize::REDACTED.into() } else { shown }
}

fn remote_summary(command: &str) -> String {
    let tokens = split_command(command.trim());
    let client = tokens[0].rsplit(['/', '\\']).next().unwrap_or_default();
    let mut args = tokens[1..].iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-p" | "-P" | "-l" | "-i" | "-o" | "-F" | "-J" | "-L" | "-R" | "-D" | "-hostkey" => {
                args.next();
            }
            _ if arg.starts_with('-') => continue,
            _ => return format!("{client} · {arg}"),
        }
    }
    client.to_owned()
}

/// Feed every file to Java's root selection in its separate-argument syntax. Only the
/// resolved values go back into the original tokens; aliases, order and unrelated text stay.
pub(super) fn local_files(
    command: &mut String, roots: &[PathBuf], edit: Option<&repair::Edit>,
    mut files: Option<(&mut Vec<PathBuf>, &mut Vec<Operand>)>, problems: &mut Vec<EngineProblem>,
) -> String {
    let mut tokens = split_command(command.trim()).into_iter().enumerate().peekable();
    let Some((_, program)) = tokens.next().filter(|(_, s)| !s.is_empty()) else {
        problems.push(EngineProblem::EmptyCommand);
        return String::new();
    };
    let mut parts = vec![program];
    // (index of the original value token, original option, inline form)
    let mut options = Vec::new();
    while let Some((index, arg)) = tokens.next() {
        let Some((canonical, inline)) = launch_file_option(&parts[0], &arg) else { continue };
        let (at, flag, path) = if let Some(value) = inline {
            (index, arg[..arg.len() - value.len() - 1].to_owned(), value.to_owned())
        } else if let Some((at, value)) = tokens.next_if(|(_, s)| !s.starts_with('-')) {
            (at, arg, value)
        } else {
            problems.push(EngineProblem::FileNotFound { option: arg, path: String::new() });
            continue;
        };
        options.push((at, flag, index == at));
        parts.push(canonical.to_owned());
        parts.push(path);
    }
    // Score the original Java command against the current folders. Replacing an operand
    // before scoring could change the winning root for all the untouched files.
    let spec = prepare_launch_parts(parts, roots).expect("non-empty program");
    let mut summary = Vec::new();
    let mut replacements = Vec::new();
    let name = edit.and_then(|e| e.path(0)).unwrap_or(&spec.program);
    let program = Path::new(name);
    if files.is_some() {
        summary.push(program.file_name().unwrap_or_default().to_string_lossy().into_owned());
    }
    let found = if program.is_absolute() {
        if let Some((files, _)) = &mut files { files.push(program.to_path_buf()); }
        replacements.push((0, name.to_owned()));
        program.is_file()
    } else {
        !name.contains(['/', '\\']) && on_path(name)
    };
    if !found {
        problems.push(EngineProblem::ProgramNotFound { path: sanitize(name) });
    }
    if let Some((_, operands)) = &mut files {
        let path = if !found && program.is_relative() && name.contains(['/', '\\']) {
            roots[0].join(program)
        } else { program.to_path_buf() };
        operands.push(Operand::new(0, ImportFileKind::Program, path, !found));
    }
    for ((at, flag, inline), pair) in options.into_iter().zip(spec.args.chunks_exact(2)) {
        let name = edit.and_then(|e| e.path(at)).unwrap_or(&pair[1]);
        let path = spec.resolve(Path::new(name));
        if files.is_some() && (pair[0] == "-jar" || pair[0].ends_with("model")) {
            summary.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        }
        let missing = name.is_empty() || !path.is_absolute() || !path.is_file();
        if let Some((_, operands)) = &mut files {
            let kind = match pair[0].trim_start_matches('-') {
                "jar" => ImportFileKind::Program,
                "config" => ImportFileKind::Config,
                "cacerts" => ImportFileKind::Certificate,
                _ => ImportFileKind::Weight,
            };
            let resolved = if path.is_relative() { roots[0].join(&path) } else { path.clone() };
            if !name.is_empty() { operands.push(Operand::new(at, kind, resolved, missing)); }
        }
        if missing {
            problems.push(EngineProblem::FileNotFound { option: flag.clone(), path: sanitize(name) });
            // An absolute edit remains an explicit missing reference, even after a program copy.
            if files.is_none() || !path.is_absolute() || name.is_empty() { continue; }
        }
        let value = path.to_string_lossy();
        replacements.push((at, if inline { format!("{flag}={value}") } else { value.into_owned() }));
        if let Some((files, _)) = &mut files { files.push(path); }
    }
    let mut replacements = replacements.into_iter().peekable();
    let mut at = 0;
    if let Some(resolved) = replace_paths(command, |old| {
        let next = replacements.next_if(|(index, _)| *index == at);
        at += 1;
        // An absolute path stays, but is written as text too.
        let (_, value) = next.filter(|(_, value)| value != old || !ikatago::simple_command(value))?;
        if value.contains('"') && value.contains('\'') {
            problems.push(EngineProblem::InvalidValue { field: "command".into() });
            return None;
        }
        Some(value)
    }) {
        *command = resolved;
    }
    summary.join(" · ")
}
