//! 移动: the 引擎与棋谱文件夹 goes to another place whole, put through an end and a failure at every
//! change it makes. What is asked each time is the same: that the folder the next start finds is
//! whole, and that nothing but this move's own files is gone.

#[path = "support/move_files.rs"]
mod move_files;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lizzie_core::storage::folder::{MARKER, MOVE_MARK};
use lizzie_core::storage::location::{self, FolderPlace, Location, Move};
use lizzie_core::storage::migration::{Files, SystemFiles};
use lizzie_core::storage::moving::{self, Costs, End, Obstacle, Record, Resumed, LIST};
use move_files::Fake;

fn put(path: impl AsRef<Path>, text: &str) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    // Two hours ago, with a part that not every disk keeps.
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - 7201;
    fs::File::options().append(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::new(time | 1, 123_456_700)).unwrap();
}

/// A file as a move has to keep it: content, modified time and permissions; none for a folder.
type State = Option<(Vec<u8>, SystemTime, u32)>;

/// Everything below `dir` except the number of a move.
fn tree(dir: &Path) -> BTreeMap<PathBuf, State> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let (path, meta) = (entry.path(), entry.path().symlink_metadata().unwrap());
            let name = path.strip_prefix(dir).unwrap().to_path_buf();
            if meta.is_dir() {
                dirs.push(path);
                found.insert(name, None);
            } else if name != Path::new(MOVE_MARK) {
                #[cfg(unix)]
                let mode = std::os::unix::fs::PermissionsExt::mode(&meta.permissions());
                #[cfg(not(unix))]
                let mode = u32::from(meta.permissions().readonly());
                found.insert(name, Some((fs::read(&path).unwrap_or_default(), meta.modified().unwrap(), mode)));
            }
        }
    }
    found
}

struct Home {
    dir: tempfile::TempDir,
}

/// The folder in use has content and `disk` waits for it.
fn home() -> Home {
    let home = Home { dir: tempfile::tempdir().unwrap() };
    let old = home.old();
    for (file, text) in [
        ("engines/katago", "program"), ("engines/default_gtp.cfg", "logDir = gtp_logs"), ("weights/net.bin.gz", "weights"),
        ("games/MyGames/a.sgf", "(;SZ[19])"), ("java-import/configs/shared.cfg", "shared"), ("my own/notes.txt", "mine"),
    ] {
        put(old.join(file), text);
    }
    put(old.join(MARKER), "marker");
    fs::create_dir_all(old.join("empty/inside")).unwrap();
    fs::create_dir_all(old.join("java-import/engines/one")).unwrap();
    fs::hard_link(old.join("java-import/configs/shared.cfg"), old.join("java-import/engines/one/shared.cfg")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(old.join("engines/katago"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(old.join("weights/net.bin.gz"), fs::Permissions::from_mode(0o444)).unwrap();
    }
    put(home.at("disk/other program/file"), "not ours");
    home
}

impl Home {
    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(path)
    }
    fn data(&self) -> PathBuf {
        self.at("local")
    }
    fn old(&self) -> PathBuf {
        self.at("local/resources")
    }
    fn new_place(&self) -> PathBuf {
        self.at("disk/lizzieyzy-next-data")
    }
    fn location(&self) -> Location {
        location::read(&self.data(), FolderPlace::Default)
    }
    fn record(&self) -> Record {
        Record { local_data: self.data(), named: None, left: Vec::new() }
    }
    /// Moves the folder to the other place as far as `files` lets it: whether the new place is in
    /// use, and what the user is told to be left.
    fn carry(&self, files: &dyn Files, go_on: &mut dyn FnMut(u64, u64) -> bool) -> Result<Vec<PathBuf>, End> {
        let survey = moving::survey(&self.old(), &SystemFiles).unwrap();
        let mut moved = moving::begin(&self.old(), &self.new_place(), &survey, self.record(), files, go_on).map_err(|(end, _)| end)?;
        match moved.switch(Some(self.new_place()), Vec::new(), files) {
            Ok(Some(removal)) => {
                let ended = removal.run(true, files, &mut |_, _| true).0;
                assert!(ended.kept.is_empty() && !ended.unconfirmed, "{ended:?}");
                Ok(ended.remaining)
            }
            Ok(None) => Ok(Vec::new()),
            Err(error) => {
                moved.undo(files);
                Err(End::Failed { path: self.data(), error })
            }
        }
    }
    /// The next start with `files`.
    fn resume(&self, files: &dyn Files) -> Option<Resumed> {
        moving::resume(&self.data(), &self.location(), None, files)
    }
}

fn across(home: &Home) -> Fake {
    Fake { other_volume: Some(home.at("disk")), ..Fake::default() }
}

/// What the record says of the move.
fn step(home: &Home) -> &'static str {
    match home.location().moving {
        None => "-",
        Some(Move::Renaming { .. }) => "renaming",
        Some(Move::Copying { .. }) => "copying",
        Some(Move::Removing { .. }) => "removing",
    }
}

/// The paths of `text` without the folder they are in.
fn short(home: &Home, text: &str) -> String {
    text.replace(&format!("{}/", home.at("").display()).replace("//", "/"), "")
}

/// The folder a start finds is whole, as `before`, and nothing else was touched.
#[track_caller]
fn whole(home: &Home, before: &BTreeMap<PathBuf, State>, after: &str) {
    let found = home.location();
    assert_eq!(found.problem(), None, "after {after}");
    assert!(tree(&found.folder) == *before, "{} is not whole after {after}", found.folder.display());
    assert_eq!(fs::read_to_string(home.at("disk/other program/file")).unwrap(), "not ours");
}

/// Nothing of a move is left, and one folder.
#[track_caller]
fn over(home: &Home, before: &BTreeMap<PathBuf, State>, after: &str) {
    whole(home, before, after);
    let found = home.location();
    assert!(found.moving.is_none() && found.left.is_empty(), "{found:?} after {after}");
    let other = if found.folder == home.old() { home.new_place() } else { home.old() };
    assert!(!other.exists(), "{} is left after {after}", other.display());
    assert!(!home.data().join(LIST).exists() && !found.folder.join(MOVE_MARK).exists(), "after {after}");
}

/// Ends the process at each change of a move, then starts again: a table of what each start found.
fn end_everywhere(files: impl Fn(&Home) -> Fake) -> usize {
    for end_at in 1.. {
        let home = home();
        let before = tree(&home.old());
        let ending = Fake { end_at: Some(end_at), ..files(&home) };
        let _ = home.carry(&ending, &mut |_, _| true);
        if !ending.ended.get() {
            over(&home, &before, "the whole move");
            return end_at - 1;
        }
        let last = short(&home, ending.log.borrow().last().unwrap());
        whole(&home, &before, &last);
        let (step, at) = (step(&home), home.location().folder == home.old());
        home.resume(&SystemFiles);
        over(&home, &before, &last);
        assert!(at == (home.location().folder == home.old()), "the folder in use stays the one in use after {last}");
        println!("{end_at:3} | {last} | {step} | {}", if at { "old folder, copy removed" } else { "new folder, old one removed" });
    }
    unreachable!()
}

#[test]
fn wherever_a_move_to_another_disk_ends_a_whole_folder_is_found() {
    let changes = end_everywhere(across);
    assert!(changes > 60, "{changes}");
}

#[test]
fn wherever_a_move_on_one_disk_ends_the_folder_is_found() {
    let changes = end_everywhere(|_| Fake::default());
    assert!(changes >= 6, "{changes}");
}

/// The start that goes on with a move can be cut off as well.
#[test]
fn a_start_cut_off_while_it_goes_on_leaves_it_to_the_next() {
    for end_at in (1..).step_by(3) {
        let mut ended = false;
        for again_at in 1.. {
            let home = home();
            let before = tree(&home.old());
            let ending = Fake { end_at: Some(end_at), ..across(&home) };
            let _ = home.carry(&ending, &mut |_, _| true);
            ended = ending.ended.get();
            let again = Fake { end_at: Some(again_at), ..across(&home) };
            home.resume(&again);
            let after = format!("{:?}, then {:?}", ending.log.borrow().last(), again.log.borrow().last());
            whole(&home, &before, &after);
            if !again.ended.get() {
                over(&home, &before, &after);
                break;
            }
            home.resume(&SystemFiles);
            over(&home, &before, &after);
        }
        if !ended {
            break;
        }
    }
}

/// Each change refused while the program goes on: the move is taken back, or finished, at once or
/// at the next start.
#[test]
fn a_change_that_is_refused_loses_nothing() {
    for other_disk in [true, false] {
        for fail_at in 1.. {
            let home = home();
            let before = tree(&home.old());
            let files = Fake { fail_at: Some(fail_at), ..if other_disk { across(&home) } else { Fake::default() } };
            let result = home.carry(&files, &mut |_, _| true);
            let refused = short(&home, &files.refused.borrow());
            if refused.is_empty() {
                assert!(result.is_ok());
                break;
            }
            whole(&home, &before, &refused);
            if result.is_err() {
                assert_eq!(home.location().folder, home.old(), "{refused}");
            }
            let told = result.unwrap_or_default();
            if let Some(left) = refused.strip_prefix("rm local/resources/").filter(|left| *left != MOVE_MARK) {
                assert_eq!(told, [home.old().join(left)], "what could not be removed is named");
            }
            home.resume(&SystemFiles);
            over(&home, &before, &refused);
        }
    }
}

#[test]
fn stopping_a_copy_leaves_nothing_of_it() {
    for stop_at in 0.. {
        let home = home();
        let before = tree(&home.old());
        let mut asked = 0;
        let (mut last, mut all) = (0, 0);
        let result = home.carry(&across(&home), &mut |done, total| {
            asked += 1;
            assert!(done >= last && done <= total);
            (last, all) = (done, total);
            asked <= stop_at
        });
        if asked <= stop_at {
            assert!(result.is_ok());
            assert_eq!(last, all, "every byte was copied and compared");
            break;
        }
        assert!(matches!(result, Err(End::Cancelled)));
        over(&home, &before, "the user's stop");
        assert_eq!(home.location().folder, home.old());
    }
}

#[test]
fn a_copy_that_comes_out_different_is_not_used() {
    let home = home();
    let before = tree(&home.old());
    assert!(matches!(home.carry(&Fake { corrupt: true, ..across(&home) }, &mut |_, _| true), Err(End::Failed { .. })));
    over(&home, &before, "a different copy");
    assert_eq!(home.location().folder, home.old());
}

/// What came into the old folder after it was copied, or changed, was never taken to the new one.
#[test]
fn what_is_not_the_moves_own_stays_and_is_named() {
    let home = home();
    let old = home.old();
    let survey = moving::survey(&old, &SystemFiles).unwrap();
    let files = across(&home);
    let mut moved = moving::begin(&old, &home.new_place(), &survey, home.record(), &files, &mut |_, _| true).unwrap();
    put(old.join("games/new.sgf"), "late");
    put(old.join("games/MyGames/a.sgf"), "edited meanwhile");
    fs::create_dir_all(old.join("late folder")).unwrap();
    let removal = moved.switch(Some(home.new_place()), Vec::new(), &files).unwrap().unwrap();
    let (ended, left) = removal.run(true, &files, &mut |_, _| true);
    assert_eq!(ended.kept, [old.join("games/MyGames/a.sgf"), old.join("games/new.sgf"), old.join("late folder")]);
    assert!(ended.remaining.is_empty() && ended.pending.is_none());
    assert_eq!(left, [old.clone()]);
    assert_eq!(home.location().left, [old.clone()]);
    assert_eq!(tree(&old).values().flatten().count(), 2, "and nothing else");
    assert!(location::marked(&old).is_err());
}

#[test]
fn another_folder_at_the_same_path_is_not_taken_for_the_moves() {
    // After the switch: the disk of the old folder is away, another one has its path.
    let home = home();
    let before = tree(&home.old());
    let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
    let files = across(&home);
    let mut moved = moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &files, &mut |_, _| true).unwrap();
    moved.switch(Some(home.new_place()), Vec::new(), &files).unwrap();
    fs::rename(home.old(), home.at("away")).unwrap();
    let (program, notes) = (home.old().join("engines/katago"), home.old().join("my own/notes.txt"));
    put(&program, "program");
    put(&notes, "mine");
    assert!(matches!(home.resume(&SystemFiles), Some(Resumed::Done(ended)) if ended.kept == [home.old()]));
    assert!(program.is_file() && notes.is_file());
    whole(&home, &before, "the switch");

    // Before it: the copy's disk is away.
    let home = self::home();
    let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
    moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &across(&home), &mut |_, _| true).unwrap();
    fs::rename(home.new_place(), home.at("away")).unwrap();
    put(home.new_place().join("engines/katago"), "program");
    home.resume(&SystemFiles);
    assert!(home.new_place().join("engines/katago").is_file());
    assert!(home.location().moving.is_none());
}

#[test]
fn nothing_is_removed_while_the_other_side_is_out_of_reach() {
    let home = home();
    let before = tree(&home.old());
    let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
    let files = across(&home);
    let mut moved = moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &files, &mut |_, _| true).unwrap();
    // The copy is whole; its disk goes before the switch is seen to.
    fs::rename(home.at("disk"), home.at("unplugged")).unwrap();
    assert!(matches!(home.resume(&SystemFiles), Some(Resumed::Undone(ended)) if ended.pending.is_some()));
    assert_eq!((home.location().folder, home.location().left), (home.old(), vec![home.new_place()]));
    fs::rename(home.at("unplugged"), home.at("disk")).unwrap();
    // After the switch: without the new folder the old one stays.
    moved.switch(Some(home.new_place()), Vec::new(), &files).unwrap();
    fs::rename(home.at("disk"), home.at("unplugged")).unwrap();
    assert!(home.resume(&SystemFiles).is_none());
    assert!(tree(&home.old()) == before);
    assert_eq!(home.location().left, [home.old()]);
    fs::rename(home.at("unplugged"), home.at("disk")).unwrap();
    home.resume(&SystemFiles);
    over(&home, &before, "both are back");
}

#[test]
fn nothing_is_removed_while_the_new_place_holds_another_folder() {
    for number in [None, Some("another-move")] {
        let home = home();
        let before = tree(&home.old());
        let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
        let files = across(&home);
        let mut moved = moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &files, &mut |_, _| true).unwrap();
        moved.switch(Some(home.new_place()), Vec::new(), &files).unwrap();
        // Another disk has the path of the one the folder went to.
        fs::rename(home.at("disk"), home.at("unplugged")).unwrap();
        put(home.new_place().join(MARKER), "marker");
        put(home.new_place().join("games/b.sgf"), "of another disk");
        if let Some(number) = number {
            put(home.new_place().join(MOVE_MARK), number);
        }
        for start in 1..=2 {
            let Some(Resumed::Done(ended)) = home.resume(&SystemFiles) else { panic!("the move is not over") };
            assert!(tree(&home.old()) == before, "{number:?}: the originals are gone");
            assert!(ended.unconfirmed && ended.pending.is_some() && ended.remaining.is_empty(), "start {start}: {ended:?}");
            assert_eq!(ended.kept, [home.old()]);
            assert_eq!(home.location().left, [home.old()]);
        }
        assert_eq!(fs::read_to_string(home.new_place().join("games/b.sgf")).unwrap(), "of another disk");
        // The right one is back.
        fs::rename(home.at("disk"), home.at("other")).unwrap();
        fs::rename(home.at("unplugged"), home.at("disk")).unwrap();
        home.resume(&SystemFiles);
        over(&home, &before, "the disk is back");
    }
}

/// What the removal took already is only in the new folder: cut off in it, and with another folder
/// there at the next start, the rest stays until the right one is back.
#[test]
fn a_removal_cut_off_goes_on_only_with_the_folder_it_belongs_to() {
    for end_at in 1.. {
        let home = home();
        let before = tree(&home.old());
        let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
        let mut moved = moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &across(&home), &mut |_, _| true).unwrap();
        let removal = moved.switch(Some(home.new_place()), Vec::new(), &across(&home)).unwrap().unwrap();
        let ending = Fake { end_at: Some(end_at), ..across(&home) };
        removal.run(true, &ending, &mut |_, _| true);
        if !ending.ended.get() {
            assert!(end_at > 20);
            break;
        }
        let last = short(&home, ending.log.borrow().last().unwrap());
        let (rest, unfinished) = (tree(&home.old()), home.location().moving.is_some());
        fs::rename(home.at("disk"), home.at("unplugged")).unwrap();
        put(home.new_place().join(MARKER), "marker");
        home.resume(&SystemFiles);
        assert!(tree(&home.old()) == rest, "after {last}");
        assert_eq!(home.location().moving.is_some(), unfinished, "after {last}");
        fs::rename(home.at("disk"), home.at("other")).unwrap();
        fs::rename(home.at("unplugged"), home.at("disk")).unwrap();
        home.resume(&SystemFiles);
        whole(&home, &before, &last);
        assert!(!home.old().exists() && home.location().moving.is_none() && home.location().left.is_empty(), "after {last}");
    }
}

/// A game saved over its copy, one that came into the new place, and one where a copy is still to
/// come: whoever takes the copy back, now or at the next start, leaves them and says so.
#[test]
fn what_the_user_put_into_the_new_place_stays_when_the_copy_goes() {
    for (coarse_times, interrupted) in [(false, false), (false, true), (true, false), (true, true)] {
        let home = home();
        let before = tree(&home.old());
        let files = Fake { coarse_times, ..across(&home) };
        let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
        let moved = moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &files, &mut |_, _| true).unwrap();
        let (over_copy, new) = (home.new_place().join("games/MyGames/a.sgf"), home.new_place().join("engines/new.sgf"));
        // As long as the copy.
        assert_eq!(fs::read_to_string(&over_copy).unwrap().len(), "(;SZ[13])".len());
        fs::write(&over_copy, "(;SZ[13])").unwrap();
        fs::write(&new, "(;SZ[9])").unwrap();
        let ended = if interrupted {
            let Some(Resumed::Undone(ended)) = home.resume(&SystemFiles) else { panic!("it is taken back") };
            ended
        } else {
            moved.undo(&files)
        };
        assert_eq!(ended.kept, [new.clone(), over_copy.clone()], "{coarse_times} {interrupted}");
        assert!(ended.remaining.is_empty() && ended.pending.is_none());
        assert_eq!(fs::read_to_string(&over_copy).unwrap(), "(;SZ[13])");
        assert_eq!(tree(&home.new_place()).values().flatten().count(), 2, "nothing else is left");
        whole(&home, &before, "the copy went");
        assert_eq!(home.location().folder, home.old());
    }

    let home = home();
    let before = tree(&home.old());
    let early = home.new_place().join("my own/notes.txt");
    let result = home.carry(&across(&home), &mut |done, _| {
        if done > 0 && !early.exists() {
            fs::write(&early, "the user's").unwrap();
        }
        true
    });
    assert!(matches!(result, Err(End::Failed { .. })), "{result:?}");
    assert_eq!(fs::read_to_string(&early).unwrap(), "the user's");
    assert_eq!(tree(&home.new_place()).values().flatten().count(), 1);
    whole(&home, &before, "a name that was taken");
}

#[test]
fn a_lost_list_removes_nothing() {
    let home = home();
    let survey = moving::survey(&home.old(), &SystemFiles).unwrap();
    let files = across(&home);
    let mut moved = moving::begin(&home.old(), &home.new_place(), &survey, home.record(), &files, &mut |_, _| true).unwrap();
    moved.switch(Some(home.new_place()), Vec::new(), &files).unwrap();
    let old = tree(&home.old());
    fs::write(home.data().join(LIST), "{").unwrap();
    assert!(matches!(home.resume(&SystemFiles), Some(Resumed::Done(ended)) if ended.kept == [home.old()]));
    assert!(tree(&home.old()) == old);
    assert!(home.location().moving.is_none());
    assert_eq!(home.location().left, [home.old()]);
}

#[test]
#[cfg(unix)]
fn links_are_named_and_never_followed() {
    let home = home();
    let old = home.old();
    std::os::unix::fs::symlink(home.at("disk/other program"), old.join("engines/linked")).unwrap();
    std::os::unix::fs::symlink(home.at("nowhere"), old.join("broken")).unwrap();
    assert_eq!(moving::survey(&old, &SystemFiles).unwrap().links, [old.join("broken"), old.join("engines/linked")]);
    // One that came into the copy meanwhile goes nowhere when the copy is removed.
    fs::remove_file(old.join("engines/linked")).unwrap();
    fs::remove_file(old.join("broken")).unwrap();
    let survey = moving::survey(&old, &SystemFiles).unwrap();
    let moved = moving::begin(&old, &home.new_place(), &survey, home.record(), &across(&home), &mut |_, _| true).unwrap();
    fs::remove_dir_all(home.new_place().join("my own")).unwrap();
    std::os::unix::fs::symlink(home.at("disk/other program"), home.new_place().join("my own")).unwrap();
    let ended = moved.undo(&across(&home));
    assert_eq!(ended.kept, [home.new_place().join("my own")]);
    assert_eq!(fs::read_to_string(home.at("disk/other program/file")).unwrap(), "not ours");
}

#[test]
fn a_disk_without_room_or_shared_names_is_refused_before_anything_is_written() {
    let home = home();
    let (old, new) = (home.old(), home.new_place());
    let survey = moving::survey(&old, &SystemFiles).unwrap();
    let size: u64 = tree(&old).values().flatten().map(|file| file.0.len() as u64).sum::<u64>() - "shared".len() as u64;
    let costs = |files: &Fake| moving::costs(&old, &new, &survey, files).unwrap();
    assert_eq!(costs(&Fake { free: Some(size), ..across(&home) }), Ok(Costs { needed: size, free: Some(size) }));
    let full = || Fake { free: Some(size - 1), ..across(&home) };
    assert_eq!(costs(&full()), Err(Obstacle::Space { needed: size, free: size - 1 }));
    assert_eq!(costs(&Fake { one_name: true, ..across(&home) }), Err(Obstacle::HardLinks));
    // On one disk neither matters.
    assert_eq!(costs(&Fake { free: Some(0), one_name: true, ..Fake::default() }), Ok(Costs { needed: 0, free: Some(0) }));
    let files = full();
    assert!(matches!(home.carry(&files, &mut |_, _| true), Err(End::Refused(Obstacle::Space { .. }))));
    assert!(files.log.borrow().is_empty() && !new.exists());

    // Two names of a file that no engines share become two files there.
    fs::remove_file(old.join("java-import/engines/one/shared.cfg")).unwrap();
    fs::hard_link(old.join("my own/notes.txt"), old.join("my own/again.txt")).unwrap();
    let before = tree(&old);
    home.carry(&Fake { one_name: true, ..across(&home) }, &mut |_, _| true).unwrap();
    over(&home, &before, "a move to a disk with one name a file");
}

#[test]
#[cfg(unix)]
fn a_shared_configuration_stays_one_file() {
    let home = home();
    home.carry(&across(&home), &mut |_, _| true).unwrap();
    let new = home.new_place();
    fs::write(new.join("java-import/configs/shared.cfg"), "edited").unwrap();
    assert_eq!(fs::read_to_string(new.join("java-import/engines/one/shared.cfg")).unwrap(), "edited");
}

#[test]
fn a_rename_the_system_refuses_becomes_a_copy() {
    // Both say they are on one volume, and the rename is refused (a bind mount, a subvolume).
    struct Bound(Fake);
    impl Files for Bound {
        fn volume(&self, _: &Path) -> std::io::Result<u64> { Ok(1) }
        fn list(&self, a: &Path) -> std::io::Result<Vec<(std::ffi::OsString, lizzie_core::storage::migration::Kind)>> { self.0.list(a) }
        fn kind(&self, a: &Path) -> std::io::Result<Option<lizzie_core::storage::migration::Kind>> { self.0.kind(a) }
        fn rename(&self, a: &Path, b: &Path) -> std::io::Result<()> { self.0.rename(a, b) }
        fn create_dir_all(&self, a: &Path) -> std::io::Result<()> { self.0.create_dir_all(a) }
        fn copy(&self, a: &Path, b: &Path) -> std::io::Result<()> { self.0.copy(a, b) }
        fn sync(&self, a: &Path) -> std::io::Result<()> { self.0.sync(a) }
        fn digest(&self, a: &Path) -> std::io::Result<(u64, [u8; 32])> { self.0.digest(a) }
        fn remove_file(&self, a: &Path) -> std::io::Result<()> { self.0.remove_file(a) }
        fn remove_dir(&self, a: &Path) -> std::io::Result<()> { self.0.remove_dir(a) }
        fn read(&self, a: &Path) -> std::io::Result<Option<Vec<u8>>> { self.0.read(a) }
        fn append(&self, a: &Path, b: &str) -> std::io::Result<()> { self.0.append(a, b) }
        fn store_resource_paths(&self, a: &Path, b: &Path, c: &[PathBuf]) -> std::io::Result<()> { self.0.store_resource_paths(a, b, c) }
        fn replace(&self, a: &Path, b: &[u8]) -> std::io::Result<()> { self.0.replace(a, b) }
        fn link_target(&self, a: &Path) -> std::io::Result<PathBuf> { self.0.link_target(a) }
    }
    let home = home();
    let before = tree(&home.old());
    home.carry(&Bound(across(&home)), &mut |_, _| true).unwrap();
    over(&home, &before, "the move");
    assert_eq!(home.location().folder, home.new_place());
}

#[test]
fn configurations_that_name_the_old_place_are_found() {
    let home = home();
    let old = home.old();
    let named = home.at("own.cfg");
    put(&named, &format!("logFile={}/gtp_logs/x.log", old.display()));
    put(old.join("engines/default_gtp.cfg"), &format!("homeDataDir = {}", old.display()));
    put(old.join("configs/neighbour.cfg"), &format!("homeDataDir = {}2/x", old.display()));
    put(old.join("games/MyGames/a.sgf"), &format!("C[{}]", old.display()));
    let survey = moving::survey(&old, &SystemFiles).unwrap();
    let found = survey.old_paths(&old, &[named.clone(), old.join("engines/default_gtp.cfg")]);
    assert_eq!(found, [old.join("engines/default_gtp.cfg"), named]);
}
