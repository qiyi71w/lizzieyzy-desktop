//! 便携版 first start: the question whether to copy the data of the program installed on this
//! computer into the portable folder's `user-data/`, and the copy itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lizzie_core::settings;
use lizzie_core::storage::portable::{self, CopyOutcome, ExistingData};
use lizzie_core::storage::{Platform, StorageRoots, SystemDirs};

const ID: &str = "cn.lizzieyzy.desktop.acceptance";

struct Setup {
    _dir: tempfile::TempDir,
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
    Setup { _dir: dir, installed, roots }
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
    ExistingData::find(&s.roots, &s.installed)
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
    assert!(ExistingData::find(&s.installed, &s.installed).is_none());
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
    assert_eq!(tree(&s.roots.config), BTreeMap::new(), "nothing copied is left");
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

/// Files and folders by relative path, with the files' content.
type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;
