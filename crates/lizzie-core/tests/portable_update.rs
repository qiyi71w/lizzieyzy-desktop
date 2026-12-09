//! The portable zip's file replacement through the operations the program and its helper use:
//! prepare while the program runs, claim and apply after it closed, recover at the next start.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use lizzie_core::update::portable::{self, PortableFailure, Recovery, WORK_DIR_NAME};

#[cfg(unix)]
#[path = "support/permissions.rs"]
mod permissions;
#[cfg(unix)]
use permissions::obeying_permissions;

const BINARY: &str = "lizzieyzy-next.exe";

/// A release zip: one folder holding the given files.
fn package(dir: &Path, files: &[(&str, &str)]) -> PathBuf {
    let path = dir.join("package.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (name, text) in files {
        zip.start_file(format!("LizzieYzy Next/{name}"), zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

/// A portable folder of version 1 whose program was renamed by the user, with its marker, its
/// data in `user-data/`, ReadBoard's own settings and a file of the user's.
fn folder(root: &Path) -> PathBuf {
    let folder = root.join("portable");
    fs::create_dir_all(folder.join("readboard")).unwrap();
    fs::create_dir_all(folder.join("user-data")).unwrap();
    fs::write(folder.join("LizzieYzy.exe"), "program 1").unwrap();
    fs::write(folder.join("LICENSE.txt"), "licence 1").unwrap();
    fs::write(folder.join(".lizzieyzy-next-portable"), "").unwrap();
    fs::write(folder.join("readboard/readboard.exe"), "readboard 1").unwrap();
    fs::write(folder.join("readboard/config.readboard.json"), "user readboard settings").unwrap();
    fs::write(folder.join("user-data/config.json"), "user settings").unwrap();
    fs::write(folder.join("my-notes.txt"), "user file").unwrap();
    folder
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}

const VERSION_2: &[(&str, &str)] = &[
    ("LICENSE.txt", "licence 2"),
    (".lizzieyzy-next-portable", ""),
    ("readboard/readboard.exe", "readboard 2"),
    ("readboard/runtimes/new.dll", "new 2"),
    (BINARY, "program 2"),
];

/// Every entry under `folder` by its relative path (compared as paths, whatever the separator).
fn snapshot(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.push((path.strip_prefix(folder).unwrap().to_path_buf(), "<dir>".into()));
                stack.push(path);
            } else {
                files.push((path.strip_prefix(folder).unwrap().to_path_buf(), read(&path)));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn an_update_replaces_only_the_packages_files_and_keeps_the_portable_folder() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let zip = package(root.path(), VERSION_2);

    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    // Preparing changes nothing the program uses.
    assert_eq!(read(folder.join("LizzieYzy.exe")), "program 1");
    let claim = portable::claim(&folder).unwrap();
    assert_eq!(claim.version(), "0.2.0");
    let mut replaced = Vec::new();
    claim.apply(&mut |f| replaced.push(f.to_string())).unwrap();

    // The renamed program keeps its name; the program is replaced last.
    assert_eq!(replaced.last().map(String::as_str), Some("LizzieYzy.exe"));
    assert_eq!(
        snapshot(&folder),
        [
            (".lizzieyzy-next-portable", ""),
            ("LICENSE.txt", "licence 2"),
            ("LizzieYzy.exe", "program 2"),
            ("my-notes.txt", "user file"),
            ("readboard", "<dir>"),
            ("readboard/config.readboard.json", "user readboard settings"),
            ("readboard/readboard.exe", "readboard 2"),
            ("readboard/runtimes", "<dir>"),
            ("readboard/runtimes/new.dll", "new 2"),
            ("user-data", "<dir>"),
            ("user-data/config.json", "user settings"),
        ]
        .map(|(a, b)| (PathBuf::from(a), b.to_string()))
    );
    assert_eq!(portable::recover(&folder), Recovery::None);
}

#[test]
fn a_package_that_is_not_this_programs_folder_is_refused_before_anything_changes() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let before = snapshot(&folder);
    let cases: Vec<Vec<(&str, &str)>> = vec![
        vec![("LICENSE.txt", "no program")],
        vec![(BINARY, "p"), ("../escape.txt", "x")],
        vec![(BINARY, "p"), (".lizzieyzy-update/journal.json", "x")],
        vec![(BINARY, "p"), ("LizzieYzy.exe", "would overwrite the renamed program twice")],
        vec![(BINARY, "p"), ("user-data/config.json", "would replace the user's data")],
    ];
    for files in cases {
        let zip = package(root.path(), &files);
        let error = portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap_err();
        assert_eq!(error.failure, PortableFailure::Package, "{files:?}");
        assert_eq!(snapshot(&folder), before, "{files:?}");
    }
    // Not a zip at all.
    let junk = root.path().join("junk.zip");
    fs::write(&junk, "not a zip").unwrap();
    let error = portable::prepare(&junk, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap_err();
    assert_eq!(error.failure, PortableFailure::Package);
    assert_eq!(snapshot(&folder), before);
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[test]
fn an_unwritable_folder_is_reported_while_the_program_still_runs() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let zip = package(root.path(), VERSION_2);
    let before = snapshot(&folder);
    set_mode(&folder, 0o555);
    let result = obeying_permissions(|| portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0"));
    set_mode(&folder, 0o755);
    assert_eq!(result.unwrap_err().failure, PortableFailure::Permission);
    assert_eq!(snapshot(&folder), before);
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_replaced_puts_every_replaced_file_back() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    fs::create_dir(folder.join("locked")).unwrap();
    fs::write(folder.join("locked/held.txt"), "held 1").unwrap();
    let mut files = VERSION_2.to_vec();
    files.insert(3, ("locked/held.txt", "held 2"));
    let zip = package(root.path(), &files);
    let before = snapshot(&folder);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();

    // The file cannot be replaced after the program closed (Windows: kept open elsewhere).
    set_mode(&folder.join("locked"), 0o555);
    let mut replaced = Vec::new();
    let result = obeying_permissions(|| portable::claim(&folder).unwrap().apply(&mut |f| replaced.push(f.to_string())));
    set_mode(&folder.join("locked"), 0o755);

    let error = result.unwrap_err();
    assert_eq!(error.failure, PortableFailure::InUse, "{error}");
    assert!(replaced.len() >= 2, "{replaced:?}");
    // Everything is as before, including the folder the update had created; nothing is left.
    assert_eq!(snapshot(&folder), before);
    assert!(!folder.join(WORK_DIR_NAME).exists());
}

/// Runs the helper's replacement and stops it after `files` files, as a power cut would.
fn interrupted_after(folder: &Path, files: usize) {
    let claim = portable::claim(folder).unwrap();
    let mut count = 0;
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        claim.apply(&mut |_| {
            count += 1;
            if count == files {
                panic!("stopped");
            }
        })
    }));
    assert!(stopped.is_err());
}

#[test]
fn an_interrupted_update_is_undone_at_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let before = snapshot(&folder);
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, 2);
    assert_eq!(read(folder.join("LICENSE.txt")), "licence 2");

    assert_eq!(portable::recover(&folder), Recovery::RolledBack);
    assert_eq!(snapshot(&folder), before);
}

#[cfg(unix)]
#[test]
fn undoing_again_after_a_partly_failed_undo_keeps_the_files_already_put_back() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let before = snapshot(&folder);
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, 3);

    // One file cannot be put back at this start; the others are.
    set_mode(&folder.join("readboard"), 0o555);
    let first = obeying_permissions(|| portable::recover(&folder));
    set_mode(&folder.join("readboard"), 0o755);
    assert!(matches!(first, Recovery::Failed { link: None, .. }), "{first:?}");
    assert_eq!(read(folder.join("LICENSE.txt")), "licence 1");

    // The next start finishes putting them back without losing the ones already restored.
    assert_eq!(portable::recover(&folder), Recovery::RolledBack);
    assert_eq!(snapshot(&folder), before);
    assert_eq!(portable::recover(&folder), Recovery::None);
}

#[test]
fn an_update_interrupted_after_its_last_file_is_finished_at_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, VERSION_2.len());

    assert_eq!(portable::recover(&folder), Recovery::Completed);
    assert_eq!(read(folder.join("LizzieYzy.exe")), "program 2");
    assert_eq!(read(folder.join("readboard/runtimes/new.dll")), "new 2");
    assert!(!folder.join(WORK_DIR_NAME).exists());
}

#[test]
fn a_program_started_while_the_helper_waits_leaves_the_update_alone() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    let claim = portable::claim(&folder).unwrap();
    assert_eq!(portable::recover(&folder), Recovery::None);
    claim.apply(&mut |_| {}).unwrap();
    assert_eq!(read(folder.join("LizzieYzy.exe")), "program 2");

    // A prepared update nobody claims (the helper never ran) is removed at the next start.
    let zip = package(root.path(), &[(BINARY, "program 3")]);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.3.0").unwrap();
    assert_eq!(portable::recover(&folder), Recovery::None);
    assert!(!folder.join(WORK_DIR_NAME).exists());
    assert_eq!(read(folder.join("LizzieYzy.exe")), "program 2");
}

/// Files outside the program folder, where a link in it may point.
#[cfg(unix)]
fn outside(root: &Path) -> PathBuf {
    let outside = root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("readboard.exe"), "outside readboard").unwrap();
    fs::write(outside.join("licence.txt"), "outside licence").unwrap();
    outside
}

#[cfg(unix)]
fn is_link(path: &Path) -> bool {
    path.symlink_metadata().unwrap().file_type().is_symlink()
}

/// A failure's detail, which goes to the log, names the link inside the program folder (`link`,
/// relative to it) but not where the folder is installed.
#[cfg(unix)]
fn logged_without_install_path(detail: &str, folder: &Path, link: &str) {
    let parent = folder.parent().unwrap().to_str().unwrap();
    assert!(detail.contains(link) && !detail.contains(parent), "{detail}");
}

/// The program's `readboard/` folder is a link (on Windows, a junction) to a folder elsewhere:
/// the update stops there, the files it had replaced are put back and nothing elsewhere changes.
#[cfg(unix)]
#[test]
fn a_folder_that_is_a_link_stops_the_update_and_nothing_outside_changes() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let outside = outside(root.path());
    fs::remove_dir_all(folder.join("readboard")).unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("readboard")).unwrap();
    let (before, outside_before) = (snapshot(&folder), snapshot(&outside));
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();

    let mut replaced = Vec::new();
    let error = portable::claim(&folder).unwrap().apply(&mut |f| replaced.push(f.to_string())).unwrap_err();
    assert_eq!(error.failure, PortableFailure::Link, "{error}");
    assert_eq!(error.link.as_deref(), Some(folder.join("readboard").as_path()));
    logged_without_install_path(&error.detail, &folder, "readboard is a link");
    assert_eq!(replaced, ["LICENSE.txt", ".lizzieyzy-next-portable"], "the files before it were replaced");
    assert_eq!(snapshot(&outside), outside_before);
    assert_eq!(snapshot(&folder), before, "and put back");
    assert!(is_link(&folder.join("readboard")));
    assert!(!folder.join(WORK_DIR_NAME).exists());
}

#[cfg(unix)]
#[test]
fn a_program_file_that_is_a_link_stops_the_update_and_stays_a_link() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let outside = outside(root.path());
    fs::remove_file(folder.join("LICENSE.txt")).unwrap();
    std::os::unix::fs::symlink(outside.join("licence.txt"), folder.join("LICENSE.txt")).unwrap();
    let (before, outside_before) = (snapshot(&folder), snapshot(&outside));
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();

    let error = portable::claim(&folder).unwrap().apply(&mut |_| {}).unwrap_err();
    assert_eq!(error.failure, PortableFailure::Link, "{error}");
    assert_eq!(error.link.as_deref(), Some(folder.join("LICENSE.txt").as_path()));
    logged_without_install_path(&error.detail, &folder, "LICENSE.txt is a link");
    assert_eq!(snapshot(&outside), outside_before);
    assert_eq!(snapshot(&folder), before);
    assert!(is_link(&folder.join("LICENSE.txt")));
    assert!(!folder.join(WORK_DIR_NAME).exists());
}

/// An interrupted update whose replaced `readboard/readboard.exe` now lies behind a link: the
/// next start puts back what it safely can, leaves that file in the work folder rather than
/// write through the link, and says where; once the link is gone a later start finishes.
#[cfg(unix)]
#[test]
fn putting_files_back_at_start_does_not_go_through_a_link() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let outside = outside(root.path());
    let before = snapshot(&folder);
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, 3);
    let kept = root.path().join("kept-readboard");
    fs::rename(folder.join("readboard"), &kept).unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("readboard")).unwrap();
    let outside_before = snapshot(&outside);

    let Recovery::Failed { link, detail } = portable::recover(&folder) else {
        panic!("the update was undone through the link")
    };
    assert_eq!(link.as_deref(), Some(folder.join("readboard").as_path()));
    logged_without_install_path(&detail, &folder, "readboard is a link");
    assert_eq!(snapshot(&outside), outside_before);
    assert_eq!(read(folder.join("LICENSE.txt")), "licence 1", "a file it can put back is put back");
    assert!(folder.join(WORK_DIR_NAME).is_dir(), "the old readboard.exe is kept for the next start");

    fs::remove_file(folder.join("readboard")).unwrap();
    fs::rename(&kept, folder.join("readboard")).unwrap();
    assert_eq!(portable::recover(&folder), Recovery::RolledBack);
    assert_eq!(snapshot(&folder), before);
    assert_eq!(snapshot(&outside), outside_before);
}

/// The update's own work folder is a link to a folder elsewhere at the next start: nothing is
/// read, created or moved through it (no lock file, no backup taken from there), and the start
/// says where. Without an update under way the same holds for an empty folder elsewhere.
#[cfg(unix)]
#[test]
fn a_work_folder_that_is_a_link_is_not_used_at_start() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, 2);
    let elsewhere = root.path().join("elsewhere-work");
    fs::rename(folder.join(WORK_DIR_NAME), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, folder.join(WORK_DIR_NAME)).unwrap();
    let elsewhere_before = snapshot(&elsewhere);

    let Recovery::Failed { link, detail } = portable::recover(&folder) else {
        panic!("the update was undone through the linked work folder")
    };
    assert_eq!(link.as_deref(), Some(folder.join(WORK_DIR_NAME).as_path()));
    logged_without_install_path(&detail, &folder, &format!("{WORK_DIR_NAME} is a link"));
    assert_eq!(snapshot(&elsewhere), elsewhere_before);
    assert!(is_link(&folder.join(WORK_DIR_NAME)));

    let empty = root.path().join("empty");
    fs::create_dir(&empty).unwrap();
    fs::remove_file(folder.join(WORK_DIR_NAME)).unwrap();
    std::os::unix::fs::symlink(&empty, folder.join(WORK_DIR_NAME)).unwrap();
    assert!(matches!(portable::recover(&folder), Recovery::Failed { link: Some(_), .. }));
    assert!(snapshot(&empty).is_empty(), "{:?}", snapshot(&empty));
}

/// An interrupted update whose backup of `readboard/` now lies behind a link: the file backed
/// up there is not taken from it, the others are put back, and the start says where; with the
/// backup folder back a later start finishes.
#[cfg(unix)]
#[test]
fn a_backup_folder_that_is_a_link_is_not_used_to_put_files_back() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let before = snapshot(&folder);
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, 3);
    let backup = folder.join(WORK_DIR_NAME).join("backup/readboard");
    let elsewhere = root.path().join("elsewhere-backup");
    fs::rename(&backup, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &backup).unwrap();
    let elsewhere_before = snapshot(&elsewhere);

    let Recovery::Failed { link, detail } = portable::recover(&folder) else {
        panic!("the file was put back through the linked backup folder")
    };
    assert_eq!(link.as_deref(), Some(backup.as_path()));
    logged_without_install_path(&detail, &folder, &format!("{WORK_DIR_NAME}/backup/readboard is a link"));
    assert_eq!(snapshot(&elsewhere), elsewhere_before);
    assert_eq!(read(folder.join("LICENSE.txt")), "licence 1", "a file it can put back is put back");
    assert_eq!(read(folder.join("readboard/readboard.exe")), "readboard 2");

    fs::remove_file(&backup).unwrap();
    fs::rename(&elsewhere, &backup).unwrap();
    assert_eq!(portable::recover(&folder), Recovery::RolledBack);
    assert_eq!(snapshot(&folder), before);
}

/// An interrupted update whose staged `new/readboard/` now lies behind a link: nothing is read
/// through it, the files already replaced are put back, the work folder with its journal stays,
/// and the start says where; with the staged folder back a later start finishes.
#[cfg(unix)]
#[test]
fn a_staged_folder_that_is_a_link_does_not_keep_the_replaced_files_from_going_back() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let before = snapshot(&folder);
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, 2);
    let staged = folder.join(WORK_DIR_NAME).join("new/readboard");
    let elsewhere = root.path().join("elsewhere-new");
    fs::rename(&staged, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &staged).unwrap();
    let elsewhere_before = snapshot(&elsewhere);
    let journal = folder.join(WORK_DIR_NAME).join("journal.json");

    let Recovery::Failed { link, detail } = portable::recover(&folder) else {
        panic!("the update was taken for finished or undone through the linked staged folder")
    };
    assert_eq!(link.as_deref(), Some(staged.as_path()));
    logged_without_install_path(&detail, &folder, &format!("{WORK_DIR_NAME}/new/readboard is a link"));
    assert_eq!(snapshot(&elsewhere), elsewhere_before);
    assert_eq!(read(folder.join("LICENSE.txt")), "licence 1", "a file it can put back is put back");
    assert_eq!(read(folder.join("readboard/readboard.exe")), "readboard 1");
    assert!(journal.is_file(), "the work folder keeps the journal for the next start");
    assert!(is_link(&staged));

    fs::remove_file(&staged).unwrap();
    fs::rename(&elsewhere, &staged).unwrap();
    assert_eq!(portable::recover(&folder), Recovery::RolledBack);
    assert_eq!(snapshot(&folder), before);
}

/// An interrupted update that had replaced every file starts being undone at a start and stops at
/// a link in its staged folder; the staged folder is then put back empty (as the helper left it).
/// Missing staged files no longer mean the update is done: the next start finishes putting the
/// old files back.
#[cfg(unix)]
#[test]
fn an_update_whose_undo_began_is_undone_and_never_taken_for_finished() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path());
    let before = snapshot(&folder);
    let zip = package(root.path(), VERSION_2);
    portable::prepare(&zip, &folder, "LizzieYzy.exe", BINARY, "0.2.0").unwrap();
    interrupted_after(&folder, VERSION_2.len());
    let staged = folder.join(WORK_DIR_NAME).join("new/readboard");
    let elsewhere = root.path().join("elsewhere-new");
    fs::rename(&staged, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &staged).unwrap();
    assert!(matches!(portable::recover(&folder), Recovery::Failed { .. }));
    assert_eq!(read(folder.join("LICENSE.txt")), "licence 1", "the undo began");

    fs::remove_file(&staged).unwrap();
    fs::rename(&elsewhere, &staged).unwrap();
    assert_eq!(portable::recover(&folder), Recovery::RolledBack);
    assert_eq!(snapshot(&folder), before);
}
