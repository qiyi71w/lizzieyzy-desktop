//! The files an engine command line names — its program, and a KataGo engine's weights
//! (`-model`) and config (`-config`) — read and replaced in place, in the syntax of
//! [`split_command`](super::gtp::split_command).
//!
//! Option names follow Java and the rest of this core: the weights are `-model`, `--model`,
//! `-weights` or `--weights` (`KataGoRuntimeHelper.findCommandPath`, `inspectSavedEngine`), the
//! config `-config` or `--config`; the value is the next token, or follows `=` in one token
//! (`-model=…`, read like `inspectSavedEngine` reads it). A next token that starts with `-` is
//! another option, not a value: the option before it names no file. A command line that names one
//! of them more than once, with or without a value (KataGo takes several configs), names no single
//! file to show or replace.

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

/// The program, weights and config a local KataGo engine's command line names; the weights and
/// config are each absent when the line names them not at all or more than once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct KataGoFiles {
    /// The program: the line's first token.
    pub program: NamedFile,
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

/// Every file switch a local launch checks, including repeated configs. The option is
/// returned in its canonical spelling for Java's launch resolver, not for display.
pub(crate) fn launch_file_option<'a>(program: &str, arg: &'a str) -> Option<(&'static str, Option<&'a str>)> {
    let (option, inline) = arg.split_once('=').map_or((arg, None), |(k, v)| (k, Some(v)));
    let canonical = if MODEL.iter().any(|s| s.eq_ignore_ascii_case(option)) || super::gtp::leela_weight(program, option) {
        "-model"
    } else if inline.is_none() && option.eq_ignore_ascii_case("-jar") {
        "-jar"
    } else {
        *super::gtp::FILE_PATH_OPTIONS.iter().find(|s| s.eq_ignore_ascii_case(option))?
    };
    Some((canonical, inline))
}

/// Where a file stands in a command line: the bytes to replace, and whether they are the whole
/// `-model=…` token (its `=` is inside quotes, so the option is written again before the new value)
/// or the value alone.
struct Found {
    file: NamedFile,
    span: Range<usize>,
    whole_token: bool,
}

/// The byte at which the first `=` of `raw` (one token as written) stands, when it is outside
/// quotes. Quotes are never `=`, so the first `=` written is the first one the token holds.
fn unquoted_equals(raw: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in raw.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) if c == '=' => return None,
            Some(_) => {}
            None if c == '=' => return Some(at),
            None if c == '\'' || c == '"' => quote = Some(c),
            None => {}
        }
    }
    None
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
                whole_token: false,
            });
        }
        CommandFile::Model => &MODEL,
        CommandFile::Config => &CONFIG,
    };
    // Each time the line names the file: the value found, or `None` for an option without one.
    let mut found: Option<Option<Found>> = None;
    let mut i = 1;
    while i < tokens.len() {
        let token = &tokens[i];
        let hit = if options.contains(&token.value.as_str()) {
            let value = tokens.get(i + 1).filter(|v| !v.value.starts_with('-'));
            if value.is_some() {
                i += 1;
            }
            Some(value.map(|v| Found {
                file: NamedFile {
                    option: token.value.clone(),
                    path: v.value.clone(),
                },
                span: at(&v.span),
                whole_token: false,
            }))
        } else {
            token
                .value
                .split_once('=')
                .filter(|(option, _)| options.contains(option))
                .map(|(option, path)| {
                    let span = at(&token.span);
                    let file = NamedFile {
                        option: option.into(),
                        path: path.into(),
                    };
                    Some(match unquoted_equals(&command[span.clone()]) {
                        Some(equals) => Found {
                            file,
                            span: span.start + equals + 1..span.end,
                            whole_token: false,
                        },
                        None => Found {
                            file,
                            span,
                            whole_token: true,
                        },
                    })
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
    found.flatten()
}

/// The file `command` names as `file`; `None` when it names it not at all or more than once.
pub fn named_file(command: &str, file: CommandFile) -> Option<NamedFile> {
    find(command, file).map(|f| f.file)
}

/// `command` with the value of `file` replaced by `path`, quoted as [`join_command`] quotes; every
/// other byte of the line stays as it was, the option's spelling and form included. In the
/// `-model=…` form only what follows `=` changes, unless that `=` is inside quotes: then the token
/// is written again whole (`-model=…`, quoted as one).
pub fn replace_file(command: &str, file: CommandFile, path: &str) -> Result<String, ReplaceError> {
    let found = find(command, file).ok_or(ReplaceError::NotFound)?;
    let token = if found.whole_token {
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

/// `command` with the value of each token (as the engine receives it: quotes removed) replaced by
/// what `change` makes of it; `None` when `change` changed none. A token `change` leaves (`None`)
/// keeps its bytes. A changed token keeps its quoting: the stretch of its value that changed is
/// written in place when it stands within one quoted or unquoted stretch of the token and the new
/// text needs no other quoting there. Otherwise the token is written again whole, quoted as
/// [`join_command`] quotes; a value it cannot quote leaves the token as it was.
pub fn replace_values(command: &str, change: impl FnMut(&str) -> Option<String>) -> Option<String> {
    replace_tokens(command, change, |text, _| Some(text))
}

/// As [`replace_values`], for paths an import writes into the line: one that a shell would read as
/// more than text (a folder named `R&D`) is quoted. A launch gets the same arguments, and the line
/// stays one simple command.
pub(crate) fn replace_paths(command: &str, change: impl FnMut(&str) -> Option<String>) -> Option<String> {
    replace_tokens(command, change, |text, value| {
        if super::ikatago::simple_command(&text) { return Some(text); }
        let quote = if value.contains('"') { '\'' } else { '"' };
        (!value.contains(quote)).then(|| format!("{quote}{value}{quote}"))
    })
}

fn replace_tokens(command: &str, mut change: impl FnMut(&str) -> Option<String>,
                  finish: impl Fn(String, &str) -> Option<String>) -> Option<String> {
    // Tokens are read from the trimmed line as in `find`; spans count from the untrimmed one.
    let offset = command.len() - command.trim_start().len();
    let mut out: Option<String> = None;
    let mut copied = 0;
    for token in command_tokens(command.trim()) {
        let Some(value) = change(&token.value) else {
            continue;
        };
        let span = token.span.start + offset..token.span.end + offset;
        let Some(text) = rewritten_in_place(&command[span.clone()], &token.value, &value)
            .or_else(|| join_command(std::slice::from_ref(&value)))
            .and_then(|text| finish(text, &value))
        else {
            continue;
        };
        let out = out.get_or_insert_with(|| String::with_capacity(command.len() + text.len()));
        out.push_str(&command[copied..span.start]);
        out.push_str(&text);
        copied = span.end;
    }
    let mut out = out?;
    out.push_str(&command[copied..]);
    Some(out)
}

/// `raw`, one token as written whose value is `old`, rewritten to hold `new` by replacing only the
/// characters that differ: `None` when they do not stand within one quoted or unquoted stretch of
/// `raw`, or when the new characters would need other quoting there.
fn rewritten_in_place(raw: &str, old: &str, new: &str) -> Option<String> {
    // Each character of the value: where it stands in `raw`, and the quote it is inside.
    let mut chars = Vec::with_capacity(raw.len());
    let mut quote = None;
    for (at, c) in raw.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => chars.push((at, c, quote)),
        }
    }
    // The program's value is trimmed: its characters are not all of `raw`'s.
    if !chars.iter().map(|&(_, c, _)| c).eq(old.chars()) {
        return None;
    }
    let new: Vec<char> = new.chars().collect();
    // Leave an anchor in the old value for pure insertions (e.g. making a quoted
    // relative path absolute). Its position and quote delimit the replacement.
    let max_same = chars.len().saturating_sub(1);
    let same_start = chars.iter().zip(&new).take(max_same).take_while(|((_, a, _), b)| a == *b).count();
    let room = max_same.min(new.len()) - same_start;
    let same_end = chars.iter().rev().zip(new.iter().rev()).take(room).take_while(|((_, a, _), b)| a == *b).count();
    let changed = &chars[same_start..chars.len() - same_end];
    let inserted: String = new[same_start..new.len() - same_end].iter().collect();
    let (&(start, _, quote), &(last, last_char, _)) = (changed.first()?, changed.last()?);
    let end = last + last_char.len_utf8();
    // No quote opens or closes among the changed characters: they stand side by side.
    let one_stretch = changed.iter().all(|&(_, _, q)| q == quote)
        && end - start == changed.iter().map(|&(_, c, _)| c.len_utf8()).sum::<usize>();
    let fits = match quote {
        None => !inserted.contains([' ', '"', '\'']),
        Some(q) => !inserted.contains(q),
    };
    (one_stretch && fits).then(|| format!("{}{inserted}{}", &raw[..start], &raw[end..]))
}

/// The program, weights and config of `profile` when it is a KataGo or KataGomo engine that runs on this
/// computer (its program's name holds `katago`; not an SSH, 远程算力 or `ssh …` engine); `None`
/// otherwise.
pub fn local_katago_files(profile: &EngineProfile) -> Option<KataGoFiles> {
    if profile.is_remote_managed() {
        return None;
    }
    let program = named_file(&profile.command, CommandFile::Program)?;
    if !super::tuning::is_local_katago(&profile.command) && (program.path.contains("://") || !super::tuning::is_katagomo_program(&program.path)) {
        return None;
    }
    Some(KataGoFiles {
        program,
        model: named_file(&profile.command, CommandFile::Model),
        config: named_file(&profile.command, CommandFile::Config),
    })
}

/// How the engine list shows an entry (saved or a draft): whether its process runs on another host
/// ([`EngineProfile::is_remote_managed`]: its 远程 tag and thread note), and the files of a local
/// KataGo engine ([`local_katago_files`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct CommandReading {
    /// Its process runs on another host ([`EngineProfile::is_remote_managed`]).
    pub remote: bool,
    /// The local program supports thread benchmarking when the draft category is Go.
    pub benchmark: bool,
    /// Its program, weights and config when it is a local KataGo engine.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub files: Option<KataGoFiles>,
}

/// [`CommandReading`] of `profile`.
pub fn read_command(profile: &EngineProfile) -> CommandReading {
    CommandReading {
        remote: profile.is_remote_managed(),
        benchmark: !profile.is_remote_managed() && super::tuning::is_local_katago(&profile.command),
        files: local_katago_files(profile),
    }
}
