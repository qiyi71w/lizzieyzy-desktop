//! The first-use guide's (初始化设置) progress through the public `Workbench`: a first use starts
//! it, settings written before the guide existed count as finished, and the step reached is kept
//! across starts.

use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::settings::{Onboarding, OnboardingSource, OnboardingStep, Storage};
use lizzie_core::workbench::Workbench;

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in this test"))
    }
}

fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

fn start(dir: &std::path::Path) -> Workbench {
    Workbench::new(storage(dir), None, Box::new(NoEngines), Vec::new())
}

#[test]
fn a_first_use_starts_the_guide_and_its_step_is_kept_across_starts() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = start(dir.path());
    assert_eq!(wb.view(false).settings.onboarding, Onboarding::InProgress { step: OnboardingStep::Welcome, import: None });
    // Any other write (here the language) creates the settings file with the guide still running.
    wb.set_language(lizzie_core::settings::Language::EnUs).unwrap();
    drop(wb);
    let mut wb = start(dir.path());
    assert_eq!(wb.view(false).settings.onboarding, Onboarding::InProgress { step: OnboardingStep::Welcome, import: None });
    let at_rules = Onboarding::InProgress { step: OnboardingStep::Rules, import: Some(OnboardingSource::Fresh) };
    assert!(wb.set_onboarding(at_rules).unwrap());
    assert!(!wb.set_onboarding(at_rules).unwrap(), "the same progress changes nothing");
    drop(wb);
    assert_eq!(start(dir.path()).view(false).settings.onboarding, at_rules);
}

#[test]
fn previous_boolean_choices_resume_the_same_path_and_a_changed_choice_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let file = storage(dir.path()).config_file;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    for (choice, step, source) in [(false, "Engine", "Fresh"), (true, "Import", "Full")] {
        let progress = serde_json::json!({"state":"InProgress", "step":step, "import":choice});
        std::fs::write(&file, serde_json::json!({"onboarding":progress}).to_string()).unwrap();
        let mut wb = start(dir.path());
        let resumed = serde_json::to_value(wb.view(false).settings.onboarding).unwrap();
        assert_eq!(resumed["step"], step);
        assert_eq!(resumed["import"], source);
    }
    let engines = serde_json::json!({"state":"InProgress", "step":"Import", "import":"Engines"});
    start(dir.path()).set_onboarding(serde_json::from_value(engines.clone()).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(start(dir.path()).view(false).settings.onboarding).unwrap(), engines);
}

#[test]
fn settings_without_the_guide_progress_count_as_finished() {
    let dir = tempfile::tempdir().unwrap();
    let config_file = storage(dir.path()).config_file;
    std::fs::create_dir_all(config_file.parent().unwrap()).unwrap();
    // A file an earlier version wrote, and one whose progress this version cannot read.
    for written in [r#"{"record": {"readKomi": false}}"#, r#"{"record": {"readKomi": false}, "onboarding": {"state": "Later"}}"#] {
        std::fs::write(&config_file, written).unwrap();
        let mut wb = start(dir.path());
        assert_eq!(wb.view(false).settings.onboarding, Onboarding::Completed, "{written}");
        assert!(!wb.view(false).settings.read_komi, "the rest of the settings still load");
    }
}

/// The reopened guide's language change: the step to reopen at survives the restart once, and the
/// finished guide stays finished.
#[test]
fn the_reopened_guide_comes_back_at_its_step_once_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = start(dir.path());
    wb.set_onboarding(Onboarding::Completed).unwrap();
    assert_eq!(wb.view(false).settings.onboarding_reopen, None);
    assert!(wb.set_onboarding_reopen(Some(OnboardingStep::Interface)).unwrap());
    drop(wb);
    let mut wb = start(dir.path());
    let s = wb.view(false).settings;
    assert_eq!((s.onboarding, s.onboarding_reopen), (Onboarding::Completed, Some(OnboardingStep::Interface)));
    // The guide opened: cleared, so the start after it opens none.
    assert!(wb.set_onboarding_reopen(None).unwrap());
    assert!(!wb.set_onboarding_reopen(None).unwrap(), "nothing left to clear");
    drop(wb);
    let mut wb = start(dir.path());
    let s = wb.view(false).settings;
    assert_eq!((s.onboarding, s.onboarding_reopen), (Onboarding::Completed, None));
}
