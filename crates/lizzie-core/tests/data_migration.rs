//! Moving the data of version `0.1.0` on Windows from Roaming to the local data root, through
//! file operations that put the two folders on one volume or two, fail, or end the process at
//! any step.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use lizzie_core::settings;
use lizzie_core::storage::migration::{self, Files, Kind, Outcome, SystemFiles, JOURNAL};
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};

const ID: &str = "cn.lizzieyzy.desktop";

/// Real file operations, with the Roaming and Local folders optionally on two volumes, copies
/// that come out different, a folder that cannot be listed, and the process ending at a step.
#[derive(Default)]
struct Fake {
    /// The local data root is on another volume: renaming into it is refused.
    other_volume: Option<PathBuf>,
    corrupt: bool,
    unreadable: Option<PathBuf>,
    /// The process ends during this change (1 is the first).
    end_at: Option<usize>,
    changes: Cell<usize>,
    ended: Cell<bool>,
    log: RefCell<Vec<String>>,
}

impl Fake {
    fn alive(&self) -> io::Result<()> {
        if self.ended.get() {
            Err(io::Error::other("the process has ended"))
        } else {
            Ok(())
        }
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
        SystemFiles.list(dir)
    }
    fn kind(&self, path: &Path) -> io::Result<Option<Kind>> {
        self.alive()?;
        SystemFiles.kind(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("rename {}", from.display()), || {})?;
        if let Some(other) = &self.other_volume {
            if from.starts_with(other) != to.starts_with(other) {
                return Err(io::Error::new(ErrorKind::CrossesDevices, "another volume"));
            }
        }
        SystemFiles.rename(from, to)
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        self.change(format!("mkdir {}", dir.display()), || {})?;
        SystemFiles.create_dir_all(dir)
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(format!("copy {}", from.display()), || {
            let bytes = std::fs::read(from).unwrap();
            std::fs::write(to, &bytes[..bytes.len() / 2]).unwrap();
        })?;
        SystemFiles.copy(from, to)?;
        if self.corrupt {
            // As long as its source, so only the SHA-256 tells them apart.
            let mut bytes = std::fs::read(to).unwrap();
            bytes[0] ^= 0xff;
            std::fs::write(to, bytes).unwrap();
        }
        Ok(())
    }
    fn digest(&self, file: &Path) -> io::Result<(u64, [u8; 32])> {
        self.alive()?;
        SystemFiles.digest(file)
    }
    fn remove_file(&self, file: &Path) -> io::Result<()> {
        self.change(format!("rm {}", file.display()), || {})?;
        SystemFiles.remove_file(file)
    }
    fn remove_dir(&self, dir: &Path) -> io::Result<()> {
        self.change(format!("rmdir {}", dir.display()), || {})?;
        SystemFiles.remove_dir(dir)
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

fn kept(outcome: &Outcome) -> &[PathBuf] {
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
        assert_eq!(kept, &[Path::new("logs").join("app.log")]);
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
    drop(wb);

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
            let again = migration::run(
                &s.roots,
                &Fake {
                    other_volume: volume(&s),
                    ..Fake::default()
                },
            );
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
    for entry in kept(&outcome) {
        let text = entry.display().to_string();
        assert!(!text.contains(&path_text(&s.roaming)) && !text.contains(&path_text(&s.local)), "{text}");
        assert!(s.roaming.join(entry).exists(), "{text}");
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
