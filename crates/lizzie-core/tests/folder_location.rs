//! 存放位置: where the 引擎与棋谱文件夹 is recorded, which places it can have, and changing it while
//! the program runs or working without it, through the public storage and `Workbench` operations.

#[path = "support/move_files.rs"]
mod move_files;
#[path = "support/remote.rs"]
mod remote;

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::sync::{Arc, Mutex};

use lizzie_core::api::*;
use lizzie_core::engine::gtp::{split_command, LaunchSpec};
use lizzie_core::engine::profile::{EngineProfile, EngineStartup};
use lizzie_core::engine::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use lizzie_core::engine::tuning::{self, ThreadPolicy};
use lizzie_core::formats::sgf;
use lizzie_core::java_import::{self, JavaSource};
use lizzie_core::record::RecordFormat;
use lizzie_core::resources::{Catalog, Downloaded, ManagedProfile, ResourceStore, ANALYSIS_EXAMPLE};
use lizzie_core::settings::{Onboarding, OnboardingSource, OnboardingStep, Storage};
use lizzie_core::storage::folder::{ResourcesFolder, MARKER};
use lizzie_core::storage::location::{self, Folder, FolderPlace, FolderProblem};
use lizzie_core::storage::migration::{Files, SystemFiles};
use lizzie_core::storage::moving;
use lizzie_core::storage::place::{self, InUse, PlaceRefusal, Surroundings, FOLDER_NAME};
use lizzie_core::storage::process_lock::{NotAlone, ProcessLock, Start};
use lizzie_core::storage::{games, Platform, StorageRoots, SystemDirs};
use lizzie_core::workbench::{FolderExit, FolderStart, FolderStep, OpenOrigin, Workbench, FOLDER_UNAVAILABLE};
use move_files::Fake;

const ID: &str = "cn.test";

fn put(path: impl AsRef<Path>, text: &str) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A folder of this program at `dir`.
fn marked(dir: PathBuf) -> PathBuf {
    put(dir.join(MARKER), "");
    dir
}

/// Every file and folder below `dir`, with the files' content.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(dir).unwrap().to_path_buf();
            if entry.file_type().unwrap().is_dir() {
                found.insert(name, None);
                dirs.push(path);
            } else {
                found.insert(name, Some(fs::read(&path).unwrap_or_default()));
            }
        }
    }
    found
}

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Home {
        Home { dir: tempfile::tempdir().unwrap() }
    }
    fn at(&self, path: &str) -> PathBuf {
        // The form `canonicalize` gives, so paths compare with what the program finds.
        self.dir.path().canonicalize().unwrap().join(path)
    }
    fn roots(&self) -> StorageRoots {
        let system = SystemDirs { config: self.at("system/config"), local_data: self.at("system/local"), cache: self.at("system/cache") };
        StorageRoots::installed(Platform::Linux, ID, &system)
    }
    fn around(&self) -> Surroundings {
        Surroundings {
            program: Some(self.at("program")),
            system: vec![self.at("system/config"), self.at("system/local"), self.at("system/cache")],
        }
    }
}

// ---------------------------------------------------------------------------- the record

#[test]
fn the_record_names_the_folder_and_an_unreadable_one_is_no_default() {
    let home = Home::new();
    let roots = home.roots();
    let found = location::locate(&roots);
    assert_eq!((found.place, found.folder.clone()), (FolderPlace::Default, roots.default_resources()));
    assert!(!roots.local_data.exists(), "looking creates nothing");

    let (folder, left) = (home.at("disk/data"), vec![home.at("disk/before")]);
    location::write(&roots.local_data, Some(&folder), &left, false, &SystemFiles).unwrap();
    let found = location::locate(&roots);
    assert_eq!((found.place, &found.folder, &found.left), (FolderPlace::Chosen, &folder, &left));
    assert_eq!(found.problem(), Some(FolderProblem::Missing));
    fs::create_dir_all(&folder).unwrap();
    assert_eq!(found.problem(), Some(FolderProblem::NotMarked));
    marked(folder.clone());
    assert_eq!(found.problem(), None);

    // A write that fails leaves the record in force.
    let refused = Fake { fail_at: Some(1), ..Fake::default() };
    location::write(&roots.local_data, None, &[], false, &refused).unwrap_err();
    assert_eq!(location::locate(&roots), found);

    // A later version's record, damage, and a record naming no whole path.
    let record = location::record_file(&roots.local_data);
    let good = fs::read_to_string(&record).unwrap();
    for bad in [good.replacen('{', "{\"moving\": {},", 1), good[..good.len() / 2].into(), r#"{"version":1,"folder":"data","left":[]}"#.into()] {
        fs::write(&record, &bad).unwrap();
        let found = location::locate(&roots);
        assert_eq!(found.place, FolderPlace::Unknown, "{bad}");
        assert!(matches!(found.problem(), Some(FolderProblem::Record { .. })));
        assert_eq!(fs::read_to_string(&record).unwrap(), bad);
        // Another place chosen over it keeps its bytes.
        location::write(&roots.local_data, None, &[], true, &SystemFiles).unwrap();
        assert_eq!(location::locate(&roots).place, FolderPlace::Default);
        assert!(tree(&roots.local_data).values().flatten().any(|bytes| *bytes == bad.as_bytes()));
    }

    // The portable program reads none.
    fs::write(&record, "damaged").unwrap();
    let portable = StorageRoots { place: FolderPlace::Portable, ..roots };
    assert_eq!(location::locate(&portable).problem(), None);
}

#[test]
fn a_chosen_folder_that_is_gone_is_not_made_again() {
    let home = Home::new();
    let path = home.at("disk/data");
    let chosen = Folder { place: FolderPlace::Chosen, path: path.clone() };
    for dir in ["games/MyGames", "configs/../weights", "../data/configs"] {
        assert!(chosen.make_dir(&path.join(dir)).is_err());
        assert!(!home.at("disk").exists(), "{dir}");
    }
    // Without its marker it is not this program's: a drive's empty mount point is one.
    fs::create_dir_all(&path).unwrap();
    assert!(chosen.make_dir(&path.join("games")).is_err());
    assert!(tree(&path).is_empty());
    chosen.make_dir(&home.at("own/configs")).unwrap();
    assert!(home.at("own/configs").is_dir(), "any other place is made");
    marked(path.clone());
    chosen.make_dir(&path.join("games/MyGames")).unwrap();
    assert!(path.join("games/MyGames").is_dir());
    let unknown = Folder { place: FolderPlace::Unknown, path: "{resources}".into() };
    assert!(unknown.holds(&home.at("program/{resources}/configs")) && !unknown.holds(&path));
}

// ---------------------------------------------------------------------------- places

#[test]
fn only_what_the_program_made_itself_leaves_the_folder_empty() {
    let home = Home::new();
    let folder = home.at("data");
    let empty = || place::is_empty(&folder, &SystemFiles).unwrap();
    assert!(empty(), "a folder that is not there");
    marked(folder.clone());
    fs::create_dir_all(folder.join("games/MyGames")).unwrap();
    put(folder.join("configs/analysis.cfg"), std::str::from_utf8(ANALYSIS_EXAMPLE).unwrap());
    assert!(empty());
    for file in [
        "engines/katago/katago",
        "weights/net.bin.gz",
        "human-sl-models/human.bin.gz",
        "quick-analysis-models/small.bin.gz",
        "runtime/nvidia/cudart.dll",
        "downloads/engine.zip.part",
        "java-import/engines/1/katago",
        "contribution/katago_contribute/log.txt",
        "strength-models/model.json",
        "games/EngineGames/a.sgf",
        "configs/gtp.cfg",
        "notes.txt",
    ] {
        put(folder.join(file), "x");
        assert!(!empty(), "{file}");
        fs::remove_file(folder.join(file)).unwrap();
        assert!(empty(), "{file}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(home.at("elsewhere"), folder.join("weights/link")).unwrap();
        assert!(!empty(), "a link");
        fs::remove_file(folder.join("weights/link")).unwrap();
    }
    put(folder.join("configs/analysis.cfg"), "mine");
    assert!(!empty(), "a changed configuration");
}

#[test]
fn a_chosen_folder_offers_its_own_data_a_free_place_or_neither() {
    let home = Home::new();
    let disk = home.at("disk");
    fs::create_dir_all(&disk).unwrap();
    let inside = disk.join(FOLDER_NAME);
    let found = |chosen: &Path, existing| place::find(chosen, existing).map(|found| (found.folder, found.existing));
    assert_eq!(found(&disk, false), Ok((inside.clone(), false)));
    assert_eq!(found(&disk, true), Err(PlaceRefusal::NotMarked));
    fs::create_dir(&inside).unwrap();
    assert_eq!(found(&disk, false), Ok((inside.clone(), false)));
    assert_eq!(found(&inside, false), Ok((inside.clone(), false)), "the empty folder itself");
    put(inside.join("notes.txt"), "mine");
    assert_eq!(found(&disk, false), Err(PlaceRefusal::Taken { path: inside.to_string_lossy().into_owned() }));
    marked(inside.clone());
    for existing in [false, true] {
        assert_eq!(found(&disk, existing), Ok((inside.clone(), true)));
        assert_eq!(found(&inside, existing), Ok((inside.clone(), true)));
    }
}

#[test]
fn places_that_would_go_with_something_else_are_refused() {
    let home = Home::new();
    let roots = home.roots();
    let default = roots.default_resources();
    let current = marked(home.at("disk/data"));
    for dir in ["program/plugins", "system/local/other", "stick/portable/user-data", "free"] {
        fs::create_dir_all(home.at(dir)).unwrap();
    }
    put(home.at("stick/portable/.lizzieyzy-next-portable"), "");
    let refusal = |folder: &Path| place::refusal(folder, Some(InUse { folder: &current, usable: true }), &default, &home.around());
    let text = |path: &str| home.at(path).to_string_lossy().into_owned();
    assert_eq!(refusal(&current), Some(PlaceRefusal::Current));
    assert_eq!(refusal(&current.join("games/new")), Some(PlaceRefusal::InsideCurrent));
    assert_eq!(refusal(&home.at("disk")), Some(PlaceRefusal::HoldsCurrent));
    assert_eq!(refusal(&home.at("program/plugins/x")), Some(PlaceRefusal::InsideProgram { folder: text("program") }));
    assert_eq!(refusal(&home.at("stick/portable/user-data/x")), Some(PlaceRefusal::InsideProgram { folder: text("stick/portable") }));
    assert_eq!(refusal(&home.at("system/local/other/x")), Some(PlaceRefusal::InsideSystem { folder: text("system/local") }));
    assert_eq!(refusal(&default), None, "the program's own default place");
    assert_eq!(refusal(&home.at("free/引擎 与棋谱")), None);
    for (name, character) in [("a,b", ','), ("a\"b", '"'), ("a\nb", '\n')] {
        assert_eq!(refusal(&home.at("free").join(name)), Some(PlaceRefusal::Character { character: Some(character) }));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::os::unix::fs::symlink(current.join("games"), home.at("free/link")).unwrap();
        fs::create_dir_all(current.join("games")).unwrap();
        assert_eq!(refusal(&home.at("free/link/x")), Some(PlaceRefusal::InsideCurrent), "through a link");
        if !root_user() {
            fs::create_dir(home.at("locked")).unwrap();
            fs::set_permissions(home.at("locked"), fs::Permissions::from_mode(0o555)).unwrap();
            assert!(matches!(refusal(&home.at("locked/x")), Some(PlaceRefusal::NotWritable { .. })));
        }
    }
    assert!(tree(&home.at("free")).keys().all(|path| path.ends_with("link")), "trying leaves nothing");
}

#[cfg(unix)]
fn root_user() -> bool {
    fs::write("/proc/self/oom_score_adj", "-1").is_ok()
}

// ---------------------------------------------------------------------------- the saved games

/// A folder's games and another one's with the same, a different and a second different game.
fn two_collections(home: &Home) -> (PathBuf, PathBuf) {
    let (from, into) = (home.at("old/games"), home.at("new/games"));
    for (file, text) in [("MyGames/a.sgf", "a"), ("MyGames/b.sgf", "b"), ("MyGames/c.sgf", "c"), ("EngineGames/7/d.sgf", "d")] {
        put(from.join(file), text);
    }
    for (file, text) in [("MyGames/b.sgf", "b"), ("MyGames/c.sgf", "other"), ("MyGames/c (2).sgf", "third")] {
        put(into.join(file), text);
    }
    (from, into)
}

#[test]
fn games_are_copied_once_each_and_different_ones_of_a_name_both_stay() {
    let home = Home::new();
    let (from, into) = two_collections(&home);
    let old = tree(&from);
    let copied = games::copy(&from, &into, &SystemFiles, &mut |_, _| true).unwrap();
    assert_eq!(tree(&from), old);
    let now = tree(&into);
    for (file, text) in [
        ("MyGames/a.sgf", "a"), ("MyGames/b.sgf", "b"), ("MyGames/c.sgf", "other"), ("MyGames/c (2).sgf", "third"),
        ("MyGames/c (3).sgf", "c"), ("EngineGames/7/d.sgf", "d"),
    ] {
        assert_eq!(now[Path::new(file)].as_deref(), Some(text.as_bytes()), "{file}");
    }
    assert_eq!(now.values().flatten().count(), 6);
    assert_eq!(copied.places[&from.join("MyGames/c.sgf")], into.join("MyGames/c (3).sgf"));
    assert_eq!(copied.places[&from.join("MyGames/b.sgf")], into.join("MyGames/b.sgf"));
    // Again: everything is there.
    let again = games::copy(&from, &into, &SystemFiles, &mut |_, _| true).unwrap();
    assert!(again.made.is_empty());
    assert_eq!(again.places, copied.places);
}

#[test]
fn a_copy_that_stops_anywhere_takes_back_only_its_own() {
    for stop_at in 1.. {
        let home = Home::new();
        let (from, into) = two_collections(&home);
        let (old, before) = (tree(&from), tree(&into));
        let files = Fake { fail_at: Some(stop_at), ..Fake::default() };
        let ended = games::copy(&from, &into, &files, &mut |_, _| true);
        assert_eq!(tree(&from), old);
        match ended {
            Err((games::CopyEnd::Failed { .. }, left)) => {
                assert!(left.is_clean(), "{left:?}");
                assert_eq!(tree(&into), before, "after {:?}", files.refused);
            }
            Ok(_) => {
                assert!(stop_at > 10);
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    for stop_at in 0..4 {
        let home = Home::new();
        let (from, into) = two_collections(&home);
        let before = tree(&into);
        let ended = games::copy(&from, &into, &SystemFiles, &mut |done, total| {
            assert_eq!(total, 4);
            done < stop_at
        });
        assert!(matches!(ended, Err((games::CopyEnd::Cancelled, left)) if left.is_clean()));
        assert_eq!(tree(&into), before);
    }
    // A copy that came out different is none.
    let home = Home::new();
    let (from, into) = two_collections(&home);
    let before = tree(&into);
    let files = Fake { corrupt: true, ..Fake::default() };
    assert!(games::copy(&from, &into, &files, &mut |_, _| true).is_err());
    assert_eq!(tree(&into), before);
}

// ---------------------------------------------------------------------------- other processes

/// What [`holds_the_data`] does as another process: nothing without this variable.
const CHILD: &str = "LIZZIE_TEST_HOLD";

#[test]
fn holds_the_data() {
    let Some(dir) = std::env::var_os(CHILD) else { return };
    let started = ProcessLock::start(Path::new(&dir));
    println!("\nstarted {}", matches!(started, Start::Go(_)));
    let _ = std::io::stdin().lines().next();
}

/// Another process of the program in the local data root `dir`, and whether it may go on.
struct Other(Child, #[allow(dead_code)] std::process::ChildStdout, bool);

impl Other {
    fn start(dir: &Path) -> Other {
        let mut child = Process::new(std::env::current_exe().unwrap())
            .args(["--exact", "holds_the_data", "--nocapture"])
            .env(CHILD, dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // Kept open: the test harness still writes to it at the end.
        let mut output = child.stdout.take().unwrap();
        let started = BufReader::new(&mut output)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("started ").map(|goes| goes == "true"))
            .expect("the other process says how it started");
        Other(child, output, started)
    }
    fn end(mut self) {
        let _ = self.0.stdin.take().unwrap().write_all(b"\n");
        self.0.wait().unwrap();
    }
}

fn hold(dir: &Path) -> ProcessLock {
    match ProcessLock::start(dir) {
        Start::Go(lock) => lock,
        Start::Switching => panic!("nothing is being changed"),
    }
}

#[test]
fn the_data_is_taken_alone_only_while_no_other_process_runs() {
    let home = Home::new();
    let dir = home.at("local");
    let mut lock = hold(&dir);
    let other = Other::start(&dir);
    assert!(other.2);
    assert_eq!(lock.alone(), Err(NotAlone::OtherProcess));
    let third = Other::start(&dir);
    assert!(third.2, "the refused attempt lets others start");
    third.end();
    other.end();
    lock.alone().unwrap();
    let late = Other::start(&dir);
    assert!(!late.2, "a process that starts during the change must not go on");
    late.end();
    lock.share();
    let after = Other::start(&dir);
    assert!(after.2);
    after.end();
}

#[test]
fn without_locks_the_program_starts_and_says_why() {
    let home = Home::new();
    // A folder where the lock file should be.
    fs::create_dir_all(home.at("local/in-use.lock")).unwrap();
    let mut lock = hold(&home.at("local"));
    assert!(lock.unsupported().is_some());
    assert!(matches!(lock.alone(), Err(NotAlone::Unsupported(_))));
}

// ---------------------------------------------------------------------------- the workbench

/// Launched processes: instance, program, lines not yet answered.
type Processes = Vec<(InstanceId, String, Vec<String>)>;

/// The launched processes and the ones that were ended.
#[derive(Clone, Default)]
struct World(Arc<Mutex<Processes>>, Arc<Mutex<Vec<InstanceId>>>);

impl World {
    /// The programs of the processes that run.
    fn running(&self) -> Vec<String> {
        let ended = self.1.lock().unwrap();
        self.0.lock().unwrap().iter().filter(|p| !ended.contains(&p.0)).map(|p| p.1.clone()).collect()
    }
    /// Answers every command of the running engines; what they were sent.
    fn serve(&self, wb: &mut Workbench) -> Vec<String> {
        let mut sent = Vec::new();
        loop {
            let pending: Vec<(InstanceId, String)> =
                self.0.lock().unwrap().iter_mut().flat_map(|p| { let id = p.0; std::mem::take(&mut p.2).into_iter().map(move |line| (id, line)) }).collect();
            if pending.is_empty() {
                return sent;
            }
            for (id, line) in pending {
                let Some((n, command)) = line.split_once(' ') else { continue };
                let reply = match command.split(' ').next().unwrap() {
                    "name" => "KataGo",
                    "version" => "1.16.4",
                    "list_commands" => "name\nversion\nlist_commands\nkomi\nboardsize\nclear_board\nplay\nundo\nset_position\nkata-analyze\nkata-set-rules\nkata-get-rules\nstop",
                    "kata-get-rules" => r#"{"friendlyPassOk":true,"hasButton":false,"ko":"SIMPLE","scoring":"AREA","suicide":false,"tax":"NONE","whiteHandicapBonus":"N"}"#,
                    _ => "",
                };
                for text in ["".to_string(), format!("={n} {reply}")].into_iter().chain((!command.starts_with("kata-analyze")).then(String::new)) {
                    wb.engine_input(id, EngineInput::Stdout(text));
                }
                sent.push(command.to_string());
            }
        }
    }
}

struct Io(World, InstanceId);
impl EngineIo for Io {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.0 .0.lock().unwrap().iter_mut().find(|p| p.0 == self.1).unwrap().2.push(line.into());
        Ok(())
    }
    fn terminate(self: Box<Self>) {
        self.0 .1.lock().unwrap().push(self.1);
    }
}
struct Launch(World);
impl Launcher for Launch {
    fn launch(&self, id: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        let name = spec.remote.as_ref().map_or_else(|| spec.program.clone(), |ssh| format!("ssh:{}", ssh.host));
        self.0 .0.lock().unwrap().push((id, name, Vec::new()));
        Ok(Box::new(Io(self.0.clone(), id)))
    }
}

fn engine(name: &str, program: &Path) -> EngineProfile {
    EngineProfile {
        id: name.into(),
        name: name.into(),
        command: format!("\"{}\" gtp -model \"{}\"", program.display(), program.with_file_name("net.bin.gz").display()),
        ..EngineProfile::default()
    }
}

/// The program started in `home` as the shell starts it, with the engines given the first time.
fn start(home: &Home, world: &World) -> Workbench {
    start_after(home, world, false, false)
}

/// [`start`] after a start-up that did not finish moving or arranging the data.
fn start_after(home: &Home, world: &World, data_move_unfinished: bool, arrangement_unfinished: bool) -> Workbench {
    let roots = home.roots();
    let location = location::locate(&roots);
    let roots = roots.with_location(&location);
    if location.place == FolderPlace::Default {
        marked(roots.resources.clone());
    }
    let mut wb = Workbench::new(roots.storage(), None, Box::new(Launch(world.clone())), Vec::new());
    wb.set_folder(FolderStart {
        location,
        around: home.around(),
        lock: hold(&roots.local_data),
        data_move_unfinished,
        arrangement_unfinished,
    });
    wb.start_engines();
    world.serve(&mut wb);
    wb
}

/// A folder with an engine in it, in use from the default place, and the program running that
/// engine in front.
fn with_engine(home: &Home, world: &World) -> Workbench {
    let storage = home.roots().storage();
    install(&storage.resources_dir);
    let mut wb = start(home, world);
    wb.set_auto_quick_analyze(false).unwrap();
    wb.set_onboarding(Onboarding::Completed).unwrap();
    let front = engine("front", &storage.resources_dir.join("engines/katago"));
    wb.save_engine_settings(vec![front], EngineStartup::Default).unwrap();
    drop(wb);
    start(home, world)
}

fn install(folder: &Path) {
    for file in [MARKER, "engines/katago", "engines/net.bin.gz"] {
        put(folder.join(file), "x");
    }
}

fn plan(wb: &mut Workbench, choice: FolderChoice) -> Result<FolderPlanView, FolderRefusal> {
    let planned = wb.begin_folder_plan(choice)?.run();
    wb.complete_folder_plan(planned)
}

/// Carries out `choice` with the file operations `files`.
fn change(wb: &mut Workbench, choice: FolderChoice, files: &dyn Files) -> FolderEnd {
    let plan = plan(wb, choice).unwrap();
    let id = wb.begin_folder_switch(plan.id).unwrap();
    if let FolderStep::Run(job) = wb.folder_step(id) {
        assert!(wb.view(true).folder.task.is_some());
        let ready = job.run(files, &mut |_, _| {});
        if let Some(cleanup) = wb.complete_folder_switch(id, ready, files) {
            let cleaned = cleanup.run(files, &mut |_, _| {});
            wb.complete_folder_cleanup(cleaned);
        }
    }
    let view = wb.view(true).folder;
    assert!(view.task.is_none());
    view.outcome.unwrap().end
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn existing(path: &Path) -> FolderChoice {
    FolderChoice::Existing { path: text(path) }
}

fn command(wb: &mut Workbench, command: Command) -> Option<String> {
    match wb.game_gate(&command)? {
        CommandResult::Refused { message_key } => Some(message_key),
        other => panic!("{other:?}"),
    }
}

fn open(wb: &mut Workbench, path: &Path) {
    let ticket = wb.begin_open(OpenOrigin::File { path: text(path), source: OpenSource::Chooser });
    let record = sgf::read(&fs::read_to_string(path).unwrap()).unwrap();
    assert!(wb.complete_open(ticket, Ok((RecordFormat::Sgf, record))));
}

#[test]
fn another_folder_takes_over_with_its_engines_and_the_games_so_far() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    let (mine, same, other) = (old.join("games/MyGames/mine.sgf"), old.join("games/MyGames/same.sgf"), home.at("own/other.sgf"));
    for path in [&mine, &same, &other] {
        put(path, "(;SZ[19];B[pd])");
        open(&mut wb, path);
    }
    open(&mut wb, &mine);
    world.serve(&mut wb);
    wb.edit(EditCommand::Pass).unwrap();
    assert!(wb.document().unsaved());
    let moves = wb.document().record.node_count();
    assert_eq!(world.running(), [text(&old.join("engines/katago"))]);

    let new = home.at("disk/engines");
    install(&new);
    put(new.join("games/MyGames/mine.sgf"), "(;SZ[9])");
    put(new.join("games/MyGames/same.sgf"), "(;SZ[19];B[pd])");
    let before = tree(&old);
    let planned = plan(&mut wb, existing(&new)).unwrap();
    assert_eq!((planned.path.as_str(), planned.existing, planned.games), (text(&new).as_str(), true, 2));
    assert!(planned.missing_engines.is_empty());

    let end = change(&mut wb, existing(&new), &SystemFiles);
    assert_eq!(end, FolderEnd::Switched { path: text(&new), left: Some(text(&old)) });
    let sent = world.serve(&mut wb);
    assert_eq!(world.running(), [text(&new.join("engines/katago"))]);
    assert!(sent.iter().any(|line| line.starts_with("kata-analyze")), "analysis goes on: {sent:?}");

    // The open record, unsaved as it was, now belongs to its copy.
    let copy = new.join("games/MyGames/mine (2).sgf");
    assert_eq!(wb.document().path.as_deref(), Some(text(&copy).as_str()));
    assert!(wb.document().unsaved());
    assert_eq!(wb.document().record.node_count(), moves);
    assert_eq!(fs::read_to_string(&copy).unwrap(), "(;SZ[19];B[pd])");
    let recent = vec![text(&copy), text(&other), text(&new.join("games/MyGames/same.sgf"))];
    assert_eq!(wb.view(true).recent_files, recent);
    assert_eq!(tree(&old), before, "the old folder is as it was");
    assert_eq!(wb.view(true).resources.unwrap().inventory.weights.len(), 0);

    // So does the next start.
    drop(wb);
    let world = World::default();
    let mut wb = start(&home, &world);
    assert_eq!(world.running(), [text(&new.join("engines/katago"))]);
    assert_eq!(wb.view(true).recent_files, recent);
    let measured = wb.begin_folder_measure().unwrap().run();
    wb.complete_folder_measure(measured);
    let view = wb.view(true).folder;
    assert_eq!((view.place, view.empty), (FolderPlace::Chosen, Some(false)));
    assert_eq!(view.left.iter().map(|left| (left.path.clone(), left.size.is_some())).collect::<Vec<_>>(), [(text(&old), true)]);
    // Back to the default place, which is an existing folder by now.
    assert!(matches!(change(&mut wb, FolderChoice::Default, &SystemFiles), FolderEnd::Switched { .. }));
    assert_eq!(location::locate(&home.roots()).place, FolderPlace::Default);
}

#[test]
fn a_change_that_fails_at_any_step_changes_nothing() {
    for (failures, fail_at) in (1..).enumerate() {
        let (home, world) = (Home::new(), World::default());
        let mut wb = with_engine(&home, &world);
        let old = home.roots().default_resources();
        let mine = old.join("games/MyGames/mine.sgf");
        put(&mine, "(;SZ[19];B[pd])");
        open(&mut wb, &mine);
        let new = marked(home.at("disk/engines"));
        put(new.join("games/MyGames/mine.sgf"), "(;SZ[9])");
        let (before, other) = (tree(&old), tree(&new));
        let settings = fs::read(home.roots().storage().config_file).unwrap();
        let files = Fake { fail_at: Some(fail_at), ..Fake::default() };
        let end = change(&mut wb, existing(&new), &files);
        world.serve(&mut wb);
        assert_eq!(tree(&old), before);
        if matches!(end, FolderEnd::Switched { .. }) {
            assert!(failures > 5, "{failures}");
            return;
        }
        let step = files.refused.borrow().clone();
        assert!(matches!(end, FolderEnd::Refused { refusal: FolderRefusal::Failed { .. } }), "{step}");
        assert_eq!(tree(&new), other, "{step}");
        assert_eq!(location::locate(&home.roots()).place, FolderPlace::Default, "{step}");
        assert_eq!(fs::read(home.roots().storage().config_file).unwrap(), settings, "{step}");
        assert_eq!(wb.document().path.as_deref(), Some(text(&mine).as_str()));
        assert_eq!(world.running(), [text(&old.join("engines/katago"))], "the engine is back after {step}");
    }
}

#[test]
fn stopping_a_change_brings_everything_back() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    wb.toggle_analysis().unwrap();
    let old = home.roots().default_resources();
    put(old.join("games/a.sgf"), "a");
    let new = marked(home.at("disk/engines"));
    let other = tree(&new);
    let planned = plan(&mut wb, existing(&new)).unwrap();
    let id = wb.begin_folder_switch(planned.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    assert!(world.running().is_empty(), "the local engine is stopped meanwhile");
    assert_eq!(command(&mut wb, Command::SwitchEngine { index: 0 }).as_deref(), Some("product.folderSwitching"));
    assert!(wb.folder_guard().refusal(&old.join("games/b.sgf")).is_some());
    assert!(wb.cancel_folder_switch());
    let ready = job.run(&SystemFiles, &mut |_, _| {});
    assert!(wb.complete_folder_switch(id, ready, &SystemFiles).is_none());
    let sent = world.serve(&mut wb);
    assert_eq!(wb.view(true).folder.outcome.unwrap().end, FolderEnd::Cancelled);
    assert_eq!(tree(&new), other);
    assert_eq!(world.running(), [text(&old.join("engines/katago"))]);
    assert!(!analyses(&sent), "paused as before: {sent:?}");
}

/// Whether the engine analyses after the commands `sent`. The start probes it with one request,
/// which it stops at once.
fn analyses(sent: &[String]) -> bool {
    let last = sent.iter().rposition(|line| line.starts_with("kata-analyze"));
    last.is_some_and(|at| !sent[at + 1..].contains(&"stop".into()))
}

#[test]
fn an_empty_folder_moves_by_making_a_new_one() {
    let (home, world) = (Home::new(), World::default());
    let old = home.roots().default_resources();
    let mut wb = start(&home, &world);
    let external = home.at("tools/katago");
    let (remote, mut local) = (remote::remote("far", "host.test"), engine("local", &external));
    local.preload = true;
    wb.save_engine_settings(vec![remote, local], EngineStartup::Default).unwrap();
    drop(wb);
    let world = World::default();
    let mut wb = start(&home, &world);
    assert_eq!(world.running(), ["ssh:host.test".to_string(), text(&external)]);
    put(old.join("configs/analysis.cfg"), std::str::from_utf8(ANALYSIS_EXAMPLE).unwrap());
    fs::create_dir_all(old.join("games/MyGames")).unwrap();

    fs::create_dir_all(home.at("disk")).unwrap();
    let choice = FolderChoice::New { path: text(&home.at("disk")) };
    let new = home.at("disk").join(FOLDER_NAME);
    // Content that came after the question keeps the folder where it is.
    let empty = plan(&mut wb, choice.clone()).unwrap();
    assert!(!empty.moves);
    put(old.join("weights/net.bin.gz"), "x");
    let id = wb.begin_folder_switch(empty.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let ready = job.run(&SystemFiles, &mut |_, _| {});
    assert!(wb.complete_folder_switch(id, ready, &SystemFiles).is_none());
    assert_eq!(wb.view(true).folder.outcome.unwrap().end, FolderEnd::Refused { refusal: FolderRefusal::NotEmpty });
    fs::remove_file(old.join("weights/net.bin.gz")).unwrap();
    world.serve(&mut wb);
    world.0.lock().unwrap().retain(|p| p.1.starts_with("ssh:") || !world.1.lock().unwrap().contains(&p.0));
    let end = change(&mut wb, choice, &SystemFiles);
    assert_eq!(end, FolderEnd::Switched { path: text(&new), left: None });
    world.serve(&mut wb);
    assert!(new.join(MARKER).is_file());
    assert_eq!(fs::read(new.join("configs/analysis.cfg")).unwrap(), ANALYSIS_EXAMPLE);
    assert_eq!(tree(&old).into_keys().collect::<Vec<_>>(), ["configs", "configs/analysis.cfg"].map(PathBuf::from), "only the marker and empty folders went");
    let launched: Vec<String> = world.0.lock().unwrap().iter().map(|p| p.1.clone()).collect();
    assert_eq!(launched, ["ssh:host.test".to_string(), text(&external), text(&external)], "the remote engine went on");
    assert_eq!(world.running().len(), 2);
}

#[test]
fn what_stands_in_the_way_is_named_and_waited_for() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    let new = marked(home.at("disk/engines"));
    let other = tree(&new);

    let busy = |tasks: Vec<FolderTask>| Err(FolderRefusal::Busy { tasks });
    wb.edit(EditCommand::SetSetupMode { enabled: true, confirmed: None }).unwrap();
    assert_eq!(plan(&mut wb, existing(&new)), busy(vec![FolderTask::SetupMode]));
    wb.edit(EditCommand::SetSetupMode { enabled: false, confirmed: None }).unwrap();
    let job = wb.begin_resource_task(ResourceCommand::Download { item: ResourceItem::HumanSlModel }).unwrap();
    assert_eq!(plan(&mut wb, existing(&new)), busy(vec![FolderTask::Download]));
    wb.complete_resource_task(job.id, Err(lizzie_core::resources::ResourceError::Cancelled));

    let ready = plan(&mut wb, existing(&new)).unwrap();
    // Another process, started while the user read the question.
    let process = Other::start(&home.roots().local_data);
    let id = wb.begin_folder_switch(ready.id).unwrap();
    assert!(matches!(wb.folder_step(id), FolderStep::Ended));
    assert_eq!(wb.view(true).folder.outcome.unwrap().end, FolderEnd::Refused { refusal: FolderRefusal::OtherProcess });
    process.end();

    // A record being saved first ends its way.
    let ready = plan(&mut wb, existing(&new)).unwrap();
    let save = wb.begin_save(&text(&home.at("own.sgf")), "test");
    let id = wb.begin_folder_switch(ready.id).unwrap();
    assert!(matches!(wb.folder_step(id), FolderStep::Wait));
    wb.complete_save(save.ticket, save.write(&wb.folder_guard()));
    assert!(matches!(wb.folder_step(id), FolderStep::Run(_)));
    wb.cancel_folder_switch();
    assert_eq!(wb.begin_folder_switch(ready.id), Err(FolderRefusal::Stale));

    #[cfg(unix)]
    {
        let (home, world) = (Home::new(), World::default());
        let mut wb = with_engine(&home, &world);
        let link = home.roots().default_resources().join("games/link");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(home.at("elsewhere"), &link).unwrap();
        let new = marked(home.at("disk/engines"));
        assert_eq!(plan(&mut wb, existing(&new)), Err(FolderRefusal::Links { paths: vec![text(&link)] }));
    }
    assert_eq!(tree(&new), other);
    assert!(old.join(MARKER).is_file());
}

#[test]
fn a_start_up_left_unfinished_or_without_locks_keeps_the_location() {
    let (home, world) = (Home::new(), World::default());
    drop(with_engine(&home, &world));
    let engine = text(&home.roots().default_resources().join("engines/katago"));
    let new = marked(home.at("disk/engines"));
    for (data_move, arrangement, refusal) in [
        (true, false, FolderRefusal::DataMoveUnfinished),
        (false, true, FolderRefusal::ArrangementUnfinished),
    ] {
        let mut wb = start_after(&home, &World::default(), data_move, arrangement);
        assert_eq!(plan(&mut wb, existing(&new)), Err(refusal));
    }
    let lock = home.roots().local_data.join("in-use.lock");
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    let world = World::default();
    let mut wb = start(&home, &world);
    assert_eq!(world.running(), [engine], "the program works as usual");
    assert!(matches!(plan(&mut wb, existing(&new)), Err(FolderRefusal::NoLocks { .. })));
    assert!(wb.view(true).folder.no_locks.is_some());
}

#[test]
fn saves_accepted_before_the_change_begins_are_in_the_new_folder() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    let mine = old.join("games/MyGames/a.sgf");
    put(&mine, "(;SZ[19];B[pd])");
    open(&mut wb, &mine);
    let new = marked(home.at("disk/engines"));
    let ready = plan(&mut wb, existing(&new)).unwrap();
    wb.edit(EditCommand::Pass).unwrap();
    let before = wb.begin_save(&text(&mine), "test");
    let id = wb.begin_folder_switch(ready.id).unwrap();
    assert!(matches!(wb.folder_step(id), FolderStep::Wait));
    assert_eq!(before.write(&wb.folder_guard()), Ok(()));
    // One more while it waits.
    let waiting = wb.begin_save(&text(&old.join("games/MyGames/b.sgf")), "test");
    wb.complete_save(before.ticket, Ok(()));
    assert!(matches!(wb.folder_step(id), FolderStep::Wait));
    assert_eq!(waiting.write(&wb.folder_guard()), Ok(()));
    wb.complete_save(waiting.ticket, Ok(()));

    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("nothing is left to wait for") };
    let late = wb.begin_save(&text(&old.join("games/MyGames/late.sgf")), "test");
    assert!(late.write(&wb.folder_guard()).unwrap_err().starts_with("product.folderSwitching"));
    wb.complete_save(late.ticket, Err("refused".into()));
    let ready = job.run(&SystemFiles, &mut |_, _| {});
    wb.complete_folder_switch(id, ready, &SystemFiles);
    assert_eq!(fs::read_to_string(new.join("games/MyGames/a.sgf")).unwrap(), before.text);
    assert_eq!(fs::read_to_string(new.join("games/MyGames/b.sgf")).unwrap(), waiting.text);
    assert!(!old.join("games/MyGames/late.sgf").exists());
}

/// A chosen folder whose engine names its configuration there, and the program not running.
fn configured(home: &Home) -> PathBuf {
    let world = World::default();
    let mut wb = with_engine(home, &world);
    let new = home.at("disk/engines");
    install(&new);
    put(new.join("configs/gtp.cfg"), "x");
    change(&mut wb, existing(&new), &SystemFiles);
    let mut front = engine("front", &new.join("engines/katago"));
    front.command = format!("{} -config \"{}\"", front.command, new.join("configs/gtp.cfg").display());
    wb.save_engine_settings(vec![front], EngineStartup::Default).unwrap();
    wb.set_auto_quick_analyze(true).unwrap();
    new
}

#[test]
fn a_record_opened_after_the_disk_went_makes_nothing_there() {
    let home = Home::new();
    configured(&home);
    let world = World::default();
    let mut wb = start(&home, &world);
    wb.shutdown_engines(EngineScope::All);
    fs::rename(home.at("disk"), home.at("away")).unwrap();
    let own = home.at("own.sgf");
    put(&own, "(;SZ[19];B[pd];W[dd];B[pp])");
    open(&mut wb, &own);
    world.serve(&mut wb);
    assert_eq!(wb.document().path.as_deref(), Some(text(&own).as_str()));
    assert!(!home.at("disk").exists());
}

#[test]
fn an_entry_changed_without_the_disk_makes_nothing_there() {
    use lizzie_core::engine::dialect::EngineCategory;
    let home = Home::new();
    configured(&home);
    fs::rename(home.at("disk"), home.at("away")).unwrap();
    let mut wb = start(&home, &World::default());
    let mut engines = wb.config().engine.engines.clone();
    let category = serde_json::json!({ "category": EngineCategory::Go, "manual": true, "source": "User", "chosen": true });
    engines[0].category = serde_json::from_value(category).unwrap();
    wb.save_engine_settings(engines.clone(), EngineStartup::Default).unwrap();
    assert_eq!(wb.config().engine.engines[0].category, engines[0].category);
    assert!(!home.at("disk").exists());
}

#[test]
fn an_analysis_configuration_of_the_users_that_is_missing_is_named() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    put(old.join("configs/analysis.cfg"), "mine");
    let command = format!(
        "\"{}\" analysis -config \"{}\"",
        old.join("engines/katago").display(),
        old.join("configs/analysis.cfg").display()
    );
    let settings = lizzie_core::settings::AnalysisEngineSettings { command, ..wb.config().analysis_engine.clone() };
    wb.save_analysis_engine_settings(settings, "", true).unwrap().unwrap();
    assert!(wb.config().analysis_engine.command_customized);
    let new = home.at("disk/engines");
    install(&new);
    assert_eq!(plan(&mut wb, existing(&new)).unwrap().missing_settings, [FolderSetting::Analysis]);

    // The program's own command is made again, and that configuration with it.
    let mut config = wb.config().clone();
    config.analysis_engine.command_customized = false;
    drop(wb);
    lizzie_core::settings::save_json(&home.roots().storage().config_file, &config).unwrap();
    let mut wb = start(&home, &world);
    assert!(plan(&mut wb, existing(&new)).unwrap().missing_settings.is_empty());
}

/// How a change can end.
#[derive(Clone, Copy, Debug)]
enum Way {
    Done,
    Fails,
    Cancelled,
}

/// Changes to `new`, ending that `way`; what runs while the folder is made ready.
fn change_ending(wb: &mut Workbench, world: &World, new: &Path, way: Way) -> Vec<String> {
    let ready = plan(wb, existing(new)).unwrap();
    let id = wb.begin_folder_switch(ready.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let meanwhile = world.running();
    let files = Fake { fail_at: matches!(way, Way::Fails).then_some(1), ..Fake::default() };
    if matches!(way, Way::Cancelled) {
        wb.cancel_folder_switch();
    }
    let ready = job.run(&files, &mut |_, _| {});
    wb.complete_folder_switch(id, ready, &files);
    world.serve(wb);
    let end = wb.view(true).folder.outcome.unwrap().end;
    match way {
        Way::Done => assert!(matches!(end, FolderEnd::Switched { .. }), "{end:?}"),
        Way::Fails => assert!(matches!(end, FolderEnd::Refused { .. }), "{end:?}"),
        Way::Cancelled => assert_eq!(end, FolderEnd::Cancelled),
    }
    meanwhile
}

#[test]
fn an_analysis_on_another_host_goes_on_through_a_change() {
    for (preload, way) in [true, false].into_iter().flat_map(|preload| [Way::Done, Way::Fails, Way::Cancelled].map(|way| (preload, way))) {
        let (home, world) = (Home::new(), World::default());
        let mut wb = with_engine(&home, &world);
        let settings = lizzie_core::settings::AnalysisEngineSettings {
            command: "~/katago analysis -config ~/a.cfg".into(),
            preload,
            use_ssh: true,
            ssh: remote::ssh("gpu"),
            ..Default::default()
        };
        wb.save_analysis_engine_settings(settings, "", true).unwrap().unwrap();
        if preload {
            wb.preload_analysis_engine();
        } else {
            // A quick analysis of the open record, under way.
            wb.set_auto_quick_analyze(true).unwrap();
            put(home.at("own.sgf"), "(;SZ[19];B[pd];W[dd];B[pp])");
            open(&mut wb, &home.at("own.sgf"));
            world.serve(&mut wb);
            wb.engine_tick(std::time::Instant::now() + std::time::Duration::from_secs(5));
            assert!(wb.view(true).quick.running);
        }
        world.serve(&mut wb);
        let launched = |world: &World| world.0.lock().unwrap().iter().filter(|p| p.1 == "ssh:gpu").count();
        assert_eq!(launched(&world), 1, "{:?}", world.running());
        let new = home.at("disk/engines");
        install(&new);
        assert_eq!(change_ending(&mut wb, &world, &new, way), ["ssh:gpu"], "{way:?}");
        assert!(world.running().contains(&"ssh:gpu".to_string()), "{way:?}");
        assert_eq!(launched(&world), 1, "the same process: {way:?}");
        assert_eq!(world.running().len(), 2, "the local engine is back: {way:?}");
        assert_eq!(wb.view(true).quick.running, !preload, "{way:?}");
    }
}

#[test]
fn engines_the_user_closed_stay_closed() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    wb.shutdown_engines(EngineScope::All);
    assert!(world.running().is_empty());
    let new = home.at("disk/engines");
    install(&new);
    change_ending(&mut wb, &world, &new, Way::Done);
    assert!(world.running().is_empty(), "{:?}", world.running());
}

#[test]
fn the_portable_program_keeps_its_place() {
    let (home, world) = (Home::new(), World::default());
    let roots = StorageRoots { place: FolderPlace::Portable, ..home.roots() };
    let location = location::locate(&roots);
    let roots = roots.with_location(&location);
    marked(roots.resources.clone());
    let mut wb = Workbench::new(roots.storage(), None, Box::new(Launch(world)), Vec::new());
    wb.set_folder(FolderStart {
        location,
        around: home.around(),
        lock: hold(&roots.local_data),
        data_move_unfinished: false,
        arrangement_unfinished: false,
    });
    let new = marked(home.at("disk/engines"));
    // Everything but the log, which its own thread writes at any time.
    let logs = roots.storage().logs_dir;
    let all = || {
        let mut found = tree(&home.at(""));
        found.retain(|path, _| !home.at("").join(path).starts_with(&logs));
        found
    };
    let before = all();
    for choice in [existing(&new), FolderChoice::New { path: text(&home.at("free")) }, FolderChoice::Default] {
        assert_eq!(plan(&mut wb, choice), Err(FolderRefusal::Portable));
    }
    assert_eq!(all(), before);
}

/// The program running the script `quits` as the engine of its folder, which touches `up` at its
/// start and ends with that script once it is told to quit.
#[cfg(unix)]
fn with_process(home: &Home, quits: &str) -> Workbench {
    use std::os::unix::fs::PermissionsExt;
    drop(with_engine(home, &World::default()));
    let script = home.roots().default_resources().join("engines/katago");
    let up = home.at("up");
    let reads = "while read line; do [ \"${line##* }\" = quit ] && break; done";
    put(&script, &format!("#!/bin/sh\ntouch '{}'\n{reads}\n{quits}\n", up.display()));
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let roots = home.roots();
    let location = location::locate(&roots);
    let launcher = lizzie_core::engine::process::ProcessLauncher::new(Arc::new(|_, _| {}));
    let mut wb = Workbench::new(roots.storage(), None, Box::new(launcher), Vec::new());
    wb.set_folder(FolderStart {
        location,
        around: home.around(),
        lock: hold(&roots.local_data),
        data_move_unfinished: false,
        arrangement_unfinished: false,
    });
    wb.start_engines();
    let begun = std::time::Instant::now();
    while !up.exists() {
        assert!(begun.elapsed().as_secs() < 20, "the engine starts");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    wb
}

#[cfg(unix)]
#[test]
fn the_old_engine_is_gone_before_the_new_folder_is_made_ready() {
    let home = Home::new();
    let gone = home.at("gone");
    let mut wb = with_process(&home, &format!("sleep 1\ntouch '{}'", gone.display()));
    put(home.roots().default_resources().join("games/a.sgf"), "a");
    let new = home.at("disk/engines");
    install(&new);
    let ready = plan(&mut wb, existing(&new)).unwrap();
    let id = wb.begin_folder_switch(ready.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let mut copied = false;
    let ready = job.run(&SystemFiles, &mut |_, _| {
        copied = true;
        assert!(gone.exists(), "the old folder's engine still runs");
    });
    assert!(copied);
    wb.complete_folder_switch(id, ready, &SystemFiles);
    assert!(matches!(wb.view(true).folder.outcome.unwrap().end, FolderEnd::Switched { .. }));
}

#[cfg(unix)]
#[test]
fn a_change_can_be_stopped_while_an_engine_quits() {
    let home = Home::new();
    let gone = home.at("gone");
    let mut wb = with_process(&home, &format!("sleep 2\ntouch '{}'", gone.display()));
    let new = home.at("disk/engines");
    install(&new);
    let before = tree(&new);
    let ready = plan(&mut wb, existing(&new)).unwrap();
    let id = wb.begin_folder_switch(ready.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let waits = std::thread::spawn(move || job.run(&SystemFiles, &mut |_, _| {}));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!waits.is_finished());
    wb.cancel_folder_switch();
    wb.complete_folder_switch(id, waits.join().unwrap(), &SystemFiles);
    assert!(!gone.exists(), "it was not waited for to the end");
    assert_eq!(wb.view(true).folder.outcome.unwrap().end, FolderEnd::Cancelled);
    assert_eq!(tree(&new), before);
}

#[test]
fn entries_without_their_files_in_the_other_folder_are_named() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    let mut engines = wb.config().engine.engines.clone();
    engines.push(engine("outside", &home.at("tools/katago")));
    wb.save_engine_settings(engines, EngineStartup::Default).unwrap();
    let saved = wb.save_analysis_engine_settings(
        lizzie_core::settings::AnalysisEngineSettings {
            command: format!("\"{}\" analysis", old.join("engines/katago").display()),
            ..wb.config().analysis_engine.clone()
        },
        "",
        true,
    );
    saved.unwrap().unwrap();
    let mut config = wb.config().clone();
    config.contribution.engine_path = text(&old.join("engines/katago"));
    config.human_sl.model_path = Some(text(&old.join("humansl/net.bin.gz")));
    drop(wb);
    lizzie_core::settings::save_json(&home.roots().storage().config_file, &config).unwrap();
    let mut wb = start(&home, &world);
    let new = marked(home.at("disk/engines"));
    let planned = plan(&mut wb, existing(&new)).unwrap();
    assert_eq!(planned.missing_engines, ["front"]);
    assert_eq!(planned.missing_settings, [FolderSetting::Analysis, FolderSetting::Contribution, FolderSetting::HumanSl]);
    let before = wb.config().engine.engines.len();
    assert!(matches!(change(&mut wb, existing(&new), &SystemFiles), FolderEnd::Switched { .. }));
    assert_eq!(wb.config().engine.engines.len(), before, "the entries stay");
}

#[test]
fn without_the_folder_only_what_needs_it_waits_for_it() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let new = home.at("disk/engines");
    install(&new);
    change(&mut wb, existing(&new), &SystemFiles);
    let mut engines = wb.config().engine.engines.clone();
    engines.push(remote::remote("far", "host.test"));
    wb.save_engine_settings(engines, EngineStartup::Default).unwrap();
    drop(wb);
    let settings = fs::read(home.roots().storage().config_file).unwrap();

    fs::rename(home.at("disk"), home.at("away")).unwrap();
    let world = World::default();
    let mut wb = start(&home, &world);
    assert!(world.running().is_empty());
    assert!(wb.view(true).engine_failures.is_empty());
    assert_eq!(wb.view(true).folder.problem, Some(FolderProblem::Missing));
    for op in [
        Command::SwitchEngine { index: 0 },
        Command::OpenGamesFolder,
        Command::Contribution { op: ContributionCommand::Start },
        Command::Resource { op: ResourceCommand::Download { item: ResourceItem::HumanSlModel } },
        Command::Resource { op: ResourceCommand::OpenResourceFolder },
    ] {
        assert_eq!(command(&mut wb, op.clone()).as_deref(), Some(FOLDER_UNAVAILABLE), "{op:?}");
    }
    assert_eq!(command(&mut wb, Command::SwitchEngine { index: 1 }), None);
    wb.switch_engine(1).unwrap();
    assert_eq!(world.running(), ["ssh:host.test"]);
    wb.shutdown_engines(EngineScope::All);
    let save = wb.begin_save(&text(&new.join("games/MyGames/a.sgf")), "test");
    assert_eq!(save.write(&wb.folder_guard()), Err(format!("{FOLDER_UNAVAILABLE}\n{}", new.display())));
    wb.complete_save(save.ticket, save.write(&wb.folder_guard()));

    // Still away: nothing changes.
    let retried = wb.begin_folder_retry().unwrap().run();
    wb.complete_folder_retry(retried);
    assert!(world.running().is_empty());
    assert!(!home.at("disk").exists(), "nothing was made where it should be");
    assert_eq!(fs::read(home.roots().storage().config_file).unwrap(), settings);

    fs::rename(home.at("away"), home.at("disk")).unwrap();
    let retried = wb.begin_folder_retry().unwrap().run();
    assert!(wb.complete_folder_retry(retried));
    world.serve(&mut wb);
    assert_eq!(wb.view(true).folder.problem, None);
    assert_eq!(world.running(), [text(&new.join("engines/katago"))]);
}

#[test]
fn another_place_or_the_default_one_can_take_over_from_a_missing_folder() {
    for choice in [None, Some("fresh")] {
        let (home, world) = (Home::new(), World::default());
        let mut wb = with_engine(&home, &world);
        let new = home.at("disk/engines");
        install(&new);
        change(&mut wb, existing(&new), &SystemFiles);
        drop(wb);
        fs::rename(home.at("disk"), home.at("away")).unwrap();
        let world = World::default();
        let mut wb = start(&home, &world);
        let (choice, folder) = match choice {
            None => (FolderChoice::Default, home.roots().default_resources()),
            Some(name) => {
                fs::create_dir_all(home.at(name)).unwrap();
                (FolderChoice::New { path: text(&home.at(name)) }, home.at(name).join(FOLDER_NAME))
            }
        };
        assert_eq!(change(&mut wb, choice, &SystemFiles), FolderEnd::Switched { path: text(&folder), left: Some(text(&new)) });
        assert_eq!(wb.view(true).folder.problem, None);
        // The entry names its file in the folder in use, there or not.
        assert_eq!(world.running(), [text(&folder.join("engines/katago"))]);
        assert!(!home.at("disk").exists());
        let measured = wb.begin_folder_measure().unwrap().run();
        wb.complete_folder_measure(measured);
        let left = wb.view(true).folder.left;
        assert!(left.iter().any(|left| left.path == text(&new) && left.missing), "{left:?}");
    }
}

#[test]
fn no_new_place_is_in_or_around_an_unavailable_folder() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let new = home.at("disk/deep/engines");
    install(&new);
    put(new.join("games/a.sgf"), "a");
    change(&mut wb, existing(&new), &SystemFiles);
    drop(wb);
    let inside = |planned: Result<FolderPlanView, FolderRefusal>| {
        matches!(planned, Err(FolderRefusal::Place { refusal: PlaceRefusal::InsideCurrent, .. }))
    };

    // There, but not this program's.
    fs::remove_file(new.join(MARKER)).unwrap();
    let mut wb = start(&home, &World::default());
    assert_eq!(wb.view(true).folder.problem, Some(FolderProblem::NotMarked));
    let planned = plan(&mut wb, FolderChoice::New { path: text(&new) });
    assert!(inside(planned));
    let around = marked(home.at("disk/deep"));
    let planned = plan(&mut wb, existing(&around));
    assert!(matches!(planned, Err(FolderRefusal::Place { refusal: PlaceRefusal::HoldsCurrent, .. })), "{planned:?}");
    fs::remove_file(around.join(MARKER)).unwrap();
    // Marked again it is chosen again, and nothing is copied onto itself.
    marked(new.clone());
    let before = tree(&new);
    assert_eq!(plan(&mut wb, existing(&new)).unwrap().games, 0);
    assert_eq!(change(&mut wb, existing(&new), &SystemFiles), FolderEnd::Switched { path: text(&new), left: None });
    assert_eq!(wb.view(true).folder.problem, None);
    assert_eq!(tree(&new), before);
    drop(wb);

    // Not there at all: a place that would be in it is none either.
    fs::rename(home.at("disk"), home.at("away")).unwrap();
    let mut wb = start(&home, &World::default());
    assert!(inside(plan(&mut wb, FolderChoice::New { path: text(&new.join("games")) })));
    fs::create_dir(home.at("free")).unwrap();
    plan(&mut wb, FolderChoice::New { path: text(&home.at("free")) }).unwrap();
    plan(&mut wb, FolderChoice::Default).unwrap();
    assert!(!home.at("disk").exists());
}

#[test]
fn an_unreadable_record_waits_for_the_user_and_is_kept() {
    let (home, world) = (Home::new(), World::default());
    let wb = with_engine(&home, &world);
    drop(wb);
    let storage: Storage = home.roots().storage();
    let settings = fs::read(&storage.config_file).unwrap();
    let record = location::record_file(&storage.data_dir);
    fs::write(&record, "damaged").unwrap();
    let world = World::default();
    let mut wb = start(&home, &world);
    assert!(world.running().is_empty());
    assert_eq!(wb.view(true).folder.path, None);
    wb.set_auto_quick_analyze(false).unwrap();
    wb.set_replace_file_hint(false).unwrap();
    wb.set_replace_file_hint(true).unwrap();
    assert_eq!(fs::read(&storage.config_file).unwrap(), settings, "the entries keep their stored paths");
    assert!(matches!(change(&mut wb, FolderChoice::Default, &SystemFiles), FolderEnd::Switched { left: None, .. }));
    assert_eq!(world.running(), [text(&ResourcesFolder::new(&storage.resources_dir).root().join("engines/katago"))]);
    assert!(tree(&storage.data_dir).values().flatten().any(|bytes| bytes == b"damaged"));
}

// ---------------------------------------------------------------------------- the first-use guide

/// A LizzieYzy Next (Java) folder with one engine of its own.
fn java(home: &Home) -> JavaSource {
    let java = home.at("java");
    for file in ["engines/katago", "engines/gtp.cfg", "weights/net.bin.gz"] {
        put(java.join(file), file);
    }
    let command = "engines/katago gtp -model weights/net.bin.gz -config engines/gtp.cfg";
    let config = serde_json::json!({ "leelaz": { "engine-settings-list": [{ "name": "Mine", "isDefault": true, "command": command }] } });
    put(java.join("config.txt"), &config.to_string());
    JavaSource::new(&java, None)
}

fn destinations<'a>(files: impl IntoIterator<Item = &'a ImportFileView>) -> Vec<PathBuf> {
    files.into_iter().filter_map(|file| file.destination.as_ref().map(PathBuf::from)).collect()
}

/// A preview made before the change, or being made during it, is not applied to the new folder; the
/// next one names that folder, the files go there, and the guide goes on from there after a restart.
#[test]
fn an_import_of_the_guide_goes_to_the_location_chosen_after_its_preview() {
    let (home, world) = (Home::new(), World::default());
    let source = java(&home);
    let old = home.roots().default_resources();
    let mut wb = start(&home, &world);
    let at_import = Onboarding::InProgress { step: OnboardingStep::Import, import: Some(OnboardingSource::Full) };
    wb.set_onboarding(at_import).unwrap();
    let before = wb.preview_java_import(java_import::read(&source).unwrap());
    let files = destinations(&before.engines[0].files);
    assert!(!files.is_empty() && files.iter().all(|file| file.starts_with(&old)), "{files:?}");

    let request = wb.begin_java_preview();
    fs::create_dir_all(home.at("disk")).unwrap();
    let new = home.at("disk").join(FOLDER_NAME);
    let end = change(&mut wb, FolderChoice::New { path: text(&home.at("disk")) }, &SystemFiles);
    assert_eq!(end, FolderEnd::Switched { path: text(&new), left: None });
    assert!(!wb.java_preview_current(request), "a reading under way belongs to the old folder");
    assert!(wb.java_engine_copy(before.id, &[]).unwrap().is_none());
    assert!(wb.apply_java_import(before.id, &[], false, false, true, None).unwrap().is_err());
    drop(wb);

    let mut wb = start(&home, &World::default());
    let view = wb.view(true);
    assert_eq!((view.folder.path, view.settings.onboarding), (Some(text(&new)), at_import));
    let after = wb.preview_java_import(java_import::read(&source).unwrap());
    let files = destinations(&after.engines[0].files);
    assert!(!files.is_empty() && files.iter().all(|file| file.starts_with(&new)), "{files:?}");
    assert_eq!(after.engine_copy_bytes, before.engine_copy_bytes);
    let staged = wb.java_engine_copy(after.id, &[]).unwrap().unwrap().run(|_, _| {});
    assert!(wb.finish_java_engine_copy(after.id, staged).unwrap());
    wb.apply_java_import(after.id, &[], false, false, true, None).unwrap().unwrap();
    for file in files {
        assert!(file.is_file(), "{}", file.display());
    }
    assert!(!old.join("java-import").exists() && !old.join("weights").exists());
}

/// The engine selection keeps its draft: its source can be read again under the same preview.
#[test]
fn an_engine_selection_is_planned_again_for_the_location_chosen_after_it() {
    let (home, world) = (Home::new(), World::default());
    let source = java(&home);
    let mut wb = start(&home, &world);
    let preview = wb.preview_java_engines(java_import::read_engines(&source).unwrap());
    let planning = wb.java_engine_selection(preview.id, &[0], Vec::new()).unwrap();
    fs::create_dir_all(home.at("disk")).unwrap();
    let new = home.at("disk").join(FOLDER_NAME);
    change(&mut wb, FolderChoice::New { path: text(&home.at("disk")) }, &SystemFiles);
    assert!(matches!(wb.finish_java_engine_selection(planning()), CommandResult::Refused { .. }), "planned for the old folder");
    assert!(wb.java_engine_selection(preview.id, &[0], Vec::new()).is_none());

    let (request, again) = wb.begin_java_engine_reread(preview.id, &source).expect("the draft's source");
    assert!(wb.java_preview_current(request));
    let next = wb.refresh_java_engines(java_import::read_engines(&again).unwrap(), Some(preview.id));
    assert_eq!(next.rows[0].previous_index, Some(0), "the row is still the chosen one");
    let planning = wb.java_engine_selection(next.id, &[0], Vec::new()).unwrap();
    let CommandResult::JavaEnginesPlan { rows, error: None, .. } = wb.finish_java_engine_selection(planning()) else { panic!("no plan") };
    let files = destinations(&rows[0].files);
    assert!(!files.is_empty() && files.iter().all(|file| file.starts_with(&new)), "{files:?}");

    // A selection given up for another preview does not come back with a change.
    wb.begin_java_preview();
    change(&mut wb, FolderChoice::Default, &SystemFiles);
    assert!(wb.begin_java_engine_reread(next.id, &source).is_none());
}

// ---------------------------------------------------------------------------- moving it

/// The disk another place is on, as the file operations of a test see it.
fn across(home: &Home) -> Fake {
    Fake { other_volume: Some(home.at("disk")), ..Fake::default() }
}

fn new_in(home: &Home) -> FolderChoice {
    fs::create_dir_all(home.at("disk")).unwrap();
    FolderChoice::New { path: text(&home.at("disk")) }
}

/// A folder in use whose engine was measured, with a registered weight, and the program running it.
fn measured(home: &Home, world: &World) -> Workbench {
    let mut wb = with_engine(home, world);
    let old = home.roots().default_resources();
    put(old.join("engines/gtp.cfg"), "numSearchThreads = 2");
    put(old.join("weights/net.bin.gz"), "a weight");
    put(old.join("my notes.txt"), "mine");
    for file in ["engines/katago", "engines/gtp.cfg", "weights/net.bin.gz"] {
        let time = std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_001, 123_456_789);
        fs::File::options().append(true).open(old.join(file)).unwrap().set_modified(time).unwrap();
    }
    let store = ResourceStore::new(&old);
    let catalog = Catalog::embedded().unwrap();
    let weight = Downloaded { path: old.join("weights/net.bin.gz"), size: 8, sha256: "ab".repeat(32), reused: false };
    store.register_weight(&catalog, &weight).unwrap();

    let command = format!("\"{}\" gtp -model \"{}\" -config \"{}\"",
        old.join("engines/katago").display(), old.join("weights/net.bin.gz").display(), old.join("engines/gtp.cfg").display());
    let mut front = wb.config().engine.engines[0].clone();
    // On Apple silicon only the entry of this package is measured at a start.
    front.managed = Some(ManagedProfile {
        command: command.clone(),
        asset_id: "macos-arm64".into(),
        weight_path: text(&old.join("weights/net.bin.gz")),
        config_path: text(&old.join("engines/gtp.cfg")),
    });
    front.command = command;
    let record = environment_of(&front);
    front.thread_policy = Some(ThreadPolicy { environment: Some(record.clone()), nn_server_threads: 2, batch_size: 8, ..ThreadPolicy::default() });
    wb.save_engine_settings(vec![front], EngineStartup::Default).unwrap();
    drop(wb);
    // The user closed the notice of the benchmark for these files.
    let file = home.roots().storage().config_file;
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    raw["engine"]["startupBenchmark"] = true.into();
    raw["engine"]["startupBenchmarkDismissedVersion"] = 5.into();
    for signature in ["for other files".to_string(), signature_of(&record)] {
        raw["engine"]["startupBenchmarkDismissedSignature"] = signature.clone().into();
        fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
        world.0.lock().unwrap().clear();
        let mut wb = start(home, world);
        world.serve(&mut wb);
        let asks = wb.begin_startup_benchmark(None).is_some();
        assert_eq!(asks, !signature.starts_with('|'), "{signature}");
        if !asks {
            return wb;
        }
    }
    unreachable!()
}

fn environment_of(profile: &EngineProfile) -> serde_json::Value {
    let mut words = split_command(&profile.command);
    let spec = LaunchSpec { program: words.remove(0), args: words, working_dir: Some(std::env::temp_dir()), ..LaunchSpec::default() };
    tuning::environment(&profile.command, &spec).unwrap()
}

/// As the startup benchmark makes it of an environment record.
fn signature_of(record: &serde_json::Value) -> String {
    let part = |key: &str| format!("|{}:{}:{}", record[key]["path"].as_str().unwrap(), record[key]["size"], record[key]["modified"]);
    let example = Path::new(record["config"]["path"].as_str().unwrap()).with_file_name("analysis_example.cfg");
    format!("{}{}|{}:0:0{}", part("engine"), part("config"), example.display(), part("model"))
}

#[test]
fn a_folder_with_content_moves_with_everything_that_names_it() {
    for other_disk in [true, false] {
        let (home, world) = (Home::new(), World::default());
        let mut wb = measured(&home, &world);
        let old = home.roots().default_resources();
        let (mine, other) = (old.join("games/MyGames/mine.sgf"), home.at("own/other.sgf"));
        for path in [&other, &mine] {
            put(path, "(;SZ[19];B[pd])");
            open(&mut wb, path);
        }
        world.serve(&mut wb);
        let before = tree(&old);
        let files = if other_disk { Fake { coarse_times: true, ..across(&home) } } else { Fake::default() };
        let choice = new_in(&home);
        let new = home.at("disk").join(FOLDER_NAME);
        let end = change(&mut wb, choice, &files);
        assert_eq!(end, FolderEnd::Switched { path: text(&new), left: None });
        let outcome = wb.view(true).folder.outcome.unwrap();
        assert!(outcome.remaining.is_empty() && !outcome.again);
        assert!(!old.exists());
        let now = tree(&new);
        assert_eq!(now.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
        assert_eq!(now[Path::new("my notes.txt")].as_deref(), Some(b"mine".as_slice()));

        let sent = world.serve(&mut wb);
        assert_eq!(world.running(), [text(&new.join("engines/katago"))]);
        assert!(sent.iter().any(|line| line.starts_with("kata-analyze")), "analysis goes on: {sent:?}");
        let moved = new.join("games/MyGames/mine.sgf");
        assert_eq!(wb.document().path.as_deref(), Some(text(&moved).as_str()));
        assert_eq!(wb.view(true).recent_files, [text(&moved), text(&other)]);

        // The results are those of the files in the new place, now and at the next start.
        for _ in 0..2 {
            let weights = ResourceStore::new(&new).inventory().unwrap().weights;
            assert_eq!(weights.iter().map(|w| w.sha256.is_some()).collect::<Vec<_>>(), [true], "the weight stays verified");
            let profile = wb.config().engine.engines[0].clone();
            let record = environment_of(&profile);
            assert!(tuning::same_environment(profile.thread_policy.as_ref().unwrap().environment.as_ref().unwrap(), &record));
            assert_eq!(wb.config().engine.startup_benchmark_dismissed_signature, signature_of(&record));
            assert!(wb.begin_startup_benchmark(None).is_none(), "no benchmark is asked for again");
            drop(wb);
            world.0.lock().unwrap().clear();
            wb = start(&home, &world);
            world.serve(&mut wb);
        }

        // And back to the default place.
        assert_eq!(change(&mut wb, FolderChoice::Default, &files), FolderEnd::Switched { path: text(&old), left: None });
        assert!(!new.exists());
        assert_eq!(location::locate(&home.roots()).place, FolderPlace::Default);
        assert_eq!(tree(&old).len(), before.len());
        world.serve(&mut wb);
        assert!(wb.begin_startup_benchmark(None).is_none());
    }
}

#[test]
fn a_move_that_fails_at_any_step_leaves_one_folder_with_its_engine() {
    for fail_at in 1.. {
        let (home, world) = (Home::new(), World::default());
        let mut wb = with_engine(&home, &world);
        let old = home.roots().default_resources();
        let mine = old.join("games/MyGames/mine.sgf");
        put(&mine, "(;SZ[19];B[pd])");
        open(&mut wb, &mine);
        let paused = fail_at % 2 == 0;
        if paused {
            // Opening a record goes on analysing.
            wb.toggle_analysis().unwrap();
        }
        let before = tree(&old);
        let choice = new_in(&home);
        let new = home.at("disk").join(FOLDER_NAME);
        let files = Fake { fail_at: Some(fail_at), ..across(&home) };
        let end = change(&mut wb, choice, &files);
        let sent = world.serve(&mut wb);
        let step = files.refused.borrow().clone();
        assert_eq!(analyses(&sent), !paused, "after {step}: {sent:?}");
        let outcome = wb.view(true).folder.outcome.unwrap();
        let used = match end {
            FolderEnd::Switched { .. } => &new,
            FolderEnd::Refused { .. } => &old,
            other => panic!("{other:?} after {step}"),
        };
        assert_eq!(world.running(), [text(&used.join("engines/katago"))], "after {step}");
        assert_eq!(wb.document().path.as_deref(), Some(text(&used.join("games/MyGames/mine.sgf")).as_str()), "after {step}");
        assert_eq!(location::locate(&home.roots()).folder, *used, "after {step}");
        let whole = tree(used);
        assert!(before.iter().all(|(name, content)| whole.get(name) == Some(content)), "after {step}");
        assert!(outcome.remaining.is_empty() || outcome.again, "what stays is tried again after {step}");
        if step.is_empty() {
            assert!(fail_at > 30 && !old.exists());
            return;
        }
        // The next start sees to what is left.
        drop(wb);
        resume(&home);
        let one = if *used == new { &old } else { &new };
        assert!(!one.exists(), "after {step}");
        assert_eq!(tree(used), before, "after {step}");
    }
}

/// What the program's start does with an unfinished move.
fn resume(home: &Home) -> Option<moving::Resumed> {
    let roots = home.roots();
    moving::resume(&roots.local_data, &location::locate(&roots), Some(&roots.storage().config_file), &SystemFiles)
}

#[test]
fn a_game_saved_into_the_new_place_stays_when_the_move_is_cancelled() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let source = home.roots().default_resources().join("games/mine.sgf");
    put(&source, "(;SZ[19];B[pd])");
    open(&mut wb, &source);
    let before = tree(&home.roots().default_resources());
    let planned = { let choice = new_in(&home); plan(&mut wb, choice).unwrap() };
    let id = wb.begin_folder_switch(planned.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    wb.edit(EditCommand::Pass).unwrap();
    let files = across(&home);
    let ready = job.run(&files, &mut |_, _| {});
    let copied = home.at("disk").join(FOLDER_NAME).join("games/mine.sgf");
    let save = wb.begin_save(&text(&copied), "test");
    let (ticket, saved) = (save.ticket, save.text.clone());
    let result = save.write(&wb.folder_guard());
    assert_eq!(result, Ok(()));
    wb.complete_save(ticket, result);
    assert!(wb.cancel_folder_switch());
    if let Some(cleanup) = wb.complete_folder_switch(id, ready, &files) {
        let cleaned = cleanup.run(&files, &mut |_, _| {});
        wb.complete_folder_cleanup(cleaned);
    }
    assert_eq!(fs::read_to_string(&copied).ok(), Some(saved), "the save the user was told of");
    let outcome = wb.view(true).folder.outcome.unwrap();
    assert_eq!((outcome.end, outcome.kept, outcome.remaining, outcome.again), (FolderEnd::Cancelled, vec![text(&copied)], vec![], false));
    let there = tree(&home.at("disk").join(FOLDER_NAME));
    assert_eq!(there.into_keys().collect::<Vec<_>>(), ["games", "games/mine.sgf"].map(PathBuf::from), "nothing of the copy is left");
    assert_eq!(tree(&home.roots().default_resources()), before);
}

/// The same where only the games are copied, into a folder that is there already.
#[test]
fn a_game_saved_over_its_copy_stays_when_the_change_is_cancelled() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    put(old.join("games/a/mine.sgf"), "mine");
    put(old.join("games/b/other.sgf"), "other");
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    fs::File::options().append(true).open(old.join("games/a/mine.sgf")).unwrap().set_modified(earlier).unwrap();
    let new = marked(home.at("disk/engines"));
    let planned = plan(&mut wb, existing(&new)).unwrap();
    let id = wb.begin_folder_switch(planned.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let ready = job.run(&SystemFiles, &mut |_, _| {});
    // As long as before, like a game with one move changed.
    put(new.join("games/a/mine.sgf"), "MINE");
    assert!(wb.cancel_folder_switch());
    assert!(wb.complete_folder_switch(id, ready, &SystemFiles).is_none());
    let outcome = wb.view(true).folder.outcome.unwrap();
    assert_eq!((outcome.end, outcome.kept, outcome.remaining), (FolderEnd::Cancelled, vec![text(&new.join("games/a/mine.sgf"))], vec![]));
    assert_eq!(fs::read_to_string(new.join("games/a/mine.sgf")).unwrap(), "MINE");
    assert!(!new.join("games/b").exists());
}

#[cfg(unix)]
#[test]
fn the_folder_a_link_points_to_can_be_chosen_and_then_moved() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let (old, real) = (home.roots().default_resources(), home.at("real"));
    fs::rename(&old, &real).unwrap();
    std::os::unix::fs::symlink(&real, &old).unwrap();
    assert_eq!(plan(&mut wb, new_in(&home)), Err(FolderRefusal::FolderIsLink { target: text(&real) }));
    // Nothing else of it can be chosen, and not the link again.
    for (path, refusal) in [(&old, PlaceRefusal::Current), (&real.join("engines"), PlaceRefusal::InsideCurrent)] {
        put(real.join("engines").join(MARKER), "");
        assert_eq!(plan(&mut wb, existing(path)), Err(FolderRefusal::Place { refusal, path: text(path) }));
        fs::remove_file(real.join("engines").join(MARKER)).unwrap();
    }
    let mine = old.join("games/MyGames/mine.sgf");
    put(&mine, "(;SZ[19];B[pd])");
    open(&mut wb, &mine);
    world.serve(&mut wb);
    let before = tree(&real);

    let chosen = plan(&mut wb, existing(&real)).unwrap();
    assert!(chosen.existing && !chosen.moves && !chosen.default, "{chosen:?}");
    assert_eq!((chosen.games, chosen.needed, chosen.missing_engines.len()), (0, 0, 0));
    let end = change(&mut wb, existing(&real), &SystemFiles);
    assert_eq!(end, FolderEnd::Switched { path: text(&real), left: None });
    assert_eq!(tree(&real), before, "no game is copied to itself");
    assert_eq!(fs::read_link(&old).unwrap(), real);
    assert_eq!(wb.document().path.as_deref(), Some(text(&real.join("games/MyGames/mine.sgf")).as_str()));
    assert_eq!(wb.view(true).recent_files, [text(&real.join("games/MyGames/mine.sgf"))]);
    world.serve(&mut wb);
    assert_eq!(world.running(), [text(&real.join("engines/katago"))]);
    let found = location::locate(&home.roots());
    assert_eq!((found.place, found.folder, found.left), (FolderPlace::Chosen, real.clone(), vec![]));
    // It is the folder in use like any other now.
    assert_eq!(plan(&mut wb, existing(&real)), Err(FolderRefusal::Place { refusal: PlaceRefusal::Current, path: text(&real) }));

    let new = home.at("disk").join(FOLDER_NAME);
    let choice = new_in(&home);
    assert_eq!(change(&mut wb, choice, &across(&home)), FolderEnd::Switched { path: text(&new), left: None });
    assert!(!real.exists());
    assert_eq!(tree(&new), before);
    assert_eq!(fs::read_link(&old).unwrap(), real);
}

#[test]
fn a_move_can_be_stopped_until_the_new_folder_is_in_use() {
    let stops = ["while copying", "when the copy is whole", "by closing the program"];
    for (stop, paused) in stops.into_iter().flat_map(|stop| [(stop, false), (stop, true)]) {
        let (home, world) = (Home::new(), World::default());
        let mut wb = with_engine(&home, &world);
        if paused {
            wb.toggle_analysis().unwrap();
        }
        let old = home.roots().default_resources();
        let before = tree(&old);
        let planned = { let choice = new_in(&home); plan(&mut wb, choice).unwrap() };
        assert!(planned.moves && !planned.existing);
        let id = wb.begin_folder_switch(planned.id).unwrap();
        let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
        assert!(world.running().is_empty());
        let files = across(&home);
        let wb_cell = std::cell::RefCell::new(&mut wb);
        let ready = job.run(&files, &mut |done, total| {
            let mut wb = wb_cell.borrow_mut();
            wb.folder_progress(id, done, total);
            let view = wb.view(true).folder.task.unwrap();
            if done > 0 && view.phase == FolderPhase::Moving {
                match stop {
                    "while copying" => assert!(wb.cancel_folder_switch()),
                    "by closing the program" => {
                        assert_eq!(wb.folder_exit(false), FolderExit::Ask);
                        assert_eq!(wb.folder_exit(false), FolderExit::Ask, "nothing stops before the answer");
                        assert_eq!(wb.folder_exit(true), FolderExit::Wait);
                    }
                    _ => {}
                }
            }
        });
        if stop == "when the copy is whole" {
            assert!(wb.cancel_folder_switch());
        }
        if let Some(cleanup) = wb.complete_folder_switch(id, ready, &files) {
            assert!(world.running().is_empty(), "the engines wait until the copy is gone");
            let cleaned = cleanup.run(&files, &mut |_, _| {});
            wb.complete_folder_cleanup(cleaned);
        }
        let sent = world.serve(&mut wb);
        assert_eq!(analyses(&sent), !paused, "{stop}: {sent:?}");
        let view = wb.view(true).folder;
        assert!(view.task.is_none());
        let outcome = view.outcome.unwrap();
        assert_eq!((outcome.end, outcome.remaining, outcome.again), (FolderEnd::Cancelled, vec![], false), "{stop}");
        assert_eq!(wb.folder_exit(false), FolderExit::Free);
        assert_eq!(fs::read_dir(home.at("disk")).unwrap().count(), 0, "nothing stays there {stop}");
        assert_eq!(tree(&old), before);
        assert_eq!(world.running(), [text(&old.join("engines/katago"))]);
    }
}

#[test]
fn the_new_folder_is_used_while_the_old_one_is_removed() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    let planned = { let choice = new_in(&home); plan(&mut wb, choice).unwrap() };
    let new = home.at("disk").join(FOLDER_NAME);
    let id = wb.begin_folder_switch(planned.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let files = across(&home);
    let ready = job.run(&files, &mut |_, _| {});
    let cleanup = wb.complete_folder_switch(id, ready, &files).unwrap();
    world.serve(&mut wb);
    assert_eq!(wb.view(true).folder.task.unwrap().phase, FolderPhase::Removing);
    assert_eq!(world.running(), [text(&new.join("engines/katago"))]);
    assert_eq!(command(&mut wb, Command::OpenGamesFolder), None);
    assert!(wb.folder_guard().is_usable());
    let other = Other::start(&home.roots().local_data);
    assert!(!other.2, "another process waits for the end");
    other.end();
    assert!(!wb.cancel_folder_switch(), "this cannot be taken back");
    // Closing the program stops the removal; the next start goes on.
    assert_eq!(wb.folder_exit(false), FolderExit::Wait);
    let cleaned = cleanup.run(&files, &mut |_, _| {});
    wb.complete_folder_cleanup(cleaned);
    assert_eq!(wb.folder_exit(false), FolderExit::Free);
    assert!(old.join("engines/katago").exists());
    assert_eq!(location::locate(&home.roots()).left, [old.clone()]);
    drop(wb);
    let resumed = resume(&home).unwrap();
    assert!(!old.exists());
    let mut wb = start(&home, &world);
    wb.report_folder_move(resumed);
    let outcome = wb.view(true).folder.outcome.unwrap();
    assert_eq!((outcome.end, outcome.again), (FolderEnd::Switched { path: text(&new), left: None }, false));
}

#[test]
fn what_keeps_a_folder_from_moving_is_said_before_anything_changes() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    put(old.join("engines/gtp.cfg"), &format!("homeDataDir = {}", old.display()));
    put(old.join("java-import/configs/a.cfg"), "shared");
    let (before, choice) = (tree(&old), new_in(&home));
    let size: u64 = before.values().flatten().map(|content| content.len() as u64).sum();
    let with = |wb: &mut Workbench, files: &Fake| {
        let planned = wb.begin_folder_plan(choice.clone())?.run_with(files);
        wb.complete_folder_plan(planned)
    };
    let fits = Fake { free: Some(size), ..across(&home) };
    let view = with(&mut wb, &fits).unwrap();
    assert_eq!((view.needed, view.free, view.moves), (size, Some(size), true));
    assert_eq!(view.old_paths, [text(&old.join("engines/gtp.cfg"))]);
    let full = Fake { free: Some(size - 1), ..across(&home) };
    let no_space = FolderRefusal::NoSpace { needed: size, free: size - 1 };
    assert_eq!(with(&mut wb, &full), Err(no_space.clone()));
    // The disk filled up while the user read the question.
    let id = wb.begin_folder_switch(view.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let ready = job.run(&full, &mut |_, _| {});
    assert!(wb.complete_folder_switch(id, ready, &full).is_none());
    assert_eq!(wb.view(true).folder.outcome.unwrap().end, FolderEnd::Refused { refusal: no_space });
    assert!(full.log.borrow().is_empty());
    world.serve(&mut wb);

    fs::hard_link(old.join("java-import/configs/a.cfg"), old.join("java-import/configs/b.cfg")).unwrap();
    assert_eq!(with(&mut wb, &Fake { one_name: true, ..across(&home) }), Err(FolderRefusal::NoHardLinks));
    fs::remove_file(old.join("java-import/configs/b.cfg")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/", old.join("root")).unwrap();
        assert_eq!(with(&mut wb, &fits), Err(FolderRefusal::LinksInside { paths: vec![text(&old.join("root"))] }));
        fs::remove_file(old.join("root")).unwrap();
        // The folder itself is a link: the user chooses what it points to.
        let real = home.at("real");
        fs::rename(&old, &real).unwrap();
        std::os::unix::fs::symlink(&real, &old).unwrap();
        assert_eq!(with(&mut wb, &fits), Err(FolderRefusal::FolderIsLink { target: text(&real) }));
        fs::remove_file(&old).unwrap();
        fs::rename(&real, &old).unwrap();
    }
    assert_eq!(tree(&old), before);
    assert_eq!(fs::read_dir(home.at("disk")).unwrap().count(), 0);
    assert_eq!(world.running(), [text(&old.join("engines/katago"))]);
    assert_eq!(location::locate(&home.roots()).place, FolderPlace::Default);
}

/// The disk of the folder in use goes after the user confirmed.
#[test]
fn a_folder_that_went_after_the_question_is_not_left() {
    for moves in [true, false] {
        let (home, world) = (Home::new(), World::default());
        let used = home.at("usb/engines");
        install(&used);
        put(used.join("games/a.sgf"), "a");
        location::write(&home.roots().local_data, Some(&used), &[], false, &SystemFiles).unwrap();
        let mut wb = start(&home, &world);
        let other = home.at("disk/other");
        install(&other);
        let (choice, there) = (if moves { new_in(&home) } else { existing(&other) }, tree(&home.at("disk")));
        for when in ["before the change", "while it runs"] {
            let planned = plan(&mut wb, choice.clone()).unwrap();
            assert_eq!(planned.moves, moves);
            let id = wb.begin_folder_switch(planned.id).unwrap();
            let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
            let mut away = when == "before the change";
            if away {
                fs::rename(home.at("usb"), home.at("unplugged")).unwrap();
            }
            let ready = job.run(&across(&home), &mut |_, _| {
                if !std::mem::replace(&mut away, true) {
                    fs::rename(home.at("usb"), home.at("unplugged")).unwrap();
                }
            });
            if let Some(cleanup) = wb.complete_folder_switch(id, ready, &across(&home)) {
                let cleaned = cleanup.run(&across(&home), &mut |_, _| {});
                wb.complete_folder_cleanup(cleaned);
            }
            let view = wb.view(true).folder;
            let end = view.outcome.unwrap().end;
            assert_eq!(end, FolderEnd::Refused { refusal: FolderRefusal::SourceGone { path: text(&used) } }, "{when}");
            assert_eq!(view.problem, Some(FolderProblem::Missing));
            assert_eq!((view.place, view.path), (FolderPlace::Chosen, Some(text(&used))));
            assert_eq!(tree(&home.at("disk")), there, "{when}");
            fs::rename(home.at("unplugged"), home.at("usb")).unwrap();
            let retried = wb.begin_folder_retry().unwrap().run();
            wb.complete_folder_retry(retried);
            assert_eq!(location::locate(&home.roots()).folder, used);
            assert!(wb.folder_guard().is_usable());
        }
    }
}

/// What a move could not remove from the default place is no folder to go back to.
#[test]
fn the_rest_of_a_moved_folder_does_not_take_over_from_the_whole_one() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    let choice = new_in(&home);
    assert!(matches!(change(&mut wb, choice, &across(&home)), FolderEnd::Switched { .. }));
    put(old.join("games/late.sgf"), "late");
    let taken = PlaceRefusal::Taken { path: text(&old) };
    assert_eq!(plan(&mut wb, FolderChoice::Default), Err(FolderRefusal::Place { refusal: taken, path: text(&old) }));
    fs::remove_file(old.join("games/late.sgf")).unwrap();
    assert!(matches!(change(&mut wb, FolderChoice::Default, &across(&home)), FolderEnd::Switched { left: None, .. }));
    assert!(old.join("engines/katago").is_file() && !home.at("disk").join(FOLDER_NAME).exists());
}

/// Choosing another folder needs room for the games it has not.
#[test]
fn the_games_to_copy_need_their_space() {
    let (home, world) = (Home::new(), World::default());
    let mut wb = with_engine(&home, &world);
    let old = home.roots().default_resources();
    for (file, text) in [("a.sgf", "12345"), ("b.sgf", "1234567")] {
        put(old.join("games").join(file), text);
    }
    let new = marked(home.at("disk/engines"));
    put(new.join("games/a.sgf"), "12345");
    let there = tree(&new);
    let with = |wb: &mut Workbench, free| {
        let planned = wb.begin_folder_plan(existing(&new))?.run_with(&Fake { free: Some(free), ..Fake::default() });
        wb.complete_folder_plan(planned)
    };
    assert_eq!(with(&mut wb, 6), Err(FolderRefusal::NoSpace { needed: 7, free: 6 }));
    let view = with(&mut wb, 7).unwrap();
    assert_eq!((view.needed, view.free, view.games), (7, Some(7), 2));
    let id = wb.begin_folder_switch(view.id).unwrap();
    let FolderStep::Run(job) = wb.folder_step(id) else { panic!("it runs") };
    let ready = job.run(&Fake { free: Some(6), ..Fake::default() }, &mut |_, _| {});
    assert!(wb.complete_folder_switch(id, ready, &SystemFiles).is_none());
    assert_eq!(tree(&new), there);
    assert_eq!(location::locate(&home.roots()).place, FolderPlace::Default);
}
