//! 首次启动整理: what earlier versions kept directly in the local data root comes into the
//! 引擎与棋谱文件夹 at start-up, for a normal installation and a portable program, on one volume or
//! across two, with a step failing or the process ending anywhere.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use lizzie_core::settings::{self, Persisted};
use lizzie_core::storage::arrangement::{self, Arrangement, LeftWhy, JOURNAL};
use lizzie_core::storage::folder::{ResourcesFolder, MARKER, MOVE_MARK, ROOT_FILES, SUBFOLDERS};
use lizzie_core::storage::migration::{self, Files, SystemFiles, Why};
use lizzie_core::storage::{portable, Platform, StorageRoots, SystemDirs};

#[path = "support/move_files.rs"]
mod move_files;
use move_files::Fake;

const ID: &str = "cn.lizzieyzy.desktop";

/// Where each folder of an earlier version goes, relative to the local data root.
const PLACES: [(&str, &str); 7] = [
    ("strength-models", "resources/strength-models"),
    (
        "strength-humansl40-policy-cache",
        "resources/strength-humansl40-policy-cache",
    ),
    ("contribution", "resources/contribution"),
    ("MyGames", "resources/games/MyGames"),
    ("EngineGames", "resources/games/EngineGames"),
    ("AnalyzedGames", "resources/games/AnalyzedGames"),
    ("ContributeGames", "resources/games/ContributeGames"),
];

/// The files of an earlier version, relative to the local data root.
const FILES: [(&str, &[u8]); 9] = [
    ("strength-models/club/booster.json", b"{\"club\":1}"),
    ("strength-models/club/meta.json", b"{}"),
    ("strength-humansl40-policy-cache/abc.json", b"[0.5]"),
    ("contribution/katago_contribute/kata1/models/net.bin.gz", b"network"),
    ("contribution/katago_contribute/kata1/sgfs/1.sgfs", b"(;GM[1])"),
    ("MyGames/2027-01-01-10-0000(a_Vs_b).sgf", b"(;C[mine])"),
    ("EngineGames/batch/1.sgf", b"(;C[engine])"),
    ("AnalyzedGames/20270101.sgf", b"(;C[analyzed])"),
    ("ContributeGames/2027-01-01-10/1.sgf", b"(;C[contributed])"),
];

const MINE: &str = "MyGames/2027-01-01-10-0000(a_Vs_b).sgf";

struct Setup {
    dir: tempfile::TempDir,
    roots: StorageRoots,
}

type Tree = BTreeMap<PathBuf, Vec<u8>>;

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

/// The files below `dir`, links not followed.
fn tree(dir: &Path) -> Tree {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(&next).into_iter().flatten() {
            let path = entry.unwrap().path();
            let kind = path.symlink_metadata().unwrap().file_type();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                out.insert(
                    path.strip_prefix(dir).unwrap().to_path_buf(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

/// An installation or a portable program without data.
fn empty(portable: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let base = |name: &str| dir.path().join(name);
    let system = SystemDirs {
        config: base("config"),
        local_data: base("data"),
        cache: base("cache"),
    };
    let program = base("program");
    if portable {
        write(&program.join(portable::MARKER), b"");
    }
    let roots = StorageRoots::resolve(Platform::current(), ID, &system, Some(&program));
    assert_eq!(roots.config.starts_with(&program), portable);
    Setup { dir, roots }
}

impl Setup {
    fn local(&self, relative: &str) -> PathBuf {
        // With the system's separators, as the program names its files.
        self.roots.local_data.join(relative.split('/').collect::<PathBuf>())
    }

    /// Where the old file `relative` belongs.
    fn place(&self, relative: &str) -> PathBuf {
        let (top, rest) = relative.split_once('/').unwrap_or((relative, ""));
        let (_, place) = PLACES.iter().find(|(old, _)| *old == top).unwrap();
        self.local(&format!("{place}/{rest}"))
    }

    fn remember(&self, recent: &[PathBuf], folder: &Path) {
        let recent: Vec<String> = recent.iter().map(|path| text(path)).collect();
        let storage = self.roots.storage();
        write(
            &storage.config_file,
            serde_json::json!({ "recentFiles": recent, "later": { "kept": 1 } })
                .to_string()
                .as_bytes(),
        );
        let persist = serde_json::json!({ "lastFolder": text(folder), "lastImageFolder": text(self.dir.path()) });
        write(&storage.persist_file, persist.to_string().as_bytes());
    }

    fn recent(&self) -> Vec<PathBuf> {
        let storage = self.roots.storage();
        let config = settings::load_config(&storage.config_file, &storage.resources_dir).config;
        config.recent_files.iter().map(PathBuf::from).collect()
    }

    fn persisted(&self) -> Persisted {
        settings::load_persisted(&self.roots.storage())
    }

    fn arrange(&self, files: &dyn Files) -> Arrangement {
        arrangement::run(&self.roots, &migration::run(&self.roots, &SystemFiles), files).expect("the migration is done")
    }

    fn across(&self) -> Fake {
        Fake {
            other_volume: Some(self.roots.resources.clone()),
            ..Fake::default()
        }
    }

    fn files(&self, other_volume: bool) -> Fake {
        if other_volume {
            self.across()
        } else {
            Fake::default()
        }
    }

    /// Every old file is in its place with its content, and nothing is left in an old one.
    fn assert_arranged(&self, context: &str) {
        for (file, content) in FILES {
            assert_eq!(
                std::fs::read(self.place(file)).ok().as_deref(),
                Some(content),
                "{context}: {file}"
            );
        }
        for (old, _) in PLACES {
            assert!(
                self.local(old).symlink_metadata().is_err(),
                "{context}: {old} is still there"
            );
        }
        let partial: Vec<PathBuf> = tree(&self.roots.resources)
            .into_keys()
            .filter(|p| text(p).contains(migration::PARTIAL))
            .collect();
        assert!(partial.is_empty(), "{context}: {partial:?}");
    }
}

/// The data of an earlier version beside an engine in `resources/`, with a recent record and the
/// choosers' folder among its games.
fn old_layout(portable: bool) -> Setup {
    let s = empty(portable);
    for (file, content) in FILES {
        write(&s.local(file), content);
    }
    write(&s.local("resources/engines/katago/katago"), b"engine");
    write(&s.local("save/game1.sgf"), b"(;C[slot])");
    write(&s.local("logs/app.log"), b"log");
    s.remember(
        &[s.dir.path().join("elsewhere.sgf"), s.local(MINE)],
        &s.local("MyGames"),
    );
    s
}

fn finished(done: &Arrangement) {
    assert!(
        done.error.is_none() && done.kept.is_empty() && done.left.is_empty(),
        "{done:?}"
    );
}

#[test]
fn every_old_folder_comes_to_its_place_and_the_next_start_changes_nothing() {
    for portable in [false, true] {
        for other_volume in [false, true] {
            let s = old_layout(portable);
            let done = s.arrange(&s.files(other_volume));
            finished(&done);
            assert_eq!(done.moved, PLACES.map(|(old, _)| old));
            s.assert_arranged(&format!("{portable} {other_volume}"));
            // What does not belong to the folder is where it was.
            for (stays, content) in [
                ("save/game1.sgf", &b"(;C[slot])"[..]),
                ("logs/app.log", b"log"),
                ("resources/engines/katago/katago", b"engine"),
            ] {
                assert_eq!(std::fs::read(s.local(stays)).unwrap(), content, "{stays}");
            }
            assert!(s.roots.resources.join(MARKER).is_file());
            assert_eq!(s.recent(), [s.dir.path().join("elsewhere.sgf"), s.place(MINE)]);
            let persisted = s.persisted();
            assert_eq!(
                persisted.last_folder,
                Some(text(&s.roots.storage().resources().my_games()))
            );
            assert_eq!(
                persisted.last_image_folder,
                Some(text(s.dir.path())),
                "a folder elsewhere stays"
            );

            let (local, config) = (tree(&s.roots.local_data), tree(&s.roots.config));
            let again = s.arrange(&s.files(other_volume));
            finished(&again);
            assert!(again.moved.is_empty());
            assert_eq!((tree(&s.roots.local_data), tree(&s.roots.config)), (local, config));
        }
    }
}

/// The program's readers and writers use the places the arrangement fills, all of them in folders
/// the content list names.
#[test]
fn the_content_list_names_every_place() {
    let s = empty(false);
    let storage = s.roots.storage();
    let folder: ResourcesFolder = storage.resources();
    let store = lizzie_core::resources::ResourceStore::new(&storage.resources_dir);
    let arranged = [
        folder.strength_models(),
        folder.strength_cache(),
        folder.contribution(),
        folder.my_games(),
        folder.engine_games(),
        folder.analyzed_games(),
        folder.contribute_games(),
    ];
    assert_eq!(arranged, PLACES.map(|(_, place)| s.roots.local_data.join(place)));
    let places = [
        store.downloads_dir(),
        store.weights_dir(),
        store.human_sl_models_dir(),
        store.quick_models_dir(),
        store.runtime_dir(),
        store.gtp_config(),
        store.analysis_config(),
    ];
    for place in arranged.into_iter().chain(places) {
        let first = place
            .strip_prefix(folder.root())
            .unwrap()
            .iter()
            .next()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(SUBFOLDERS.contains(&first.as_str()), "{}", place.display());
    }
    assert_eq!(ROOT_FILES, [MARKER, MOVE_MARK]);
}

#[test]
fn a_new_installation_gets_the_marker_and_no_other_folder() {
    for portable in [false, true] {
        let s = empty(portable);
        let done = s.arrange(&Fake::default());
        finished(&done);
        let names: Vec<_> = std::fs::read_dir(&s.roots.resources)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [MARKER]);
        assert!(!s.local(JOURNAL).exists());
    }
}

/// The process ends at each step in turn, or that step is refused and the program runs on. Every
/// file has a whole copy at that moment; the next start finishes, and the recent record and the
/// choosers' folder name what is there at both starts.
#[test]
fn stopped_at_any_step_every_file_is_whole_and_the_next_start_finishes() {
    for portable in [false, true] {
        for other_volume in [false, true] {
            let steps = {
                let s = old_layout(portable);
                let files = s.files(other_volume);
                finished(&s.arrange(&files));
                files.changes.get()
            };
            assert!(steps > 8, "{steps}");
            for at in 1..=steps {
                for ends in [true, false] {
                    let s = old_layout(portable);
                    let files = Fake {
                        end_at: ends.then_some(at),
                        fail_at: (!ends).then_some(at),
                        ..s.files(other_volume)
                    };
                    let first = s.arrange(&files);
                    let context = format!(
                        "portable {portable}, other volume {other_volume}, step {at}, ends {ends}: {:?}",
                        files.log.borrow().last()
                    );
                    assert!(first.error.is_some(), "{context}: {first:?}");
                    let all = tree(&s.roots.local_data);
                    for (file, content) in FILES {
                        assert!(all.values().any(|found| found == content), "{context}: {file} is gone");
                    }
                    for left in &first.left {
                        assert_eq!(left.why, LeftWhy::Unfinished, "{context}");
                    }
                    if !ends {
                        // The program goes on with what is there: the record is found, unless
                        // the settings themselves could not be written.
                        let refused = files.refused.borrow();
                        if !refused.contains(&text(&s.roots.storage().config_file)) {
                            assert!(
                                s.recent()[1].is_file(),
                                "{context}, refused {refused}: {:?}",
                                s.recent()
                            );
                        }
                        for name in PLACES.map(|(old, _)| old) {
                            let reported = first.left.iter().any(|left| left.path == s.local(name));
                            assert_eq!(s.local(name).exists(), reported, "{context}: {name}");
                        }
                    }

                    let again = s.arrange(&s.files(other_volume));
                    finished(&again);
                    s.assert_arranged(&context);
                    assert_eq!(
                        s.recent(),
                        [s.dir.path().join("elsewhere.sgf"), s.place(MINE)],
                        "{context}"
                    );
                    assert_eq!(
                        s.persisted().last_folder,
                        Some(text(&s.roots.storage().resources().my_games())),
                        "{context}"
                    );
                }
            }
        }
    }
}

/// A copy that comes out different from its source: nothing goes, nothing of the copy is left, and
/// each folder is named to the user.
#[test]
fn a_copy_that_differs_keeps_every_source() {
    let s = old_layout(false);
    let before = tree(&s.roots.local_data);
    let done = s.arrange(&Fake {
        corrupt: true,
        ..s.across()
    });
    assert_eq!(done.error.as_ref().map(|e| e.kind()), Some(ErrorKind::InvalidData));
    assert_eq!(
        done.left.iter().map(|left| left.path.clone()).collect::<Vec<_>>(),
        PLACES.map(|(old, _)| s.local(old))
    );
    let mut after = tree(&s.roots.local_data);
    after.remove(Path::new(JOURNAL));
    // On Windows the 0.1.0 migration runs first.
    after.remove(Path::new(migration::JOURNAL));
    after.remove(&Path::new("resources").join(MARKER));
    assert_eq!(after, before);
    assert_eq!(s.recent()[1], s.local(MINE), "the record is still where it was");
    finished(&s.arrange(&s.across()));
    s.assert_arranged("after the failure");
}

/// One folder that cannot be moved does not keep the others.
#[test]
fn a_folder_that_fails_is_named_and_the_others_move() {
    let s = old_layout(false);
    let files = s.across();
    let steps = {
        finished(&s.arrange(&files));
        files.made()
    };
    let at = steps
        .iter()
        .position(|step| step.starts_with("copy") && step.contains("net.bin.gz"))
        .unwrap()
        + 1;
    let s = old_layout(false);
    let done = s.arrange(&Fake {
        fail_at: Some(at),
        ..s.across()
    });
    assert_eq!(done.left.len(), 1, "{done:?}");
    assert_eq!(
        (done.left[0].path.clone(), done.left[0].why),
        (s.local("contribution"), LeftWhy::Unfinished)
    );
    assert_eq!(done.moved.len(), 6, "{done:?}");
    assert_eq!(s.recent()[1], s.place(MINE));
    assert!(
        !tree(&s.roots.resources)
            .keys()
            .any(|path| text(path).contains(migration::PARTIAL)),
        "the copy under way is taken back"
    );
}

#[test]
fn of_two_files_with_one_name_the_same_content_is_kept_once_and_different_games_both() {
    for other_volume in [false, true] {
        let s = old_layout(false);
        write(&s.place(MINE), b"(;C[mine])");
        write(&s.local("MyGames/g.sgf"), b"(;C[old])");
        write(&s.local("MyGames/g (2).sgf"), b"(;C[old second])");
        write(&s.place("MyGames/g.sgf"), b"(;C[new])");
        write(&s.local("MyGames/notes.txt"), b"old notes");
        write(&s.place("MyGames/notes.txt"), b"new notes");
        write(&s.place("strength-models/club/booster.json"), b"{\"club\":2}");
        let recent = [
            s.local("MyGames/g.sgf"),
            s.local(MINE),
            s.place(MINE),
            s.place("MyGames/g.sgf"),
            s.local("MyGames/notes.txt"),
        ];
        s.remember(&recent, &s.local("MyGames"));
        let done = s.arrange(&s.files(other_volume));
        assert!(done.error.is_none(), "{done:?}");

        let games = s.roots.storage().resources().my_games();
        assert_eq!(std::fs::read(games.join("g.sgf")).unwrap(), b"(;C[new])");
        assert_eq!(std::fs::read(games.join("g (2).sgf")).unwrap(), b"(;C[old second])");
        assert_eq!(std::fs::read(games.join("g (3).sgf")).unwrap(), b"(;C[old])");
        assert_eq!(tree(&games).len(), 5);
        // Any other file stays in its old place, and is named.
        let stays = [
            s.local("strength-models/club/booster.json"),
            s.local("MyGames/notes.txt"),
        ];
        assert_eq!(
            done.left
                .iter()
                .map(|left| (left.path.clone(), left.why))
                .collect::<Vec<_>>(),
            stays.clone().map(|path| (path, LeftWhy::Different))
        );
        assert!(done.kept.iter().all(|kept| kept.why == Why::Different));
        assert_eq!(std::fs::read(&stays[0]).unwrap(), b"{\"club\":1}");
        assert_eq!(std::fs::read(&stays[1]).unwrap(), b"old notes");
        assert_eq!(tree(&s.local("MyGames")).len(), 1);
        // The recent records name the files themselves, each once; the newest place stays.
        assert_eq!(
            s.recent(),
            [
                games.join("g (3).sgf"),
                s.place(MINE),
                games.join("g.sgf"),
                stays[1].clone()
            ]
        );
        assert_eq!(s.persisted().last_folder, Some(text(&games)));

        // The next start leaves them where they are, and does not name them again.
        let before = tree(&s.roots.local_data);
        let again = s.arrange(&s.files(other_volume));
        assert!(
            again.error.is_none() && again.left.is_empty() && again.moved.is_empty(),
            "{again:?}"
        );
        assert_eq!(again.kept.len(), 2);
        assert_eq!(tree(&s.roots.local_data), before);
    }
}

/// A renamed game's recent record finds it, and the game is there once, wherever the arrangement
/// stopped.
#[test]
fn a_renamed_game_is_found_after_a_stop_at_any_step() {
    let fixture = || {
        let s = empty(false);
        write(&s.local("MyGames/g.sgf"), b"(;C[old])");
        write(&s.place("MyGames/g.sgf"), b"(;C[new])");
        s.remember(&[s.local("MyGames/g.sgf")], &s.local("MyGames"));
        s
    };
    for other_volume in [false, true] {
        let steps = {
            let s = fixture();
            let files = s.files(other_volume);
            finished(&s.arrange(&files));
            files.changes.get()
        };
        for end_at in 1..=steps {
            let s = fixture();
            let files = Fake {
                end_at: Some(end_at),
                ..s.files(other_volume)
            };
            s.arrange(&files);
            let context = format!("{other_volume} {end_at} {:?}", files.log.borrow().last());
            finished(&s.arrange(&s.files(other_volume)));
            let games = s.roots.storage().resources().my_games();
            assert_eq!(
                tree(&games).into_values().collect::<Vec<_>>(),
                [b"(;C[old])".to_vec(), b"(;C[new])".to_vec()],
                "{context}"
            );
            assert_eq!(s.recent(), [games.join("g (2).sgf")], "{context}");
        }
    }
}

/// Something of the user's has the name an unfinished copy would take, for a whole folder and for a
/// single game: it is never removed or written over, wherever the arrangement stops, and the
/// arrangement finishes beside it.
#[test]
fn what_only_has_the_name_of_an_unfinished_copy_is_left_alone() {
    let fixture = || {
        let s = old_layout(false);
        let users = [
            (
                s.place("MyGames").with_file_name("MyGames.move-0.1.0").join("only.sgf"),
                &b"(;C[only])"[..],
            ),
            (s.place("EngineGames/batch/1.sgf.move-0.1.0"), b"(;C[named so])"),
            (s.roots.resources.join("contribution.move-0.1.0 (2)"), b"a file"),
        ];
        for (path, content) in &users {
            write(path, content);
        }
        (s, users)
    };
    let intact = |users: &[(PathBuf, &[u8])], context: &str| {
        for (path, content) in users {
            assert_eq!(
                std::fs::read(path).ok().as_deref(),
                Some(*content),
                "{context}: {}",
                path.display()
            );
        }
    };
    for other_volume in [false, true] {
        let steps = {
            let (s, users) = fixture();
            let files = s.files(other_volume);
            finished(&s.arrange(&files));
            intact(&users, "a whole run");
            files.changes.get()
        };
        for at in 1..=steps {
            for ends in [true, false] {
                let (s, users) = fixture();
                let files = Fake {
                    end_at: ends.then_some(at),
                    fail_at: (!ends).then_some(at),
                    ..s.files(other_volume)
                };
                s.arrange(&files);
                let context = format!("{other_volume} {at} {ends} {:?}", files.log.borrow().last());
                intact(&users, &context);
                finished(&s.arrange(&s.files(other_volume)));
                intact(&users, &context);
                for (path, _) in &users {
                    std::fs::remove_file(path).unwrap();
                }
                s.assert_arranged(&context);
            }
        }
    }
}

/// The name of a copy that was taken back is the user's again at the next start.
#[test]
fn a_name_given_back_after_a_failure_is_not_the_arrangements_any_more() {
    let s = old_layout(false);
    let failed = s.arrange(&Fake {
        corrupt: true,
        ..s.across()
    });
    assert!(failed.error.is_some());
    let only = s.place("MyGames").with_file_name("MyGames.move-0.1.0").join("only.sgf");
    write(&only, b"(;C[only])");
    finished(&s.arrange(&s.across()));
    assert_eq!(std::fs::read(&only).unwrap(), b"(;C[only])");
}

/// While the 0.1.0 migration is unfinished nothing is arranged or marked; the start that finishes
/// it arranges what it brought, and the records 0.1.0 remembered in Roaming are found.
#[test]
fn the_arrangement_waits_for_the_0_1_0_migration() {
    let dir = tempfile::tempdir().unwrap();
    let base = |name: &str| dir.path().join(name);
    let system = SystemDirs {
        config: base("Roaming"),
        local_data: base("Local"),
        cache: base("Local"),
    };
    let s = Setup {
        roots: StorageRoots::installed(Platform::Windows, ID, &system),
        dir,
    };
    let roaming = s.roots.previous.clone().unwrap();
    for (file, content) in FILES {
        write(&roaming.join(file), content);
    }
    s.remember(&[roaming.join(MINE)], &roaming.join("MyGames"));
    let stopped = migration::run(
        &s.roots,
        &Fake {
            fail_at: Some(4),
            ..Fake::default()
        },
    );
    assert!(matches!(stopped, migration::Outcome::Unfinished { .. }), "{stopped:?}");
    let before = tree(s.dir.path());
    assert!(arrangement::run(&s.roots, &stopped, &SystemFiles).is_none());
    assert_eq!(tree(s.dir.path()), before);

    finished(&s.arrange(&Fake::default()));
    s.assert_arranged("after the migration");
    assert_eq!(s.recent(), [s.place(MINE)]);
    assert_eq!(
        s.persisted().last_folder,
        Some(text(&s.roots.storage().resources().my_games()))
    );
}

/// The records are kept relative to the folder, so a portable folder that moved still opens them.
#[test]
fn recent_records_follow_a_portable_folder_that_moves() {
    let s = old_layout(true);
    finished(&s.arrange(&Fake::default()));
    let raw = std::fs::read_to_string(s.roots.storage().config_file).unwrap();
    let stored: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert!(
        stored["recentFiles"][1].as_str().unwrap().starts_with("{resources}"),
        "{raw}"
    );
    assert_eq!(stored["later"]["kept"], 1, "what this version does not know stays");
    let moved = s.dir.path().join("moved");
    std::fs::rename(s.dir.path().join("program"), &moved).unwrap();
    let system = SystemDirs {
        config: s.dir.path().into(),
        local_data: s.dir.path().into(),
        cache: s.dir.path().into(),
    };
    let storage = StorageRoots::resolve(Platform::current(), ID, &system, Some(&moved)).storage();
    let config = settings::load_config(&storage.config_file, &storage.resources_dir).config;
    assert_eq!(std::fs::read(&config.recent_files[1]).unwrap(), b"(;C[mine])");
    let persisted = settings::load_persisted(&storage);
    assert_eq!(persisted.last_folder, Some(text(&storage.resources().my_games())));
    // Written again by the program, they stay relative.
    settings::save_both(&storage, &config, Some(&persisted)).unwrap();
    for file in [&storage.config_file, &storage.persist_file] {
        let raw = std::fs::read_to_string(file).unwrap();
        assert!(raw.contains("{resources}") && !raw.contains("moved"), "{raw}");
    }
}

/// Nothing is moved, and what the settings remember in the folder still gets the stored form, so it
/// is found after the portable folder moved. A start with nothing to convert writes neither file.
#[test]
fn remembered_paths_in_the_folder_become_relative_when_nothing_is_moved() {
    let s = empty(true);
    let mine = s.local("resources/records/mine.sgf");
    write(&mine, b"(;C[mine])");
    let elsewhere = s.dir.path().join("elsewhere.sgf");
    s.remember(&[elsewhere.clone(), mine.clone()], mine.parent().unwrap());
    let done = s.arrange(&Fake::default());
    finished(&done);
    assert!(done.moved.is_empty());
    let storage = s.roots.storage();
    for (file, other) in [
        (&storage.config_file, text(&elsewhere)),
        (&storage.persist_file, text(s.dir.path())),
    ] {
        let raw = std::fs::read_to_string(file).unwrap();
        let other = serde_json::to_string(&other).unwrap();
        assert!(raw.contains("{resources}") && raw.contains(&other), "{raw}");
    }
    assert_eq!(s.recent(), [elsewhere, mine]);
    let again = Fake::default();
    finished(&s.arrange(&again));
    assert_eq!(again.changes.get(), 0, "{:?}", again.log);

    let moved = s.dir.path().join("moved");
    std::fs::rename(s.dir.path().join("program"), &moved).unwrap();
    let system = SystemDirs {
        config: s.dir.path().into(),
        local_data: s.dir.path().into(),
        cache: s.dir.path().into(),
    };
    let storage = StorageRoots::resolve(Platform::current(), ID, &system, Some(&moved)).storage();
    let config = settings::load_config(&storage.config_file, &storage.resources_dir).config;
    assert_eq!(std::fs::read(&config.recent_files[1]).unwrap(), b"(;C[mine])");
    assert_eq!(
        settings::load_persisted(&storage).last_folder,
        Some(text(&storage.resources_dir.join("records")))
    );
}

/// A record 0.1.0 remembered in its own `resources/` in Roaming is found where the migration put
/// it; one the migration left there is still named there.
#[test]
fn records_in_the_resources_of_0_1_0_are_followed() {
    let dir = tempfile::tempdir().unwrap();
    let base = |name: &str| dir.path().join(name);
    let system = SystemDirs {
        config: base("Roaming"),
        local_data: base("Local"),
        cache: base("Local"),
    };
    let s = Setup {
        roots: StorageRoots::installed(Platform::Windows, ID, &system),
        dir,
    };
    let roaming = s.roots.previous.clone().unwrap().join("resources");
    write(&roaming.join("records/mine.sgf"), b"(;C[mine])");
    write(&roaming.join("kept/other.sgf"), b"(;C[old])");
    write(&s.roots.resources.join("kept/other.sgf"), b"(;C[new])");
    s.remember(
        &[roaming.join("records/mine.sgf"), roaming.join("kept/other.sgf")],
        &roaming.join("records"),
    );
    finished(&s.arrange(&Fake::default()));
    assert_eq!(
        s.recent(),
        [
            s.roots.resources.join("records/mine.sgf"),
            roaming.join("kept/other.sgf")
        ]
    );
    assert_eq!(
        s.persisted().last_folder,
        Some(text(&s.roots.resources.join("records")))
    );
    let raw = std::fs::read_to_string(s.roots.storage().config_file).unwrap();
    assert!(raw.contains("{resources}"), "{raw}");
}

/// The folder is a link to another volume: its content goes there as across volumes, copied and
/// checked first, and the link stays.
#[cfg(unix)]
#[test]
fn a_folder_that_is_a_link_to_another_volume_gets_checked_copies() {
    let s = old_layout(false);
    let other = s.dir.path().join("other volume");
    std::fs::rename(&s.roots.resources, &other).unwrap();
    std::os::unix::fs::symlink(&other, &s.roots.resources).unwrap();
    let before = tree(&s.roots.local_data);
    let failed = s.arrange(&Fake { corrupt: true, ..s.across() });
    assert_eq!(failed.error.map(|e| e.kind()), Some(ErrorKind::InvalidData));
    let mut after = tree(&s.roots.local_data);
    after.remove(Path::new(JOURNAL));
    assert_eq!(after, before, "a copy that differs keeps every source");
    assert_eq!(std::fs::read_link(&s.roots.resources).unwrap(), other);

    finished(&s.arrange(&s.across()));
    s.assert_arranged("a link");
    assert_eq!(std::fs::read_link(&s.roots.resources).unwrap(), other);
    assert!(other.join("games/MyGames").is_dir() && other.join(MARKER).is_file());
}

/// Links are not followed. Across volumes they stay; on one volume a link that names its target
/// from its own folder stays too, as the rest of its folder moves, and another moves as itself.
#[cfg(unix)]
#[test]
fn links_are_not_followed_and_none_is_broken() {
    use std::os::unix::fs::symlink;
    for other_volume in [false, true] {
        let s = old_layout(false);
        let outside = s.dir.path().join("outside");
        write(&outside.join("x.sgf"), b"(;C[outside])");
        write(&s.dir.path().join("data/outside.sgf"), b"(;C[relative])");
        symlink(&outside, s.local("EngineGames/linked")).unwrap();
        symlink("../../outside.sgf", s.local("MyGames/relative.sgf")).unwrap();
        let done = s.arrange(&s.files(other_volume));
        assert!(done.error.is_none(), "{done:?}");
        let left: Vec<_> = done.left.iter().map(|left| (left.path.clone(), left.why)).collect();
        let mut want = vec![(s.local("MyGames/relative.sgf"), LeftWhy::Link)];
        if other_volume {
            want.push((s.local("EngineGames/linked"), LeftWhy::Link));
        } else {
            assert_eq!(std::fs::read_link(s.place("EngineGames/linked")).unwrap(), outside);
        }
        assert_eq!(left, want);
        assert_eq!(
            std::fs::read(s.local("MyGames/relative.sgf")).unwrap(),
            b"(;C[relative])",
            "the link still works"
        );
        for (file, content) in FILES {
            assert_eq!(std::fs::read(s.place(file)).unwrap(), content, "{file}");
        }
        assert_eq!(tree(&outside).len(), 1);
    }
}

/// `games/` is the local data root itself under another name: everything is in its place, and
/// nothing is taken for its own copy and removed.
#[cfg(unix)]
#[test]
fn an_old_place_that_is_the_new_one_loses_nothing() {
    for other_volume in [false, true] {
        let s = old_layout(false);
        std::os::unix::fs::symlink(&s.roots.local_data, s.roots.resources.join("games")).unwrap();
        let done = s.arrange(&s.files(other_volume));
        assert!(done.error.is_none(), "{done:?}");
        for (file, content) in FILES {
            assert_eq!(std::fs::read(s.place(file)).unwrap(), content, "{file}");
        }
    }
}

/// An arrangement into one folder is cut off, and the next start arranges into another one: what has
/// the name of the cut-off copy there is the user's. The copy goes once its own folder is in use
/// again, and then its name is the user's there too.
#[test]
fn an_arrangement_that_goes_on_in_another_folder_takes_nothing_there_for_its_copy() {
    let begun = |end_at| {
        let mut s = old_layout(false);
        s.roots.resources = s.dir.path().join("disk/one");
        let files = Fake { other_volume: Some(s.dir.path().join("disk")), end_at, ..Fake::default() };
        s.arrange(&files);
        (s, files)
    };
    // From the claim of the name to its release.
    let log = begun(None).1.made();
    let names = |step: &String| step.contains("MyGames.move-0.1.0");
    let (first, last) = (log.iter().position(names).unwrap(), log.iter().rposition(names).unwrap());
    assert!(last - first > 5, "{log:#?}");
    for at in first + 1..=last + 2 {
        let (mut s, files) = begun(Some(at));
        assert!(files.ended.get());
        let (one, other) = (s.roots.resources.clone(), s.dir.path().join("disk/other"));
        let context = format!("{at} {:?}", files.log.borrow().last());
        let whole = || Fake { other_volume: Some(s.dir.path().join("disk")), ..Fake::default() };
        let users = [&one, &other].map(|folder| folder.join("games/MyGames.move-0.1.0/only.sgf"));
        write(&users[1], b"(;C[only])");
        s.roots.resources = other;
        finished(&s.arrange(&whole()));
        assert!(users[1].exists(), "{context}");
        assert!(tree(&s.roots.resources).values().any(|content| content == b"(;C[mine])") || one.join("games").join(MINE).exists(), "{context}");

        s.roots.resources = one.clone();
        finished(&s.arrange(&whole()));
        let partial: Vec<PathBuf> = tree(&one).into_keys().filter(|path| text(path).contains(migration::PARTIAL)).collect();
        assert!(partial.is_empty(), "{context}: {partial:?}");
        write(&users[0], b"(;C[only])");
        finished(&s.arrange(&whole()));
        assert!(users[0].exists(), "{context}");
    }
}
