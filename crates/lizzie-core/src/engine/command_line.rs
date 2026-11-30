//! The files an engine command line names — its program, and a KataGo engine's weights
//! (`-model`) and config (`-config`) — read and replaced in place, in the syntax of
//! [`split_command`](super::gtp::split_command).
//!
//! Option names follow Java and the rest of this core: the weights are `-model`, `--model`,
//! `-weights` or `--weights` (`KataGoRuntimeHelper.findCommandPath`, `inspectSavedEngine`), the
//! config `-config` or `--config`; the value is the next token, or follows `=` in one token
//! (`-model=…`, read like `inspectSavedEngine` reads it). A command line that names one of them
//! more than once (KataGo takes several configs) names no single file to show or replace.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::gtp::{command_tokens, join_command};
use super::profile::EngineProfile;

/// A file of a command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum CommandFile {
    /// The program: the first token.
    Program,
    /// The weights: `-model` and its aliases.
    Model,
    /// The config: `-config` / `--config`.
    Config,
}

/// A file a command line names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NamedFile {
    /// The option as written (`-model`, `--weights`, …); empty for the program.
    pub option: String,
    /// The path as the engine receives it: quotes removed.
    pub path: String,
}

/// The weights and config a local KataGo engine's command line names; each is absent when the
/// line names it not at all or more than once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub struct KataGoFiles {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<NamedFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub config: Option<NamedFile>,
}

/// Why [`replace_file`] left a command line as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplaceError {
    /// The line does not name that file exactly once.
    NotFound,
    /// The path holds both kinds of quote, which the syntax cannot express.
    Unrepresentable,
}

const MODEL: [&str; 4] = ["-model", "--model", "-weights", "--weights"];
const CONFIG: [&str; 2] = ["-config", "--config"];

/// Where a file stands in a command line: the bytes to replace, and the option a new value goes
/// after inside that token (`-model=` form) or none (its own token).
struct Found {
    file: NamedFile,
    span: Range<usize>,
    joined: bool,
}

fn find(command: &str, file: CommandFile) -> Option<Found> {
    // Engines start from the trimmed line (`prepare_launch`); spans count from the untrimmed one.
    let offset = command.len() - command.trim_start().len();
    let tokens = command_tokens(command.trim());
    let at = |span: &Range<usize>| span.start + offset..span.end + offset;
    let options: &[&str] = match file {
        CommandFile::Program => {
            let program = tokens.first()?;
            return Some(Found {
                file: NamedFile {
                    option: String::new(),
                    path: program.value.clone(),
                },
                span: at(&program.span),
                joined: false,
            });
        }
        CommandFile::Model => &MODEL,
        CommandFile::Config => &CONFIG,
    };
    let mut found = None;
    let mut i = 1;
    while i < tokens.len() {
        let token = &tokens[i].value;
        let hit = if options.contains(&token.as_str()) {
            let value = tokens.get(i + 1);
            i += 1;
            value.map(|v| Found {
                file: NamedFile {
                    option: token.clone(),
                    path: v.value.clone(),
                },
                span: at(&v.span),
                joined: false,
            })
        } else {
            token
                .split_once('=')
                .filter(|(option, _)| options.contains(option))
                .map(|(option, path)| Found {
                    file: NamedFile {
                        option: option.into(),
                        path: path.into(),
                    },
                    span: at(&tokens[i].span),
                    joined: true,
                })
        };
        if let Some(hit) = hit {
            if found.is_some() {
                return None;
            }
            found = Some(hit);
        }
        i += 1;
    }
    found
}

/// The file `command` names as `file`; `None` when it names it not at all or more than once.
pub fn named_file(command: &str, file: CommandFile) -> Option<NamedFile> {
    find(command, file).map(|f| f.file)
}

/// `command` with the value of `file` replaced by `path`, quoted as [`join_command`] quotes; every
/// other byte of the line stays as it was, the option's spelling and form included.
pub fn replace_file(command: &str, file: CommandFile, path: &str) -> Result<String, ReplaceError> {
    let found = find(command, file).ok_or(ReplaceError::NotFound)?;
    let token = if found.joined {
        format!("{}={path}", found.file.option)
    } else {
        path.to_string()
    };
    let text = join_command(std::slice::from_ref(&token)).ok_or(ReplaceError::Unrepresentable)?;
    let mut out = String::with_capacity(command.len() + text.len());
    out.push_str(&command[..found.span.start]);
    out.push_str(&text);
    out.push_str(&command[found.span.end..]);
    Ok(out)
}

/// The weights and config of `profile` when it is a KataGo engine that runs on this computer
/// (its program's name holds `katago`; not an SSH, 远程算力 or `ssh …` engine); `None` otherwise.
pub fn local_katago_files(profile: &EngineProfile) -> Option<KataGoFiles> {
    if profile.is_remote_managed() || !super::tuning::is_local_katago(&profile.command) {
        return None;
    }
    Some(KataGoFiles {
        model: named_file(&profile.command, CommandFile::Model),
        config: named_file(&profile.command, CommandFile::Config),
    })
}
