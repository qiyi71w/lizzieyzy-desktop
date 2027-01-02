//! 便携版 first start: the question whether to copy the data of the program installed on this
//! computer into the portable folder's `user-data/`, and the copy itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lizzie_core::appearance::{self, AppearanceSettings, ThemeSettings};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::settings::{self, ByoyomiSoundSettings, CustomStoneSound, StoneSoundSettings};
use lizzie_core::api::PortableNotCopiedWhy;
use lizzie_core::storage::migration::SystemFiles;
use lizzie_core::storage::process_lock::{self, ProcessLock};
use lizzie_core::storage::{folder, location};
use lizzie_core::storage::portable::{self, CopyOutcome, ExistingData, Folder, NotCopied as PortableNotCopied, Why};
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};
use lizzie_core::workbench::Workbench;

#[path = "support/seal.rs"]
mod seal;

#[path = "support/case.rs"]
mod case;
#[path = "support/move_files.rs"]
mod move_files;

const ID: &str = "cn.lizzieyzy.desktop.acceptance";

struct Setup {
    dir: tempfile::TempDir,
    system: SystemDirs,
    folder: PathBuf,
    installed: StorageRoots,
    roots: StorageRoots,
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
        engine.display(),
        weight.display(),
        config.display()
    )
}

/// A Windows installation (Roaming and Local) and a portable program folder with the marker,
/// without any data yet.
fn empty() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let system = SystemDirs {
        config: dir.path().join("Roaming"),
        local_data: dir.path().join("Local"),
        cache: dir.path().join("Local"),
    };
    let folder = dir.path().join("LizzieYzy Next");
    write(&folder.join(portable::MARKER), b"");
    let installed = StorageRoots::installed(Platform::Windows, ID, &system);
    let roots = StorageRoots::resolve(Platform::Windows, ID, &system, Some(&folder));
    Setup { dir, system, folder, installed, roots }
}

/// The resources an engine command names, under `resources`.
fn resources(resources: &Path) {
    write(&resources.join("engines").join("windows-x64-cpu").join("katago.exe"), &[7; 300_000]);
    write(
        &resources.join("weights").join("w.bin.gz"),
        &(0..=255u8).cycle().take(200_000).collect::<Vec<_>>(),
    );
    write(&resources.join("configs").join("gtp.cfg"), b"numSearchThreads = 2");
}

/// The size of the files [`installed`] has for the copy: the resources, persist file, theme, log,
/// saves and game, and the settings file.
fn copied_bytes(s: &Setup) -> u64 {
    let config = std::fs::metadata(s.installed.storage().config_file).unwrap().len();
    300_000 + 200_000 + 20 + 2 + 5 + 5 + 8 + 9 + 3 + config
}

/// An installation as this version leaves it: settings in Roaming with the engine command in the
/// stored form, everything else in Local; with the credentials, the update cache, the 0.1.0 move's
/// journal and WebView2's data, which are not copied.
fn installed() -> Setup {
    filled(empty())
}

/// [`installed`]'s data put into the roots of `s`.
fn filled(s: Setup) -> Setup {
    let storage = s.installed.storage();
    resources(&storage.resources_dir);
    let config = serde_json::json!({ "engine": { "engines": [{ "id": "a", "command": command(&storage.resources_dir) }] } });
    write(&storage.config_file, config.to_string().as_bytes());
    settings::store_resource_paths(&storage.config_file, &storage.resources_dir, &[]).unwrap();
    write(&storage.persist_file, b"{}");
    write(&s.installed.config.join("themes").join("mine").join("theme.txt"), b"theme");
    write(&storage.logs_dir.join("app.log"), b"log 1");
    write(&storage.save_dir.join("save.json"), b"{\"s\":1}\n");
    write(&storage.save_dir.join("game1.sgf"), b"(;GM[1])\n");
    write(&s.installed.local_data.join("MyGames").join("g.sgf"), b"(;)");
    write(&s.installed.credentials.join("api-key-1.dpapi"), b"secret");
    write(&s.installed.update_cache.join("handover-failed"), b"install");
    write(&s.installed.local_data.join("migration-0.1.0.jsonl"), b"\"done\"\n");
    write(&s.installed.local_data.join("EBWebView").join("Local State"), b"{}");
    s
}

/// Every file and folder under `dir`, with the files' content.
fn tree(dir: &Path) -> Tree {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else { continue };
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

/// What the installation holds, to compare after the copy.
fn originals(s: &Setup) -> (Tree, Tree) {
    (tree(&s.installed.config), tree(&s.installed.local_data))
}

fn question(s: &Setup) -> Option<ExistingData> {
    ExistingData::find(&s.roots, &s.installed, Platform::Windows).unwrap()
}

/// The names directly in `user-data/`.
fn top(s: &Setup) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(&s.roots.config)
        .map(|entries| entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// The copied engine command is stored relative to the resources directory and names the copy.
fn assert_engine_in_user_data(s: &Setup) {
    let file = s.roots.storage().config_file;
    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let raw = stored["engine"]["engines"][0]["command"].as_str().unwrap();
    assert!(raw.starts_with("\"{resources}"), "{raw}");
    let loaded = settings::load_config(&file, &s.roots.resources);
    let actual = &loaded.config.engine.engines[0].command;
    assert_eq!(actual, &command(&s.roots.resources));
    assert!(s.roots.resources.starts_with(&s.roots.config), "the resources are in user-data");
    for part in actual.split('"').filter(|p| p.contains("resources")) {
        assert!(Path::new(part).is_file(), "{part}");
    }
}

/// The installed configuration root and local data root are one folder under two names: what is
/// not copied (the credential storage, the trusted SSH host keys, the update cache, the 0.1.0
/// move's journal, WebView2's data) stays out under either name, and the rest is copied once.
#[cfg(unix)]
#[test]
fn installed_roots_that_are_one_folder_under_two_names_leave_out_the_same_entries() {
    let plain = installed();
    question(&plain).unwrap().copy(&mut |_| true).unwrap();

    let s = empty();
    std::fs::create_dir_all(&s.installed.config).unwrap();
    std::fs::create_dir_all(s.installed.local_data.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&s.installed.config, &s.installed.local_data).unwrap();
    let s = filled(s);
    write(&s.installed.known_hosts, b"{\"hosts\":[]}");
    let outcome = question(&s).unwrap().copy(&mut |_| true).unwrap();

    assert_eq!(outcome, CopyOutcome::Copied(Vec::new()));
    let names = top(&s);
    for left_out in ["secure-credentials", "ssh-known-hosts.json", "updates", "migration-0.1.0.jsonl", "EBWebView"] {
        assert!(!names.iter().any(|name| name.eq_ignore_ascii_case(left_out)), "{left_out} in {names:?}");
    }
    assert_eq!(names, top(&plain));
    assert_engine_in_user_data(&s);
}

#[test]
fn the_question_comes_only_when_the_installed_program_has_settings_and_the_folder_has_none() {
    let s = empty();
    assert!(question(&s).is_none(), "nothing installed: nothing to ask");
    let s = installed();
    let existing = question(&s).expect("the installed program has settings");
    assert_eq!(existing.bytes(), copied_bytes(&s), "the space the copy needs");
    // A normal installation never asks.
    assert!(ExistingData::find(&s.installed, &s.installed, Platform::Windows).unwrap().is_none());
    // A portable folder that already has settings is not asked either.
    write(&s.roots.storage().config_file, b"{}");
    assert!(question(&s).is_none());
}

#[test]
fn copying_brings_the_data_and_leaves_the_original_unchanged() {
    let s = installed();
    let before = originals(&s);
    let existing = question(&s).unwrap();
    let mut seen = Vec::new();
    let outcome = existing
        .copy(&mut |copied| {
            seen.push(copied);
            true
        })
        .unwrap();
    assert_eq!(outcome, CopyOutcome::Copied(Vec::new()));
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "progress only grows");
    assert_eq!(seen.last(), Some(&copied_bytes(&s)));
    assert_eq!(originals(&s), before, "the installed program's data is only read");

    let user_data = tree(&s.roots.config);
    let copied = |relative: &str| user_data.get(Path::new(relative)).cloned().flatten();
    assert_eq!(copied("persist.json"), Some(b"{}".to_vec()));
    assert_eq!(copied("themes/mine/theme.txt"), Some(b"theme".to_vec()));
    assert_eq!(copied("logs/app.log"), Some(b"log 1".to_vec()));
    assert_eq!(copied("save/save.json"), Some(b"{\"s\":1}\n".to_vec()));
    assert_eq!(copied("save/game1.sgf"), Some(b"(;GM[1])\n".to_vec()));
    assert_eq!(copied("MyGames/g.sgf"), Some(b"(;)".to_vec()));
    assert_eq!(copied("resources/engines/windows-x64-cpu/katago.exe"), Some(vec![7; 300_000]));
    for left_out in ["secure-credentials", "updates", "migration-0.1.0.jsonl", "EBWebView"] {
        assert!(!user_data.contains_key(Path::new(left_out)), "{left_out} is not copied");
    }
    assert_engine_in_user_data(&s);
    assert!(question(&s).is_none(), "asked once");
}

/// An installed program that uses an engines-and-games folder elsewhere: the copy comes from
/// there, waits while it is away, and brings neither the location record, the process locks nor
/// the earlier folder at the default place.
#[test]
fn the_copy_comes_from_the_folder_the_installed_program_uses() {
    let s = installed();
    let storage = s.installed.storage();
    let (disk, away) = (s.dir.path().join("disk"), s.dir.path().join("away"));
    let used = disk.join("lizzieyzy-next-data");
    resources(&used);
    write(&used.join(folder::MARKER), b"");
    write(&used.join("games/MyGames/new.sgf"), b"(;C[new])");
    write(&storage.resources_dir.join("games/MyGames/old.sgf"), b"(;C[old])");
    // Chosen by a link's path, where links are.
    #[cfg(unix)]
    let used = {
        let link = s.dir.path().join("link");
        std::os::unix::fs::symlink(&used, &link).unwrap();
        link
    };
    location::write(&storage.data_dir, Some(&used), std::slice::from_ref(&storage.resources_dir), false, &SystemFiles).unwrap();
    drop(ProcessLock::start(&storage.data_dir));
    let before = originals(&s);

    std::fs::rename(&disk, &away).unwrap();
    let existing = question(&s).unwrap();
    assert_eq!(existing.folder_unavailable(), Some(used.to_str().unwrap()));
    let asked = top(&s);
    let refused = existing.copy(&mut |_| panic!("nothing is copied")).unwrap_err();
    assert!(refused.folder_unavailable && !refused.left);
    assert_eq!(top(&s), asked);
    assert!(!disk.exists());

    std::fs::rename(&away, &disk).unwrap();
    let existing = existing.look_again().unwrap().expect("still asked");
    assert_eq!(existing.folder_unavailable(), None);
    assert_eq!(existing.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_eq!(originals(&s), before);
    assert_engine_in_user_data(&s);
    let games = tree(&s.roots.resources.join("games/MyGames"));
    assert_eq!(games.keys().collect::<Vec<_>>(), [Path::new("new.sgf")]);
    let names = top(&s);
    for left_out in [location::RECORD, process_lock::IN_USE, process_lock::SWITCH] {
        assert!(!names.iter().any(|name| name == left_out), "{left_out} in {names:?}");
    }
}

/// The installed program is moving its folder, or was cut off at it: no side of the move is copied.
#[test]
fn nothing_is_copied_while_the_installed_folder_is_being_moved() {
    use lizzie_core::storage::moving::{self, Record};
    let s = installed();
    let storage = s.installed.storage();
    let (from, to) = (storage.resources_dir.clone(), s.dir.path().join("disk/lizzieyzy-next-data"));
    write(&from.join(folder::MARKER), b"");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    let survey = moving::survey(&from, &SystemFiles).unwrap();
    let record = Record { local_data: storage.data_dir.clone(), named: None, left: Vec::new() };
    let mut moved = moving::begin(&from, &to, &survey, record, &SystemFiles, &mut |_, _| true).unwrap();
    let existing = question(&s).unwrap();
    assert!(existing.folder_moving());
    let asked = top(&s);
    let refused = existing.copy(&mut |_| panic!("nothing is copied")).unwrap_err();
    assert!(refused.folder_moving && !refused.left);
    assert_eq!(top(&s), asked);

    moved.switch(Some(to), Vec::new(), &SystemFiles).unwrap();
    let existing = existing.look_again().unwrap().expect("still asked");
    assert!(!existing.folder_moving());
    assert_eq!(existing.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_engine_in_user_data(&s);
}

/// What the question found may be over by the time the user answers it.
#[test]
fn a_move_begun_after_the_question_is_not_copied_half() {
    use lizzie_core::storage::moving::{self, Record};
    let s = installed();
    let storage = s.installed.storage();
    let (from, to) = (storage.resources_dir.clone(), s.dir.path().join("disk/lizzieyzy-next-data"));
    write(&from.join(folder::MARKER), b"");
    write(&from.join("games/MyGames/kept.sgf"), b"(;GM[1])");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    let existing = question(&s).unwrap();
    assert!(!existing.folder_moving());
    let files = move_files::Fake { other_volume: Some(s.dir.path().join("disk")), ..Default::default() };
    let survey = moving::survey(&from, &files).unwrap();
    let record = Record { local_data: storage.data_dir.clone(), named: None, left: Vec::new() };
    let mut moved = moving::begin(&from, &to, &survey, record, &files, &mut |_, _| true).unwrap();
    let removal = moved.switch(Some(to.clone()), Vec::new(), &files).unwrap().unwrap();
    // The old folder is being removed; the user answers the question now.
    let mut looked = 0;
    removal.run(true, &files, &mut |_, _| { looked += 1; looked < 3 });
    assert!(from.exists());
    let asked = top(&s);
    let refused = existing.copy(&mut |_| true).expect_err("a part of the folder");
    assert!(refused.folder_moving && !refused.left);
    assert_eq!(top(&s), asked);

    // The installed program finishes it; the same question is answered again.
    moving::resume(&storage.data_dir, &location::locate(&s.installed), None, &files);
    assert!(!from.exists());
    assert_eq!(existing.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_eq!(tree(&s.roots.resources), tree(&to));
}

#[test]
fn a_move_begun_during_the_copy_ends_it() {
    use lizzie_core::storage::moving::{self, Record};
    for other_disk in [true, false] {
        let s = installed();
        let storage = s.installed.storage();
        let (from, to) = (storage.resources_dir.clone(), s.dir.path().join("disk/lizzieyzy-next-data"));
        write(&from.join(folder::MARKER), b"");
        write(&from.join("games/MyGames/kept.sgf"), b"(;GM[1])");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let existing = question(&s).unwrap();
        let asked = top(&s);
        let files = move_files::Fake { other_volume: other_disk.then(|| s.dir.path().join("disk")), ..Default::default() };
        // All of it, between two files of the copy.
        let mut moved = false;
        let result = existing.copy(&mut |copied| {
            if copied > 0 && !std::mem::replace(&mut moved, true) {
                let survey = moving::survey(&from, &files).unwrap();
                let record = Record { local_data: storage.data_dir.clone(), named: None, left: Vec::new() };
                let mut moved = moving::begin(&from, &to, &survey, record, &files, &mut |_, _| true).unwrap();
                if let Some(removal) = moved.switch(Some(to.clone()), Vec::new(), &files).unwrap() {
                    removal.run(true, &files, &mut |_, _| true);
                }
            }
            true
        });
        let refused = result.expect_err("a part of the folder");
        assert!(moved && refused.folder_moving && !refused.left, "{refused:?}");
        assert_eq!(top(&s), asked, "nothing of it is left");
        assert_eq!(existing.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
        assert_eq!(tree(&s.roots.resources), tree(&to));
    }
}

#[test]
fn nothing_is_copied_while_the_installed_location_record_cannot_be_read() {
    let s = installed();
    let record = location::record_file(&s.installed.local_data);
    write(&record, b"damaged");
    let existing = question(&s).unwrap();
    assert_eq!(existing.folder_unavailable(), Some(record.to_str().unwrap()));
    assert!(existing.copy(&mut |_| true).unwrap_err().folder_unavailable);
    existing.start_empty().unwrap();
    assert!(question(&s).is_none());
}

/// The recent records and the choosers' folders among what is copied name the copies; the
/// installed program's own, and a record elsewhere, stay as they are.
#[test]
fn remembered_records_and_folders_name_the_copies() {
    let s = installed();
    let storage = s.installed.storage();
    let arranged = storage.resources().my_games().join("arranged.sgf");
    write(&arranged, b"(;C[arranged])");
    let elsewhere = s.dir.path().join("elsewhere.sgf");
    let text = |path: &Path| path.to_str().unwrap().to_string();
    let mut config: serde_json::Value = serde_json::from_slice(&std::fs::read(&storage.config_file).unwrap()).unwrap();
    config["recentFiles"] = serde_json::json!([text(&elsewhere), text(&storage.data_dir.join("MyGames").join("g.sgf")), text(&arranged)]);
    write(&storage.config_file, config.to_string().as_bytes());
    let persist = serde_json::json!({ "lastFolder": text(arranged.parent().unwrap()), "lastImageFolder": text(s.dir.path()) });
    write(&storage.persist_file, persist.to_string().as_bytes());
    let before = originals(&s);
    assert_eq!(question(&s).unwrap().copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_eq!(originals(&s), before);

    let copied = s.roots.storage();
    let recent = settings::load_config(&copied.config_file, &copied.resources_dir).config.recent_files;
    let games = copied.resources().my_games();
    assert_eq!(recent, [text(&elsewhere), text(&s.roots.local_data.join("MyGames").join("g.sgf")), text(&games.join("arranged.sgf"))]);
    for path in &recent[1..] {
        assert!(Path::new(path).is_file(), "{path}");
    }
    let persisted = settings::load_persisted(&copied);
    assert_eq!(persisted.last_folder, Some(text(&games)));
    assert_eq!(persisted.last_image_folder, Some(text(s.dir.path())));
}

#[test]
fn starting_empty_is_never_asked_again() {
    let s = installed();
    let before = originals(&s);
    question(&s).unwrap().start_empty().unwrap();
    assert!(question(&s).is_none());
    let user_data = tree(&s.roots.config);
    assert_eq!(user_data.keys().collect::<Vec<_>>(), [Path::new(portable::ANSWER)], "only the answer");
    assert_eq!(originals(&s), before);
}

#[test]
fn a_cancelled_copy_leaves_nothing_and_is_asked_again() {
    let s = installed();
    let before = originals(&s);
    let existing = question(&s).unwrap();
    let outcome = existing.copy(&mut |copied| copied < 100_000).unwrap();
    assert_eq!(outcome, CopyOutcome::Cancelled);
    assert_eq!(top(&s), [portable::WORK], "nothing copied is left; the question stays open");
    assert_eq!(originals(&s), before);
    // The next start asks again, and a copy then completes.
    let again = question(&s).expect("asked again");
    assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_engine_in_user_data(&s);
    assert_eq!(originals(&s), before);
}

#[test]
fn version_0_1_0_data_still_in_roaming_is_copied_with_its_engines() {
    // 0.1.0 kept everything in Roaming, with absolute paths into its resources directory.
    let s = empty();
    let roaming = s.installed.config.clone();
    resources(&roaming.join("resources"));
    let config = serde_json::json!({ "engine": { "engines": [{ "id": "a", "command": command(&roaming.join("resources")) }] } });
    write(&roaming.join("config.json"), config.to_string().as_bytes());
    write(&roaming.join("logs").join("app.log"), b"old log");
    let before = originals(&s);
    assert_eq!(question(&s).unwrap().copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_eq!(originals(&s), before);
    assert_eq!(std::fs::read(s.roots.storage().logs_dir.join("app.log")).unwrap(), b"old log");
    assert_engine_in_user_data(&s);
}

/// Folders made read-only to make a step of the copy fail; writable again when dropped. A path
/// that does not exist (yet) is left alone.
#[cfg(unix)]
struct ReadOnly(Vec<PathBuf>);

#[cfg(unix)]
impl ReadOnly {
    fn set(paths: Vec<PathBuf>, mode: u32) -> ReadOnly {
        use std::os::unix::fs::PermissionsExt;
        for path in paths.iter().filter(|p| p.exists()) {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        ReadOnly(paths)
    }
}

#[cfg(unix)]
impl Drop for ReadOnly {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        for path in &self.0 {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
        }
    }
}

/// Where the copy is put together: the folder inside the question's work folder.
#[cfg(unix)]
fn staged_copy(s: &Setup) -> Option<PathBuf> {
    std::fs::read_dir(s.roots.config.join(portable::WORK)).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir())
}

/// Runs a copy that fails while moving into place: once the copy is complete up to the theme,
/// the staged `save/` cannot be moved, and the folders in `stuck` (relative to the staged copy and
/// to `user-data/`) cannot be emptied, until the returned guard is dropped.
#[cfg(unix)]
fn copy_failing_in_place(s: &Setup, stuck: &[&str]) -> (portable::CopyFailure, ReadOnly) {
    let mut guard = None;
    let failure = question(s)
        .unwrap()
        .copy(&mut |_| {
            let staged = staged_copy(s).unwrap();
            if guard.is_none() && staged.join("themes").exists() {
                let mut paths = vec![staged.join("save")];
                for path in stuck {
                    paths.extend([staged.join(path), s.roots.config.join(path)]);
                }
                guard = Some(ReadOnly::set(paths, 0o555));
            }
            true
        })
        .unwrap_err();
    (failure, guard.expect("the copy reached the theme"))
}

/// A move into place that stops part-way (a folder that cannot be moved, and then one that cannot
/// be removed, standing in for a crash) leaves moved entries without an answer. The next start
/// removes them before asking, and either choice then sees nothing of that attempt: Start empty
/// keeps no copied data, Copy brings one copy of the installed data as it is now.
#[cfg(unix)]
#[test]
fn a_move_into_place_stopped_part_way_is_removed_before_either_choice() {
    for copy in [false, true] {
        let s = installed();
        let before = originals(&s);
        let (failure, stuck) = copy_failing_in_place(&s, &["resources/configs"]);
        assert!(failure.left, "part of the attempt is reported as left: {failure}");
        assert!(s.roots.config.join("resources").exists(), "the stop left an entry it had moved");
        drop(stuck);
        assert_eq!(originals(&s), before);
        write(&s.installed.storage().save_dir.join("game2.sgf"), b"(;GM[1]C[2])\n");
        let again = question(&s).expect("asked again");
        assert_eq!(top(&s), [portable::WORK], "nothing of the stopped attempt is left");
        if copy {
            assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
            assert_eq!(tree(&s.roots.storage().save_dir), tree(&s.installed.storage().save_dir), "the saves as they are now");
            assert_engine_in_user_data(&s);
        } else {
            again.start_empty().unwrap();
            assert_eq!(top(&s), [portable::ANSWER], "no copied data");
        }
        assert!(question(&s).is_none());
    }
}

/// A rename that fails while moving into place: the entries already moved are removed at once,
/// and the failure says whether part of the copy is still there (here the staged folder that could
/// not be moved cannot be removed either); the next start removes it.
#[cfg(unix)]
#[test]
fn a_failed_move_into_place_removes_what_it_moved_and_says_what_is_left() {
    let s = installed();
    let (failure, stuck) = copy_failing_in_place(&s, &[]);
    assert!(failure.left, "{failure}");
    assert_eq!(top(&s), [portable::WORK], "the moved entries are removed; no answer");
    drop(stuck);
    let again = question(&s).expect("asked again");
    assert_eq!(std::fs::read_dir(s.roots.config.join(portable::WORK)).unwrap().count(), 0, "the rest is removed");
    assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_engine_in_user_data(&s);
}

/// An installed folder, or an entry in one, that exists but cannot be read is not taken for empty:
/// the copy fails naming it, places nothing and records no answer, and once it can be read the
/// question comes again and the copy brings everything.
#[cfg(unix)]
#[test]
fn an_installed_folder_that_cannot_be_read_fails_the_copy_and_is_asked_again() {
    for locked in [None, Some("save")] {
        let s = installed();
        let full = question(&s).unwrap().bytes();
        let before = originals(&s);
        let folder = locked.map_or_else(|| s.installed.local_data.clone(), |name| s.installed.local_data.join(name));
        let guard = ReadOnly::set(vec![folder.clone()], 0o000);
        if std::fs::read_dir(&folder).is_ok() {
            eprintln!("skipped: these privileges read a folder without permissions");
            return;
        }
        let failure = question(&s).expect("asked").copy(&mut |_| true).unwrap_err();
        assert!(!failure.left);
        assert!(failure.to_string().contains(&folder.display().to_string()), "{failure}");
        assert_eq!(top(&s), [portable::WORK], "nothing placed, no answer");
        drop(guard);
        assert_eq!(originals(&s), before);
        let again = question(&s).expect("asked again once it can be read");
        assert_eq!(again.bytes(), full);
        assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
        assert_eq!(tree(&s.roots.storage().save_dir), tree(&s.installed.storage().save_dir));
        assert_engine_in_user_data(&s);
    }
}

/// A `user-data/` folder that holds the portable program's own data, without settings or an
/// answer, is not asked about, and nothing is brought into it.
#[test]
fn a_user_data_folder_holding_the_programs_data_is_not_asked_about() {
    let s = installed();
    let user_data = s.roots.config.clone();
    write(&user_data.join("save").join("save.json"), b"{\"slots\":[\"portable.sgf\"]}\n");
    write(&user_data.join("save").join("portable.sgf"), b"(;GM[1]C[portable])\n");
    write(&user_data.join("persist.json"), b"{\"portable\":true}");
    let before = tree(&user_data);
    assert!(question(&s).is_none());
    assert_eq!(tree(&user_data), before, "nothing is added");
}

/// The question window's web view keeps its data in `user-data/` (on Windows WebView2's
/// `EBWebView` folder) before any answer: a question closed unanswered still comes again, and
/// the copy then keeps that data beside the copied one.
#[test]
fn a_question_closed_unanswered_comes_again_beside_the_web_views_data() {
    let s = installed();
    assert!(question(&s).is_some());
    write(&s.roots.config.join("EBWebView").join("Local State"), b"{\"portable\":1}");
    let again = question(&s).expect("closed unanswered: asked again");
    assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_eq!(std::fs::read(s.roots.config.join("EBWebView").join("Local State")).unwrap(), b"{\"portable\":1}");
    assert_engine_in_user_data(&s);
}

/// The copy's question as `platform` compares names.
fn question_on(s: &Setup, platform: Platform) -> Option<ExistingData> {
    ExistingData::find(&s.roots, &s.installed, platform).unwrap()
}

/// The 0.1.0 data migration's journal in the installed local data root.
fn journal(s: &Setup, bytes: &[u8]) {
    write(&s.installed.local_data.join("migration-0.1.0.jsonl"), bytes);
}

const STARTED: &[u8] = b"{\"start\":{\"from\":\"R\",\"to\":\"L\"}}\n";

/// Entries that are not copied, named in a case of their own: under the Windows and macOS rules
/// they are still left out, under the Linux rule names compare exactly as before.
#[test]
fn left_out_entries_named_in_another_case_follow_the_platforms_rule() {
    let variants = ["SECURE-CREDENTIALS", "Ssh-Known-Hosts.json", "Migration-0.1.0.JSONL", "ebwebview", "UPDATES"];
    for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        let s = installed();
        // The Linux rule's fixture has each name beside its other-case variant in one folder.
        if platform == Platform::Linux && !case::tells_case_apart(s.dir.path()) {
            continue;
        }
        write(&s.installed.config.join("SECURE-CREDENTIALS").join("api-key-2.dpapi"), b"secret");
        write(&s.installed.config.join("Ssh-Known-Hosts.json"), b"{}");
        write(&s.installed.local_data.join("Migration-0.1.0.JSONL"), b"\"done\"\n");
        write(&s.installed.local_data.join("ebwebview").join("Local State"), b"{}");
        write(&s.installed.local_data.join("UPDATES").join("handover-failed"), b"install");
        let outcome = question_on(&s, platform).unwrap().copy(&mut |_| true).unwrap();
        assert_eq!(outcome, CopyOutcome::Copied(Vec::new()));
        let copied: Vec<&str> = variants.iter().copied().filter(|name| s.roots.config.join(name).exists()).collect();
        if platform == Platform::Linux {
            assert_eq!(copied, variants, "Linux compares names exactly");
        } else {
            assert!(copied.is_empty(), "{platform:?}: {copied:?} copied");
        }
        assert_engine_in_user_data(&s);
    }
}

/// One entry under two names that differ in case, one in each root (Roaming `Themes`, Local
/// `themes`): under the Windows and macOS rules they are one entry, copied once from the root it
/// belongs to (themes are configuration: Roaming); under the Linux rule they are two, both copied.
#[test]
fn one_entry_named_in_two_cases_across_the_roots_is_copied_once_from_its_own_root() {
    for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        let s = installed();
        // The Linux rule copies `Themes` and `themes` into one folder.
        if platform == Platform::Linux && !case::tells_case_apart(s.dir.path()) {
            continue;
        }
        std::fs::rename(s.installed.config.join("themes"), s.installed.config.join("Themes")).unwrap();
        write(&s.installed.local_data.join("themes").join("other").join("theme.txt"), b"local");
        let outcome = question_on(&s, platform).unwrap().copy(&mut |_| true).unwrap();
        assert_eq!(outcome, CopyOutcome::Copied(Vec::new()), "{platform:?}");
        let themes: Vec<String> = top(&s).into_iter().filter(|name| name.eq_ignore_ascii_case("themes")).collect();
        if platform == Platform::Linux {
            assert_eq!(themes, ["Themes", "themes"], "Linux compares names exactly");
        } else {
            assert_eq!(themes, ["Themes"], "{platform:?}");
            assert_eq!(std::fs::read(s.roots.config.join("Themes").join("mine").join("theme.txt")).unwrap(), b"theme");
        }
    }
}

/// Two names in one root that differ only in case (a folder that tells case apart) are two
/// entries under every rule: names are taken for one only across the two roots.
#[test]
fn two_names_in_one_root_that_differ_in_case_are_both_copied() {
    for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        let s = installed();
        if !case::tells_case_apart(s.dir.path()) {
            return;
        }
        write(&s.installed.local_data.join("mygames").join("h.sgf"), b"(;C[other])");
        let outcome = question_on(&s, platform).unwrap().copy(&mut |_| true).unwrap();
        assert_eq!(outcome, CopyOutcome::Copied(Vec::new()), "{platform:?}");
        assert_eq!(std::fs::read(s.roots.config.join("MyGames").join("g.sgf")).unwrap(), b"(;)", "{platform:?}");
        assert_eq!(std::fs::read(s.roots.config.join("mygames").join("h.sgf")).unwrap(), b"(;C[other])", "{platform:?}");
    }
}

/// Links in the installed data, directly in either root or inside a folder that is copied, are
/// neither followed nor made again: user-data holds none of them and nothing of what they point
/// at, and the copy names each as not copied.
#[cfg(unix)]
#[test]
fn links_at_any_depth_are_left_out_and_named() {
    use std::os::unix::fs::symlink;
    let s = installed();
    let outside = s.dir.path().join("outside");
    write(&outside.join("secret.txt"), b"outside file");
    write(&outside.join("games").join("g.sgf"), b"(;C[outside])");
    let links = [
        (s.installed.local_data.join("file-link"), outside.join("secret.txt")),
        (s.installed.local_data.join("folder-link"), outside.join("games")),
        (s.installed.config.join("themes").join("linked-theme"), outside.join("games")),
        (s.installed.storage().save_dir.join("linked.sgf"), outside.join("games").join("g.sgf")),
        (s.installed.storage().resources_dir.join("weights").join("linked.bin.gz"), outside.join("secret.txt")),
        // To an entry that is left out itself.
        (s.installed.storage().logs_dir.join("keys"), s.installed.credentials.clone()),
    ];
    for (link, target) in &links {
        symlink(target, link).unwrap();
    }
    let before = originals(&s);
    let existing = question(&s).unwrap();
    assert_eq!(existing.bytes(), copied_bytes(&s), "links take no space in the copy");
    let outcome = existing.copy(&mut |_| true).unwrap();
    // Each named with its installed folder and its path relative to it, as the log gives it.
    let mut named: Vec<PortableNotCopied> = links
        .iter()
        .map(|(link, _)| {
            let (folder, root) = if link.starts_with(&s.installed.local_data) {
                (Folder::LocalData, &s.installed.local_data)
            } else {
                (Folder::Config, &s.installed.config)
            };
            let entry = link.strip_prefix(root).unwrap().to_path_buf();
            PortableNotCopied { path: link.clone(), folder, entry, why: Why::Link }
        })
        .collect();
    named.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(outcome, CopyOutcome::Copied(named));
    let mut found = Vec::new();
    let mut stack = vec![s.roots.config.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            assert!(!kind.is_symlink(), "a link in user-data: {}", entry.path().display());
            if kind.is_dir() {
                stack.push(entry.path());
            } else {
                found.push(std::fs::read(entry.path()).unwrap());
            }
        }
    }
    for content in [&b"outside file"[..], b"(;C[outside])", b"secret"] {
        assert!(!found.iter().any(|f| f == content), "{} was read into user-data", String::from_utf8_lossy(content));
    }
    assert_eq!(originals(&s), before);
    assert_engine_in_user_data(&s);
}

/// The resources directory, or a folder in it, is a link (as a cross-volume 0.1.0 migration that
/// kept a linked resources folder in Roaming leaves it): it is not copied, and the copied settings
/// still name the files behind it where they are; paths into what was copied name the copy. Both
/// for settings in the stored form and for settings naming the installed files in full.
#[cfg(unix)]
#[test]
fn settings_naming_files_behind_a_link_that_is_not_copied_still_name_them() {
    use std::os::unix::fs::symlink;
    for stored in [true, false] {
        // The linked part, relative to the resources directory: all of it, or its weights.
        for linked in ["", "weights"] {
            let s = installed();
            let resources = s.installed.storage().resources_dir;
            if !stored {
                let config = serde_json::json!({ "engine": { "engines": [{ "id": "a", "command": command(&resources) }] } });
                write(&s.installed.storage().config_file, config.to_string().as_bytes());
            }
            let at = if linked.is_empty() { resources.clone() } else { resources.join(linked) };
            let outside = s.dir.path().join("outside-resources");
            std::fs::rename(&at, &outside).unwrap();
            symlink(&outside, &at).unwrap();
            let outcome = question(&s).unwrap().copy(&mut |_| true).unwrap();
            let CopyOutcome::Copied(not_copied) = &outcome else {
                panic!("{outcome:?}")
            };
            assert_eq!(not_copied.iter().map(|n| n.path.clone()).collect::<Vec<_>>(), [at.clone()], "{stored} {linked:?}");
            let behind = |relative: &str| linked.is_empty() || Path::new(relative).starts_with(linked);
            let named = |relative: &str| {
                let root = if behind(relative) { &resources } else { &s.roots.resources };
                root.join(relative).display().to_string()
            };
            let files = ["engines/windows-x64-cpu/katago.exe", "weights/w.bin.gz", "configs/gtp.cfg"];
            let want = format!("\"{}\" gtp -model \"{}\" -config \"{}\"", named(files[0]), named(files[1]), named(files[2]));
            let loaded = settings::load_config(&s.roots.storage().config_file, &s.roots.resources);
            assert_eq!(loaded.config.engine.engines[0].command, want, "{stored} {linked:?}");
            for file in files {
                assert!(Path::new(&named(file)).is_file(), "{file}");
                assert_eq!(s.roots.resources.join(file).exists(), !behind(file), "{stored} {linked:?} {file}");
            }
        }
    }
}

/// Windows: an installed program whose 0.1.0 data migration began and is not finished (the
/// journal empty, without its finish, or with the finish cut off) is not copied: the copy fails
/// saying so, places nothing, records no answer, and the question comes again; once the installed
/// program has finished the migration, the copy goes ahead.
#[test]
fn an_unfinished_data_migration_of_the_installed_program_fails_the_copy() {
    let cut: Vec<u8> = [STARTED, b"\"do"].concat();
    for unfinished in [&b""[..], STARTED, &cut] {
        let s = installed();
        journal(&s, unfinished);
        let before = originals(&s);
        let failure = question(&s).expect("asked").copy(&mut |_| true).unwrap_err();
        assert!(failure.move_unfinished && !failure.left, "{failure}");
        assert_eq!(top(&s), [portable::WORK], "nothing placed, no answer");
        assert_eq!(originals(&s), before, "the installed data is only read");
        journal(&s, &[STARTED, b"\"done\"\n"].concat());
        let again = question(&s).expect("asked again");
        assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
        assert_engine_in_user_data(&s);
    }
    // Not on the other systems, where there is no 0.1.0 folder to move.
    let s = installed();
    journal(&s, STARTED);
    let linux = StorageRoots::installed(Platform::Linux, ID, &s.system);
    assert!(linux.previous.is_none());
    let existing = ExistingData::find(&s.roots, &linux, Platform::Linux).unwrap().expect("asked");
    assert!(matches!(existing.copy(&mut |_| true), Ok(CopyOutcome::Copied(_))));
}

/// Windows: after a finished 0.1.0 data migration that left entries in Roaming, the copy goes
/// ahead and names those it does not bring (their name is taken from the local data root); one
/// under a name taken from Roaming comes along and is not named. Without a journal the copy is
/// as before.
#[test]
fn entries_a_finished_migration_left_in_roaming_are_named_when_not_copied() {
    let s = installed();
    let roaming = s.installed.config.clone();
    write(&roaming.join("save").join("game1.sgf"), b"(;C[roaming])\n");
    write(&roaming.join("logs").join("app.log"), b"roaming log");
    write(&roaming.join("extra").join("notes.txt"), b"only in roaming");
    journal(
        &s,
        &[STARTED, b"{\"kept\":\"save/game1.sgf\"}\n{\"kept\":\"logs/app.log\"}\n{\"kept\":\"extra/notes.txt\"}\n\"done\"\n"].concat(),
    );
    let outcome = question(&s).unwrap().copy(&mut |_| true).unwrap();
    let kept = |relative: &str| PortableNotCopied {
        path: roaming.join(relative),
        folder: Folder::Config,
        entry: PathBuf::from(relative),
        why: Why::KeptByMove,
    };
    assert_eq!(outcome, CopyOutcome::Copied(vec![kept("logs/app.log"), kept("save/game1.sgf")]));
    assert_eq!(std::fs::read(s.roots.config.join("extra").join("notes.txt")).unwrap(), b"only in roaming");
    assert_eq!(std::fs::read(s.roots.storage().save_dir.join("game1.sgf")).unwrap(), b"(;GM[1])\n", "Local's saves");

    let s = installed();
    std::fs::remove_file(s.installed.local_data.join("migration-0.1.0.jsonl")).unwrap();
    assert_eq!(question(&s).unwrap().copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_engine_in_user_data(&s);
}

/// The installed settings file cannot even be looked up (its folder cannot be searched): the
/// question still comes, the copy fails naming it and places nothing, and once it can be read the
/// question comes again. Not finding it is still no question at all.
#[cfg(unix)]
#[test]
fn installed_settings_that_cannot_be_looked_up_fail_the_copy_and_keep_the_question() {
    let s = installed();
    let before = originals(&s);
    let guard = ReadOnly::set(vec![s.installed.config.clone()], 0o000);
    if std::fs::metadata(s.installed.storage().config_file).is_ok() {
        eprintln!("skipped: these privileges search a folder without permissions");
        return;
    }
    let failure = question(&s).expect("asked").copy(&mut |_| true).unwrap_err();
    assert!(!failure.left && !failure.move_unfinished);
    assert!(failure.to_string().contains(&s.installed.storage().config_file.display().to_string()), "{failure}");
    assert_eq!(top(&s), [portable::WORK], "nothing placed, no answer");
    drop(guard);
    assert_eq!(originals(&s), before);
    assert_eq!(question(&s).expect("asked again").copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    assert_engine_in_user_data(&s);

    let s = installed();
    std::fs::remove_file(s.installed.storage().config_file).unwrap();
    assert!(question(&s).is_none(), "no installed settings: nothing to ask");
}

/// What the copy did not bring reaches the interface once, at the start after the copy.
#[test]
fn the_entries_not_copied_are_shown_once() {
    let s = installed();
    let mut wb = workbench(&s.roots);
    assert!(wb.view(true).portable_not_copied.is_empty(), "nothing to say");
    let entries = [PortableNotCopied {
        path: s.installed.local_data.join("file-link"),
        folder: Folder::LocalData,
        entry: PathBuf::from("file-link"),
        why: Why::Link,
    }];
    wb.report_portable_not_copied(&entries);
    let shown = wb.view(true).portable_not_copied;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].path, s.installed.local_data.join("file-link").display().to_string());
    assert_eq!(shown[0].why, PortableNotCopiedWhy::Link);
    assert!(wb.view(true).portable_not_copied.is_empty(), "once");
}

struct NoEngine;

impl Launcher for NoEngine {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("not started"))
    }
}

fn workbench(roots: &StorageRoots) -> Workbench {
    Workbench::new(roots.storage(), Some("zh-CN"), Box::new(NoEngine), Vec::new())
}

/// Chooses through the program a custom board picture, a background picture for the named theme
/// sabaki and a stone sound, from files that are gone afterwards.
fn choose_media(roots: &StorageRoots, outside: &Path) {
    let mut wb = workbench(roots);
    let board = outside.join("board.png");
    write(&board, include_bytes!("../../../ui/public/assets/board.png"));
    let background = outside.join("background.jpg");
    write(&background, include_bytes!("../../../ui/public/assets/background.jpg"));
    let sound = outside.join("click.wav");
    write(&sound, b"RIFF\x24\0\0\0WAVEfmt \x01");
    let byoyomi_sound = outside.join("tick.wav");
    write(&byoyomi_sound, b"RIFF\x24\0\0\0WAVEfmt \x02");
    let mut theme = appearance::load_theme(wb.storage(), "sabaki", &ThemeSettings::default());
    theme.background_image = background.to_string_lossy().into_owned();
    let chosen = AppearanceSettings {
        theme: "sabaki".into(),
        custom_board_image: board.to_string_lossy().into_owned(),
        ..Default::default()
    };
    wb.set_appearance_settings(chosen, theme).unwrap();
    let sounds = StoneSoundSettings {
        stone: Some(CustomStoneSound { path: sound.to_string_lossy().into_owned(), name: "click.wav".into() }),
        ..Default::default()
    };
    assert!(wb.set_stone_sounds(sounds).unwrap());
    let mut byo_seconds: [Option<CustomStoneSound>; 10] = Default::default();
    byo_seconds[0] = Some(CustomStoneSound { path: byoyomi_sound.to_string_lossy().into_owned(), name: "tick.wav".into() });
    let byoyomi = ByoyomiSoundSettings {
        unified: Some(CustomStoneSound { path: sound.to_string_lossy().into_owned(), name: "click.wav".into() }),
        seconds: byo_seconds,
        ..Default::default()
    };
    assert!(wb.set_byoyomi_sounds(byoyomi).unwrap());
    std::fs::remove_dir_all(outside).unwrap();
    seal::journal(wb.diagnostics());
}

/// The program started on `roots` finds and shows the media [`choose_media`] chose, in `roots`.
fn assert_media_found(roots: &StorageRoots) {
    let mut wb = workbench(roots);
    let s = wb.view(true).settings;
    let images = appearance::images(wb.storage(), &s.appearance, &s.theme);
    assert!(images.custom_board && images.board.starts_with("data:image/"), "board {}", s.appearance.custom_board_image);
    assert!(images.background.starts_with("data:image/"), "theme background {}", s.theme.background_image);
    let sound = s.stone_sounds.stone.expect("a stone sound").path;
    let byo_unified = s.byoyomi_sounds.unified.expect("a unified byoyomi sound").path;
    let byo_zero = s.byoyomi_sounds.seconds[0].clone().expect("a per-second byoyomi sound").path;
    for value in [&s.appearance.custom_board_image, &s.theme.background_image, &sound, &byo_unified, &byo_zero] {
        assert!(Path::new(value).starts_with(&roots.config) && Path::new(value).is_file(), "{value}");
    }
    seal::journal(wb.diagnostics());
}

#[test]
fn chosen_pictures_and_sounds_move_with_the_portable_folder() {
    let s = empty();
    choose_media(&s.roots, &s.dir.path().join("outside"));
    assert_media_found(&s.roots);
    let moved = s.dir.path().join("other drive").join("LizzieYzy Next");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    std::fs::rename(&s.folder, &moved).unwrap();
    assert_media_found(&StorageRoots::resolve(Platform::Windows, ID, &s.system, Some(&moved)));
}

#[test]
fn chosen_pictures_and_sounds_come_with_the_first_start_copy() {
    let s = installed();
    choose_media(&s.installed, &s.dir.path().join("outside"));
    assert_media_found(&s.installed);
    assert_eq!(question(&s).unwrap().copy(&mut |_| true).unwrap(), CopyOutcome::Copied(Vec::new()));
    std::fs::rename(&s.installed.config, s.dir.path().join("Roaming away")).unwrap();
    std::fs::rename(&s.installed.local_data, s.dir.path().join("Local away")).unwrap();
    assert_media_found(&s.roots);
}

/// Files and folders by relative path, with the files' content.
type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;
