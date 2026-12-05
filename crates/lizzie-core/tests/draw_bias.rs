//! 和棋归属 (draw bias) through the public `Workbench`: a session value held to −10…+10 that starts
//! at 0, belongs to no record (saving writes nothing of it, a new record keeps it) and is gone
//! after a restart.

use lizzie_core::api::{EditCommand, OpenSource};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::record::{GameType, GomokuRule, RecordFormat};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, Workbench};

const AP: &str = "LizzieYzy Next 2:test";

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines here"))
    }
}

fn workbench(dir: &std::path::Path) -> Workbench {
    Workbench::new(Storage::in_dirs(&dir.join("config"), &dir.join("data")), None, Box::new(NoEngines), Vec::new())
}

fn open(wb: &mut Workbench, text: &str) {
    let t = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    assert!(wb.complete_open(t, formats::parse(RecordFormat::Sgf, text).map(|r| (RecordFormat::Sgf, r))));
}

fn bias(wb: &mut Workbench) -> i8 {
    wb.view(false).draw_bias
}

#[test]
fn the_draw_bias_starts_at_0_and_stays_within_minus_10_and_10() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(bias(&mut wb), 0);
    assert!(wb.set_draw_bias(4));
    assert_eq!(bias(&mut wb), 4);
    assert!(!wb.set_draw_bias(4), "the same value changes nothing");
    assert!(wb.set_draw_bias(-4));
    assert_eq!(bias(&mut wb), -4);
    for (asked, held) in [(11, 10), (i32::MAX, 10), (-11, -10), (i32::MIN, -10), (10, 10), (-10, -10), (0, 0)] {
        wb.set_draw_bias(asked);
        assert_eq!(bias(&mut wb), held, "{asked}");
    }
}

#[test]
fn the_draw_bias_is_not_part_of_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open(&mut wb, "(;GM[4]RU[Gomoku Renju]SZ[15];B[hh];W[hi])");
    let before = wb.view(false).document;
    let text = wb.record_text(AP);
    wb.set_draw_bias(-7);
    let after = wb.view(false).document;
    assert_eq!((after.revision, after.unsaved), (before.revision, before.unsaved), "the record did not change");
    assert_eq!(wb.record_text(AP), text, "nothing of it is saved");
    // A new record, of either game type, leaves it as it is: it belongs to the session.
    let new = |game_type| EditCommand::NewRecord { game_type, gomoku_rule: GomokuRule::Caro, size: None, confirmed: None };
    wb.edit(new(GameType::Go)).unwrap();
    assert_eq!(bias(&mut wb), -7);
    wb.edit(new(GameType::Gomoku)).unwrap();
    assert_eq!(bias(&mut wb), -7);
    // A record read back from what was saved carries none either.
    open(&mut wb, &text);
    assert_eq!(wb.record_text(AP), text);
}

#[test]
fn a_restart_starts_the_draw_bias_at_0_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_draw_bias(9);
    // Settings saved during the session are written with whatever else the session holds.
    let mut settings = wb.config().edit.clone();
    settings.allow_drag = !settings.allow_drag;
    wb.set_edit_settings(settings).unwrap();
    drop(wb);
    let mut wb = workbench(dir.path());
    assert_eq!(bias(&mut wb), 0);
}
