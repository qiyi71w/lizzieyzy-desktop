//! 诊断与日志 through the workbench commands the dialog sends (`SetLogging`, `SetFullTrace`).
use lizzie_core::diagnostics::{DiagnosticModule, Diagnostics, LoggingSettings, TraceScope};
use lizzie_core::diagnostics::journal::{read, Channel, Event, Operation, ResultCode, SyncStep};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::Workbench;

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

// These tests inspect sealed files, not the shutdown latency of a busy machine.
fn seal(diagnostics: &Diagnostics) {
    diagnostics.close();
    assert!(diagnostics.flush());
}

fn events(root: &std::path::Path, channel: Channel) -> Vec<Event> {
    read(&storage(root).logs_dir, channel).unwrap().flat_map(|s| s.unwrap().records).map(|r| r.event).collect()
}

#[test]
fn switches_take_effect_at_once_and_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(false).settings.logging, LoggingSettings::default());
    let only_gtp = LoggingSettings { diagnostic_modules: vec![DiagnosticModule::GtpSummary], ..LoggingSettings::default() };
    assert!(wb.set_logging(only_gtp.clone()).unwrap());
    wb.diagnostics().sync(SyncStep::Confirmed);
    wb.diagnostics().engine_event(1, 1, Event::Waiting);
    assert!(wb.set_logging(LoggingSettings { diagnostics_enabled: false, ..only_gtp.clone() }).unwrap());
    wb.diagnostics().engine_event(1, 2, Event::Waiting);
    seal(wb.diagnostics());
    let daily = events(dir.path(), Channel::Daily);
    assert!(matches!(&daily[..], [
        Event::Settings { enabled: true, .. },
        Event::Settings { enabled: true, engine: false, gtp: true, board: false, network: false },
        Event::Waiting,
        Event::Settings { enabled: false, .. },
    ]), "{daily:?}");
    drop(wb);
    let mut reopened = workbench(dir.path());
    assert_eq!(reopened.view(false).settings.logging, LoggingSettings { diagnostics_enabled: false, ..only_gtp });
    assert!(!reopened.diagnostics().records(DiagnosticModule::GtpSummary));
}

#[test]
fn choosing_scopes_records_nothing_until_a_session_starts_and_a_restart_does_not_resume_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let scopes = vec![TraceScope::ReadBoardYike, TraceScope::NetworkWebSocket];
    wb.set_logging(LoggingSettings { preferred_full_trace_scopes: scopes.clone(), ..LoggingSettings::default() }).unwrap();
    wb.diagnostics().socket_frame(true);
    assert!(events(dir.path(), Channel::NetworkTrace).is_empty());
    assert!(wb.view(false).full_trace.is_empty());

    assert!(wb.set_full_trace(true, Some(scopes.clone())).unwrap());
    assert_eq!(wb.view(false).full_trace, scopes);
    // The running session keeps its scopes; only the preference changes.
    assert!(!wb.set_full_trace(true, Some(vec![TraceScope::EngineGtp])).unwrap());
    wb.set_logging(LoggingSettings { preferred_full_trace_scopes: vec![TraceScope::EngineGtp], ..LoggingSettings::default() }).unwrap();
    assert_eq!(wb.view(false).full_trace, scopes);
    wb.diagnostics().socket_frame(false);
    wb.diagnostics().sync(SyncStep::Confirmed);
    assert!(!storage(dir.path()).logs_dir.join("network-trace.log").exists());
    assert!(wb.set_full_trace(false, None).unwrap());
    wb.diagnostics().socket_frame(true);
    seal(wb.diagnostics());
    assert_eq!(events(dir.path(), Channel::NetworkTrace), [Event::SocketFrame { sent: false }]);
    assert_eq!(events(dir.path(), Channel::BoardTrace), [Event::Sync(SyncStep::Confirmed)]);

    drop(wb);
    let mut reopened = workbench(dir.path());
    let view = reopened.view(false);
    assert!(view.full_trace.is_empty());
    assert_eq!(view.settings.logging.preferred_full_trace_scopes, [TraceScope::EngineGtp]);
}

#[test]
fn starting_without_a_choice_uses_the_saved_preference_and_none_chosen_means_all() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_logging(LoggingSettings { preferred_full_trace_scopes: vec![TraceScope::EngineGtp], ..LoggingSettings::default() }).unwrap();
    wb.set_full_trace(true, None).unwrap();
    assert_eq!(wb.view(false).full_trace, [TraceScope::EngineGtp]);
    wb.set_full_trace(false, None).unwrap();
    wb.set_full_trace(true, Some(Vec::new())).unwrap();
    assert_eq!(wb.view(false).full_trace, TraceScope::ALL);
    assert_eq!(wb.view(false).settings.logging.preferred_full_trace_scopes, TraceScope::ALL);
}

#[test]
fn network_failures_are_written_even_with_diagnostics_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_logging(LoggingSettings { diagnostics_enabled: false, ..LoggingSettings::default() }).unwrap();
    wb.diagnostics().network(Operation::Authentication, ResultCode::Ok, 5);
    wb.diagnostics().network(Operation::Authentication, ResultCode::Denied, 7);
    seal(wb.diagnostics());
    let daily = events(dir.path(), Channel::Daily);
    assert!(matches!(&daily[..], [
        Event::Settings { enabled: true, .. }, Event::Settings { enabled: false, .. },
        Event::NetworkFailure(ResultCode::Denied),
    ]), "{daily:?}");
}

#[test]
fn a_new_session_prunes_old_and_excess_parts_only_in_its_own_channel() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let logs = storage(dir.path()).logs_dir.join("journal-v1");
    std::fs::create_dir_all(&logs).unwrap();
    let part = |prefix: &str, n: u64, age, size| {
        let day = chrono::Local::now().date_naive() - chrono::Days::new(age);
        let path = logs.join(format!("{prefix}.{day}.{n}.1.jsonl.gz"));
        std::fs::File::create(&path).unwrap().set_len(size).unwrap();
        path
    };
    let expired = part("network", 1, 30, 10);
    let excess = part("network", 2, 3, 60 << 20);
    let recent = part("network", 3, 2, 50 << 20);
    let other = part("board", 2, 3, 60 << 20);
    let daily = part("daily", 1, 3, 60 << 20);
    wb.set_full_trace(true, Some(vec![TraceScope::NetworkWebSocket])).unwrap();
    wb.diagnostics().socket_frame(true);
    seal(wb.diagnostics());
    assert!(!expired.exists() && !excess.exists());
    assert!(recent.exists() && other.exists() && daily.exists());
}

#[test]
fn a_new_run_reads_valid_rows_before_a_damaged_tail_and_respects_the_saved_switches() {
    use lizzie_core::diagnostics::journal::{read, Channel, Event, Stage};
    use std::io::{Seek, SeekFrom, Write};
    let root = tempfile::tempdir().unwrap();
    let logs = root.path();
    let old = logs.join("engine-trace.log");
    std::fs::write(&old, "legacy-private").unwrap();
    let first = Diagnostics::new(logs.into());
    first.engine_event(1, 0, Event::Engine(Stage::Start));
    seal(&first);
    let file = std::fs::read_dir(logs.join("journal-v1")).unwrap().map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|ext| ext == "jsonl")).unwrap();
    let mut f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    f.seek(SeekFrom::End(-5)).unwrap();
    f.write_all(b"{\"event\":\"private-tail").unwrap();
    drop(f);
    let next = Diagnostics::new(logs.into());
    next.apply(&LoggingSettings { diagnostics_enabled: false, ..Default::default() });
    next.engine_event(2, 0, Event::Engine(Stage::Start));
    next.start_full_trace(&[TraceScope::EngineGtp]).unwrap();
    next.engine_event(2, 0, Event::Stderr { bytes: 30 });
    next.stop_full_trace();
    next.engine_event(2, 0, Event::Stderr { bytes: 42 });
    seal(&next);
    let daily = read(logs, Channel::Daily).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(daily.len(), 1);
    assert!(daily[0].incomplete);
    assert_eq!(daily[0].records.len(), 1);
    assert_eq!(daily[0].records[0].event, Event::Engine(Stage::Start));
    let trace = read(logs, Channel::EngineTrace).unwrap().next().unwrap().unwrap();
    assert!(!trace.incomplete);
    assert_eq!(trace.records.len(), 1);
    assert_eq!(trace.records[0].event, Event::Stderr { bytes: 30 });
    assert_eq!(std::fs::read_to_string(old).unwrap(), "legacy-private");
}
