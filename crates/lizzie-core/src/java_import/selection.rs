//! Engine-only reads never inspect themes, slots, credential stores or persisted window state.
use super::*;
use crate::api::{JavaEngineRow, JavaEngineSkip};
use std::collections::HashMap;

#[derive(PartialEq)]
pub struct EngineBatch {
    pub(crate) source: JavaSource,
    pub(crate) rows: Vec<JavaEngineRow>,
    pub(crate) profiles: Vec<Option<EngineProfile>>,
    // Bind the preview to the actual files, including links whose spelling did not change.
    files: HashMap<PathBuf, (u64, Option<std::time::SystemTime>)>,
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
    reader.engines(ui, leelaz, &mut handled);
    let entries = leelaz.get("engine-settings-list").and_then(Value::as_array);
    let mut batch = EngineBatch {
        source: source.clone(), rows: vec![], profiles: vec![], files: HashMap::new(),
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
    let mut uses = HashMap::<PathBuf, Vec<u32>>::new();
    for (entry, view) in reader.mapped.engines.into_iter().flatten().zip(reader.engines) {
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
        let summary = if let Some(ssh) = &profile.ssh {
            if ssh.use_key { files.push(PathBuf::from(&ssh.key_path)); }
            sanitize(&ssh.account())
        } else if profile.cloud.is_some() {
            view.command.clone()
        } else {
            local_files(&view.command, &mut files, &mut problems)
        };
        let credentials = view.credential || profile.name != sanitize(&profile.name)
            || profile.command != view.command || crate::engine::ikatago::parse(&profile.command).is_some()
            || profile.ssh.as_ref().is_some_and(|ssh| !ssh.use_key || sanitize(&ssh.account()) != ssh.account())
            || profile.cloud.is_some();
        let skip = if credentials {
            Some(JavaEngineSkip::Credentials)
        } else if !problems.is_empty() || profile.ssh.as_ref().is_some_and(|s| s.host.trim().is_empty() || s.user.trim().is_empty()) {
            Some(JavaEngineSkip::Repair)
        } else { None };
        let mut depends_on_java = false;
        for file in files {
            if let Ok(real) = file.canonicalize() {
                depends_on_java |= roots.iter().any(|root| real.starts_with(root) || file.starts_with(root));
                remember(&real);
                uses.entry(real).or_default().push(view.index);
            }
        }
        batch.rows.push(JavaEngineRow {
            index: view.index, name: sanitize(&view.name), command: view.command, summary,
            shared_with: vec![], problems, depends_on_java, skip, added_id: None,
        });
        batch.profiles.push(skip.is_none().then_some(profile));
    }
    for indices in uses.values() {
        for &index in indices {
            batch.rows[index as usize].shared_with.extend(indices.iter().copied().filter(|&i| i != index));
        }
    }
    for row in &mut batch.rows {
        row.shared_with.sort_unstable();
        row.shared_with.dedup();
    }
    Ok(batch)
}

fn local_files(command: &str, files: &mut Vec<PathBuf>, problems: &mut Vec<EngineProblem>) -> String {
    let tokens = split_command(command);
    let Some(program) = tokens.first() else { return String::new() };
    let mut summary = Vec::new();
    let mut add = |name: &str, show: bool| {
        let path = Path::new(name);
        if show { summary.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned()); }
        if path.is_absolute() { files.push(path.to_path_buf()); }
    };
    add(program, true);
    for (i, flag) in tokens.iter().enumerate() {
        if flag != "-jar" && !FILE_PATH_OPTIONS.contains(&flag.as_str()) { continue; }
        let path = tokens.get(i + 1).map(String::as_str).unwrap_or_default();
        if path.is_empty() || path.starts_with('-') || !Path::new(path).is_file() {
            let problem = EngineProblem::FileNotFound { option: flag.clone(), path: path.into() };
            if !problems.contains(&problem) { problems.push(problem); }
        }
        add(path, flag == "-jar" || flag.ends_with("model"));
    }
    summary.join(" · ")
}
