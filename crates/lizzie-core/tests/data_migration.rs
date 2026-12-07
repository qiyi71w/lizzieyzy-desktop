//! Moving the data of version `0.1.0` on Windows from Roaming to the local data root, through
//! file operations that put the two folders on one volume or two, fail, or end the process at
//! any step.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use lizzie_core::settings::{self, Storage};
use lizzie_core::storage::migration::{self, Files, Kind, Outcome, SystemFiles, JOURNAL};
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};
use lizzie_core::{appearance, stone_sound};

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
            std::fs::write(to, b"something else").unwrap();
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
    fn store_resource_paths(&self, config_file: &Path, resources_dir: &Path) -> io::Result<()> {
        self.change("settings".into(), || {})?;
        SystemFiles.store_resource_paths(config_file, resources_dir)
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
    let roaming = roots.previous.clone().unwrap();
    let old = Storage::in_dirs(&roaming, &roaming);
    let command = command(&old.resources_dir);
    let config = serde_json::json!({ "engine": { "engines": [{ "id": "a", "command": command }] } });
    write(&old.config_file, config.to_string().as_bytes());
    write(&old.persist_file, b"{}");
    write(&roaming.join("config.json.unreadable-backup"), b"not settings");
    write(&old.opening_libraries_file(), b"[]");
    write(&roaming.join("hidden-themes.json"), b"[]");
    write(&appearance::themes_dir(&old).join("mine").join("theme.txt"), b"theme");
    write(&stone_sound::sounds_dir(&old).join("stone.wav"), b"RIFF");
    write(&old.credentials_dir().join("api-key-1.dpapi"), b"secret");
    write(&old.ssh_known_hosts_file(), b"{}");
    write(&old.logs_dir.join("app.log"), b"log");
    write(&old.logs_dir.join("crash.log"), b"crash");
    write(
        &old.resources_dir
            .join("engines")
            .join("windows-x64-cpu")
            .join("katago.exe"),
        &[7; 300_000],
    );
    write(
        &old.resources_dir.join("weights").join("w.bin.gz"),
        &(0..=255u8).cycle().take(200_000).collect::<Vec<_>>(),
    );
    write(
        &old.resources_dir.join("configs").join("gtp.cfg"),
        b"numSearchThreads = 2",
    );
    std::fs::create_dir_all(old.resources_dir.join("downloads")).unwrap();
    write(&old.save_dir.join("save.json"), b"{\"slots\":1}");
    write(&old.save_dir.join("game1.sgf"), b"(;GM[1])");
    write(&old.readboard_java_dir.join("config.txt"), b"x");
    write(&roaming.join("chatgpt").join("accounts.json"), b"[]");
    write(&roaming.join("MyGames").join("g.sgf"), b"(;)");
    write(&roaming.join("strength-models").join("m").join("booster.json"), b"{}");
    let local = roots.local_data.clone();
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
        let side = if Storage::in_config_root(&top(path)) {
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
    let raw = std::fs::read_to_string(s.roots.storage().config_file).unwrap();
    assert!(!raw.contains(&path_text(&s.roaming.join("resources"))), "{raw}");
    let stored: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert!(
        stored["engine"]["engines"][0]["command"]
            .as_str()
            .unwrap()
            .starts_with("\"{resources}"),
        "{raw}"
    );
    let loaded = settings::load_config(&s.roots.storage().config_file, &s.roots.resources);
    assert_eq!(loaded.config.engine.engines[0].command, command(&s.roots.resources));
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
        write(&s.local.join("save").join("save.json"), b"newer");
        write(&s.local.join("logs").join("app.log"), b"newer log");
        let files = Fake {
            other_volume: other_volume.then(|| s.local.clone()),
            ..Fake::default()
        };
        let outcome = migration::run(&s.roots, &files);
        let Outcome::Finished { kept, .. } = &outcome else {
            panic!("{outcome:?}")
        };
        let mut kept = kept.clone();
        kept.sort();
        assert_eq!(
            kept,
            vec![
                s.roaming.join("logs").join("app.log"),
                s.roaming.join("save").join("save.json")
            ]
        );
        assert_eq!(std::fs::read(s.local.join("save").join("save.json")).unwrap(), b"newer");
        assert_eq!(
            std::fs::read(s.local.join("logs").join("app.log")).unwrap(),
            b"newer log"
        );
        assert_eq!(
            std::fs::read(s.roaming.join("save").join("save.json")).unwrap(),
            b"{\"slots\":1}"
        );
        assert_eq!(std::fs::read(s.roaming.join("logs").join("app.log")).unwrap(), b"log");
        // The rest of those folders moved.
        assert_eq!(
            std::fs::read(s.local.join("save").join("game1.sgf")).unwrap(),
            b"(;GM[1])"
        );
        assert_eq!(std::fs::read(s.local.join("logs").join("crash.log")).unwrap(), b"crash");
        assert!(!s.roaming.join("resources").exists());
        assert_settings(&s);
        // Finished: the files left behind are not tried again.
        assert!(matches!(migration::run(&s.roots, &Fake::default()), Outcome::NotNeeded));
        assert_eq!(
            std::fs::read(s.roaming.join("save").join("save.json")).unwrap(),
            b"{\"slots\":1}"
        );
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
    assert!(!roots.storage().config_file.exists());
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
        write(&roots.storage().logs_dir.join("app.log"), b"log");
        assert!(matches!(migration::run(&roots, &SystemFiles), Outcome::NotNeeded));
        assert!(!roots.local_data.join(JOURNAL).exists());
    }
}
