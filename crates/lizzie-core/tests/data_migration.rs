//! Moving the data of version `0.1.0` on Windows from Roaming to the local data root, through
//! file operations that put the two folders on one volume or two, fail, or end the process at
//! any step.

#[path = "support/seal.rs"]
mod seal;

#[path = "support/journal.rs"]
mod journal;
use lizzie_core::diagnostics::journal::Event as LogEvent;
use lizzie_core::diagnostics::journal::Notice as LogKind;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use lizzie_core::settings;
use lizzie_core::storage::migration::{self, Files, Kind, Kept, Outcome, SystemFiles, Why, JOURNAL, PARTIAL};
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};

#[path = "support/case.rs"]
mod case;

const ID: &str = "cn.lizzieyzy.desktop";

/// Real file operations, with the Roaming and Local folders optionally on two volumes, copies
/// that come out different, a folder that cannot be listed, and the process ending at a step.
#[derive(Default)]
struct Fake {
    /// The local data root is on another volume: renaming into it is refused.
    other_volume: Option<PathBuf>,
    /// That volume takes the names that are one under this rule for one: a name in it means the
    /// entry there that is one with it ([`case_folding`], [`normalizing`]).
    fold: Option<fn(&str) -> String>,
    corrupt: bool,
    unreadable: Option<PathBuf>,
    /// The process ends during this change (1 is the first).
    end_at: Option<usize>,
    changes: Cell<usize>,
    ended: Cell<bool>,
    log: RefCell<Vec<String>>,
}

impl Fake {
    /// The entry `path` means: on a volume that folds names, the existing entry below the local
    /// data root that each name is one with.
    fn at(&self, path: &Path) -> PathBuf {
        let (Some(root), Some(fold)) = (self.other_volume.as_ref(), self.fold) else { return path.to_path_buf() };
        let Ok(rest) = path.strip_prefix(root) else { return path.to_path_buf() };
        let mut at = root.clone();
        for name in rest.iter() {
            let existing = std::fs::read_dir(&at).ok().and_then(|entries| {
                entries.flatten().map(|e| e.file_name()).find(|n| fold(&n.to_string_lossy()) == fold(&name.to_string_lossy()))
            });
            at.push(existing.as_deref().unwrap_or(name));
        }
        at
    }
    fn alive(&self) -> io::Result<()> {
        if self.ended.get() {
            Err(io::Error::other("the process has ended"))
        } else {
            Ok(())
        }
    }
    /// The changes that were made: the one the process ended at never was.
    fn made(self) -> Vec<String> {
        let mut log = self.log.into_inner();
        if self.ended.get() {
            log.pop();
        }
        log
    }
    /// Counts a change; `Err` when the process ends at it, after `partial` did what a cut-off
    /// change leaves behind.
    fn change(&self, what: String, partial: impl FnOnce()) -> io::Result<()> {
        self.alive()?;
        self.changes.set(self.changes.get() + 1);
        self.log.borrow_mut().push(what);
        if self.end_at == Some(self.changes.get()) {
            partial();
            self.ended.set(true);
            return Err(io::Error::new(ErrorKind::Interrupted, "the process ended"));
        }
        Ok(())
    }
}

impl Files for Fake {
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>> {
        self.alive()?;
        if self.unreadable.as_deref() == Some(dir) {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "refused"));
        }
        SystemFiles.list(&self.at(dir))
    }
    fn kind(&self, path: &Path) -> io::Result<Option<Kind>> {
        self.alive()?;
        SystemFiles.kind(&self.at(path))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("rename {} -> {}", from.display(), to.display()), || {})?;
        if let Some(other) = &self.other_volume {
            if from.starts_with(other) != to.starts_with(other) {
                return Err(io::Error::new(ErrorKind::CrossesDevices, "another volume"));
            }
        }
        SystemFiles.rename(&self.at(from), &self.at(to))
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        // The folders this makes, outermost first, for the checker of durable names.
        let mut made: Vec<String> = dir.ancestors().take_while(|d| !d.exists()).map(|d| d.display().to_string()).collect();
        made.reverse();
        self.change(format!("mkdir {} new {}", dir.display(), made.join("|")), || {})?;
        SystemFiles.create_dir_all(&self.at(dir))
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("copy {} -> {}", from.display(), to.display()), || {
            let bytes = std::fs::read(from).unwrap();
            std::fs::write(to, &bytes[..bytes.len() / 2]).unwrap();
        })?;
        SystemFiles.copy(from, &self.at(to))?;
        if self.corrupt {
            // As long as its source, so only the SHA-256 tells them apart.
            let mut bytes = std::fs::read(to).unwrap();
            bytes[0] ^= 0xff;
            std::fs::write(to, bytes).unwrap();
        }
        Ok(())
    }
    fn sync(&self, path: &Path) -> io::Result<()> {
        self.change(format!("sync {}", path.display()), || {})?;
        SystemFiles.sync(&self.at(path))
    }
    fn digest(&self, file: &Path) -> io::Result<(u64, [u8; 32])> {
        self.alive()?;
        SystemFiles.digest(&self.at(file))
    }
    fn remove_file(&self, file: &Path) -> io::Result<()> {
        self.change(format!("rm {}", file.display()), || {})?;
        SystemFiles.remove_file(&self.at(file))
    }
    fn remove_dir(&self, dir: &Path) -> io::Result<()> {
        self.change(format!("rmdir {}", dir.display()), || {})?;
        SystemFiles.remove_dir(&self.at(dir))
    }
    fn read(&self, file: &Path) -> io::Result<Option<Vec<u8>>> {
        self.alive()?;
        SystemFiles.read(file)
    }
    fn append(&self, file: &Path, text: &str) -> io::Result<()> {
        self.change(format!("journal {}", text.trim()), || {
            SystemFiles.append(file, &text[..text.len() / 2]).unwrap();
        })?;
        SystemFiles.append(file, text)
    }
    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path, keep: &[PathBuf]) -> io::Result<()> {
        self.change("settings".into(), || {})?;
        SystemFiles.store_resource_paths(config_file, resources_dir, keep)
    }
    fn volume(&self, dir: &Path) -> io::Result<u64> {
        self.alive()?;
        Ok(if self.other_volume.as_ref().is_some_and(|other| dir.starts_with(other)) { 2 } else { 1 })
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    roots: StorageRoots,
    roaming: PathBuf,
    local: PathBuf,
}

fn path_text(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn command(resources: &Path) -> String {
    let engine = resources.join("engines").join("windows-x64-cpu").join("katago.exe");
    let weight = resources.join("weights").join("w.bin.gz");
    let config = resources.join("configs").join("gtp.cfg");
    format!(
        "\"{}\" gtp -model \"{}\" -config \"{}\"",
        path_text(&engine),
        path_text(&weight),
        path_text(&config)
    )
}

/// The entries directly in the Roaming folder that are configuration and stay there; every other
/// entry is local data and moves.
const CONFIGURATION: &[&str] = &[
    "config.json",
    "config.json.unreadable-backup",
    "persist.json",
    "opening-libraries.json",
    "themes",
    "hidden-themes.json",
    "sounds",
    "secure-credentials",
    "ssh-known-hosts.json",
];

/// The folder `0.1.0` left in Roaming: its settings and what belongs with them, next to its
/// logs, resources, saves and other data.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let base = |name: &str| dir.path().join(name);
    let system = SystemDirs {
        config: base("Roaming"),
        local_data: base("Local"),
        cache: base("Local"),
    };
    let roots = StorageRoots::installed(Platform::Windows, ID, &system);
    let roaming = base("Roaming").join(ID);
    let local = base("Local").join(ID);
    // The system's own folder is there; the local data root is not yet.
    std::fs::create_dir_all(base("Local")).unwrap();
    let command = command(&roaming.join("resources"));
    let config = serde_json::json!({ "engine": { "engines": [{ "id": "a", "command": command }] } });
    write(&roaming.join("config.json"), config.to_string().as_bytes());
    write(&roaming.join("persist.json"), b"{}");
    write(&roaming.join("config.json.unreadable-backup"), b"not settings");
    write(&roaming.join("opening-libraries.json"), b"[]");
    write(&roaming.join("hidden-themes.json"), b"[]");
    write(&roaming.join("themes").join("mine").join("theme.txt"), b"theme");
    write(&roaming.join("sounds").join("stone.wav"), b"RIFF");
    write(&roaming.join("secure-credentials").join("api-key-1.dpapi"), b"secret");
    write(&roaming.join("ssh-known-hosts.json"), b"{}");
    write(&roaming.join("logs").join("app.log"), b"log");
    write(&roaming.join("logs").join("crash.log"), b"crash");
    let resources = roaming.join("resources");
    write(
        &resources.join("engines").join("windows-x64-cpu").join("katago.exe"),
        &[7; 300_000],
    );
    write(
        &resources.join("weights").join("w.bin.gz"),
        &(0..=255u8).cycle().take(200_000).collect::<Vec<_>>(),
    );
    write(&resources.join("configs").join("gtp.cfg"), b"numSearchThreads = 2");
    std::fs::create_dir_all(resources.join("downloads")).unwrap();
    write(&roaming.join("save").join("save.json"), b"{\"slots\":1}");
    write(&roaming.join("save").join("game1.sgf"), b"(;GM[1])");
    write(&roaming.join("readboard_java").join("config.txt"), b"x");
    write(&roaming.join("chatgpt").join("accounts.json"), b"[]");
    write(&roaming.join("MyGames").join("g.sgf"), b"(;)");
    write(&roaming.join("strength-models").join("m").join("booster.json"), b"{}");
    Setup {
        _dir: dir,
        roots,
        roaming,
        local,
    }
}

/// Every file and folder under `dir`, with the files' content.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            let relative = path.strip_prefix(dir).unwrap().to_path_buf();
            if path.is_dir() {
                out.insert(relative, None);
                stack.push(path);
            } else {
                out.insert(relative, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    out
}

fn top(relative: &Path) -> String {
    relative.iter().next().unwrap().to_str().unwrap().to_string()
}

/// Where everything should be after the move: the configuration in Roaming, the rest in Local;
/// the settings file is checked by [`assert_settings`].
fn assert_moved(s: &Setup, before: &BTreeMap<PathBuf, Option<Vec<u8>>>) {
    let mut roaming = tree(&s.roaming);
    let mut local = tree(&s.local);
    roaming.remove(Path::new("config.json"));
    local.remove(Path::new(JOURNAL));
    let (mut want_roaming, mut want_local) = (BTreeMap::new(), BTreeMap::new());
    for (path, content) in before {
        if path == Path::new("config.json") {
            continue;
        }
        let side = if CONFIGURATION.contains(&top(path).as_str()) {
            &mut want_roaming
        } else {
            &mut want_local
        };
        side.insert(path.clone(), content.clone());
    }
    assert_eq!(roaming, want_roaming, "Roaming keeps the configuration only");
    assert_eq!(local, want_local, "Local holds the rest, unchanged");
}

/// The engine command is in the stored form and reads as the new place.
fn assert_settings(s: &Setup) {
    let config_file = s.roaming.join("config.json");
    let raw = std::fs::read_to_string(&config_file).unwrap();
    assert!(!raw.contains(&path_text(&s.roaming.join("resources"))), "{raw}");
    let stored: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert!(
        stored["engine"]["engines"][0]["command"]
            .as_str()
            .unwrap()
            .starts_with("\"{resources}"),
        "{raw}"
    );
    let resources = s.local.join("resources");
    let loaded = settings::load_config(&config_file, &resources);
    assert_eq!(loaded.config.engine.engines[0].command, command(&resources));
}

fn kept(outcome: &Outcome) -> &[Kept] {
    match outcome {
        Outcome::Finished { kept, .. } | Outcome::Unfinished { kept, .. } => kept,
        Outcome::NotNeeded => &[],
    }
}

#[test]
fn on_one_volume_the_entries_are_renamed() {
    let s = setup();
    let before = tree(&s.roaming);
    let files = Fake::default();
    let outcome = migration::run(&s.roots, &files);
    let Outcome::Finished { moved, kept } = &outcome else {
        panic!("{outcome:?}")
    };
    assert!(kept.is_empty());
    assert_eq!(moved.len(), 7, "{moved:?}");
    assert!(
        !files.log.borrow().iter().any(|step| step.starts_with("copy")),
        "{:?}",
        files.log.borrow()
    );
    assert_moved(&s, &before);
    assert_settings(&s);
    assert!(matches!(migration::run(&s.roots, &Fake::default()), Outcome::NotNeeded));
}

#[test]
fn across_volumes_the_files_are_copied_checked_and_then_removed() {
    let s = setup();
    let before = tree(&s.roaming);
    let files = Fake {
        other_volume: Some(s.local.clone()),
        ..Fake::default()
    };
    let outcome = migration::run(&s.roots, &files);
    assert!(
        matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()),
        "{outcome:?}"
    );
    let log = files.log.borrow();
    // An entry's sources go only after all of its files are copied.
    let last_copy = log
        .iter()
        .rposition(|step| step.starts_with("copy") && step.contains("resources"))
        .unwrap();
    let first_removal = log
        .iter()
        .position(|step| step.starts_with("rm ") && step.contains("resources"))
        .unwrap();
    assert!(last_copy < first_removal, "{log:?}");
    drop(log);
    assert_moved(&s, &before);
    assert_settings(&s);
}

#[test]
fn a_copy_that_differs_from_its_source_stops_the_move_and_keeps_the_source() {
    let s = setup();
    let before = tree(&s.roaming);
    let files = Fake {
        other_volume: Some(s.local.clone()),
        corrupt: true,
        ..Fake::default()
    };
    let outcome = migration::run(&s.roots, &files);
    assert!(
        matches!(&outcome, Outcome::Unfinished { error, .. } if error.kind() == ErrorKind::InvalidData),
        "{outcome:?}"
    );
    assert_eq!(tree(&s.roaming), before);
}

#[test]
fn files_already_in_the_local_folder_are_not_replaced_and_their_sources_stay() {
    for other_volume in [false, true] {
        let s = setup();
        write(&s.local.join("logs").join("app.log"), b"newer log");
        // The same content is no conflict: its source goes.
        write(&s.local.join("logs").join("crash.log"), b"crash");
        let files = Fake {
            other_volume: other_volume.then(|| s.local.clone()),
            ..Fake::default()
        };
        let outcome = migration::run(&s.roots, &files);
        let Outcome::Finished { kept, .. } = &outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(kept, &[Kept { entry: Path::new("logs").join("app.log"), why: Why::Different }]);
        assert_eq!(
            std::fs::read(s.local.join("logs").join("app.log")).unwrap(),
            b"newer log"
        );
        assert_eq!(std::fs::read(s.roaming.join("logs").join("app.log")).unwrap(), b"log");
        assert!(!s.roaming.join("logs").join("crash.log").exists());
        assert_eq!(std::fs::read(s.local.join("logs").join("crash.log")).unwrap(), b"crash");
        assert!(!s.roaming.join("resources").exists());
        assert_settings(&s);
        // Finished: the files left behind are not tried again.
        assert!(matches!(migration::run(&s.roots, &Fake::default()), Outcome::NotNeeded));
        assert_eq!(std::fs::read(s.roaming.join("logs").join("app.log")).unwrap(), b"log");
    }
}

/// Across volumes onto a local data root that takes names in any case for one, as Windows does
/// (by lowercase, which takes U+1F80 and U+1F88 for one, as NTFS does and `Platform::same_name`
/// does not).
fn case_folding(s: &Setup) -> Fake {
    Fake {
        other_volume: Some(s.local.clone()),
        fold: Some(|name| name.to_lowercase()),
        ..Fake::default()
    }
}

/// As [`case_folding`], on a drive that also takes `e` with a combining acute accent and `é` for
/// one (as a drive normalizing names does): a pair no rule of this program sees as one.
fn normalizing(s: &Setup) -> Fake {
    Fake {
        fold: Some(|name| name.to_lowercase().replace("e\u{301}", "é")),
        ..case_folding(s)
    }
}

/// The Roaming folder can hold two names that differ only in case (a folder with per-folder case
/// sensitivity); the local data root on another volume cannot. The folder of the Roaming folder
/// holding them stays whole in Roaming as a conflict; with the resources, the engine commands
/// keep naming them there, each its own file.
#[test]
fn resources_holding_two_names_in_one_case_stay_whole_and_each_command_opens_its_own() {
    let s = setup();
    // The fixture holds `NET.cfg` and `net.cfg` in one Roaming folder, as only a host file system
    // that tells case apart can.
    if !case::tells_case_apart(&s.roaming) {
        return;
    }
    let resources = s.roaming.join("resources");
    write(&resources.join("configs").join("NET.cfg"), b"upper config");
    write(&resources.join("configs").join("net.cfg"), b"lower config");
    let exe = path_text(&resources.join("engines").join("windows-x64-cpu").join("katago.exe"));
    let engines: Vec<_> = ["NET.cfg", "net.cfg"]
        .iter()
        .map(|cfg| {
            let config = path_text(&resources.join("configs").join(cfg));
            serde_json::json!({ "id": cfg, "command": format!("\"{exe}\" gtp -config \"{config}\"") })
        })
        .collect();
    let config_file = s.roaming.join("config.json");
    write(&config_file, serde_json::json!({ "engine": { "engines": engines } }).to_string().as_bytes());
    let before = tree(&resources);

    let outcome = migration::run(&s.roots, &case_folding(&s));
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(kept, &[Kept { entry: PathBuf::from("resources"), why: Why::Different }]);
    assert_eq!(tree(&resources), before);
    assert!(!s.local.join("resources").exists());
    let journal = std::fs::read_to_string(s.local.join(JOURNAL)).unwrap();
    assert!(journal.lines().any(|line| line == r#"{"kept":"resources"}"#), "{journal}");
    let loaded = settings::load_config(&config_file, &s.local.join("resources"));
    for (engine, bytes) in loaded.config.engine.engines.iter().zip([&b"upper config"[..], b"lower config"]) {
        let tokens: Vec<&str> = engine.command.split('"').collect();
        let config = tokens[tokens.iter().position(|t| t.contains("-config")).unwrap() + 1];
        assert_eq!(std::fs::read(config).unwrap(), bytes, "{}", engine.command);
    }
}

/// The save folder holding two games in one case stays whole in Roaming: nothing of it reaches
/// the local data root, and its slot list keeps naming its own games.
#[test]
fn a_save_folder_holding_two_names_in_one_case_stays_whole() {
    let s = setup();
    if !case::tells_case_apart(&s.roaming) {
        return;
    }
    let saves = s.roaming.join("save");
    write(&saves.join("game2.sgf"), b"(;GM[1]C[second])");
    write(&saves.join("GAME2.sgf"), b"(;GM[1]C[SECOND])");
    let slots = serde_json::json!({ "slots": [{ "name": "a" }, { "name": "b" }] }).to_string();
    write(&saves.join("save.json"), slots.as_bytes());
    let before = tree(&saves);

    let outcome = migration::run(&s.roots, &case_folding(&s));
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(kept, &[Kept { entry: PathBuf::from("save"), why: Why::Different }]);
    assert_eq!(tree(&saves), before);
    assert!(!s.local.join("save").exists());
    assert_settings(&s);
}

/// Two names that this program's rule tells apart but the local data root's drive takes for one
/// (U+1F80 and U+1F88, one under NTFS's uppercase table): the copy there shows it, and the folder
/// stays whole in Roaming, both files in it, nothing of it in the local data root.
#[test]
fn a_folder_whose_copy_does_not_keep_every_name_stays_whole() {
    let s = setup();
    if !case::tells_case_apart(&s.roaming) {
        return;
    }
    write(&s.roaming.join("logs").join("\u{1F80}.log"), b"small");
    write(&s.roaming.join("logs").join("\u{1F88}.log"), b"title");
    let logs = tree(&s.roaming.join("logs"));
    assert_eq!(logs.len(), 4, "{logs:?}");

    let outcome = migration::run(&s.roots, &case_folding(&s));
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(kept, &[Kept { entry: PathBuf::from("logs"), why: Why::Different }]);
    assert_eq!(tree(&s.roaming.join("logs")), logs);
    assert!(!s.local.join("logs").exists());
    assert!(std::fs::read_dir(&s.local).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with("logs")));
    assert_settings(&s);
}

/// The process ends at each step of a move with a folder that stays whole for two names in one
/// case; the next start finishes it, and that folder is still whole in Roaming, nothing of it in
/// the local data root.
#[test]
fn a_folder_kept_whole_stays_whole_when_the_move_ends_at_any_step() {
    let fixture = || {
        let s = setup();
        write(&s.roaming.join("logs").join("APP.LOG"), b"upper log");
        s
    };
    if !case::tells_case_apart(&setup().roaming) {
        return;
    }
    let steps = {
        let s = fixture();
        let files = case_folding(&s);
        assert!(matches!(migration::run(&s.roots, &files), Outcome::Finished { .. }));
        files.changes.get()
    };
    for end_at in 1..=steps {
        let s = fixture();
        let logs = tree(&s.roaming.join("logs"));
        let files = Fake {
            end_at: Some(end_at),
            ..case_folding(&s)
        };
        let ended = migration::run(&s.roots, &files);
        assert!(matches!(ended, Outcome::Unfinished { .. }), "{end_at}: {ended:?}");
        let again = migration::run(&s.roots, &case_folding(&s));
        let Outcome::Finished { kept, .. } = &again else {
            panic!("{end_at}: {again:?}")
        };
        assert_eq!(kept, &[Kept { entry: PathBuf::from("logs"), why: Why::Different }], "{end_at}");
        assert_eq!(tree(&s.roaming.join("logs")), logs, "{end_at}");
        assert!(!s.local.join("logs").exists(), "{end_at}");
        assert_settings(&s);
    }
}

/// The local data root already has `logs` (made by an earlier start of this version), and the
/// Roaming `logs` holds two names the local drive takes for one, with the same content. Moving
/// to the existing folder, uninterrupted or ended at any step and started again: `logs` stays
/// whole in Roaming, unchanged, and the journal keeps it.
#[test]
fn into_an_existing_folder_two_names_taken_for_one_keep_the_folder_whole() {
    let fixture = || {
        let s = setup();
        write(&s.roaming.join("logs").join("\u{1F80}.log"), b"same");
        write(&s.roaming.join("logs").join("\u{1F88}.log"), b"same");
        std::fs::create_dir_all(s.local.join("logs")).unwrap();
        s
    };
    if !case::tells_case_apart(&setup().roaming) {
        return;
    }
    let steps = {
        let s = fixture();
        let files = case_folding(&s);
        assert!(matches!(migration::run(&s.roots, &files), Outcome::Finished { .. }));
        files.changes.get()
    };
    for end_at in std::iter::once(None).chain((1..=steps).map(Some)) {
        let s = fixture();
        let logs = tree(&s.roaming.join("logs"));
        if end_at.is_some() {
            let files = Fake { end_at, ..case_folding(&s) };
            let ended = migration::run(&s.roots, &files);
            assert!(matches!(ended, Outcome::Unfinished { .. }), "{end_at:?}: {ended:?}");
        }
        let again = migration::run(&s.roots, &case_folding(&s));
        let Outcome::Finished { kept, .. } = &again else {
            panic!("{end_at:?}: {again:?}")
        };
        assert_eq!(kept, &[Kept { entry: PathBuf::from("logs"), why: Why::Different }], "{end_at:?}");
        assert_eq!(tree(&s.roaming.join("logs")), logs, "{end_at:?}");
        let journal = std::fs::read_to_string(s.local.join(JOURNAL)).unwrap();
        assert!(journal.lines().any(|line| line == r#"{"kept":"logs"}"#), "{end_at:?}: {journal}");
        assert_settings(&s);
    }
}

/// Two names that no rule of this program takes for one but the local drive does, as a folder
/// and a file (the copy cannot even be made) or as two files (the copy keeps one name): the
/// move finishes with the folder whole in Roaming, unchanged, nothing of it in the local data
/// root, not even a copy under way.
#[test]
fn names_the_local_drive_alone_takes_for_one_keep_the_folder_whole() {
    for folder in [false, true] {
        let s = setup();
        if !case::tells_case_apart(&s.roaming) {
            return;
        }
        let logs = s.roaming.join("logs");
        if folder {
            write(&logs.join("e\u{301}").join("x.log"), b"in a folder");
        } else {
            write(&logs.join("e\u{301}"), b"decomposed");
        }
        write(&logs.join("é"), b"composed");
        let before = tree(&logs);

        let outcome = migration::run(&s.roots, &normalizing(&s));
        let Outcome::Finished { kept, .. } = &outcome else {
            panic!("{folder}: {outcome:?}")
        };
        assert_eq!(kept, &[Kept { entry: PathBuf::from("logs"), why: Why::Different }], "{folder}");
        assert_eq!(tree(&logs), before, "{folder}");
        let local: Vec<_> = std::fs::read_dir(&s.local).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(local.iter().all(|name| !name.to_string_lossy().starts_with("logs")), "{folder}: {local:?}");
        assert_settings(&s);
    }
}

/// On one volume a rename takes a folder as it is: a save folder with names in two cases, and a
/// folder with a folder in it that cannot be listed, move like any other.
#[test]
fn on_one_volume_folders_move_as_they_are_whatever_names_they_hold() {
    let s = setup();
    if !case::tells_case_apart(&s.roaming) {
        return;
    }
    write(&s.roaming.join("save").join("game2.sgf"), b"(;C[lower])");
    write(&s.roaming.join("save").join("GAME2.sgf"), b"(;C[upper])");
    write(&s.roaming.join("logs").join("closed").join("x.log"), b"x");
    let save = tree(&s.roaming.join("save"));
    let files = Fake {
        unreadable: Some(s.roaming.join("logs").join("closed")),
        ..Fake::default()
    };
    let outcome = migration::run(&s.roots, &files);
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert!(kept.is_empty(), "{kept:?}");
    assert_eq!(tree(&s.local.join("save")), save);
    assert_eq!(std::fs::read(s.local.join("logs").join("closed").join("x.log")).unwrap(), b"x");
    assert_settings(&s);
}

/// Every path the saved engine command names opens the bytes it named before the move.
fn assert_commands_open_their_files(s: &Setup) {
    let loaded = settings::load_config(&s.roaming.join("config.json"), &s.local.join("resources"));
    let command = &loaded.config.engine.engines[0].command;
    let tokens: Vec<&str> = command.split('"').collect();
    let path = |option: &str| tokens[tokens.iter().position(|t| t.contains(option)).unwrap() + 1];
    assert_eq!(std::fs::read(tokens[1]).unwrap(), vec![7; 300_000], "{command}");
    assert_eq!(std::fs::read(path("-model")).unwrap(), (0..=255u8).cycle().take(200_000).collect::<Vec<_>>(), "{command}");
    assert_eq!(std::fs::read(path("-config")).unwrap(), b"numSearchThreads = 2", "{command}");
}

/// On one volume, into a local `resources/` that already has the same weight (an earlier start of
/// this version) but no engines, with two names in two cases in a later folder of the Roaming
/// `resources/`: uninterrupted, or ended at any step and started again, the move finishes,
/// keeps nothing of `resources/`, and the saved command opens the engine, weight and config it
/// named.
#[test]
fn on_one_volume_a_merge_with_an_equal_file_never_checks_names() {
    let fixture = || {
        let s = setup();
        write(&s.roaming.join("resources").join("z").join("A.txt"), b"upper");
        write(&s.roaming.join("resources").join("z").join("a.txt"), b"lower");
        write(
            &s.local.join("resources").join("weights").join("w.bin.gz"),
            &(0..=255u8).cycle().take(200_000).collect::<Vec<_>>(),
        );
        s
    };
    if !case::tells_case_apart(&setup().roaming) {
        return;
    }
    let steps = {
        let s = fixture();
        let files = Fake::default();
        assert!(matches!(migration::run(&s.roots, &files), Outcome::Finished { .. }));
        files.changes.get()
    };
    for end_at in std::iter::once(None).chain((1..=steps).map(Some)) {
        let s = fixture();
        if end_at.is_some() {
            let ended = migration::run(&s.roots, &Fake { end_at, ..Fake::default() });
            assert!(matches!(ended, Outcome::Unfinished { .. }), "{end_at:?}: {ended:?}");
        }
        let again = migration::run(&s.roots, &Fake::default());
        let Outcome::Finished { kept, .. } = &again else {
            panic!("{end_at:?}: {again:?}")
        };
        assert!(kept.iter().all(|k| !k.entry.starts_with("resources")), "{end_at:?}: {kept:?}");
        assert_commands_open_their_files(&s);
        assert_eq!(std::fs::read(s.local.join("resources").join("z").join("A.txt")).unwrap(), b"upper", "{end_at:?}");
        assert_eq!(std::fs::read(s.local.join("resources").join("z").join("a.txt")).unwrap(), b"lower", "{end_at:?}");
    }
}

/// On one volume, a file already in the local folder with the same content, then a later folder
/// that cannot be listed: the folder is renamed with the rest and the move finishes.
#[test]
fn on_one_volume_an_equal_file_then_a_folder_that_cannot_be_listed_does_not_stop_the_move() {
    let s = setup();
    write(&s.local.join("logs").join("app.log"), b"log");
    write(&s.roaming.join("logs").join("z").join("x.log"), b"x");
    let files = Fake {
        unreadable: Some(s.roaming.join("logs").join("z")),
        ..Fake::default()
    };
    let outcome = migration::run(&s.roots, &files);
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert!(kept.is_empty(), "{kept:?}");
    assert_eq!(std::fs::read(s.local.join("logs").join("z").join("x.log")).unwrap(), b"x");
    assert!(!s.roaming.join("logs").exists());
    assert_settings(&s);
}

#[test]
fn a_roaming_folder_that_cannot_be_read_is_left_as_it_is_until_the_next_start() {
    let s = setup();
    let before = tree(&s.roaming);
    let files = Fake {
        unreadable: Some(s.roaming.clone()),
        ..Fake::default()
    };
    let outcome = migration::run(&s.roots, &files);
    assert!(
        matches!(&outcome, Outcome::Unfinished { error, .. } if error.kind() == ErrorKind::PermissionDenied),
        "{outcome:?}"
    );
    assert_eq!(tree(&s.roaming), before);
    assert_eq!(tree(&s.local).keys().collect::<Vec<_>>(), vec![Path::new(JOURNAL)]);
    // Start-up passes it on to the interface, which says so once.
    let mut wb = lizzie_core::workbench::Workbench::new(s.roots.storage(), None, Box::new(NoEngines), Vec::new());
    wb.report_unfinished_data_move();
    assert!(wb.view(true).data_move_unfinished);
    assert!(!wb.view(true).data_move_unfinished);
    seal::journal(wb.diagnostics());
    drop(wb);
    // The failed start has its own local journal. The retry must preserve it alongside
    // the old files from Roaming, including the original log.
    let mut before = before;
    let local_logs = tree(&s.local.join("logs"));
    assert!(local_logs.keys().any(|path| path.starts_with("journal-v1") && path.extension().is_some_and(|e| e == "jsonl")));
    for (path, contents) in local_logs {
        assert!(path.starts_with("journal-v1"));
        assert!(before.insert(Path::new("logs").join(path), contents).is_none());
    }

    let outcome = migration::run(&s.roots, &Fake::default());
    assert!(
        matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()),
        "{outcome:?}"
    );
    assert_moved(&s, &before);
    assert_settings(&s);
}

struct NoEngines;
impl lizzie_core::engine::runtime::Launcher for NoEngines {
    fn launch(
        &self,
        _: lizzie_core::engine::runtime::InstanceId,
        _: &lizzie_core::engine::gtp::LaunchSpec,
    ) -> io::Result<Box<dyn lizzie_core::engine::runtime::EngineIo>> {
        Err(io::Error::other("no engines here"))
    }
}

/// The process ends at each step in turn (mid-copy and mid-journal-line included, and before the
/// settings are rewritten); the next start finishes the move with nothing taken for a conflict.
#[test]
fn a_move_ended_at_any_step_finishes_at_the_next_start() {
    for other_volume in [false, true] {
        let volume = |s: &Setup| other_volume.then(|| s.local.clone());
        let steps = {
            let s = setup();
            let files = Fake {
                other_volume: volume(&s),
                ..Fake::default()
            };
            assert!(matches!(migration::run(&s.roots, &files), Outcome::Finished { .. }));
            files.changes.get()
        };
        assert!(steps > 10, "{steps}");
        for end_at in 1..=steps {
            let s = setup();
            let before = tree(&s.roaming);
            let files = Fake {
                other_volume: volume(&s),
                end_at: Some(end_at),
                ..Fake::default()
            };
            let ended = migration::run(&s.roots, &files);
            assert!(
                matches!(ended, Outcome::Unfinished { .. }),
                "{other_volume} {end_at}: {ended:?}"
            );
            let step = files.log.borrow().last().cloned().unwrap();
            let next = Fake {
                other_volume: volume(&s),
                ..Fake::default()
            };
            let again = migration::run(&s.roots, &next);
            if other_volume {
                let log = [files.made(), next.made()].concat();
                assert_durable_before_removal(&s, &log, &[]);
            }
            assert!(
                matches!(&again, Outcome::Finished { .. }),
                "{other_volume} {end_at} {step}: {again:?}"
            );
            assert!(kept(&again).is_empty(), "{other_volume} {end_at} {step}: {again:?}");
            assert_moved(&s, &before);
            assert_settings(&s);
            assert!(
                matches!(migration::run(&s.roots, &Fake::default()), Outcome::NotNeeded),
                "{end_at} {step}"
            );
        }
    }
}

#[test]
fn a_finished_move_never_runs_again() {
    let s = setup();
    assert!(matches!(
        migration::run(&s.roots, &SystemFiles),
        Outcome::Finished { .. }
    ));
    write(&s.roaming.join("logs").join("later.log"), b"later");
    assert!(matches!(migration::run(&s.roots, &SystemFiles), Outcome::NotNeeded));
    assert!(s.roaming.join("logs").join("later.log").exists());
}

/// The local data root is the Roaming folder itself under another name (here a link to it):
/// there is nothing to move, and every file stays as it is.
#[cfg(unix)]
#[test]
fn a_local_data_root_that_is_the_roaming_folder_moves_and_removes_nothing() {
    for other_volume in [false, true] {
        let s = setup();
        std::os::unix::fs::symlink(&s.roaming, &s.local).unwrap();
        let before = tree(&s.roaming);
        let outcome = migration::run(
            &s.roots,
            &Fake {
                other_volume: other_volume.then(|| s.local.clone()),
                ..Fake::default()
            },
        );
        assert!(matches!(outcome, Outcome::NotNeeded), "{outcome:?}");
        assert_eq!(tree(&s.roaming), before, "{other_volume}");
    }
}

#[test]
fn a_new_installation_records_the_move_as_finished() {
    let dir = tempfile::tempdir().unwrap();
    let system = SystemDirs {
        config: dir.path().join("Roaming"),
        local_data: dir.path().join("Local"),
        cache: dir.path().join("Local"),
    };
    let roots = StorageRoots::installed(Platform::Windows, ID, &system);
    assert!(
        matches!(migration::run(&roots, &SystemFiles), Outcome::Finished { moved, kept } if moved.is_empty() && kept.is_empty())
    );
    assert!(!dir.path().join("Roaming").join(ID).join("config.json").exists());
    assert!(matches!(migration::run(&roots, &SystemFiles), Outcome::NotNeeded));
}

#[test]
fn other_systems_have_nothing_to_move() {
    let dir = tempfile::tempdir().unwrap();
    let support = dir.path().join("Application Support");
    for platform in [Platform::Linux, Platform::MacOs] {
        let system = SystemDirs {
            config: support.clone(),
            local_data: support.clone(),
            cache: dir.path().join("Caches"),
        };
        let roots = StorageRoots::installed(platform, ID, &system);
        write(&support.join(ID).join("logs").join("app.log"), b"log");
        assert!(matches!(migration::run(&roots, &SystemFiles), Outcome::NotNeeded));
        assert!(!support.join(ID).join(JOURNAL).exists());
    }
}

/// [`Fake`], but the removal of one source file fails once, as when another program holds it open.
struct FailRemoveOnce {
    inner: Fake,
    target: PathBuf,
    failed: Cell<bool>,
}

impl Files for FailRemoveOnce {
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, Kind)>> {
        self.inner.list(dir)
    }
    fn kind(&self, path: &Path) -> io::Result<Option<Kind>> {
        self.inner.kind(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.rename(from, to)
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        self.inner.create_dir_all(dir)
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.inner.copy(from, to)
    }
    fn sync(&self, path: &Path) -> io::Result<()> {
        self.inner.sync(path)
    }
    fn digest(&self, file: &Path) -> io::Result<(u64, [u8; 32])> {
        self.inner.digest(file)
    }
    fn remove_file(&self, file: &Path) -> io::Result<()> {
        if file == self.target && !self.failed.replace(true) {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "in use"));
        }
        self.inner.remove_file(file)
    }
    fn remove_dir(&self, dir: &Path) -> io::Result<()> {
        self.inner.remove_dir(dir)
    }
    fn read(&self, file: &Path) -> io::Result<Option<Vec<u8>>> {
        self.inner.read(file)
    }
    fn append(&self, file: &Path, text: &str) -> io::Result<()> {
        self.inner.append(file, text)
    }
    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path, keep: &[PathBuf]) -> io::Result<()> {
        self.inner.store_resource_paths(config_file, resources_dir, keep)
    }
    fn volume(&self, dir: &Path) -> io::Result<u64> {
        self.inner.volume(dir)
    }
}

fn slot(sgf: &[u8]) -> lizzie_core::recovery::SlotWrite<'_> {
    lizzie_core::recovery::SlotWrite {
        meta: lizzie_core::recovery::SlotMeta::default(),
        sgf,
        png: None,
    }
}

/// Every file's content in both folders.
fn all_content(s: &Setup) -> Vec<Vec<u8>> {
    tree(&s.roaming).into_values().chain(tree(&s.local).into_values()).flatten().collect()
}

/// A move across volumes stops when a source cannot be removed; the program starts on the local
/// data and the user saves over slot 1 there. The next start keeps that game, and the earlier one
/// stays in Roaming.
#[test]
fn a_game_saved_after_a_stopped_move_is_not_replaced_at_the_next_start() {
    let s = setup();
    let old_saves = s.roaming.join("save");
    let slots = serde_json::json!({ "slots": [{ "name": "old" }] }).to_string();
    write(&old_saves.join("save.json"), slots.as_bytes());
    let files = FailRemoveOnce {
        inner: Fake {
            other_volume: Some(s.local.clone()),
            ..Fake::default()
        },
        target: old_saves.join("game1.sgf"),
        failed: Cell::new(false),
    };
    let first = migration::run(&s.roots, &files);
    assert!(matches!(first, Outcome::Unfinished { .. }), "{first:?}");
    let saves = s.local.join("save");
    let mut store = lizzie_core::recovery::Store::open(&saves);
    store.overwrite(1, slot(b"(;GM[1]C[newer game])")).unwrap();
    let again = migration::run(
        &s.roots,
        &Fake {
            other_volume: Some(s.local.clone()),
            ..Fake::default()
        },
    );
    assert!(matches!(again, Outcome::Finished { .. }), "{again:?}");
    assert_eq!(std::fs::read(saves.join("game1.sgf")).unwrap(), b"(;GM[1]C[newer game])");
    assert!(all_content(&s).iter().any(|c| c == b"(;GM[1])"), "the earlier game is gone");
}

/// The local data root already has saves of its own (a slot list, or games without one): the
/// saves of 0.1.0 stay together in Roaming, and new slots never write over an earlier game, the
/// local one included, which stays a slot.
#[test]
fn saves_already_in_the_local_folder_keep_the_old_saves_together() {
    for local_list in [true, false] {
        let s = setup();
        let old_saves = s.roaming.join("save");
        let two = serde_json::json!({ "slots": [{ "name": "a" }, { "name": "b" }] }).to_string();
        write(&old_saves.join("save.json"), two.as_bytes());
        write(&old_saves.join("game2.sgf"), b"(;GM[1]C[old second game])");
        let roaming_saves = tree(&old_saves);
        let saves = s.local.join("save");
        if local_list {
            let one = serde_json::json!({ "slots": [{ "name": "local" }] }).to_string();
            write(&saves.join("save.json"), one.as_bytes());
        }
        write(&saves.join("game1.sgf"), b"(;GM[1]C[local game])");
        let local_saves = tree(&saves);
        let outcome = migration::run(&s.roots, &Fake::default());
        assert!(matches!(outcome, Outcome::Finished { .. }), "{outcome:?}");
        assert_eq!(tree(&old_saves), roaming_saves, "{local_list}");
        assert_eq!(tree(&saves), local_saves, "{local_list}");
        let mut store = lizzie_core::recovery::Store::open(&saves);
        store.add(slot(b"(;GM[1]C[brand new])")).unwrap();
        store.add(slot(b"(;GM[1]C[another])")).unwrap();
        let all = all_content(&s);
        for game in [&b"(;GM[1])"[..], b"(;GM[1]C[old second game])"] {
            assert!(all.iter().any(|c| c == game), "{local_list}: {}", String::from_utf8_lossy(game));
        }
        let store = lizzie_core::recovery::Store::open(&saves);
        let slots: Vec<Vec<u8>> = (1..=store.manual_count())
            .map(|index| {
                let (path, _) = store.slot(lizzie_core::api::SlotRef::Manual { index }).unwrap();
                std::fs::read(path).unwrap()
            })
            .collect();
        assert_eq!(
            slots,
            [&b"(;GM[1]C[local game])"[..], b"(;GM[1]C[brand new])", b"(;GM[1]C[another])"],
            "{local_list}"
        );
    }
    // An empty save folder is no saves: the old ones move into it.
    let s = setup();
    let saves = s.local.join("save");
    std::fs::create_dir_all(&saves).unwrap();
    let outcome = migration::run(&s.roots, &Fake::default());
    assert!(matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()), "{outcome:?}");
    assert_eq!(std::fs::read(saves.join("game1.sgf")).unwrap(), b"(;GM[1])");
}

/// A resource file that stayed in Roaming (the local data root had a different one of that name)
/// is still the one the settings name, not the local file.
#[test]
fn a_resource_that_stays_in_roaming_is_still_the_one_the_settings_name() {
    for other_volume in [false, true] {
        let s = setup();
        let (config_file, resources) = (s.roaming.join("config.json"), s.local.join("resources"));
        write(&resources.join("configs").join("gtp.cfg"), b"numSearchThreads = 64");
        let outcome = migration::run(
            &s.roots,
            &Fake {
                other_volume: other_volume.then(|| s.local.clone()),
                ..Fake::default()
            },
        );
        assert!(matches!(outcome, Outcome::Finished { .. }), "{outcome:?}");
        let loaded = settings::load_config(&config_file, &resources);
        let command = &loaded.config.engine.engines[0].command;
        let tokens: Vec<&str> = command.split('"').collect();
        let config = tokens[tokens.iter().position(|t| t.contains("-config")).unwrap() + 1];
        assert_eq!(std::fs::read(config).unwrap(), b"numSearchThreads = 2", "{command}");
        // The files that moved are found in their new place.
        let engine = tokens[1];
        assert_eq!(std::fs::read(engine).unwrap(), vec![7; 300_000], "{command}");
        assert!(Path::new(engine).starts_with(&resources), "{command}");
    }
}

/// A settings file of an earlier version that has no layouts yet: after the move the workbench
/// upgrades its layout state as it does when the file is read in place.
#[test]
fn the_settings_rewrite_keeps_an_earlier_layout_state() {
    use lizzie_core::layout::{Format, LayoutId};
    let s = setup();
    let old_config = s.roaming.join("config.json");
    let config = serde_json::json!({
        "ui": { "extraMode": "FourSub" },
        "panels": { "classicMode": false, "showSubBoard": true, "showWinrateGraph": true, "showComment": true,
            "showVariationGraph": true, "showListPane": true, "showCaptured": true, "showStatus": true, "largeSubBoard": false },
        "engine": { "engines": [{ "id": "a", "command": command(&s.roaming.join("resources")) }] }
    });
    write(&old_config, config.to_string().as_bytes());
    let outcome = migration::run(&s.roots, &Fake::default());
    assert!(matches!(outcome, Outcome::Finished { .. }), "{outcome:?}");
    assert_settings(&s);
    let mut wb = lizzie_core::workbench::Workbench::new(s.roots.storage(), Some("zh-CN"), Box::new(NoEngines), Vec::new());
    assert_eq!(wb.view(false).settings.layouts.current, LayoutId::BuiltIn(Format::FourSub));
}

/// What the move reports for the log names entries within the data folders, never a full path.
#[test]
fn the_move_reports_no_full_paths() {
    let s = setup();
    write(&s.local.join("resources").join("configs").join("gtp.cfg"), b"other");
    let outcome = migration::run(&s.roots, &Fake::default());
    assert!(!kept(&outcome).is_empty(), "{outcome:?}");
    for kept in kept(&outcome) {
        let text = kept.entry.display().to_string();
        assert!(!text.contains(&path_text(&s.roaming)) && !text.contains(&path_text(&s.local)), "{text}");
        assert!(s.roaming.join(&kept.entry).exists(), "{text}");
    }
    let s = setup();
    let outcome = migration::run(
        &s.roots,
        &Fake {
            other_volume: Some(s.local.clone()),
            corrupt: true,
            ..Fake::default()
        },
    );
    let Outcome::Unfinished { error, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    let text = error.to_string();
    assert!(!text.contains(&path_text(&s.roaming)) && !text.contains(&path_text(&s.local)), "{text}");
}

/// What a power cut could take back, followed through the steps of `log` (one start across
/// volumes, or an interrupted one and the next): a copied file's content until the file is synced,
/// and the name of what a step put in a folder (a copy, a folder made, the local data root and the
/// folders above it included, a copy renamed into place) until that folder is synced. `fresh`
/// names entries already in the local data root whose names are not on disk yet. A source file may
/// go only when no copy of its whole entry (every file and folder under the entry's top-level name)
/// could be taken back, nor a name on the way to the entry.
fn assert_durable_before_removal(s: &Setup, log: &[String], fresh: &[PathBuf]) {
    let mut content: HashSet<PathBuf> = HashSet::new();
    let mut names: HashSet<PathBuf> = fresh.iter().cloned().collect();
    let pair = |rest: &str| {
        let (from, to) = rest.split_once(" -> ").unwrap();
        (PathBuf::from(from), PathBuf::from(to))
    };
    for (i, step) in log.iter().enumerate() {
        if let Some(rest) = step.strip_prefix("copy ") {
            let (_, to) = pair(rest);
            content.insert(to.clone());
            names.insert(to);
        } else if let Some(rest) = step.strip_prefix("mkdir ") {
            let (_, made) = rest.split_once(" new ").unwrap();
            names.extend(made.split('|').filter(|dir| !dir.is_empty()).map(PathBuf::from));
        } else if let Some(path) = step.strip_prefix("sync ") {
            let path = Path::new(path);
            content.remove(path);
            names.retain(|name| name.parent() != Some(path));
        } else if let Some(rest) = step.strip_prefix("rename ") {
            let (from, to) = pair(rest);
            let follow = |set: &mut HashSet<PathBuf>| {
                *set = set
                    .drain()
                    .map(|path| match path.strip_prefix(&from) {
                        Ok(below) if below.as_os_str().is_empty() => to.clone(),
                        Ok(below) => to.join(below),
                        Err(_) => path,
                    })
                    .collect();
            };
            follow(&mut content);
            follow(&mut names);
            // A copy put into place; a source renamed on one volume is moved, not copied.
            if from.starts_with(&s.local) {
                names.insert(to);
            }
        } else if let Some(source) = step.strip_prefix("rm ") {
            let Ok(relative) = Path::new(source).strip_prefix(&s.roaming) else {
                continue;
            };
            let entry = s.local.join(relative.iter().next().unwrap());
            let open: Vec<&PathBuf> = content.iter().filter(|copy| copy.starts_with(&entry)).collect();
            assert!(open.is_empty(), "step {i} {step}: copies not on disk {open:?}\n{log:#?}");
            let unnamed: Vec<&PathBuf> = names
                .iter()
                .filter(|name| name.starts_with(&entry) || entry.starts_with(name))
                .collect();
            assert!(unnamed.is_empty(), "step {i} {step}: not durably in their folders {unnamed:?}\n{log:#?}");
        }
    }
}

/// Across volumes a source goes only after its copy is on disk, renamed into place and named
/// durably in its folder. The process ends where a copy is written but not on disk, where it is on
/// disk but not in place, and where it is in place with its source not yet removed: the next start
/// finishes, again in that order, and nothing is lost.
#[test]
fn across_volumes_a_source_goes_only_after_its_copy_is_durable_and_in_place() {
    let s = setup();
    let before = tree(&s.roaming);
    let files = Fake {
        other_volume: Some(s.local.clone()),
        ..Fake::default()
    };
    assert!(matches!(migration::run(&s.roots, &files), Outcome::Finished { .. }));
    let log = files.log.into_inner();
    assert_durable_before_removal(&s, &log, &[]);
    assert_moved(&s, &before);
    assert_settings(&s);

    // The changes are numbered from 1.
    let at = |found: &dyn Fn(&str) -> bool| log.iter().position(|step| found(step)).unwrap() + 1;
    let points = [
        ("written, not on disk", at(&|step| step.starts_with("sync ") && step.contains(PARTIAL))),
        ("on disk, not in place", at(&|step| step.starts_with("rename ") && step.contains(&format!("{PARTIAL} -> ")))),
        ("in place, source not removed", at(&|step| step.starts_with("rm "))),
    ];
    for (point, end_at) in points {
        let s = setup();
        let before = tree(&s.roaming);
        let files = Fake {
            other_volume: Some(s.local.clone()),
            end_at: Some(end_at),
            ..Fake::default()
        };
        let ended = migration::run(&s.roots, &files);
        assert!(matches!(ended, Outcome::Unfinished { .. }), "{point}: {ended:?}");
        let all = all_content(&s);
        for content in before.values().flatten() {
            assert!(all.contains(content), "{point}: a source is gone");
        }
        let next = Fake {
            other_volume: Some(s.local.clone()),
            ..Fake::default()
        };
        let again = migration::run(&s.roots, &next);
        assert!(matches!(again, Outcome::Finished { .. }), "{point}: {again:?}");
        assert_durable_before_removal(&s, &[files.made(), next.made()].concat(), &[]);
        assert_moved(&s, &before);
        assert_settings(&s);
    }
}

/// What is at a link and what it points at, without following it.
#[cfg(unix)]
fn link_target(path: &Path) -> Option<PathBuf> {
    path.symlink_metadata().ok().filter(|meta| meta.file_type().is_symlink())?;
    std::fs::read_link(path).ok()
}

/// Every link under `dir`, links inside linked folders not followed.
#[cfg(unix)]
fn links_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten() {
        let path = entry.unwrap().path();
        let kind = path.symlink_metadata().unwrap().file_type();
        if kind.is_symlink() {
            found.push(path);
        } else if kind.is_dir() {
            found.extend(links_under(&path));
        }
    }
    found
}

/// 0.1.0's folder with links: to a file and to a folder at the top, to a file inside the logs,
/// to a weight the settings name inside the resources, and to a game inside the save folder. The
/// second engine's weight is the linked one.
#[cfg(unix)]
fn with_links(s: &Setup) -> PathBuf {
    use std::os::unix::fs::symlink;
    let outside = s._dir.path().join("outside");
    write(&outside.join("target.txt"), b"LINK TARGET");
    write(&outside.join("dir").join("inner.txt"), b"LINKED FOLDER");
    write(&outside.join("w.bin.gz"), b"LINKED WEIGHT");
    symlink(outside.join("target.txt"), s.roaming.join("file-link")).unwrap();
    symlink(outside.join("dir"), s.roaming.join("dir-link")).unwrap();
    symlink(outside.join("target.txt"), s.roaming.join("logs").join("nested-link")).unwrap();
    let resources = s.roaming.join("resources");
    symlink(outside.join("w.bin.gz"), resources.join("weights").join("linked.bin.gz")).unwrap();
    symlink(outside.join("target.txt"), s.roaming.join("save").join("linked.sgf")).unwrap();
    let linked = format!("\"{}\" gtp -model \"{}\"", path_text(&resources.join("engines").join("windows-x64-cpu").join("katago.exe")), path_text(&resources.join("weights").join("linked.bin.gz")));
    let config = serde_json::json!({ "engine": { "engines": [
        { "id": "a", "command": command(&resources) },
        { "id": "b", "command": linked },
    ] } });
    write(&s.roaming.join("config.json"), config.to_string().as_bytes());
    outside
}

/// Across volumes the move reads and copies no link: each, at any depth, stays in Roaming as it
/// is, named in the outcome and the journal, and the move finishes. The save folder holding one
/// stays whole; a setting naming a file through a link still names it in Roaming.
#[cfg(unix)]
#[test]
fn across_volumes_links_stay_in_roaming_and_the_move_finishes() {
    let s = setup();
    let outside = with_links(&s);
    let outside_before = tree(&outside);
    let links: Vec<(PathBuf, PathBuf)> = links_under(&s.roaming)
        .into_iter()
        .map(|link| {
            let target = link_target(&link).unwrap();
            (link, target)
        })
        .collect();
    let saves = tree(&s.roaming.join("save"));
    let outcome = migration::run(
        &s.roots,
        &Fake {
            other_volume: Some(s.local.clone()),
            ..Fake::default()
        },
    );
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    let want = [
        ("dir-link", Why::Link),
        ("file-link", Why::Link),
        ("logs/nested-link", Why::Link),
        ("resources/weights/linked.bin.gz", Why::Link),
        ("save", Why::HoldsLink),
    ]
    .map(|(entry, why)| Kept { entry: PathBuf::from(entry), why });
    assert_eq!(kept, &want);
    let journal = std::fs::read_to_string(s.local.join(JOURNAL)).unwrap();
    for kept in &want {
        assert!(journal.contains(&format!("\"{}\"", kept.entry.display())), "{journal}");
    }
    // The links are where they were, as they were; nothing they point at was read into Local.
    for (link, target) in &links {
        assert_eq!(link_target(link).as_ref(), Some(target), "{}", link.display());
    }
    assert!(links_under(&s.local).is_empty());
    for content in tree(&s.local).into_values().flatten() {
        assert!(![&b"LINK TARGET"[..], b"LINKED FOLDER", b"LINKED WEIGHT"].contains(&content.as_slice()));
    }
    assert_eq!(tree(&outside), outside_before);
    // The save folder as a whole stays; the rest of the logs moved.
    assert_eq!(tree(&s.roaming.join("save")), saves);
    assert!(!s.local.join("save").exists());
    assert_eq!(std::fs::read(s.local.join("logs").join("app.log")).unwrap(), b"log");
    assert_eq!(std::fs::read_dir(s.roaming.join("logs")).unwrap().count(), 1);
    // The settings: the moved engine and weight in Local, the linked weight still in Roaming.
    let loaded = settings::load_config(&s.roaming.join("config.json"), &s.local.join("resources"));
    assert_eq!(loaded.config.engine.engines[0].command, command(&s.local.join("resources")));
    let linked = s.roaming.join("resources").join("weights").join("linked.bin.gz");
    assert!(loaded.config.engine.engines[1].command.contains(&path_text(&linked)), "{}", loaded.config.engine.engines[1].command);
    assert!(matches!(migration::run(&s.roots, &Fake::default()), Outcome::NotNeeded));
    assert!(link_target(&s.roaming.join("file-link")).is_some());
}

/// On one volume a link is renamed as itself, as any entry: never what it points at.
#[cfg(unix)]
#[test]
fn on_one_volume_links_move_as_themselves() {
    let s = setup();
    let outside = with_links(&s);
    let outside_before = tree(&outside);
    let links: Vec<(PathBuf, PathBuf)> = links_under(&s.roaming)
        .into_iter()
        .map(|link| {
            let target = link_target(&link).unwrap();
            (link.strip_prefix(&s.roaming).unwrap().to_path_buf(), target)
        })
        .collect();
    let outcome = migration::run(&s.roots, &Fake::default());
    assert!(matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()), "{outcome:?}");
    for (link, target) in &links {
        assert_eq!(link_target(&s.local.join(link)).as_ref(), Some(target), "{}", link.display());
    }
    assert!(links_under(&s.roaming).is_empty());
    assert_eq!(tree(&outside), outside_before);
}

/// Windows names files without regard to case: an entry of the configuration named in another
/// case is configuration and stays in Roaming.
#[test]
fn configuration_named_in_another_case_stays_in_roaming() {
    for other_volume in [false, true] {
        let s = setup();
        let variants = [Path::new("Themes").join("mine").join("theme.txt"), Path::new("SOUNDS").join("s.wav"), PathBuf::from("Config.JSON.old")];
        for variant in &variants {
            write(&s.roaming.join(variant), b"variant");
        }
        let outcome = migration::run(
            &s.roots,
            &Fake {
                other_volume: other_volume.then(|| s.local.clone()),
                ..Fake::default()
            },
        );
        assert!(matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()), "{outcome:?}");
        for variant in &variants {
            assert_eq!(std::fs::read(s.roaming.join(variant)).unwrap(), b"variant", "{}", variant.display());
            assert!(!s.local.join(variant.iter().next().unwrap()).exists(), "{}", variant.display());
        }
        assert_settings(&s);
    }
}

/// The move ends after the logs, one of whose files stayed (Local had a different one), were
/// recorded as done: the start that finishes the move still names that file.
#[test]
fn what_stayed_before_an_interruption_is_named_when_the_move_finishes() {
    for other_volume in [false, true] {
        let volume = |s: &Setup| other_volume.then(|| s.local.clone());
        let conflicting = || {
            let s = setup();
            write(&s.local.join("logs").join("app.log"), b"newer log");
            s
        };
        let s = conflicting();
        let files = Fake {
            other_volume: volume(&s),
            ..Fake::default()
        };
        assert!(matches!(migration::run(&s.roots, &files), Outcome::Finished { .. }));
        let logs_done = files.log.borrow().iter().position(|step| step.contains("{\"moved\":\"logs\"}")).unwrap();
        let s = conflicting();
        let ended = migration::run(
            &s.roots,
            &Fake {
                other_volume: volume(&s),
                // The change after the one recording the logs as done.
                end_at: Some(logs_done + 2),
                ..Fake::default()
            },
        );
        assert!(matches!(ended, Outcome::Unfinished { .. }), "{ended:?}");
        let again = migration::run(
            &s.roots,
            &Fake {
                other_volume: volume(&s),
                ..Fake::default()
            },
        );
        let Outcome::Finished { moved, kept } = &again else {
            panic!("{again:?}")
        };
        assert!(!moved.contains(&"logs".to_string()), "{moved:?}");
        assert_eq!(kept, &[Kept { entry: Path::new("logs").join("app.log"), why: Why::Different }]);
        assert_eq!(std::fs::read(s.roaming.join("logs").join("app.log")).unwrap(), b"log");
    }
}

/// A staged file the settings writer left directly in Roaming stays there, neither moved nor
/// removed; the settings themselves are rewritten as always.
#[test]
fn a_staged_file_left_by_a_settings_write_stays_where_it_is() {
    for other_volume in [false, true] {
        let s = setup();
        let staged = s.roaming.join(".lizzie-sgf-4242-0.tmp");
        write(&staged, b"{\"engine\":");
        let outcome = migration::run(
            &s.roots,
            &Fake {
                other_volume: other_volume.then(|| s.local.clone()),
                ..Fake::default()
            },
        );
        let Outcome::Finished { moved, kept } = &outcome else {
            panic!("{outcome:?}")
        };
        assert!(kept.is_empty() && moved.iter().all(|entry| !entry.starts_with(".lizzie-sgf")), "{outcome:?}");
        assert_eq!(std::fs::read(&staged).unwrap(), b"{\"engine\":");
        assert!(!s.local.join(".lizzie-sgf-4242-0.tmp").exists());
        assert_settings(&s);
        assert!(matches!(migration::run(&s.roots, &Fake::default()), Outcome::NotNeeded));
        assert!(staged.exists());
    }
}

/// The settings file cannot be read at the upgrade: the move leaves it as it is, and the start
/// that follows keeps its bytes in a backup and records the outcome once.
#[test]
fn an_unreadable_settings_file_at_the_upgrade_is_backed_up_and_recorded_once() {
    let s = setup();
    let damaged = b"{ \"engine\": not settings".to_vec();
    write(&s.roaming.join("config.json"), &damaged);
    assert!(matches!(migration::run(&s.roots, &SystemFiles), Outcome::Finished { .. }));
    assert_eq!(std::fs::read(s.roaming.join("config.json")).unwrap(), damaged);
    let wb = lizzie_core::workbench::Workbench::new(s.roots.storage(), None, Box::new(NoEngines), Vec::new());
    let logs = journal::daily(&wb);
    // The fixture's folder has a backup already: this one takes the next free name.
    let backup = "config.json.unreadable-backup.1";
    assert_eq!(std::fs::read(s.roaming.join(backup)).unwrap(), damaged);
    let notice = LogEvent::Application { kind: LogKind::SettingsBackup, warn: true };
    assert_eq!(logs.iter().filter(|event| **event == notice).count(), 1);
}

/// Files already in the local data root, the same as their sources, whose names are not on disk
/// yet: each source goes only once the file and every name on the way to it are.
#[test]
fn an_identical_file_in_the_local_folder_is_durable_before_its_source_goes() {
    for other_volume in [false, true] {
        let s = setup();
        let logs = s.local.join("logs");
        write(&logs.join("app.log"), b"log");
        write(&logs.join("crash.log"), b"crash");
        let before = tree(&s.roaming);
        let files = Fake {
            other_volume: other_volume.then(|| s.local.clone()),
            ..Fake::default()
        };
        let outcome = migration::run(&s.roots, &files);
        assert!(matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()), "{outcome:?}");
        let fresh = [logs.clone(), logs.join("app.log"), logs.join("crash.log")];
        assert_durable_before_removal(&s, &files.made(), &fresh);
        assert_moved(&s, &before);
    }
}

/// Read-only files (the user's mark) move across volumes as any other: a read-only source, and a
/// read-only file the same as its source already in the local data root. Both stay read-only.
#[test]
fn read_only_files_move_across_volumes_and_stay_read_only() {
    let s = setup();
    let read_only = |path: &Path| {
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(path, permissions).unwrap();
    };
    let weight = Path::new("resources").join("weights").join("w.bin.gz");
    let crash = Path::new("logs").join("crash.log");
    read_only(&s.roaming.join(&weight));
    read_only(&s.roaming.join(&crash));
    write(&s.local.join(&crash), b"crash");
    read_only(&s.local.join(&crash));
    let before = tree(&s.roaming);
    let outcome = migration::run(
        &s.roots,
        &Fake {
            other_volume: Some(s.local.clone()),
            ..Fake::default()
        },
    );
    assert!(matches!(&outcome, Outcome::Finished { kept, .. } if kept.is_empty()), "{outcome:?}");
    assert_moved(&s, &before);
    assert_settings(&s);
    for file in [&weight, &crash] {
        assert!(std::fs::metadata(s.local.join(file)).unwrap().permissions().readonly(), "{}", file.display());
    }
}

/// Across volumes the resources directory of 0.1.0 is itself a link: it stays in Roaming, and the
/// settings still name the engine, weight and configuration through it there; nothing it points
/// at is read into the local data root.
#[cfg(unix)]
#[test]
fn across_volumes_a_linked_resources_directory_stays_and_the_settings_still_name_it() {
    let s = setup();
    let outside = s._dir.path().join("outside-resources");
    let resources = s.roaming.join("resources");
    std::fs::rename(&resources, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &resources).unwrap();
    let outcome = migration::run(
        &s.roots,
        &Fake {
            other_volume: Some(s.local.clone()),
            ..Fake::default()
        },
    );
    let Outcome::Finished { kept, .. } = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(kept, &[Kept { entry: PathBuf::from("resources"), why: Why::Link }]);
    assert_eq!(link_target(&resources), Some(outside.clone()));
    assert!(!s.local.join("resources").exists());
    let loaded = settings::load_config(&s.roaming.join("config.json"), &s.local.join("resources"));
    assert_eq!(loaded.config.engine.engines[0].command, command(&resources));
}
