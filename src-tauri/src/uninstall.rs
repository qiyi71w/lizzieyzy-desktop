//! The commands the Windows uninstaller (`src-tauri/nsis/installer.nsi`) runs before it removes the
//! program. What is deleted is the core's ([`lizzie_core::storage::uninstall`]); here are the
//! command line, the answer files and their words.
//!
//! ```text
//! <program> --uninstall-info   <answer> <language>
//! <program> --uninstall-delete <report> <language> [--settings] [--games <answer>]
//! ```
//!
//! The first writes where the engines and games are: the folder's path on the first line, then what
//! the user should know. The second deletes the ticked parts, the engines and games only in the
//! folder the given answer names, and writes what was not deleted. The files are UTF-16LE without a
//! byte order mark, as NSIS reads them, so a path comes back exactly as it went. `<language>` is the
//! uninstaller's Windows language identifier. Neither command opens a window, starts an engine, logs
//! or makes a file of the program.
//!
//! The uninstaller ends a command that says nothing for a while, so a deletion writes a dot to the
//! standard output as it goes on.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lizzie_core::storage::location::FolderProblem;
use lizzie_core::storage::migration::SystemFiles;
use lizzie_core::storage::uninstall::{self, Choice, Left, Progress, Why};
use lizzie_core::storage::StorageRoots;
use serde::Deserialize;

/// All is done and there is nothing to say; for the first command: the folder can be deleted.
const DONE: i32 = 0;
/// The command could not do its work.
const FAILED: i32 = 1;
/// The command line is not one of these: nothing was done.
const MISUSED: i32 = 2;
/// The file says what stays; for the first command: why the folder cannot be deleted.
const LEFT: i32 = 3;

/// How often, and how long apart, what could not be deleted is tried again. WebView2's processes
/// hold their files for a moment after the program has ended.
const TRIES: u32 = 10;
const BETWEEN: Duration = Duration::from_millis(500);

/// The paths listed under one reason; a folder nobody may write could fill thousands of lines.
const LISTED: usize = 50;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Info { answer: PathBuf, language: Language },
    Delete { report: PathBuf, language: Language, settings: bool, games: Option<PathBuf> },
}

/// The command in the arguments `args` (without the program's name); `None` when they are not for
/// the uninstaller, `Err` when they are but make no command.
fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Result<Command, ()>> {
    let delete = match args.next()?.to_str()? {
        "--uninstall-info" => false,
        "--uninstall-delete" => true,
        _ => return None,
    };
    let mut command = || {
        let file = PathBuf::from(args.next()?);
        let language = Language::of(args.next()?.to_str()?.parse().ok()?);
        if !delete {
            return args.next().is_none().then_some(Command::Info { answer: file, language });
        }
        let (mut settings, mut games) = (false, None);
        while let Some(part) = args.next() {
            match part.to_str()? {
                "--settings" => settings = true,
                "--games" => games = Some(PathBuf::from(args.next()?)),
                _ => return None,
            }
        }
        Some(Command::Delete { report: file, language, settings, games })
    };
    Some(command().ok_or(()))
}

/// Runs the uninstaller's command when this process was started for one; its exit code.
pub fn run(roots: impl FnOnce() -> Option<StorageRoots>) -> Option<i32> {
    let command = match parse(std::env::args_os().skip(1))? {
        Ok(command) => command,
        Err(()) => return Some(MISUSED),
    };
    Some(roots().and_then(|roots| execute(&command, &roots).ok()).unwrap_or(FAILED))
}

fn execute(command: &Command, roots: &StorageRoots) -> io::Result<i32> {
    match command {
        Command::Info { answer, language } => {
            let words = Words::of(*language)?;
            let found = uninstall::engines_and_games(roots, &SystemFiles);
            let mut text = Text::default();
            if let Some(folder) = &found.folder {
                text.path(folder);
            }
            let mut notes = Vec::from_iter(found.problem.clone());
            notes.extend(found.earlier.into_iter().map(|path| Left { path, why: Why::Earlier }));
            text.left(&notes, &words, found.folder.as_deref());
            let choice = Choice { settings: false, games: found.folder };
            text.not_ticked(&uninstall::not_ticked_in(roots, &choice, &notes, &SystemFiles), &words);
            std::fs::write(answer, text.bytes())?;
            Ok(if found.problem.is_some() { LEFT } else { DONE })
        }
        Command::Delete { report, language, settings, games } => {
            let words = Words::of(*language)?;
            let games = games.as_deref().map(shown_folder).transpose()?;
            let choice = Choice { settings: *settings, games };
            let said = Cell::new(Instant::now());
            let alive = || {
                if said.get().elapsed() >= Duration::from_secs(1) {
                    said.set(Instant::now());
                    let mut out = io::stdout();
                    let _ = out.write_all(b".").and_then(|()| out.flush());
                }
            };
            let tries = Cell::new(0);
            let again = || {
                tries.set(tries.get() + 1);
                std::thread::sleep(BETWEEN);
                alive();
                tries.get() <= TRIES
            };
            let left = uninstall::delete(roots, &choice, &SystemFiles, Progress { step: &alive, again: &again });
            let mut text = Text::default();
            text.left(&left, &words, None);
            text.not_ticked(&uninstall::not_ticked_in(roots, &choice, &left, &SystemFiles), &words);
            std::fs::write(report, text.bytes())?;
            Ok(if left.is_empty() { DONE } else { LEFT })
        }
    }
}

/// The folder an answer of the first command names: its first line.
fn shown_folder(answer: &Path) -> io::Result<PathBuf> {
    let bytes = std::fs::read(answer)?;
    let units = bytes.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]]));
    let line: Vec<u16> = units.take_while(|&unit| unit != u16::from(b'\r')).collect();
    if line.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(windows)]
    let folder = <OsString as std::os::windows::ffi::OsStringExt>::from_wide(&line);
    #[cfg(not(windows))]
    let folder = String::from_utf16(&line).map_err(|_| io::ErrorKind::InvalidData)?;
    Ok(folder.into())
}

/// A text for the uninstaller's window.
#[derive(Default)]
struct Text(Vec<u16>);

impl Text {
    fn push(&mut self, text: &str) {
        self.0.extend(text.encode_utf16());
    }

    #[cfg(windows)]
    fn name(&mut self, name: &OsStr) {
        self.0.extend(std::os::windows::ffi::OsStrExt::encode_wide(name));
    }

    #[cfg(not(windows))]
    fn name(&mut self, name: &OsStr) {
        self.push(&name.to_string_lossy());
    }

    fn path(&mut self, path: &Path) {
        self.name(path.as_os_str());
        self.push("\r\n");
    }

    /// Each reason of `left` once, with its paths below it; not the path `known`, which the text
    /// has already.
    fn left(&mut self, left: &[Left], words: &Words, known: Option<&Path>) {
        let mut reasons: Vec<(&str, Vec<&Left>)> = Vec::new();
        for left in left {
            let reason = reason(&left.why, words);
            match reasons.iter_mut().find(|(known, _)| *known == reason) {
                Some((_, all)) => all.push(left),
                None => reasons.push((reason, vec![left])),
            }
        }
        for (reason, all) in reasons {
            if !self.0.is_empty() {
                self.push("\r\n");
            }
            self.push(reason);
            self.push("\r\n");
            for left in all.iter().take(LISTED) {
                let detail = detail(&left.why);
                if known != Some(&left.path) || detail.is_some() {
                    self.name(left.path.as_os_str());
                    match detail {
                        Some(Detail::Target(target)) => {
                            self.push(" → ");
                            self.name(target.as_os_str());
                        }
                        Some(Detail::Error(error)) => self.push(&format!(" ({error})")),
                        None => {}
                    }
                    self.push("\r\n");
                }
            }
            if all.len() > LISTED {
                self.push(&format!("… +{}\r\n", all.len() - LISTED));
            }
        }
    }

    /// What has to stay when the folders above are deleted by hand.
    fn not_ticked(&mut self, paths: &[PathBuf], words: &Words) {
        if paths.is_empty() {
            return;
        }
        self.push("\r\n");
        self.push(&words.not_ticked);
        self.push("\r\n");
        for path in paths {
            self.path(path);
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|unit| unit.to_le_bytes()).collect()
    }
}

enum Detail<'a> {
    Target(&'a Path),
    Error(&'a str),
}

fn detail(why: &Why) -> Option<Detail<'_>> {
    match why {
        Why::Link(target) => target.as_deref().map(Detail::Target),
        Why::Failed(error) | Why::RunningUnknown(error) => Some(Detail::Error(error)),
        Why::Folder(FolderProblem::Record { detail } | FolderProblem::Unreadable { detail }) => Some(Detail::Error(detail)),
        _ => None,
    }
}

/// The languages of the installer: another one is shown in English.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
enum Language {
    English,
    SimpChinese,
    TradChinese,
    Japanese,
    Korean,
}

impl Language {
    /// By the Windows language identifier NSIS has in `$LANGUAGE`.
    fn of(identifier: u16) -> Language {
        match identifier {
            2052 => Language::SimpChinese,
            1028 => Language::TradChinese,
            1041 => Language::Japanese,
            1042 => Language::Korean,
            _ => Language::English,
        }
    }
}

/// What the user is told for each reason, in one language (`src-tauri/nsis/uninstall.json`). The
/// same words serve before and after the deletion.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Words {
    running: String,
    running_unknown: String,
    portable: String,
    unknown: String,
    missing: String,
    not_marked: String,
    unreadable: String,
    moved: String,
    link: String,
    failed: String,
    other_files: String,
    kept: String,
    earlier: String,
    not_ticked: String,
}

impl Words {
    fn of(language: Language) -> io::Result<Words> {
        let mut words: HashMap<Language, Words> = serde_json::from_str(include_str!("../nsis/uninstall.json"))?;
        words.remove(&language).ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

/// What the user is told about everything left for the reason `why`.
fn reason<'a>(why: &Why, words: &'a Words) -> &'a str {
    match why {
        Why::Running => &words.running,
        Why::RunningUnknown(_) => &words.running_unknown,
        Why::Portable => &words.portable,
        Why::Folder(FolderProblem::Record { .. }) => &words.unknown,
        Why::Folder(FolderProblem::Missing) => &words.missing,
        Why::Folder(FolderProblem::NotMarked) => &words.not_marked,
        Why::Folder(FolderProblem::Unreadable { .. }) => &words.unreadable,
        Why::Moved => &words.moved,
        Why::Link(_) => &words.link,
        Why::Failed(_) => &words.failed,
        Why::OtherFiles => &words.other_files,
        Why::Kept => &words.kept,
        Why::Earlier => &words.earlier,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lizzie_core::storage::folder::{MARKER, SUBFOLDERS};
    use lizzie_core::storage::process_lock::ProcessLock;
    use lizzie_core::storage::{location, Platform, SystemDirs};
    use std::fs;

    const LANGUAGES: [(u16, &str); 5] =
        [(1033, "English"), (2052, "SimpChinese"), (1028, "TradChinese"), (1041, "Japanese"), (1042, "Korean")];

    fn args(args: &[&OsStr]) -> Option<Result<Command, ()>> {
        parse(args.iter().map(|arg| arg.to_os_string()))
    }

    fn read(file: &Path) -> String {
        let bytes = fs::read(file).unwrap();
        let units: Vec<u16> = bytes.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]])).collect();
        String::from_utf16(&units).unwrap()
    }

    /// Settings and logs, and engines and games in `folder`, in a home of its own.
    fn home(dir: &Path, folder: &Path) -> StorageRoots {
        let system = SystemDirs { config: dir.join("config"), local_data: dir.join("local"), cache: dir.join("local") };
        let roots = StorageRoots::installed(Platform::Windows, "cn.test", &system);
        fs::create_dir_all(roots.local_data.join("logs")).unwrap();
        fs::create_dir_all(&roots.config).unwrap();
        fs::write(roots.config.join("config.json"), "{}").unwrap();
        for name in SUBFOLDERS {
            fs::create_dir_all(folder.join(name)).unwrap();
        }
        fs::write(folder.join(MARKER), "").unwrap();
        location::write(&roots.local_data, Some(folder), &[], false, &SystemFiles).unwrap();
        roots
    }

    fn run(roots: &StorageRoots, line: &[&OsStr]) -> i32 {
        execute(&args(line).unwrap().unwrap(), roots).unwrap()
    }

    #[test]
    fn long_path_with_spaces_and_other_scripts_comes_back_as_it_went() {
        let dir = tempfile::tempdir().unwrap();
        let mut folder = dir.path().canonicalize().unwrap();
        folder.push("盘 D 囲碁 바둑 🀄");
        // Longer than a Windows path used to be.
        for _ in 0..4 {
            folder.push("引擎与棋谱 engines and games".repeat(2));
        }
        let roots = home(dir.path(), &folder);
        let (answer, report) = (dir.path().join("答 案.txt"), dir.path().join("报 告.txt"));
        assert_eq!(run(&roots, &["--uninstall-info".as_ref(), answer.as_ref(), "2052".as_ref()]), DONE);
        assert_eq!(read(&answer), format!("{}\r\n", folder.display()));
        let delete: [&OsStr; 5] =
            ["--uninstall-delete".as_ref(), report.as_ref(), "2052".as_ref(), "--games".as_ref(), answer.as_ref()];
        assert_eq!(run(&roots, &delete), DONE);
        assert_eq!(read(&report), "");
        assert!(!folder.exists() && roots.config.join("config.json").exists());
    }

    #[test]
    fn only_a_folder_that_can_be_deleted_is_answered_as_one_and_the_reason_is_told() {
        let begins = ["This folder has no ", "这个文件夹里没有", "這個資料夾裡沒有", "このフォルダーには", "이 폴더에는"];
        for ((identifier, _), begins) in LANGUAGES.into_iter().zip(begins) {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().canonicalize().unwrap().join("games folder");
            let roots = home(dir.path(), &folder);
            fs::remove_file(folder.join(MARKER)).unwrap();
            let language = identifier.to_string();
            let (answer, report) = (dir.path().join("a.txt"), dir.path().join("r.txt"));
            assert_eq!(run(&roots, &["--uninstall-info".as_ref(), answer.as_ref(), language.as_ref()]), LEFT);
            let words = Words::of(Language::of(identifier)).unwrap();
            let reason = reason(&Why::Folder(FolderProblem::NotMarked), &words);
            assert!(reason.starts_with(begins), "{identifier}: {reason}");
            assert_eq!(read(&answer), format!("{}\r\n\r\n{reason}\r\n", folder.display()));
            let delete: [&OsStr; 6] = [
                "--uninstall-delete".as_ref(),
                report.as_ref(),
                language.as_ref(),
                "--settings".as_ref(),
                "--games".as_ref(),
                answer.as_ref(),
            ];
            assert_eq!(run(&roots, &delete), LEFT);
            assert_eq!(read(&report), format!("{reason}\r\n{}\r\n", folder.display()));
            assert!(folder.join("games").is_dir() && !roots.config.exists());
        }
    }

    /// The report of deleting the settings alone in `roots`, in the language `identifier`.
    fn settings_report(dir: &Path, roots: &StorageRoots, identifier: u16) -> String {
        let (report, language) = (dir.join("r.txt"), identifier.to_string());
        let delete: [&OsStr; 4] =
            ["--uninstall-delete".as_ref(), report.as_ref(), language.as_ref(), "--settings".as_ref()];
        assert_eq!(run(roots, &delete), LEFT);
        read(&report)
    }

    #[test]
    fn what_to_delete_by_hand_while_the_program_runs_leaves_out_the_engines_and_games() {
        for (identifier, _) in LANGUAGES {
            let dir = tempfile::tempdir().unwrap();
            let roots = home(dir.path(), &dir.path().join("unused"));
            location::clear(&roots.local_data, &SystemFiles).unwrap();
            let folder = roots.default_resources();
            fs::create_dir_all(folder.join("games")).unwrap();
            fs::write(folder.join(MARKER), "").unwrap();
            let running = ProcessLock::start(&roots.local_data);
            let report = settings_report(dir.path(), &roots, identifier);
            drop(running);
            let named: Vec<&Path> = report.lines().map(Path::new).filter(|line| line.is_absolute()).collect();
            assert!(named.contains(&roots.local_data.join("logs").as_path()), "{report}");
            assert!(named.contains(&roots.config.as_path()), "{report}");
            assert!(!named.iter().any(|path| folder.starts_with(path)), "{report}");
        }
    }

    #[test]
    fn a_system_folder_to_delete_by_hand_is_told_with_what_has_to_stay_in_it() {
        for (identifier, _) in LANGUAGES {
            let dir = tempfile::tempdir().unwrap();
            let roots = home(dir.path(), &dir.path().join("folder"));
            // Redirected to a place that cannot be reached now.
            fs::remove_dir_all(roots.config.parent().unwrap()).unwrap();
            let report = settings_report(dir.path(), &roots, identifier);
            let words = Words::of(Language::of(identifier)).unwrap();
            let (_, stays) = report.split_once(&words.not_ticked).expect("says what has to stay");
            for name in ["resources", "strength-models", "contribution", "MyGames", "ContributeGames", location::RECORD] {
                let path = roots.config.join(name);
                assert!(stays.lines().any(|line| Path::new(line) == path), "{name}: {report}");
            }
        }
    }

    /// The uninstaller's page for a program that failed has the names from its own script.
    #[test]
    fn the_script_names_everything_that_is_not_settings() {
        let script = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("nsis/installer.nsi")).unwrap();
        let names = script.lines().find_map(|line| line.strip_prefix("!define NOT_SETTINGS ")).unwrap();
        let names: Vec<&str> = names.trim_matches('"').split("$\\r$\\n").collect();
        assert_eq!(names, uninstall::system_folder_names().collect::<Vec<_>>());
    }

    #[test]
    fn a_line_that_is_not_understood_deletes_nothing() {
        let line = |parts: &[&str]| args(&parts.iter().map(OsStr::new).collect::<Vec<_>>());
        assert_eq!(line(&[]), None);
        assert_eq!(line(&["game.sgf"]), None);
        assert_eq!(line(&["game.sgf", "--uninstall-delete", "r", "1033", "--settings"]), None);
        for parts in [
            &["--uninstall-delete"][..],
            &["--uninstall-delete", "r"],
            &["--uninstall-delete", "--settings", "r", "1033"],
            &["--uninstall-delete", "r", "1033", "--all"],
            &["--uninstall-delete", "r", "1033", "--settings", "--games"],
            &["--uninstall-delete", "r", "1033", "--settings", "/S"],
            &["--uninstall-info", "a", "1033", "--settings"],
        ] {
            assert_eq!(line(parts), Some(Err(())), "{parts:?}");
        }
        assert_eq!(
            line(&["--uninstall-delete", "r", "1054"]),
            Some(Ok(Command::Delete { report: "r".into(), language: Language::English, settings: false, games: None }))
        );
        // Without the answer that was shown, the engines and games part is no command either.
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let roots = home(dir.path(), &folder);
        let missing = Command::Delete {
            report: dir.path().join("r"),
            language: Language::English,
            settings: true,
            games: Some(dir.path().join("no answer")),
        };
        assert!(execute(&missing, &roots).is_err());
        assert!(folder.join("games").is_dir() && roots.config.join("config.json").exists());
    }

    /// The uninstaller's own words: a string missing in one language would be an empty label there.
    #[test]
    fn every_installer_language_has_every_string() {
        let strings = |name: &str| -> Vec<String> {
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("nsis/{name}.nsh"));
            let prefix = format!("${{LANG_{}}}", name.to_uppercase());
            fs::read_to_string(file)
                .unwrap()
                .lines()
                .filter_map(|line| line.strip_prefix("LangString "))
                .map(|line| {
                    let (key, rest) = line.split_once(' ').unwrap();
                    let text = rest.strip_prefix(&prefix).unwrap_or_else(|| panic!("{name}: {line}")).trim();
                    assert!(text.len() > 2 && text.starts_with('"') && text.ends_with('"'), "{name}: {line}");
                    key.to_owned()
                })
                .collect()
        };
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let nsis = &config["bundle"]["windows"]["nsis"];
        // The first language is the one for every other system language.
        assert_eq!(nsis["languages"][0], "English");
        let mut shown: Vec<&str> = nsis["languages"].as_array().unwrap().iter().map(|name| name.as_str().unwrap()).collect();
        shown.sort_unstable();
        let mut known = LANGUAGES.map(|(_, name)| name);
        known.sort_unstable();
        assert_eq!(shown, known);
        for name in known {
            assert_eq!(nsis["customLanguageFiles"][name], format!("nsis/{name}.nsh"));
            assert_eq!(strings(name), strings("English"), "{name}");
        }
    }
}
