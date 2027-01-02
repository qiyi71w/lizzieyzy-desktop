//! 卸载: what each ticked option deletes and, above all, what stays. Every test compares whole
//! trees, so a file deleted without its option, or one outside the content list, fails it:
//!
//! - `combination_…`: the four combinations, at the default and at a chosen place;
//! - `user_…`: the user's own files in and beside the program's subfolders;
//! - `link_…`, `folder_…`, `earlier_…`, `identity_…`: what is never followed or touched;
//! - `unfinished_…`: a move of the folder that was cut off, at every one of its steps;
//! - `failure_…`: every single step refused, and the process ending at every step;
//! - `running_…`: another copy of the program;
//! - `by_hand_…`: what the user is told to delete instead.

#[path = "support/move_files.rs"]
mod move_files;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lizzie_core::storage::folder::{MARKER, MOVE_MARK, ROOT_FILES, SUBFOLDERS};
use lizzie_core::storage::location::{self, FolderPlace, FolderProblem, Move, RECORD};
use lizzie_core::storage::migration::{Files, SystemFiles};
use lizzie_core::storage::moving::{self, LIST};
use lizzie_core::storage::process_lock::{ProcessLock, Start, IN_USE, SWITCH};
use lizzie_core::storage::uninstall::{self, Choice, Left, Progress, Why};
use lizzie_core::storage::{portable, Platform, StorageRoots, SystemDirs};
use move_files::Fake;

const ID: &str = "cn.test.desktop";
const QUIET: Progress = Progress { step: &|| {}, again: &|| false };

fn put(path: impl AsRef<Path>, text: &str) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Everything below a folder: a folder is `None`, a link its target, a file its content.
type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;

fn tree(dir: &Path) -> Tree {
    let mut found = Tree::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let (path, kind) = entry.map(|e| (e.path(), e.file_type().unwrap())).unwrap();
            let content = if kind.is_symlink() {
                Some(fs::read_link(&path).unwrap().to_string_lossy().into_owned().into_bytes())
            } else if kind.is_dir() {
                dirs.push(path.clone());
                None
            } else {
                Some(fs::read(&path).unwrap())
            };
            found.insert(path.strip_prefix(dir).unwrap().to_path_buf(), content);
        }
    }
    found
}

/// A computer with the folders Windows has: Roaming, and Local for the data and the cache.
struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    /// The program of [`ID`] with settings and with engines and games at `chosen`, or at the
    /// default place.
    fn with(chosen: Option<&str>) -> Home {
        let home = Home::empty();
        home.seed(&home.roots(), chosen);
        home
    }
    fn empty() -> Home {
        let home = Home { dir: tempfile::tempdir().unwrap() };
        for folder in ["用户 一/Roaming", "用户 一/Local", "盘 D"] {
            fs::create_dir_all(home.at(folder)).unwrap();
        }
        home
    }
    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(path)
    }
    fn identity(&self, id: &str) -> StorageRoots {
        let local = self.at("用户 一/Local");
        let system = SystemDirs { config: self.at("用户 一/Roaming"), local_data: local.clone(), cache: local };
        StorageRoots::installed(Platform::Windows, id, &system)
    }
    fn roots(&self) -> StorageRoots {
        self.identity(ID)
    }
    fn seed(&self, roots: &StorageRoots, chosen: Option<&str>) {
        for file in SETTINGS_IN_CONFIG {
            put(roots.config.join(file), file);
        }
        for file in SETTINGS_IN_LOCAL {
            put(roots.local_data.join(file), file);
        }
        let folder = chosen.map(|at| self.at(at));
        engines(folder.as_deref().unwrap_or(&roots.default_resources()));
        if let Some(folder) = folder {
            location::write(&roots.local_data, Some(&folder), &[], false, &SystemFiles).unwrap();
        }
    }
    fn folder(&self) -> PathBuf {
        location::locate(&self.roots()).folder
    }
    fn tree(&self) -> Tree {
        tree(&self.at(""))
    }
    /// Deletes the ticked parts, the folder being the one the page would show.
    fn delete(&self, settings: bool, games: bool) -> Vec<Left> {
        self.delete_with(settings, games, &SystemFiles)
    }
    fn delete_with(&self, settings: bool, games: bool, files: &dyn Files) -> Vec<Left> {
        let choice = Choice { settings, games: games.then(|| self.folder()) };
        uninstall::delete(&self.roots(), &choice, files, QUIET)
    }
}

/// Every kind of file the settings part covers.
const SETTINGS_IN_CONFIG: [&str; 9] = [
    "config.json",
    "config.json.unreadable-backup",
    "persist.json",
    "opening-libraries.json",
    "themes/wood/theme.json",
    "sounds/stone.wav",
    "secure-credentials/api-key-0011.dpapi",
    "ssh-known-hosts.json",
    "a note of an earlier version.txt",
];
const SETTINGS_IN_LOCAL: [&str; 13] = [
    "logs/journal-v1/2027-01-01.jsonl",
    "save/save.json",
    "save/autoGame1.sgf",
    "update-releases.json",
    "updates/setup.exe",
    "readboard_java/config.txt",
    "chatgpt/accounts.json",
    "EBWebView/Default/Network/Cookies",
    "migration-0.1.0.jsonl",
    "arrangement.jsonl",
    "engines-and-games-folder.json.unreadable-backup",
    IN_USE,
    SWITCH,
];

/// An engines-and-games folder with something in every subfolder, a deep one and the user's own
/// among it.
fn engines(folder: &Path) {
    put(folder.join(MARKER), "");
    for name in SUBFOLDERS {
        put(folder.join(name).join("程序 file.bin"), name);
    }
    put(folder.join("games/MyGames/我的 对局.sgf"), "(;)");
    put(folder.join("weights/user/own.bin.gz"), "own");
}

fn whys(left: &[Left]) -> Vec<(&Path, &Why)> {
    left.iter().map(|left| (left.path.as_path(), &left.why)).collect()
}

/// `before` without what is at or below `gone`.
fn without(before: &Tree, home: &Home, gone: &[PathBuf]) -> Tree {
    let root = home.at("");
    let is_gone = |path: &Path| gone.iter().any(|gone| root.join(path).starts_with(gone));
    before.iter().filter(|(path, _)| !is_gone(path)).map(|(path, content)| (path.clone(), content.clone())).collect()
}

const CHOSEN: &str = "盘 D/围棋 数据/lizzieyzy-next-data";

// ------------------------------------------------------------------------------ combinations

/// The four combinations with the folder at `chosen`, each against the whole tree.
fn combinations(chosen: Option<&str>) {
    for (settings, games) in [(false, false), (true, false), (false, true), (true, true)] {
        let home = Home::with(chosen);
        let roots = home.roots();
        let (before, folder) = (home.tree(), home.folder());
        let record = roots.local_data.join(RECORD);

        let left = home.delete(settings, games);

        let mut gone = Vec::new();
        if games {
            gone.extend([folder.clone(), record.clone()]);
        }
        if settings {
            gone.push(roots.config.clone());
            gone.extend(SETTINGS_IN_LOCAL.map(|file| roots.local_data.join(Path::new(file).iter().next().unwrap())));
        }
        if settings && games {
            gone.push(roots.local_data.clone());
        }
        // Settings alone, the folder being elsewhere: the record alone still says where it is.
        let case = format!("settings {settings}, games {games}, at {chosen:?}");
        assert_eq!(home.tree(), without(&before, &home, &gone), "{case}");
        assert_eq!(left, [], "{case}");
        assert_eq!(folder.exists(), !games, "{case}");
        assert_eq!(roots.config.exists(), !settings, "{case}");
        // A new installation starts at the default place once the games are deleted.
        let place = location::locate(&roots).place;
        assert_eq!(place == FolderPlace::Chosen, chosen.is_some() && !games, "{case}");
    }
}

#[test]
fn combination_at_the_default_place_deletes_only_what_is_ticked() {
    combinations(None);
}

#[test]
fn combination_at_a_chosen_place_deletes_only_what_is_ticked() {
    combinations(Some(CHOSEN));
}

// -------------------------------------------------------------------------- the user's files

#[test]
fn user_files_in_the_subfolders_go_and_those_beside_them_stay_with_the_folder() {
    for chosen in [None, Some(CHOSEN)] {
        for settings in [false, true] {
            let home = Home::with(chosen);
            let folder = home.folder();
            put(folder.join("games/MyGames/收藏/old.sgf"), "(;)");
            put(folder.join("我的笔记.txt"), "mine");
            put(folder.join("my engines/engine.exe"), "mine");
            put(folder.parent().unwrap().join("beside.txt"), "mine");

            let left = home.delete(settings, true);

            let mut expected = Tree::new();
            expected.insert("我的笔记.txt".into(), Some(b"mine".to_vec()));
            expected.insert("my engines".into(), None);
            expected.insert("my engines/engine.exe".into(), Some(b"mine".to_vec()));
            assert_eq!(tree(&folder), expected);
            // Beside a chosen folder nothing is the program's; the local data root is.
            assert_eq!(folder.parent().unwrap().join("beside.txt").exists(), chosen.is_some() || !settings);
            assert_eq!(whys(&left), [(folder.as_path(), &Why::OtherFiles)]);
            assert!(!home.roots().local_data.join(RECORD).exists());
        }
    }
}

#[test]
fn user_file_named_like_a_subfolder_stays() {
    let home = Home::with(Some(CHOSEN));
    let folder = home.folder();
    fs::remove_dir_all(folder.join("runtime")).unwrap();
    put(folder.join("runtime"), "a file, not the program's folder");
    home.delete(false, true);
    assert_eq!(tree(&folder).len(), 1);
    assert!(folder.join("runtime").is_file());
}

// ------------------------------------------------------------------------------------- links

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A folder of the user's that only links lead to.
    fn outside(home: &Home) -> PathBuf {
        let outside = home.at("盘 D/别处 files");
        put(outside.join("MyGames/game.sgf"), "(;)");
        put(outside.join("weights/big.bin.gz"), "big");
        outside
    }

    #[test]
    fn link_inside_or_as_a_subfolder_goes_without_what_it_points_to() {
        for chosen in [None, Some(CHOSEN)] {
            let home = Home::with(chosen);
            let folder = home.folder();
            let outside = outside(&home);
            let kept = tree(&outside);
            fs::remove_dir_all(folder.join("games")).unwrap();
            symlink(&outside, folder.join("games")).unwrap();
            symlink(outside.join("weights"), folder.join("weights/linked")).unwrap();
            symlink(outside.join("weights/big.bin.gz"), folder.join("weights/big.bin.gz")).unwrap();
            symlink("程序 file.bin", folder.join("weights/inside")).unwrap();
            symlink("nowhere", folder.join("weights/dangling")).unwrap();

            let left = home.delete(true, true);

            assert_eq!(tree(&outside), kept);
            assert!(!folder.exists());
            let mut links: Vec<_> = left.iter().map(|left| left.path.strip_prefix(&folder).unwrap().to_path_buf()).collect();
            links.sort();
            assert_eq!(links, ["games", "weights/big.bin.gz", "weights/linked"].map(PathBuf::from));
            assert!(left.contains(&Left { path: folder.join("games"), why: Why::Link(Some(outside)) }));
        }
    }

    #[test]
    fn link_as_the_folder_itself_is_left_alone() {
        for chosen in [None, Some(CHOSEN)] {
            let home = Home::with(chosen);
            let folder = home.folder();
            let real = home.at("盘 D/real");
            fs::rename(&folder, &real).unwrap();
            symlink(&real, &folder).unwrap();
            let before = home.tree();

            let left = home.delete(false, true);

            assert_eq!(home.tree(), before);
            assert_eq!(whys(&left), [(folder.as_path(), &Why::Link(Some(real.clone())))]);
            // Nor through the settings.
            let kept = tree(&real);
            home.delete(true, false);
            assert_eq!(tree(&real), kept);
            assert!(folder.symlink_metadata().is_ok());
        }
    }

    #[test]
    fn link_among_the_settings_or_as_a_system_folder_is_not_followed() {
        let home = Home::with(None);
        let roots = home.roots();
        let outside = outside(&home);
        symlink(&outside, roots.config.join("themes/mine")).unwrap();
        let moved = home.at("盘 D/local data");
        fs::rename(&roots.local_data, &moved).unwrap();
        symlink(&moved, &roots.local_data).unwrap();
        let (kept, kept_local) = (tree(&outside), tree(&moved));

        let left = home.delete(true, false);

        assert_eq!(tree(&outside), kept);
        assert_eq!(tree(&moved), kept_local);
        assert!(!roots.config.exists());
        assert_eq!(
            whys(&left),
            [
                (roots.config.join("themes/mine").as_path(), &Why::Link(Some(outside))),
                (roots.local_data.as_path(), &Why::Link(Some(moved))),
            ]
        );
    }
}

// ------------------------------------------------- a folder that is not touched, and its path

/// Only the settings go, and the path and reason of the folder are told.
fn untouched(home: &Home, folder: &Path, expected: impl Fn(&Why) -> bool) {
    let games = uninstall::engines_and_games(&home.roots(), &SystemFiles);
    let problem = games.problem.expect("the page says that it cannot be deleted");
    assert!(problem.path == folder && expected(&problem.why), "{problem:?}");
    for settings in [false, true] {
        let before = home.tree();
        let left = home.delete(settings, true);
        assert!(left.iter().any(|left| left.path == folder && expected(&left.why)), "{left:?}");
        let roots = home.roots();
        let mut gone = Vec::new();
        if settings {
            gone.push(roots.config.clone());
            gone.extend(SETTINGS_IN_LOCAL.map(|file| roots.local_data.join(Path::new(file).iter().next().unwrap())));
        }
        assert_eq!(home.tree(), without(&before, home, &gone));
    }
}

#[test]
fn folder_that_is_missing_keeps_its_record() {
    let home = Home::with(Some(CHOSEN));
    fs::rename(home.at("盘 D"), home.at("unplugged")).unwrap();
    untouched(&home, &home.at(CHOSEN), |why| *why == Why::Folder(FolderProblem::Missing));
}

#[test]
fn folder_without_the_marker_stays_also_at_the_default_place() {
    for chosen in [None, Some(CHOSEN)] {
        let home = Home::with(chosen);
        fs::remove_file(home.folder().join(MARKER)).unwrap();
        untouched(&home, &home.folder(), |why| *why == Why::Folder(FolderProblem::NotMarked));
    }
}

#[cfg(unix)]
#[test]
fn folder_that_cannot_be_read_stays() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::with(Some(CHOSEN));
    let folder = home.folder();
    let kept = tree(&folder);
    let mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    if fs::read_dir(&folder).is_ok() {
        return; // root reads everything
    }
    let left = home.delete(true, true);
    mode(0o755);
    assert!(matches!(whys(&left)[..], [(path, Why::Folder(FolderProblem::Unreadable { .. }))] if path == folder), "{left:?}");
    assert_eq!(tree(&folder), kept);
    assert_eq!(home.folder(), folder);
}

#[test]
fn folder_of_an_unreadable_record_is_unknown_and_no_other_is_taken_for_it() {
    let home = Home::with(None);
    let roots = home.roots();
    engines(&home.at(CHOSEN));
    let record = roots.local_data.join(RECORD);
    for text in ["", "{\"version\":2,\"folder\":null,\"left\":[]}"] {
        put(&record, text);
        for file in SETTINGS_IN_CONFIG {
            put(roots.config.join(file), file);
        }
        assert_eq!(uninstall::engines_and_games(&roots, &SystemFiles).folder, None);
        // Whatever folder is named, the default one among them.
        for shown in [roots.default_resources(), home.at(CHOSEN)] {
            let before = home.tree();
            let choice = Choice { settings: false, games: Some(shown) };
            let left = uninstall::delete(&roots, &choice, &SystemFiles, QUIET);
            assert_eq!(home.tree(), before);
            assert!(matches!(whys(&left)[0], (path, Why::Folder(FolderProblem::Record { .. })) if path == record));
        }
        untouched(&home, &record, |why| matches!(why, Why::Folder(FolderProblem::Record { .. })));
    }
}

#[test]
fn folder_that_is_not_the_one_shown_stays() {
    let home = Home::with(Some(CHOSEN));
    let shown = home.folder();
    let now = home.at("盘 D/new place");
    engines(&now);
    location::write(&home.roots().local_data, Some(&now), &[], false, &SystemFiles).unwrap();
    let before = home.tree();
    let choice = Choice { settings: false, games: Some(shown.clone()) };
    let left = uninstall::delete(&home.roots(), &choice, &SystemFiles, QUIET);
    assert_eq!(home.tree(), before);
    assert_eq!(whys(&left), [(shown.as_path(), &Why::Moved)]);
}

#[test]
fn folder_of_a_portable_program_stays_with_its_settings() {
    let home = Home::with(None);
    let program = home.at("盘 D/LizzieYzy Next");
    put(program.join(portable::MARKER), "");
    let system = SystemDirs {
        config: home.at("用户 一/Roaming"),
        local_data: home.at("用户 一/Local"),
        cache: home.at("用户 一/Local"),
    };
    let roots = StorageRoots::resolve(Platform::Windows, ID, &system, Some(&program));
    put(roots.local_data.join("config.json"), "{}");
    engines(&roots.resources);
    let before = home.tree();
    let choice = Choice { settings: true, games: Some(roots.resources.clone()) };
    let left = uninstall::delete(&roots, &choice, &SystemFiles, QUIET);
    assert_eq!(home.tree(), before);
    assert_eq!(whys(&left), [(roots.local_data.as_path(), &Why::Portable)]);
}

// --------------------------------------------------------------------------- earlier places

#[test]
fn earlier_places_are_listed_and_stay() {
    let home = Home::with(Some(CHOSEN));
    let roots = home.roots();
    let old = home.at("盘 D/old place");
    engines(&old);
    engines(&roots.default_resources());
    // What version 0.1.0 and a cut-off move left directly in the system folders.
    put(roots.config.join("resources/engines/katago.exe"), "0.1.0");
    put(roots.local_data.join("MyGames/game.sgf"), "(;)");
    put(roots.local_data.join("resources.move-0.1.0/weights/half.bin.gz"), "half");
    put(roots.local_data.join("another copy").join(MARKER), "");
    location::write(&roots.local_data, Some(&home.folder()), &[old.clone()], false, &SystemFiles).unwrap();
    let expected = [
        old,
        roots.default_resources(),
        roots.local_data.join("MyGames"),
        roots.config.join("resources"),
    ];
    assert_eq!(uninstall::engines_and_games(&roots, &SystemFiles).earlier, expected);
    let mut kept: Vec<(PathBuf, Tree)> = expected.iter().map(|path| (path.clone(), tree(path))).collect();
    for name in ["resources.move-0.1.0", "another copy"] {
        kept.push((roots.local_data.join(name), tree(&roots.local_data.join(name))));
    }

    // The settings alone: nothing that holds engines or games.
    assert_eq!(home.delete(true, false), []);
    assert!(home.folder().is_dir());
    assert!(!roots.local_data.join("save").exists() && !roots.config.join("config.json").exists());
    for (path, before) in &kept {
        assert_eq!(tree(path), *before, "{}", path.display());
    }

    let folder = home.folder();
    let left = home.delete(true, true);
    assert!(!folder.exists());
    for (path, before) in &kept {
        assert_eq!(tree(path), *before, "{}", path.display());
    }
    assert_eq!(left, expected.map(|path| Left { path, why: Why::Earlier }));
}

/// A volume that takes names differing in case for one.
fn ignoring_case(home: &Home) -> Fake {
    Fake { other_volume: Some(home.at("")), fold: Some(|name| name.to_lowercase()), ..Fake::default() }
}

#[test]
fn earlier_place_written_in_another_case_stays_on_a_volume_that_ignores_it() {
    for written in ["Games/Earlier", "games/earlier", "GAMES/EARLIER"] {
        let home = Home::with(Some(CHOSEN));
        let folder = home.folder();
        // In two steps: on a volume that ignores case the names are one.
        fs::rename(folder.join("games"), folder.join("moving")).unwrap();
        fs::rename(folder.join("moving"), folder.join("Games")).unwrap();
        let old = folder.join("Games/Earlier");
        engines(&old);
        let before = tree(&old);
        let named = folder.join(written);
        location::write(&home.roots().local_data, Some(&folder), &[named.clone()], false, &SystemFiles).unwrap();

        let left = home.delete_with(false, true, &ignoring_case(&home));

        assert_eq!(tree(&old), before, "{written}");
        assert!(left.contains(&Left { path: named, why: Why::Kept }), "{written}: {left:?}");
        assert!(!folder.join("Games/MyGames").exists() && !folder.join("engines").exists());
    }
}

#[test]
fn earlier_place_written_in_another_case_stays_when_the_settings_go() {
    let home = Home::with(None);
    let roots = home.roots();
    let old = roots.local_data.join("save/Earlier");
    put(old.join("games/MyGames/game.sgf"), "(;)");
    let before = tree(&old);
    location::write(&roots.local_data, None, &[roots.local_data.join("SAVE/earlier")], false, &SystemFiles).unwrap();
    home.delete_with(true, false, &ignoring_case(&home));
    assert_eq!(tree(&old), before);
    assert!(!roots.local_data.join("save/save.json").exists() && !roots.local_data.join("logs").exists());
}

#[test]
fn earlier_place_is_not_another_folder_where_case_matters() {
    let home = Home::with(Some(CHOSEN));
    let folder = home.folder();
    let (old, other) = (folder.join("weights/old"), folder.join("weights/OLD"));
    engines(&old);
    if other.exists() {
        return; // this volume ignores case
    }
    engines(&other);
    location::write(&home.roots().local_data, Some(&folder), &[old.clone()], false, &SystemFiles).unwrap();
    home.delete(false, true);
    assert!(old.join("games").is_dir() && !other.exists());
}

#[test]
fn earlier_place_or_system_folder_inside_a_subfolder_stays() {
    // The chosen folder holds, in one of its subfolders, an earlier place and the user's system
    // folders.
    let home = Home::with(None);
    let roots = home.roots();
    let chosen = home.at("outer");
    engines(&chosen);
    fs::rename(home.at("用户 一"), chosen.join("games/用户 一")).unwrap();
    let inner = |path: &Path| chosen.join("games").join(path.strip_prefix(home.at("")).unwrap());
    let system = SystemDirs { config: inner(&home.at("用户 一/Roaming")), local_data: inner(&home.at("用户 一/Local")), cache: inner(&home.at("用户 一/Local")) };
    let moved = StorageRoots::installed(Platform::Windows, ID, &system);
    let old = chosen.join("weights/old");
    engines(&old);
    location::write(&moved.local_data, Some(&chosen), &[old.clone()], false, &SystemFiles).unwrap();
    let kept = [&old, &moved.config, &moved.local_data].map(|path| (path.clone(), tree(path)));

    let choice = Choice { settings: false, games: Some(chosen.clone()) };
    let left = uninstall::delete(&moved, &choice, &SystemFiles, QUIET);

    for (path, before) in kept {
        assert_eq!(tree(&path), before, "{}", path.display());
        assert!(left.contains(&Left { path, why: Why::Kept }));
    }
    assert!(!chosen.join("engines").exists() && !chosen.join("weights/user").exists());
    assert!(roots.config != moved.config);
}

// ----------------------------------------------------------------------- an unfinished move

/// The user's own file beside the program's subfolders: it moves with the folder.
const NOTE: &str = "我的笔记.txt";

/// The program's data as a move that `files` lets go so far leaves it: from the default place to
/// [`CHOSEN`], or `back`.
fn moved(back: bool, files: impl FnOnce(&Home) -> Fake) -> (Home, Fake) {
    let home = Home::with(back.then_some(CHOSEN));
    let (local, default, chosen) = (home.roots().local_data, home.roots().default_resources(), home.at(CHOSEN));
    fs::create_dir_all(chosen.parent().unwrap()).unwrap();
    let (from, to) = if back { (&chosen, &default) } else { (&default, &chosen) };
    put(from.join(NOTE), "mine");
    let files = files(&home);
    let survey = moving::survey(from, &SystemFiles).unwrap();
    let record = moving::Record { local_data: local, named: back.then(|| chosen.clone()), left: Vec::new() };
    if let Ok(mut moved) = moving::begin(from, to, &survey, record, &files, &mut |_, _| true) {
        if let Ok(Some(removal)) = moved.switch((!back).then(|| chosen.clone()), Vec::new(), &files) {
            removal.run(true, &files, &mut |_, _| true);
        }
    }
    (home, files)
}

fn cut_off(home: &Home, other_disk: bool, end_at: usize) -> Fake {
    Fake { other_volume: other_disk.then(|| home.at("盘 D")), end_at: Some(end_at), ..Fake::default() }
}

fn step_of(home: &Home) -> &'static str {
    match location::locate(&home.roots()).moving {
        None => "-",
        Some(Move::Renaming { .. }) => "renaming",
        Some(Move::Copying { .. }) => "copying",
        Some(Move::Removing { .. }) => "removing",
    }
}

/// The folder without the number of the move.
fn content(folder: &Path) -> Tree {
    let mut found = if folder.exists() { tree(folder) } else { Tree::new() };
    found.remove(Path::new(MOVE_MARK));
    found
}

/// The next start of a program that is installed again.
fn start_again(home: &Home) {
    let roots = home.roots();
    moving::resume(&roots.local_data, &location::locate(&roots), Some(&roots.storage().config_file), &SystemFiles);
}

/// Each ticked choice at each end of a move that the record calls `state`.
fn unfinished(state: &str) {
    for back in [false, true] {
        let mut seen = 0;
        for end_at in 1.. {
            let (home, files) = moved(back, |home| cut_off(home, state != "renaming", end_at));
            if !files.ended.get() {
                break;
            }
            if step_of(&home) != state {
                continue;
            }
            seen += 1;
            for (settings, games) in [(false, true), (true, false), (true, true)] {
                let (home, files) = moved(back, |home| cut_off(home, state != "renaming", end_at));
                let case = format!("{state}, back {back}, settings {settings}, games {games}, after {:?}", files.log.borrow().last());
                let roots = home.roots();
                let location = location::locate(&roots);
                let (folder, other) = (location.folder.clone(), location.left[0].clone());
                let (before, whole) = (home.tree(), content(&folder));
                assert!(SUBFOLDERS.iter().all(|name| whole.contains_key(Path::new(name))) && folder != other, "{case}");
                let page = uninstall::engines_and_games(&roots, &SystemFiles);
                assert_eq!((page.folder.as_ref(), page.problem, page.earlier.first()), (Some(&folder), None, Some(&other)), "{case}");

                let left = home.delete(settings, games);

                let mut gone = Vec::new();
                if games {
                    gone.extend(SUBFOLDERS.iter().chain(&ROOT_FILES).map(|name| folder.join(name)));
                    gone.extend([LIST, RECORD].map(|name| roots.local_data.join(name)));
                }
                if settings {
                    gone.push(roots.config.clone());
                    gone.extend(SETTINGS_IN_LOCAL.map(|file| roots.local_data.join(Path::new(file).iter().next().unwrap())));
                }
                let mut expected = without(&before, &home, &gone);
                let local = roots.local_data.strip_prefix(home.at("")).unwrap();
                if !expected.keys().any(|path| path != local && path.starts_with(local)) {
                    expected.remove(local);
                }
                assert_eq!(home.tree(), expected, "{case}");

                let others = content(&other);
                if games {
                    let told = [Left { path: folder.clone(), why: Why::OtherFiles }, Left { path: other.clone(), why: Why::Earlier }];
                    assert_eq!(left, told, "{case}");
                    fs::create_dir_all(&roots.local_data).unwrap();
                    start_again(&home);
                    assert_eq!(content(&other), others, "{case}");
                } else {
                    assert_eq!(left, [], "{case}");
                    assert_eq!(location::locate(&roots), location, "{case}");
                    // The move is finished or taken back as if nothing had been deleted.
                    start_again(&home);
                    assert_eq!((content(&folder), step_of(&home)), (whole, "-"), "{case}");
                    assert_eq!(location::locate(&roots).folder, folder, "{case}");
                    assert!(!other.exists() && !roots.local_data.join(LIST).exists(), "{case}");
                }
            }
        }
        assert!(seen > 1, "{state}: {seen}");
    }
}

#[test]
fn unfinished_renaming_deletes_only_what_is_ticked_of_the_folder_in_use() {
    unfinished("renaming");
}

#[test]
fn unfinished_copying_deletes_only_what_is_ticked_of_the_folder_in_use() {
    unfinished("copying");
}

#[test]
fn unfinished_removing_deletes_only_what_is_ticked_of_the_folder_in_use() {
    unfinished("removing");
}

/// A deletion of the engines and games that stops part way, and a program that starts after it: the
/// other place, told to stay, is not removed once the folder in use is not whole.
#[test]
fn unfinished_move_is_not_gone_on_with_after_a_deletion_that_stopped() {
    for state in ["copying", "removing"] {
        let ends: Vec<usize> = (1..)
            .map(|end_at| (end_at, moved(false, |home| cut_off(home, true, end_at))))
            .take_while(|(_, (_, files))| files.ended.get())
            .filter(|(_, (home, _))| step_of(home) == state)
            .map(|(end_at, _)| end_at)
            .collect();
        // The copy is whole at its last step, and the old folder is before the first one.
        let end_at = if state == "copying" { ends[ends.len() - 1] } else { ends[0] };
        for stops in [true, false] {
            for step in 1.. {
                let (home, _) = moved(false, |home| cut_off(home, true, end_at));
                let location = location::locate(&home.roots());
                let (folder, other) = (location.folder.clone(), location.left[0].clone());
                let (whole, others) = (content(&folder), content(&other));
                let files = Fake { end_at: stops.then_some(step), fail_at: (!stops).then_some(step), ..Fake::default() };
                home.delete_with(false, true, &files);
                if files.changes.get() < step {
                    break;
                }
                start_again(&home);
                let case = format!("{state}, stops {stops}, step {step}: {:?}", files.log.borrow().last());
                assert!(content(&folder) == whole || content(&other) == others, "{case}");
            }
        }
    }
}

// ------------------------------------------------------------------------------- identities

#[test]
fn identity_deletes_nothing_of_the_other() {
    let acceptance = format!("{ID}.acceptance");
    for (mine, other) in [(ID, acceptance.as_str()), (acceptance.as_str(), ID)] {
        let home = Home::empty();
        let (mine, other) = (home.identity(mine), home.identity(other));
        home.seed(&mine, None);
        home.seed(&other, Some(CHOSEN));
        let kept = [&other.config, &other.local_data, &home.at("盘 D")].map(|path| (path.clone(), tree(path)));
        let choice = Choice { settings: true, games: Some(mine.default_resources()) };
        assert_eq!(uninstall::delete(&mine, &choice, &SystemFiles, QUIET), []);
        assert!(!mine.config.exists() && !mine.local_data.exists());
        for (path, before) in kept {
            assert_eq!(tree(&path), before);
        }
    }
}

// --------------------------------------------------------------------------------- failures

/// The content of the folder that is still there. Once some of it is gone without the rest, the
/// marker and the record have to be there: they say that it is this program's and where it is.
fn recognizable(home: &Home, folder: &Path, chosen: bool) {
    let content = SUBFOLDERS.iter().any(|name| folder.join(name).exists());
    if content {
        assert!(folder.join(MARKER).is_file());
        assert_eq!(home.roots().local_data.join(RECORD).is_file(), chosen);
        assert_eq!(home.folder(), folder);
    }
}

#[test]
fn failure_at_any_step_leaves_the_rest_told_and_a_second_run_finishes() {
    for chosen in [None, Some(CHOSEN)] {
        for (settings, games) in [(true, false), (false, true), (true, true)] {
            let mut step = 1;
            loop {
                let home = Home::with(chosen);
                let folder = home.folder();
                let before = home.tree();
                let finished: Vec<PathBuf> = {
                    let home = Home::with(chosen);
                    home.delete(settings, games);
                    home.tree().into_keys().collect()
                };
                let files = Fake { fail_at: Some(step), ..Fake::default() };
                let left = home.delete_with(settings, games, &files);
                let case = format!("step {step}, settings {settings}, games {games}, {chosen:?}");
                let after = home.tree();
                // Whatever fails, nothing goes that the whole deletion would have kept.
                assert!(finished.iter().all(|path| after.get(path) == before.get(path)), "{case}");
                recognizable(&home, &folder, chosen.is_some());
                if files.changes.get() < step {
                    assert!(after.keys().eq(&finished), "{case}");
                    break;
                }
                // Flushing the record's removal to the disk is the one step nobody is told of.
                if !files.refused.borrow().starts_with("sync") {
                    assert!(left.iter().any(|left| matches!(left.why, Why::Failed(_))), "{case}: {left:?}");
                    assert!(after.len() > finished.len(), "{case}");
                }
                // A second run finishes, except for what is no longer known to be the program's: the
                // empty folder itself, and the record of a folder that is gone.
                let again = Choice { settings, games: games.then_some(folder.clone()) };
                uninstall::delete(&home.roots(), &again, &SystemFiles, QUIET);
                let refused = files.refused.borrow().clone();
                let unknown = [format!("rmdir {}", folder.display()), format!("rm {}", home.roots().local_data.join(RECORD).display())];
                if !games || !unknown.contains(&refused) {
                    assert!(home.tree().keys().eq(&finished), "{case}: {refused}");
                }
                step += 1;
            }
            assert!(step > 10);
        }
    }
}

#[test]
fn failure_by_the_process_ending_at_any_step_keeps_what_is_left_recognizable() {
    for chosen in [None, Some(CHOSEN)] {
        for step in 1.. {
            let home = Home::with(chosen);
            let folder = home.folder();
            put(folder.join("mine.txt"), "mine");
            let settings = [home.roots().config, home.roots().local_data.join("save")].map(|path| (path.clone(), tree(&path)));
            let files = Fake { end_at: Some(step), ..Fake::default() };
            home.delete_with(false, true, &files);
            recognizable(&home, &folder, chosen.is_some());
            assert!(folder.join("mine.txt").is_file());
            for (path, before) in settings {
                assert_eq!(tree(&path), before);
            }
            if !files.ended.get() {
                break;
            }
        }
    }
}

#[test]
fn failure_is_tried_again_while_the_caller_waits() {
    let home = Home::with(Some(CHOSEN));
    let waits = Cell::new(0);
    let steps = Cell::new(0);
    let files = Fake { fail_at: Some(3), ..Fake::default() };
    let choice = Choice { settings: true, games: Some(home.folder()) };
    let progress = Progress {
        step: &|| steps.set(steps.get() + 1),
        again: &|| {
            waits.set(waits.get() + 1);
            true
        },
    };
    assert_eq!(uninstall::delete(&home.roots(), &choice, &files, progress), []);
    assert_eq!(waits.get(), 1);
    assert!(steps.get() > SUBFOLDERS.len());
    assert!(!home.roots().local_data.exists());
}

#[test]
fn failure_to_reach_a_system_folder_is_told() {
    let home = Home::with(None);
    fs::remove_dir_all(home.at("用户 一/Roaming")).unwrap();
    let left = home.delete(true, false);
    assert_eq!(whys(&left), [(home.roots().config.as_path(), &Why::Folder(FolderProblem::Missing))]);
}

// ------------------------------------------------------------------------- a running program

#[test]
fn running_program_keeps_all_its_data() {
    for chosen in [None, Some(CHOSEN)] {
        let home = Home::with(chosen);
        let roots = home.roots();
        let Start::Go(running) = ProcessLock::start(&roots.local_data) else { panic!("nobody runs") };
        let before = home.tree();
        for (settings, games) in [(true, false), (false, true), (true, true)] {
            let left = home.delete(settings, games);
            assert_eq!(home.tree(), before);
            assert!(!left.is_empty() && left.iter().all(|left| left.why == Why::Running));
            assert_eq!(left.iter().any(|left| left.path == roots.config), settings);
            assert_eq!(left.iter().any(|left| left.path == home.folder()), games);
        }
        drop(running);
        home.delete(true, true);
        assert!(!roots.local_data.exists() && !roots.config.exists());
    }
}

// ---------------------------------------------------------------------- what to delete by hand

/// Engines and games of earlier versions, and files of the user's own, beside what is ticked.
fn mixed(chosen: Option<&str>) -> Home {
    let home = Home::with(chosen);
    let roots = home.roots();
    put(home.folder().join("my engines/engine.exe"), "mine");
    put(roots.local_data.join("MyGames/game.sgf"), "(;)");
    put(roots.local_data.join("strength-models/model.bin.gz"), "model");
    put(roots.local_data.join("resources.move-0.1.0/weights/half.bin.gz"), "half");
    put(roots.config.join("resources/engines/katago.exe"), "0.1.0");
    home
}

/// A copy to the other place that was cut off.
fn half_moved(chosen: Option<&str>) -> Home {
    let (home, _) = moved(chosen.is_some(), |home| cut_off(home, true, 20));
    assert_eq!(step_of(&home), "copying");
    home
}

#[test]
fn by_hand_goes_what_the_program_would_have_deleted() {
    for make in [Home::with, mixed, half_moved] {
        for chosen in [None, Some(CHOSEN)] {
            for (settings, games) in [(true, false), (false, true), (true, true)] {
                let case = format!("settings {settings}, games {games}, at {chosen:?}");
                let home = make(chosen);
                let folder = home.folder();
                let running = ProcessLock::start(&home.roots().local_data);
                assert!(matches!(running, Start::Go(_)));
                let left = home.delete(settings, games);
                drop(running);
                for Left { path, why } in &left {
                    assert_eq!(*why, Why::Running, "{case}");
                    assert!(games || !folder.starts_with(path), "{case}: {}", path.display());
                    if path.is_dir() {
                        fs::remove_dir_all(path).unwrap();
                    } else if path.exists() {
                        fs::remove_file(path).unwrap();
                    }
                }
                let program = make(chosen);
                program.delete(settings, games);
                let mut expected = program.tree();
                // The two homes differ in the paths their records hold.
                let mut found = home.tree();
                for tree in [&mut expected, &mut found] {
                    tree.values_mut().for_each(|content| *content = None);
                }
                assert_eq!(found, expected, "{case}");
            }
        }
    }
}

#[test]
fn by_hand_an_earlier_place_inside_a_subfolder_is_not_named() {
    let home = Home::with(Some(CHOSEN));
    let folder = home.folder();
    let old = folder.join("weights/old");
    engines(&old);
    location::write(&home.roots().local_data, Some(&folder), &[old.clone()], false, &SystemFiles).unwrap();
    let running = ProcessLock::start(&home.roots().local_data);
    let left = home.delete(false, true);
    drop(running);
    assert!(left.iter().all(|left| !old.starts_with(&left.path)), "{left:?}");
    for path in [folder.join("weights/user"), folder.join("games")] {
        assert!(left.iter().any(|left| left.path == path), "{left:?}");
    }
}

#[test]
fn by_hand_what_has_to_stay_in_a_folder_that_cannot_be_listed_is_told() {
    // The local data root, holding the folder in use and what earlier versions left.
    let home = mixed(None);
    let roots = home.roots();
    let files = Fake { unreadable: Some(roots.local_data.clone()), ..Fake::default() };
    let choice = Choice { settings: true, games: None };
    let left = uninstall::delete(&roots, &choice, &files, QUIET);
    assert!(left.iter().any(|left| left.path == roots.local_data), "{left:?}");
    let stays = uninstall::not_ticked_in(&roots, &choice, &left, &files);
    for name in ["resources", "MyGames", "strength-models", RECORD] {
        assert!(stays.contains(&roots.local_data.join(name)), "{name}: {stays:?}");
    }

    // A subfolder holding an earlier place.
    let home = Home::with(Some(CHOSEN));
    let (roots, folder) = (home.roots(), home.folder());
    let old = folder.join("weights/old");
    engines(&old);
    location::write(&roots.local_data, Some(&folder), &[old.clone()], false, &SystemFiles).unwrap();
    let files = Fake { unreadable: Some(folder.join("weights")), ..Fake::default() };
    let choice = Choice { settings: false, games: Some(folder.clone()) };
    let left = uninstall::delete(&roots, &choice, &files, QUIET);
    assert!(left.iter().any(|left| left.path == folder.join("weights")), "{left:?}");
    assert_eq!(uninstall::not_ticked_in(&roots, &choice, &left, &files), [old]);
}

#[cfg(unix)]
#[test]
fn running_program_that_cannot_be_ruled_out_keeps_all_its_data() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::with(Some(CHOSEN));
    let local = home.roots().local_data;
    fs::remove_file(local.join(IN_USE)).unwrap();
    let mode = |mode| fs::set_permissions(&local, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    if fs::write(local.join("probe"), "").is_ok() {
        return; // root writes everywhere
    }
    let before = home.tree();
    let left = home.delete(true, true);
    assert_eq!(home.tree(), before);
    mode(0o755);
    assert!(left.len() == 3 && left.iter().all(|left| matches!(left.why, Why::RunningUnknown(_))), "{left:?}");
}

#[test]
fn running_it_makes_no_files() {
    // Data of a version without the locks, and no data at all.
    let home = Home::with(None);
    let roots = home.roots();
    for lock in [IN_USE, SWITCH] {
        fs::remove_file(roots.local_data.join(lock)).unwrap();
    }
    let before = home.tree();
    let games = uninstall::engines_and_games(&roots, &SystemFiles);
    assert_eq!((games.folder, games.problem, games.earlier), (Some(home.folder()), None, Vec::new()));
    assert_eq!(home.tree(), before);
    home.delete(false, true);
    assert_eq!(home.tree(), without(&before, &home, &[roots.default_resources()]));

    let empty = Home::empty();
    let before = empty.tree();
    uninstall::engines_and_games(&empty.roots(), &SystemFiles);
    let left = empty.delete(true, true);
    assert_eq!(empty.tree(), before);
    assert_eq!(whys(&left), [(empty.folder().as_path(), &Why::Folder(FolderProblem::Missing))]);
}

/// With the list a later start goes on with the move, and removes the other place: while it cannot
/// be removed, the folder in use stays whole.
#[test]
fn unfinished_move_whose_list_cannot_be_removed_keeps_both_folders() {
    for state in ["copying", "removing"] {
        let end_at = (1..).find(|end_at| step_of(&moved(false, |home| cut_off(home, true, *end_at)).0) == state).unwrap();
        let (home, _) = moved(false, |home| cut_off(home, true, end_at));
        let roots = home.roots();
        let (location, before) = (location::locate(&roots), home.tree());
        let files = Fake { fail_at: Some(1), ..Fake::default() };
        let left = home.delete_with(false, true, &files);
        assert!(files.refused.borrow().contains(LIST), "{:?}", files.refused);
        assert_eq!(home.tree(), before, "{state}");
        let refused = Why::Failed("refused".into());
        let (list, other) = (roots.local_data.join(LIST), &location.left[0]);
        assert_eq!(whys(&left), [(list.as_path(), &refused), (&location.folder, &refused), (other, &Why::Earlier)], "{state}");
    }
}
