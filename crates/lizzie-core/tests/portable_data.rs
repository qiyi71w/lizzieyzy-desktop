//! 便携版 first start: the question whether to copy the data of the program installed on this
//! computer into the portable folder's `user-data/`, and the copy itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lizzie_core::appearance::{self, AppearanceSettings, ThemeSettings};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::settings::{self, CustomStoneSound, StoneSoundSettings};
use lizzie_core::storage::portable::{self, CopyOutcome, ExistingData};
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};
use lizzie_core::workbench::Workbench;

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
    let s = empty();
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
    ExistingData::find(&s.roots, &s.installed).unwrap()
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

#[test]
fn the_question_comes_only_when_the_installed_program_has_settings_and_the_folder_has_none() {
    let s = empty();
    assert!(question(&s).is_none(), "nothing installed: nothing to ask");
    let s = installed();
    let existing = question(&s).expect("the installed program has settings");
    assert_eq!(existing.bytes(), copied_bytes(&s), "the space the copy needs");
    // A normal installation never asks.
    assert!(ExistingData::find(&s.installed, &s.installed).unwrap().is_none());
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
    assert_eq!(outcome, CopyOutcome::Copied);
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
    assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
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
    assert_eq!(question(&s).unwrap().copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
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
            assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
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
    assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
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
        assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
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
    assert_eq!(again.copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
    assert_eq!(std::fs::read(s.roots.config.join("EBWebView").join("Local State")).unwrap(), b"{\"portable\":1}");
    assert_engine_in_user_data(&s);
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
    std::fs::remove_dir_all(outside).unwrap();
}

/// The program started on `roots` finds and shows the media [`choose_media`] chose, in `roots`.
fn assert_media_found(roots: &StorageRoots) {
    let mut wb = workbench(roots);
    let s = wb.view(true).settings;
    let images = appearance::images(wb.storage(), &s.appearance, &s.theme);
    assert!(images.custom_board && images.board.starts_with("data:image/"), "board {}", s.appearance.custom_board_image);
    assert!(images.background.starts_with("data:image/"), "theme background {}", s.theme.background_image);
    let sound = s.stone_sounds.stone.expect("a stone sound").path;
    for value in [&s.appearance.custom_board_image, &s.theme.background_image, &sound] {
        assert!(Path::new(value).starts_with(&roots.config) && Path::new(value).is_file(), "{value}");
    }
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
    assert_eq!(question(&s).unwrap().copy(&mut |_| true).unwrap(), CopyOutcome::Copied);
    std::fs::rename(&s.installed.config, s.dir.path().join("Roaming away")).unwrap();
    std::fs::rename(&s.installed.local_data, s.dir.path().join("Local away")).unwrap();
    assert_media_found(&s.roots);
}

/// Files and folders by relative path, with the files' content.
type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;
