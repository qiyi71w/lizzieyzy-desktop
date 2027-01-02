//! Paths into the resources directory as the settings file keeps them.
//!
//! `config.json` keeps a path inside the resources directory as [`RESOURCES`] followed by the rest
//! of the path (`{resources}/engines/…`; Windows writes `{resources}\engines\…`), so engines made
//! from downloaded resources still start after the data folder moves. Reading the file puts the
//! current resources directory in its place: in memory, at an engine's launch and in the interface
//! every path is the actual one. A `{resources}` the user wrote by hand reads the same way.
//!
//! [`Config::convert_resource_paths`] is the one conversion, in either direction, for any
//! resources directory; [`super::load_config`] and [`super::save_config`] apply it with the
//! program's own. Settings changes expand a hand-written `{resources}` with [`Paths`] before they
//! are compared with the settings in force, so a change that names the same files is no change.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{AnalysisEngineSettings, Config, ContributionSettings, Persisted};
use crate::engine::{command_line::replace_values, profile::EngineProfile, ssh::is_external_ssh};
use crate::quick_links::QuickLinkSettings;

/// What a path inside the resources directory begins with in the settings file.
pub const RESOURCES: &str = "{resources}";

/// The form [`Config::convert_resource_paths`] gives the paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathForm {
    /// As the settings file keeps them: a path inside the resources directory begins with
    /// [`RESOURCES`]; any other path stays as it is.
    Stored,
    /// As the program uses them: a path beginning with [`RESOURCES`] followed by a separator of
    /// this platform's paths (`/`; on Windows also `\`), or by nothing, begins with the resources
    /// directory instead.
    Actual,
}

impl Config {
    /// Gives every setting that names a file of this computer or runs a program on it `form` for
    /// the resources directory `resources_dir`. A path is converted only where a path starts: a
    /// whole path setting; in a command, each token (read as engines read the line: quotes and
    /// spaces) and, within one, what follows each `=` and `,` (`-model=…`, `-config=…`, KataGo's
    /// `-override-config key=value,…`). Commands that run on another host (an SSH or 远程算力
    /// engine, an `ssh …` command, 精析设置's and 跑谱贡献's remote engines) are left as they are.
    ///
    /// The settings: each engine entry's command, its ownership marker (command, weights and
    /// config) and the commands and files its benchmark and tuning results recorded; the analysis
    /// engine command; 跑谱贡献's engine, config and command; the two engines of 引擎对战; the 快速启动
    /// programs; the lightweight model; the HumanSL model; the recent records.
    pub fn convert_resource_paths(&mut self, resources_dir: &Path, form: PathForm) {
        self.convert(&Paths::new(resources_dir, form));
    }

    /// [`PathForm::Stored`] for the resources directory `resources_dir`, except that a path naming
    /// one of `keep` (paths relative to `resources_dir`; an empty one is `resources_dir` itself) or
    /// something below it stays as it is.
    pub fn store_resource_paths_keeping(&mut self, resources_dir: &Path, keep: &[PathBuf]) {
        self.convert(&Paths::storing(resources_dir, keep));
    }

    fn convert(&mut self, paths: &Paths) {
        for engine in &mut self.engine.engines {
            paths.engine(engine);
        }
        paths.analysis(&mut self.analysis_engine);
        paths.contribution(&mut self.contribution);
        for identity in [&mut self.matches.first, &mut self.matches.second] {
            paths.local_command(&mut identity.commands);
        }
        paths.quick_links(&mut self.quick_links);
        for model in [&mut self.quick_model.path, &mut self.human_sl.model_path].into_iter().flatten() {
            paths.path(model);
        }
        for record in &mut self.recent_files {
            paths.path(record);
        }
    }
}

impl Persisted {
    /// [`Config::convert_resource_paths`] for the window state: the folders the record and picture
    /// choosers start in.
    pub fn convert_resource_paths(&mut self, resources_dir: &Path, form: PathForm) {
        self.convert(&Paths::new(resources_dir, form));
    }

    /// [`Config::store_resource_paths_keeping`] for the window state.
    pub(crate) fn store_resource_paths_keeping(&mut self, resources_dir: &Path, keep: &[PathBuf]) {
        self.convert(&Paths::storing(resources_dir, keep));
    }

    fn convert(&mut self, paths: &Paths) {
        for folder in [&mut self.last_folder, &mut self.last_image_folder].into_iter().flatten() {
            paths.path(folder);
        }
    }
}

/// One direction of the conversion for one resources directory, section by section of the
/// settings ([`Config::convert_resource_paths`]).
pub(crate) struct Paths {
    /// The resources directory without a trailing separator.
    dir: String,
    form: PathForm,
    /// Paths relative to `dir` that [`PathForm::Stored`] leaves as they are.
    keep: Vec<String>,
}

impl Paths {
    pub(crate) fn new(resources_dir: &Path, form: PathForm) -> Paths {
        let dir = resources_dir.to_string_lossy();
        Paths {
            dir: dir.trim_end_matches(is_separator).to_string(),
            form,
            keep: Vec::new(),
        }
    }

    /// [`PathForm::Stored`], leaving the paths that name `keep` (relative to `resources_dir`).
    fn storing(resources_dir: &Path, keep: &[PathBuf]) -> Paths {
        Paths {
            keep: keep.iter().map(|path| path.to_string_lossy().into_owned()).collect(),
            ..Paths::new(resources_dir, PathForm::Stored)
        }
    }

    /// An engine entry, unless it runs on another host.
    pub(crate) fn engine(&self, engine: &mut EngineProfile) {
        if engine.is_remote_managed() {
            return;
        }
        self.command(&mut engine.command);
        if let Some(marker) = &mut engine.managed {
            self.command(&mut marker.command);
            self.path(&mut marker.weight_path);
            self.path(&mut marker.config_path);
        }
        if let Some(policy) = &mut engine.thread_policy {
            for record in [&mut policy.environment, &mut policy.tuning_profiles, &mut policy.measured_scenes]
                .into_iter()
                .flatten()
            {
                self.record(record);
            }
        }
    }

    /// 精析设置's command, unless it runs on its SSH host.
    pub(crate) fn analysis(&self, analysis: &mut AnalysisEngineSettings) {
        if !analysis.use_ssh {
            self.local_command(&mut analysis.command);
        }
    }

    /// 跑谱贡献's engine and config, which the command line takes as they are written (the
    /// choosers write them quoted), and its custom command unless it runs on the SSH host.
    pub(crate) fn contribution(&self, contribution: &mut ContributionSettings) {
        self.command(&mut contribution.engine_path);
        self.command(&mut contribution.config_path);
        if !contribution.remote {
            self.local_command(&mut contribution.command);
        }
    }

    pub(crate) fn quick_links(&self, quick_links: &mut QuickLinkSettings) {
        for program in &mut quick_links.programs {
            self.command(&mut program.command);
        }
    }

    /// The length of the beginning of `text` this direction replaces, and what replaces it: the
    /// resources directory itself or a path below it.
    fn prefix(&self, text: &str) -> Option<(usize, &str)> {
        if self.dir.is_empty() {
            return None;
        }
        let (len, with) = match self.form {
            PathForm::Stored => (dir_prefix(text, &self.dir)?, RESOURCES),
            PathForm::Actual => (text.starts_with(RESOURCES).then_some(RESOURCES.len())?, self.dir.as_str()),
        };
        let rest = &text[len..];
        if !(rest.is_empty() || rest.starts_with(is_separator)) {
            return None;
        }
        let inside = rest.trim_start_matches(is_separator);
        let kept = |keep: &String| {
            let keep = keep.trim_end_matches(is_separator);
            keep.is_empty()
                || dir_prefix(inside, keep).is_some_and(|n| {
                    let after = &inside[n..];
                    after.is_empty() || after.starts_with(',') || after.starts_with(is_separator)
                })
        };
        (self.form == PathForm::Actual || !self.keep.iter().any(kept)).then_some((len, with))
    }

    /// The file `path` relative to the resources directory, when it is in it.
    pub(crate) fn inside(&self, path: &str) -> Option<PathBuf> {
        let (len, _) = self.prefix(path)?;
        Some(PathBuf::from(path[len..].trim_start_matches(is_separator)))
    }

    /// The files in the resources directory that `command` names, relative to it. The cache folder
    /// of OpenVINO is no such file: the engine makes it where it is missing.
    pub(crate) fn named(&self, command: &str) -> Vec<PathBuf> {
        let mut found = Vec::new();
        replace_values(command, |value| {
            let starts = std::iter::once(0).chain(value.match_indices(['=', ',']).map(|(at, _)| at + 1));
            for at in starts.filter(|&at| !value[..at].ends_with("CacheDir=")) {
                let text = &value[at..];
                found.extend(self.inside(&text[..text.find(',').unwrap_or(text.len())]));
            }
            None
        });
        found
    }

    /// `text` with the path converted where one starts: at the start and, `within` a token, after
    /// each `=` and `,`. `None` when nothing changed.
    fn converted(&self, text: &str, within: bool) -> Option<String> {
        let mut out = String::new();
        let mut copied = 0;
        let mut at = 0;
        loop {
            if let Some((len, with)) = self.prefix(&text[at..]) {
                out.push_str(&text[copied..at]);
                out.push_str(with);
                at += len;
                copied = at;
            }
            if !within {
                break;
            }
            match text[at..].find(['=', ',']) {
                Some(i) => at += i + 1,
                None => break,
            }
        }
        (copied > 0).then(|| {
            out.push_str(&text[copied..]);
            out
        })
    }

    /// A whole path. On Windows a verbatim path (`\\?\C:\…`, as a benchmark records the files it
    /// measured) inside the resources directory is kept in its plain form, when that names the
    /// same file ([`crate::engine::tuning::display_path`]).
    pub(crate) fn path(&self, path: &mut String) {
        if let Some(converted) = self.converted(path, false) {
            *path = converted;
        } else if cfg!(windows) && self.form == PathForm::Stored {
            let plain = crate::engine::tuning::display_path(path);
            if plain != *path {
                if let Some(converted) = self.converted(&plain, false) {
                    *path = converted;
                }
            }
        }
    }

    fn command(&self, command: &mut String) {
        if let Some(converted) = replace_values(command, |value| self.converted(value, true)) {
            *command = converted;
        }
    }

    /// A command, unless it starts an SSH client: the rest of its line runs on another host.
    fn local_command(&self, command: &mut String) {
        if !is_external_ssh(command) {
            self.command(command);
        }
    }

    /// A benchmark or tuning record: its `command` values and its file paths (`path`,
    /// `workingDirectory`), at any depth.
    fn record(&self, value: &mut Value) {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    match (key.as_str(), value) {
                        ("command", Value::String(command)) => self.command(command),
                        ("path" | "workingDirectory", Value::String(path)) => self.path(path),
                        (_, value) => self.record(value),
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.record(item)),
            _ => {}
        }
    }
}

/// A separator of this platform's paths.
pub(crate) fn is_separator(c: char) -> bool {
    c == '/' || cfg!(windows) && c == '\\'
}

/// The length of the beginning of `text` that names `dir`. On Windows letter case and the kind
/// of separator do not matter.
pub(crate) fn dir_prefix(text: &str, dir: &str) -> Option<usize> {
    if !cfg!(windows) {
        return text.starts_with(dir).then_some(dir.len());
    }
    let mut chars = text.char_indices();
    for d in dir.chars() {
        let (_, t) = chars.next()?;
        if !(t.eq_ignore_ascii_case(&d) || is_separator(t) && is_separator(d)) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(at, _)| at))
}
