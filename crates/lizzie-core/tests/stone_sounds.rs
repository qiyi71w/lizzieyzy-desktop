//! 落子声 settings through the same committed settings/projection seam as the UI.
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::settings::{CustomStoneSound, Storage, StoneSoundSettings};
use lizzie_core::stone_sound;
use lizzie_core::workbench::{Workbench, SETTINGS_SAVE_FAILED};

struct NoEngine;
impl Launcher for NoEngine {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("not started"))
    }
}
fn storage(root: &std::path::Path) -> Storage {
    Storage::in_dirs(&root.join("config"), &root.join("data"))
}
fn workbench(root: &std::path::Path) -> Workbench {
    Workbench::new(storage(root), Some("zh-CN"), Box::new(NoEngine), Vec::new())
}
/// A minimal RIFF WAVE file: enough for the accepted-format check.
fn wav(tag: u8) -> Vec<u8> {
    let mut bytes = b"RIFF\x24\0\0\0WAVEfmt ".to_vec();
    bytes.push(tag);
    bytes
}
fn custom(path: &std::path::Path, name: &str) -> Option<CustomStoneSound> {
    Some(CustomStoneSound { path: path.to_string_lossy().into_owned(), name: name.into() })
}
fn sounds_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(stone_sound::sounds_dir(&storage(root)))
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    files
}

#[test]
fn imported_files_are_kept_as_copies_and_released_when_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("my click.wav");
    std::fs::write(&outside, wav(1)).unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(true).settings.stone_sounds, StoneSoundSettings::default());

    let draft = StoneSoundSettings { volume: 40, stone: custom(&outside, "my click.wav"), ..Default::default() };
    assert!(wb.set_stone_sounds(draft).unwrap());
    let saved = wb.view(false).settings.stone_sounds;
    let kept = saved.stone.clone().unwrap();
    assert_eq!((saved.volume, kept.name.as_str()), (40, "my click.wav"));
    assert_eq!(sounds_files(dir.path()), vec![std::path::PathBuf::from(&kept.path)]);
    assert_eq!(std::fs::read(&kept.path).unwrap(), wav(1));

    // The copy, not the chosen file, is what the settings keep across a restart.
    std::fs::remove_file(&outside).unwrap();
    let mut reopened = workbench(dir.path());
    assert_eq!(reopened.view(true).settings.stone_sounds, saved);
    // Saving the same settings again changes nothing.
    assert!(!reopened.set_stone_sounds(saved.clone()).unwrap());

    // Another file in its place: the old copy goes, the new one is kept.
    let other = dir.path().join("other.wav");
    std::fs::write(&other, wav(2)).unwrap();
    reopened.set_stone_sounds(StoneSoundSettings { stone: custom(&other, "other.wav"), ..saved.clone() }).unwrap();
    let replaced = reopened.view(false).settings.stone_sounds.stone.unwrap();
    assert_eq!(sounds_files(dir.path()), vec![std::path::PathBuf::from(&replaced.path)]);

    // 恢复默认 for the slot leaves no copy behind.
    reopened.set_stone_sounds(StoneSoundSettings { stone: None, ..saved }).unwrap();
    assert!(sounds_files(dir.path()).is_empty());
}

#[test]
fn a_slot_whose_copy_went_missing_still_saves_with_other_changes() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("a.wav");
    std::fs::write(&outside, wav(1)).unwrap();
    let mut wb = workbench(dir.path());
    wb.set_stone_sounds(StoneSoundSettings { dead_stone: custom(&outside, "a.wav"), ..Default::default() }).unwrap();
    let saved = wb.view(false).settings.stone_sounds;
    std::fs::remove_file(&saved.dead_stone.as_ref().unwrap().path).unwrap();

    assert!(wb.set_stone_sounds(StoneSoundSettings { volume: 70, ..saved.clone() }).unwrap());
    let now = wb.view(false).settings.stone_sounds;
    assert_eq!((now.volume, now.dead_stone), (70, saved.dead_stone));
}

#[test]
fn unusable_files_and_volumes_leave_the_settings_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let ogg = dir.path().join("click.ogg");
    std::fs::write(&ogg, b"OggS\0\x02 not accepted").unwrap();
    let good = dir.path().join("good.wav");
    std::fs::write(&good, wav(3)).unwrap();
    let mut wb = workbench(dir.path());

    let draft = StoneSoundSettings {
        stone: custom(&good, "good.wav"),
        dead_stone_more: custom(&ogg, "click.ogg"),
        ..Default::default()
    };
    let error = wb.set_stone_sounds(draft).unwrap_err();
    assert_eq!(error.message, format!("{}\n{}", stone_sound::SAVE_FAILED, ogg.display()));
    assert_eq!(wb.view(false).settings.stone_sounds, StoneSoundSettings::default());
    // The copy made for the accepted slot went with the refused change.
    assert!(sounds_files(dir.path()).is_empty());
    assert!(!stone_sound::sounds_dir(&storage(dir.path())).exists());

    assert!(wb.set_stone_sounds(StoneSoundSettings { volume: 101, ..Default::default() }).is_err());
    assert_eq!(wb.view(false).settings.stone_sounds.volume, 100);
}

#[test]
fn reading_accepts_wav_and_mp3_up_to_the_size_limit() {
    let dir = tempfile::tempdir().unwrap();
    let wav_file = dir.path().join("a.wav");
    std::fs::write(&wav_file, wav(1)).unwrap();
    assert_eq!(stone_sound::read(&wav_file).unwrap().1, stone_sound::SoundFormat::Wav);
    let mp3 = dir.path().join("a.mp3");
    std::fs::write(&mp3, b"ID3\x04\0\0\0\0\0\0").unwrap();
    assert_eq!(stone_sound::read(&mp3).unwrap().1, stone_sound::SoundFormat::Mp3);

    let large = dir.path().join("large.wav");
    let mut bytes = wav(1);
    bytes.resize(stone_sound::MAX_BYTES as usize + 1, 0);
    std::fs::write(&large, bytes).unwrap();
    assert_eq!(stone_sound::read(&large).unwrap_err().message, stone_sound::TOO_LARGE);
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "not audio").unwrap();
    assert_eq!(stone_sound::read(&text).unwrap_err().message, stone_sound::UNSUPPORTED);
    assert_eq!(stone_sound::read(&dir.path().join("missing.wav")).unwrap_err().message, stone_sound::UNREADABLE);
}

/// A pipe named like a sound file is refused at once instead of blocking the reader (which holds
/// the workbench while a choice is saved).
#[cfg(unix)]
#[test]
fn a_pipe_named_like_a_sound_file_is_refused_without_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("pipe.wav");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(stone_sound::read(&pipe).map(|_| ()).map_err(|e| e.message)));
    let outcome = result.recv_timeout(std::time::Duration::from_secs(5)).expect("reading a pipe blocked");
    assert_eq!(outcome, Err(stone_sound::UNREADABLE.to_string()));
}

#[test]
fn files_the_user_put_in_the_sounds_folder_are_copied_and_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let sounds = stone_sound::sounds_dir(&storage(dir.path()));
    std::fs::create_dir_all(&sounds).unwrap();
    let mine = sounds.join("mine.wav");
    let other = sounds.join("other.wav");
    std::fs::write(&mine, wav(1)).unwrap();
    std::fs::write(&other, wav(2)).unwrap();
    let mut wb = workbench(dir.path());

    wb.set_stone_sounds(StoneSoundSettings { stone: custom(&mine, "mine.wav"), ..Default::default() }).unwrap();
    let kept = wb.view(false).settings.stone_sounds.stone.unwrap();
    assert_ne!(std::path::PathBuf::from(&kept.path), mine, "the settings name a copy of their own");
    wb.set_stone_sounds(StoneSoundSettings::default()).unwrap();
    assert!(mine.is_file() && other.is_file(), "the user's files stay");
    assert!(!std::path::Path::new(&kept.path).exists(), "the copy no settings name is removed");
}

#[test]
fn choosing_the_original_again_repairs_a_damaged_copy() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("a.wav");
    std::fs::write(&outside, wav(1)).unwrap();
    let mut wb = workbench(dir.path());
    wb.set_stone_sounds(StoneSoundSettings { stone: custom(&outside, "a.wav"), ..Default::default() }).unwrap();
    let copy = wb.view(false).settings.stone_sounds.stone.unwrap().path;
    std::fs::write(&copy, b"damaged").unwrap();

    wb.set_stone_sounds(StoneSoundSettings { stone: custom(&outside, "a.wav"), ..Default::default() }).unwrap();
    assert_eq!(wb.view(false).settings.stone_sounds.stone.unwrap().path, copy);
    assert_eq!(std::fs::read(&copy).unwrap(), wav(1));
}

#[test]
fn a_copy_that_cannot_be_written_is_a_settings_folder_problem() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("a.wav");
    std::fs::write(&outside, wav(1)).unwrap();
    let mut wb = workbench(dir.path());
    // A file where the sounds folder belongs: the folder cannot be made.
    let sounds = stone_sound::sounds_dir(&storage(dir.path()));
    std::fs::create_dir_all(sounds.parent().unwrap()).unwrap();
    std::fs::write(&sounds, b"in the way").unwrap();

    let error = wb.set_stone_sounds(StoneSoundSettings { stone: custom(&outside, "a.wav"), ..Default::default() }).unwrap_err();
    assert!(error.message.starts_with(&format!("{SETTINGS_SAVE_FAILED}\n")), "{}", error.message);
    assert_eq!(wb.view(false).settings.stone_sounds, StoneSoundSettings::default());
}
