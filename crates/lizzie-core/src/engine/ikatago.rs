//! iKataGo passwords. An iKataGo command (the program's file name starts with `ikatago`, in any
//! case, and the command carries `--password <value>`) keeps its password out of the settings:
//! the saved command reads `--password "{saved-password}"`, and the password itself is kept by
//! `--username` (case kept) through a [`PasswordPort`], which the desktop backs with the system
//! credential store. Only the arguments of the process being started get the real password
//! ([`launch_spec`]); failure messages, logs, diagnostics and every shown command keep the
//! placeholder. Other programs' commands are never changed, whatever they carry.

use std::borrow::Cow;

use super::diagnosis::StartupDiagnosis;
use super::gtp::{self, CommandToken, LaunchSpec};
use crate::api::SshPasswordState;

/// What a saved iKataGo command carries in place of its password.
pub const PLACEHOLDER: &str = "{saved-password}";
const PASSWORD: &str = "--password";
const USER_NAME: &str = "--username";

/// Where iKataGo passwords are kept, by the `--username` they belong to (compared with case).
/// Entries with one user name share its password; deleting an entry keeps it.
pub trait PasswordPort: Send + Sync {
    /// The password kept for `user_name`: this run's, else the credential store's.
    fn read(&self, user_name: &str) -> Option<String>;
    /// The scan form's password: into the credential store, else (store unavailable) kept for
    /// this run only. Says where it went; an empty password forgets the user name's
    /// ([`SshPasswordState::None`]).
    fn scan_write(&self, user_name: &str, password: &str) -> SshPasswordState;
    /// A password moved out of a command: into the credential store only. When the store cannot
    /// keep it, fails and leaves this run's passwords as they were.
    fn migration_write(&self, user_name: &str, password: &str) -> Result<(), StoreUnavailable>;
}

/// [`PasswordPort::migration_write`] could not reach the credential store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreUnavailable;

/// Whether `program` (a path or a bare name) is the iKataGo client: its file name, without the
/// folder, starts with `ikatago` in any case.
pub fn is_ikatago_program(program: &str) -> bool {
    let name = program.trim().rsplit(['/', '\\']).next().unwrap_or("");
    name.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("ikatago"))
}

/// The value of the last `option` among `args` (the client reads its flags so).
fn last_value<'a>(args: impl Iterator<Item = &'a str> + Clone, option: &str) -> Option<&'a str> {
    args.clone().zip(args.skip(1)).filter(|(name, _)| *name == option).map(|(_, value)| value).last()
}

/// An iKataGo command line: who it logs in as and the password it carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IkatagoCommand<'a> {
    line: &'a str,
    tokens: Vec<CommandToken>,
}

/// `command` as an iKataGo command; `None` for any other command, also an `ikatago…` program
/// without `--password <value>`.
pub fn parse(command: &str) -> Option<IkatagoCommand<'_>> {
    let tokens = gtp::command_tokens(command);
    let command = IkatagoCommand { line: command, tokens };
    (is_ikatago_program(&command.tokens.first()?.value) && command.password().is_some()).then_some(command)
}

impl IkatagoCommand<'_> {
    fn values(&self) -> impl Iterator<Item = &str> + Clone {
        self.tokens.iter().map(|t| t.value.as_str())
    }

    /// The tokens following a `--password`: the values the client may read as its password.
    fn passwords(&self) -> impl Iterator<Item = &CommandToken> {
        self.tokens.windows(2).filter(|w| w[0].value == PASSWORD).map(|w| &w[1])
    }

    fn password(&self) -> Option<&str> {
        last_value(self.values(), PASSWORD)
    }

    /// The `--username` value, if the command names one.
    pub fn user_name(&self) -> Option<&str> {
        last_value(self.values(), USER_NAME)
    }

    /// The password as the command carries it: [`PLACEHOLDER`] once saved, else typed text.
    pub fn typed_password(&self) -> &str {
        self.password().unwrap_or_default()
    }

    /// Every `--password` of the command is the placeholder.
    pub fn is_saved(&self) -> bool {
        self.passwords().all(|t| t.value == PLACEHOLDER)
    }

    /// The command with every `--password` value written as `"{saved-password}"`, the rest as
    /// it was.
    pub fn saved(&self) -> String {
        let mut line = self.line.to_string();
        let spans: Vec<_> = self.passwords().map(|t| t.span.clone()).collect();
        for span in spans.into_iter().rev() {
            line.replace_range(span, &format!("\"{PLACEHOLDER}\""));
        }
        line
    }
}

/// The scan form's command for the iKataGo client at `exe`: the saved form, the password kept
/// apart. `user_name` holds no quote or line break (the form refuses them).
pub fn scan_command(exe: &str, platform: &str, user_name: &str) -> String {
    format!("\"{exe}\" --platform {platform} --username \"{user_name}\" --password \"{PLACEHOLDER}\"")
}

/// The launch `spec` starts as: an iKataGo client whose `--password` is the placeholder gets its
/// user name's password from `passwords` in its place. Every other launch is unchanged (other
/// programs, a password typed into the command, remote and cloud engines). Refused, before any
/// process exists, when the command names no `--username` or no password is kept for it.
pub fn launch_spec<'a>(
    spec: &'a LaunchSpec,
    passwords: Option<&dyn PasswordPort>,
) -> Result<Cow<'a, LaunchSpec>, StartupDiagnosis> {
    let saved = |w: &[String]| w[0] == PASSWORD && w[1] == PLACEHOLDER;
    if spec.remote.is_some()
        || spec.cloud.is_some()
        || !is_ikatago_program(&spec.program)
        || !spec.args.windows(2).any(saved)
    {
        return Ok(Cow::Borrowed(spec));
    }
    let user_name = last_value(spec.args.iter().map(String::as_str), USER_NAME);
    let password = user_name
        .zip(passwords)
        .and_then(|(user, passwords)| passwords.read(user))
        .filter(|p| !p.is_empty())
        .ok_or_else(|| StartupDiagnosis::IkatagoPasswordMissing { user_name: user_name.map(String::from) })?;
    let mut launch = spec.clone();
    for at in 1..launch.args.len() {
        if saved(&launch.args[at - 1..=at]) {
            launch.args[at].clone_from(&password);
        }
    }
    Ok(Cow::Owned(launch))
}
