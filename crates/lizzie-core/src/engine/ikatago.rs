//! iKataGo passwords. An iKataGo command (the program's file name starts with `ikatago`, in any
//! case, and the command carries `--password <value>`) keeps its password out of the settings:
//! the saved command reads `--password "{saved-password}"`, and the password itself is kept by
//! `--username` (case kept) through a [`PasswordPort`], which the desktop backs with the system
//! credential store. Only the arguments of the process being started get the real password
//! ([`launch_spec`]); failure messages, logs, diagnostics and every shown command keep the
//! placeholder, and what the client prints of the password is masked ([`Secrets`]). Other
//! programs' commands are never changed, whatever they carry. A password
//! typed into an iKataGo command (an earlier version's settings, a Java import, a hand-written
//! command) moves into the credential store where it can keep it ([`migrate`]).

use std::borrow::Cow;

use super::diagnosis::StartupDiagnosis;
use super::gtp::{self, CommandToken, LaunchSpec};
use crate::api::SshPasswordState;
use crate::sanitize::REDACTED;
use crate::settings::Config;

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
    /// A password moved out of a command: into the credential store only. Returns what the store
    /// held for `user_name` before (`None` for nothing), for [`Self::migration_undo`]. When the
    /// store cannot be read or cannot keep it, fails and leaves this run's passwords as they were.
    fn migration_write(&self, user_name: &str, password: &str) -> Result<Option<String>, StoreUnavailable>;
    /// Puts back what the credential store held for `user_name` before a migration write
    /// (`previous`, or nothing) when the settings that write was for could not be written. The
    /// store only, like the write: this run's passwords stay as they are.
    fn migration_undo(&self, user_name: &str, previous: Option<&str>);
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

/// The positions of the values following a `--password` among `args`.
fn password_values<'a>(args: impl Iterator<Item = &'a str> + Clone + 'a) -> impl Iterator<Item = usize> + 'a {
    args.clone().zip(args.skip(1)).enumerate().filter(|(_, (name, _))| *name == PASSWORD).map(|(at, _)| at + 1)
}

/// What a shell reads as more than one command, a redirection or a substitution, outside quotes.
const SHELL_OPERATORS: [char; 6] = [';', '&', '|', '<', '>', '`'];

/// Whether `line` is one simple command as a shell reads it: outside the quotes the tokenizer
/// knows (`'…'`, `"…"`), no whitespace but spaces, no [`SHELL_OPERATORS`] and no `$(`.
pub(crate) fn simple_command(line: &str) -> bool {
    let mut quote = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if (c.is_whitespace() && c != ' ') || SHELL_OPERATORS.contains(&c) => return false,
            None if c == '$' && chars.peek() == Some(&'(') => return false,
            None => {}
        }
    }
    true
}

/// Whether the arguments of a local start are those of one simple command ([`simple_command`]),
/// as far as they show it: their quotes are gone, so an argument that is a shell operator alone
/// (`||`, `;`, `>`…), or holds other whitespace than spaces, a backtick or `$(`, marks a shell line.
fn simple_args(args: &[String]) -> bool {
    args.iter().all(|arg| {
        let operator = !arg.is_empty() && arg.chars().all(|c| SHELL_OPERATORS.contains(&c));
        !operator && !arg.contains(|c: char| (c.is_whitespace() && c != ' ') || c == '`') && !arg.contains("$(")
    })
}

/// An iKataGo command line: who it logs in as and the password it carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IkatagoCommand<'a> {
    line: &'a str,
    tokens: Vec<CommandToken>,
}

/// `command` as an iKataGo command; `None` for any other command: one not starting an `ikatago…`
/// program, one without `--password <value>` or with more than one (each could be another
/// account's), and a shell line that is not one simple command ([`simple_command`]: a fallback to
/// another client, a second command, other argument separators). Those are saved and started as
/// written. The command is read as a launch reads it: without the spaces and line breaks around
/// it.
pub fn parse(command: &str) -> Option<IkatagoCommand<'_>> {
    let line = command.trim();
    if !simple_command(line) {
        return None;
    }
    let tokens = gtp::command_tokens(line);
    let command = IkatagoCommand { line, tokens };
    (is_ikatago_program(&command.tokens.first()?.value) && command.passwords().count() == 1).then_some(command)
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

    /// The command's `--password` is the placeholder.
    pub fn is_saved(&self) -> bool {
        self.passwords().all(|t| t.value == PLACEHOLDER)
    }

    /// Ensure removing this one flag leaves no other sensitive argument. In particular,
    /// an overlapping --username/--password pair must never make a password the account.
    pub(crate) fn separable(&self, remote: bool) -> bool {
        // Java's local tokenizer does not interpret escapes or expansions. For an SSH
        // launch accept only words whose literal value is identical in the remote shell.
        if remote && !self.tokens.iter().all(|token| {
            let raw = &self.line[token.span.clone()];
            let value = token.value.as_str();
            if raw == value {
                value == PLACEHOLDER || !value.contains(['\\', '$', '`', '*', '?', '[', '#', '~', '{', '}', '(', ')'])
            } else if raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) == Some(value) {
                !value.contains('\'')
            } else {
                raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) == Some(value)
                    && !value.contains(['\\', '$', '`', '"'])
            }
        }) { return false; }
        let Some(user) = self.user_name() else { return false };
        if user.trim().is_empty() || user.trim() != user || user.starts_with('-') || user.contains(char::is_control)
            || self.values().filter(|&v| v == USER_NAME).count() != 1 { return false; }
        let mut rest = self.line.to_string();
        let Some(pair) = self.tokens.windows(2).find(|w| w[0].value == PASSWORD) else { return false };
        rest.replace_range(pair[0].span.start..pair[1].span.end, "");
        let tokens = gtp::command_tokens(&rest);
        last_value(tokens.iter().map(|t| t.value.as_str()), USER_NAME) == Some(user)
            && crate::sanitize::sanitize(&rest) == rest
    }
    /// The command with its `--password` value written as `"{saved-password}"`, the rest as it
    /// was (without the spaces and line breaks around it, as [`parse`] reads it).
    pub fn saved(&self) -> String {
        with_placeholders(self.line, &self.tokens)
    }
}

fn with_placeholders(line: &str, tokens: &[CommandToken]) -> String {
    let mut line = line.to_string();
    for pair in tokens.windows(2).rev().filter(|w| w[0].value == PASSWORD) {
        line.replace_range(pair[1].span.clone(), &format!("\"{PLACEHOLDER}\""));
    }
    line
}

/// `command` in its saved form when it carries a password after `--password`, whatever its program
/// is called: a copy can change the name.
pub(crate) fn login(command: &str) -> Option<String> {
    let line = command.trim();
    let tokens = gtp::command_tokens(line);
    tokens.windows(2).any(|w| w[0].value == PASSWORD && !w[1].value.is_empty()).then(|| with_placeholders(line, &tokens))
}

/// The scan form's command for the iKataGo client at `exe`: the saved form, the password kept
/// apart. `user_name` holds no quote or line break (the form refuses them).
pub fn scan_command(exe: &str, platform: &str, user_name: &str) -> String {
    format!("\"{exe}\" --platform {platform} --username \"{user_name}\" --password \"{PLACEHOLDER}\"")
}

/// Moves the passwords typed into the iKataGo commands of `config`'s engine entries into the
/// credential store, entry by entry in list order, so the later entry of a user name is the one
/// kept, over a password stored before. Only once [`PasswordPort::migration_write`] took an
/// entry's password is its command rewritten to the saved form ([`IkatagoCommand::saved`]), and
/// with it each 引擎对战 side naming the old command: no copy of the password stays, and the side
/// still finds its entry. An entry the store did not take, or whose command names no `--username`,
/// stays as it is. Without `passwords` nothing changes. When the settings changed so cannot be
/// written, [`Migration::undo`] puts the store back as it was.
pub fn migrate(config: &mut Config, passwords: Option<&dyn PasswordPort>) -> Migration {
    let mut migration = Migration::default();
    let Some(passwords) = passwords else { return migration };
    for entry in &mut config.engine.engines {
        let Some((saved, user_name, previous)) = moved(&entry.command, passwords) else { continue };
        migration.previous.push((user_name, previous));
        let typed = std::mem::replace(&mut entry.command, saved);
        for side in [&mut config.matches.first, &mut config.matches.second] {
            if side.commands == typed {
                side.commands.clone_from(&entry.command);
            }
        }
    }
    migration
}

/// What [`migrate`] wrote to the credential store: each user name it wrote, with what the store
/// held before.
#[must_use]
#[derive(Debug, Default)]
pub struct Migration {
    previous: Vec<(String, Option<String>)>,
}

impl Migration {
    /// A command changed.
    pub fn changed(&self) -> bool {
        !self.previous.is_empty()
    }

    /// The settings the migration changed could not be written: the store gets back what it held
    /// before ([`PasswordPort::migration_undo`]), so the entries still saved start as they did.
    pub fn undo(self, passwords: Option<&dyn PasswordPort>) {
        let Some(passwords) = passwords else { return };
        for (user_name, previous) in self.previous.into_iter().rev() {
            passwords.migration_undo(&user_name, previous.as_deref());
        }
    }
}

/// `command`'s saved form once its typed password is in the credential store, with the user name
/// it is kept for and what the store held for it before; `None` when it carries none to move
/// (another program, the placeholder, an empty password, no `--username`) or the store did not take
/// it.
fn moved(command: &str, passwords: &dyn PasswordPort) -> Option<(String, String, Option<String>)> {
    let command = parse(command).filter(|c| !c.is_saved())?;
    let password = command.typed_password();
    if password.is_empty() || password == PLACEHOLDER {
        return None;
    }
    let user_name = command.user_name()?;
    let previous = passwords.migration_write(user_name, password).ok()?;
    Some((command.saved(), user_name.to_string(), previous))
}

/// The launch `spec` starts as: an iKataGo client whose one `--password` is the placeholder gets
/// its user name's password from `passwords` in its place, as an argument of a local process or,
/// for an SSH engine, written into the command its host runs. Every other launch is unchanged
/// (other programs, a password typed into the command, a command with more than one `--password`
/// value or written as a shell line of more than one simple command, cloud engines). Refused,
/// before any process or connection exists, when the command names no `--username` or no
/// password is kept for it.
pub fn launch_spec<'a>(
    spec: &'a LaunchSpec,
    passwords: Option<&dyn PasswordPort>,
) -> Result<Cow<'a, LaunchSpec>, StartupDiagnosis> {
    if spec.cloud.is_some() {
        return Ok(Cow::Borrowed(spec));
    }
    if let Some(remote) = &spec.remote {
        let Some(command) = parse(&remote.command).filter(|c| c.is_saved()) else {
            return Ok(Cow::Borrowed(spec));
        };
        let password = kept(command.user_name(), passwords)?;
        let mut line = command.line.to_string();
        let span = command.passwords().next().unwrap().span.clone();
        line.replace_range(span, &shell_quoted(&password));
        let mut launch = spec.clone();
        launch.remote.as_mut().unwrap().command = line;
        return Ok(Cow::Owned(launch));
    }
    let args = || spec.args.iter().map(String::as_str);
    let mut values = password_values(args());
    let (Some(at), None) = (values.next(), values.next()) else {
        return Ok(Cow::Borrowed(spec));
    };
    if !is_ikatago_program(&spec.program) || spec.args[at] != PLACEHOLDER || !simple_args(&spec.args) {
        return Ok(Cow::Borrowed(spec));
    }
    let password = kept(last_value(args(), USER_NAME), passwords)?;
    let mut launch = spec.clone();
    launch.args[at] = password;
    Ok(Cow::Owned(launch))
}

/// Whether a local start of `command` gets its saved password from [`launch_spec`], with nothing
/// else in the command to keep apart.
pub(crate) fn takes_saved_password(command: &str, roots: &[std::path::PathBuf]) -> bool {
    parse(command).is_some_and(|c| c.is_saved() && c.separable(false))
        && gtp::prepare_launch(command, roots).is_some_and(|spec| launch_spec(&spec, None).is_err())
}

/// Why the credential store cannot take a password over from a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PasswordLoss {
    /// The command names no user to keep it by.
    UserName,
    /// The start would not put the saved password in place of its placeholder.
    Launch,
}

/// Whether an import that saves `before` as `after` (both from [`login`]) would lose the password:
/// one of the two is an iKataGo command, and yet `after` cannot use a saved one. An SSH host
/// (`remote`) runs the command as it is saved.
pub(crate) fn password_loss(before: &str, after: &str, remote: bool, roots: &[std::path::PathBuf]) -> Option<PasswordLoss> {
    let client = parse(after);
    let user = match &client {
        Some(client) => client.user_name().map(str::to_owned),
        None => parse(before)?.user_name().map(str::to_owned),
    };
    if user.is_none_or(|user| user.trim().is_empty()) { return Some(PasswordLoss::UserName); }
    let starts = client.is_some() && (remote
        || gtp::prepare_launch(after, roots).is_some_and(|spec| launch_spec(&spec, None).is_err()));
    (!starts).then_some(PasswordLoss::Launch)
}

/// The passwords in an iKataGo client's started command, as its output may print them. The client
/// names the password when its login fails (`failed to connect to … with password: …`), so what
/// it prints is shown and kept only through [`Self::mask`]. Empty for every other program.
#[derive(Default)]
pub struct Secrets(Vec<String>);

impl Secrets {
    /// Those of `launched`, the launch as [`launch_spec`] gives it to the process.
    pub fn of(launched: &LaunchSpec) -> Secrets {
        let mut texts: Vec<String> = Vec::new();
        if let Some(remote) = &launched.remote {
            let command = remote.command.as_str();
            // As the program recognises it, and as the host's shell, which takes any whitespace
            // between arguments.
            if gtp::command_tokens(command).iter().any(|t| is_ikatago_program(&t.value))
                || command.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'')).any(is_ikatago_program)
            {
                for (at, option) in command.match_indices(PASSWORD) {
                    let rest = &command[at + option.len()..];
                    if let Some(value) = rest.strip_prefix(|c: char| c == '=' || c.is_whitespace()) {
                        texts.extend(shell_word(value.trim_start()));
                    }
                }
            }
        } else if launched.cloud.is_none() && is_ikatago_program(&launched.program) {
            let args = || launched.args.iter().map(String::as_str);
            texts.extend(password_values(args()).map(|at| launched.args[at].clone()));
            texts.extend(args().filter_map(|a| a.strip_prefix(PASSWORD)?.strip_prefix('=')).map(String::from));
        }
        texts.retain(|t| !t.is_empty() && t != PLACEHOLDER);
        // The longest first: one may hold another.
        texts.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        texts.dedup();
        Secrets(texts)
    }

    /// `text` with every password in it masked, whatever characters the password holds.
    pub fn mask<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let mut masked = Cow::Borrowed(text);
        for secret in &self.0 {
            if masked.contains(secret.as_str()) {
                masked = Cow::Owned(masked.replace(secret.as_str(), REDACTED));
            }
        }
        masked
    }
}

/// The first word of `text`, a POSIX shell command line: as written, without the quotes around
/// it, and as the argument the shell makes of it.
fn shell_word(text: &str) -> [String; 2] {
    let (mut written, mut value) = (String::new(), String::new());
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c.is_whitespace() || SHELL_OPERATORS.contains(&c) => break,
            _ if c == '\\' && quote != Some('\'') => {
                written.push(c);
                let Some(next) = chars.next() else { break };
                written.push(next);
                // Between double quotes a backslash only escapes these.
                if quote.is_some() && !matches!(next, '"' | '\\' | '$' | '`') {
                    value.push(c);
                }
                value.push(next);
            }
            _ => {
                written.push(c);
                value.push(c);
            }
        }
    }
    [written, value]
}

/// The password kept for `user_name`, or the refusal for a command without one.
fn kept(user_name: Option<&str>, passwords: Option<&dyn PasswordPort>) -> Result<String, StartupDiagnosis> {
    user_name
        .zip(passwords)
        .and_then(|(user, passwords)| passwords.read(user))
        .filter(|p| !p.is_empty())
        .ok_or_else(|| StartupDiagnosis::IkatagoPasswordMissing { user_name: user_name.map(String::from) })
}

/// `text` as one argument of a POSIX shell command line (an SSH host runs the command through
/// its shell): double quotes, with the characters they leave special escaped.
fn shell_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}
