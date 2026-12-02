//! Board display projection (棋盘显示) as the UI receives it: move numbers in every Java mode
//! through `Workbench::view`, 落子评价 and 下一手 详细 from stored analysis, and the display
//! settings' validation and persistence.

use lizzie_core::api::{CandidateView, EditCommand, NodeAnalysisView};
use lizzie_core::browse::Navigation;
use lizzie_core::display::{self, BestNote, MoveRank, NextMoveVerdict};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats::{self, sgf};
use lizzie_core::record::{GameRecord, NodeId, Point, RecordFormat, Stone, ROOT};
use lizzie_core::settings::{DisplaySettings, MoveRankMode, MoveRankStyle, Storage};
use lizzie_core::workbench::{OpenOrigin, Workbench};

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in display tests"))
    }
}

fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

fn workbench(dir: &std::path::Path) -> Workbench {
    Workbench::new(storage(dir), None, Box::new(NoEngines), Vec::new())
}

fn open(wb: &mut Workbench, text: &str) {
    let read = formats::parse(RecordFormat::Sgf, text, wb.config().edit.no_capture);
    let t = wb.begin_open(OpenOrigin::File {
        path: "/x.sgf".into(),
        source: lizzie_core::api::OpenSource::Drop,
    });
    assert!(wb.complete_open(t, read.map(|r| (RecordFormat::Sgf, r))));
}

fn display(wb: &mut Workbench, change: impl FnOnce(&mut DisplaySettings)) {
    let mut s = wb.config().display.clone();
    change(&mut s);
    wb.set_display_settings(s).unwrap();
}

/// SGF coordinates (`"dd"`).
fn p(s: &str) -> Point {
    let b = s.as_bytes();
    Point {
        x: u16::from(b[0] - b'a'),
        y: u16::from(b[1] - b'a'),
    }
}

fn sgf_point(point: Point) -> String {
    [point.x, point.y].iter().map(|&c| char::from(b'a' + c as u8)).collect()
}

/// The drawn move numbers, `"ee1"`, with `*` after the last move's.
fn numbers(wb: &mut Workbench) -> Vec<String> {
    let mut out: Vec<_> = wb
        .view(false)
        .board
        .move_numbers
        .iter()
        .map(|l| format!("{}{}{}", sgf_point(l.point), l.number, if l.last { "*" } else { "" }))
        .collect();
    out.sort();
    out
}

fn child(rec: &GameRecord, moves: &[usize]) -> NodeId {
    let mut id = ROOT;
    for &i in moves {
        id = rec.node(id).children[i];
    }
    id
}

fn goto(wb: &mut Workbench, moves: &[usize]) {
    let id = child(&wb.document().record, moves);
    wb.goto_node(id).unwrap();
}

fn play(wb: &mut Workbench, at: &str) {
    wb.edit(EditCommand::Play { point: p(at), color: None }).unwrap();
}

/// 姓名旁胜率 (NameWinrates.SHOWN_KEY, `show-name-winrates`): hidden by default and kept across a
/// restart; a stored value that does not read is hidden, and the other settings still load.
#[test]
fn name_winrates_are_hidden_by_default_and_kept_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert!(!wb.view(true).settings.display.name_winrates);
    display(&mut wb, |d| d.name_winrates = true);
    assert!(workbench(dir.path()).view(true).settings.display.name_winrates);
    display(&mut wb, |d| d.name_winrates = false);
    assert!(!workbench(dir.path()).view(true).settings.display.name_winrates);
    let file = storage(dir.path()).config_file;
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    raw["display"]["nameWinrates"] = serde_json::json!("on");
    raw["display"]["namesOnBoard"] = serde_json::json!(false);
    std::fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    let d = workbench(dir.path()).view(true).settings.display;
    assert_eq!((d.name_winrates, d.names_on_board), (false, false));
}

/// 落子评价标记: 色点 by default, 符号 kept across a restart; a stored value that does not read is
/// 色点, and the other settings still load.
#[test]
fn move_rank_style_defaults_to_dots_and_is_kept_across_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.view(true).settings.display.move_rank_style, MoveRankStyle::Dots);
    display(&mut wb, |d| d.move_rank_style = MoveRankStyle::Glyphs);
    assert_eq!(workbench(dir.path()).view(true).settings.display.move_rank_style, MoveRankStyle::Glyphs);
    let file = storage(dir.path()).config_file;
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    raw["display"]["moveRankStyle"] = serde_json::json!("Emoji");
    raw["display"]["moveRank"] = serde_json::json!(0);
    std::fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    let d = workbench(dir.path()).view(true).settings.display;
    assert_eq!((d.move_rank_style, d.move_rank), (MoveRankStyle::Dots, 0));
}

#[test]
fn last_moves_count_back_from_the_newest_and_can_restart_at_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open(&mut wb, "(;SZ[9];B[aa];W[ba];B[ca];W[da];B[ea])");
    wb.navigate(Navigation::Last);
    assert!(numbers(&mut wb).is_empty(), "a new profile shows no move numbers");
    display(&mut wb, |s| s.move_numbers = -1);
    assert_eq!(numbers(&mut wb), ["aa1", "ba2", "ca3", "da4", "ea5*"]);
    display(&mut wb, |s| s.move_numbers = 2);
    assert_eq!(numbers(&mut wb), ["da4", "ea5*"]);
    display(&mut wb, |s| s.move_numbers_from_one = true);
    assert_eq!(numbers(&mut wb), ["da1", "ea2*"]);
    // 全部 ignores 总是从1开始.
    display(&mut wb, |s| s.move_numbers = -1);
    assert_eq!(numbers(&mut wb), ["aa1", "ba2", "ca3", "da4", "ea5*"]);
}

const TREE: &str = "(;SZ[9];B[ee];W[gc];B[cg](;W[gg];B[fg];W[gf])(;W[cc];B[dc]))";

#[test]
fn a_branch_read_with_branch_numbering_starts_at_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_numbers = -1);
    open(&mut wb, TREE);
    goto(&mut wb, &[0, 0, 0, 1, 0]);
    assert_eq!(numbers(&mut wb), ["cc1", "dc2*"]);
    goto(&mut wb, &[0, 0, 0, 0, 0, 0]);
    assert_eq!(numbers(&mut wb), ["cg3", "ee1", "fg5", "gc2", "gf6*", "gg4"]);

    // The setting applies to records read after it changed.
    display(&mut wb, |s| s.branch_numbers_from_one = false);
    goto(&mut wb, &[0, 0, 0, 1, 0]);
    assert_eq!(numbers(&mut wb), ["cc1", "dc2*"], "the open record keeps its numbering");
    open(&mut wb, TREE);
    goto(&mut wb, &[0, 0, 0, 1, 0]);
    assert_eq!(numbers(&mut wb), ["cc4", "cg3", "dc5*", "ee1", "gc2"]);
}

#[test]
fn branch_numbering_is_fixed_when_the_branch_is_played() {
    // Java 分支手数从1开始: "只影响新落子的分支".
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_numbers = -1);
    open(&mut wb, "(;SZ[9];B[ee];W[gc])");
    goto(&mut wb, &[0]);
    play(&mut wb, "cc");
    assert_eq!(numbers(&mut wb), ["cc1*"]);
    display(&mut wb, |s| s.branch_numbers_from_one = false);
    assert_eq!(numbers(&mut wb), ["cc1*"], "an existing branch keeps its numbering");
    goto(&mut wb, &[0]);
    play(&mut wb, "dd");
    assert_eq!(numbers(&mut wb), ["dd2*", "ee1"]);
}

#[test]
fn a_pass_keeps_counting_inside_a_branch() {
    // Java left a pass uncounted, so the branch fell back to the total move number after it.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_numbers = -1);
    open(&mut wb, "(;SZ[9];B[ee](;W[gc])(;W[];B[cc];W[dd]))");
    goto(&mut wb, &[0, 1, 0, 0]);
    assert_eq!(numbers(&mut wb), ["cc2", "dd3*"]);
}

#[test]
fn setup_stones_take_no_number_and_do_not_start_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_numbers = -1);
    open(&mut wb, "(;SZ[9];AB[aa]AW[bb];B[cc];W[dd])");
    wb.navigate(Navigation::Last);
    assert_eq!(numbers(&mut wb), ["cc1", "dd2*"]);
}

#[test]
fn an_sgf_move_number_renumbers_from_that_move() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_numbers = -1);
    open(&mut wb, "(;SZ[9];B[aa];W[ba]MN[10];B[ca])");
    wb.navigate(Navigation::Last);
    assert_eq!(numbers(&mut wb), ["aa1", "ba10", "ca11*"]);
}

#[test]
fn captured_stones_lose_their_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_numbers = -1);
    open(&mut wb, "(;SZ[9];B[ba];W[aa];B[ab])");
    wb.navigate(Navigation::Last);
    assert_eq!(numbers(&mut wb), ["ab3*", "ba1"]);
}

#[test]
fn all_numbers_in_a_branch_show_with_numbers_off_unless_move_ranks_do() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    // 落子评价 shows the last move by default; 不显示 it so the numbers can show.
    display(&mut wb, |s| {
        s.all_numbers_in_branch = true;
        s.move_rank = -1;
    });
    open(&mut wb, TREE);
    goto(&mut wb, &[0, 0, 0, 1, 0]);
    assert_eq!(numbers(&mut wb), ["cc1", "dc2*"]);
    goto(&mut wb, &[0, 0, 0, 0]);
    assert!(numbers(&mut wb).is_empty(), "the main trunk follows 不显示");
    // moveOverlayOrder: 落子评价 replaces the numbers while 手数 is off.
    display(&mut wb, |s| s.move_rank = 1);
    goto(&mut wb, &[0, 0, 0, 1, 0]);
    assert!(numbers(&mut wb).is_empty());
}

#[test]
fn try_play_numbers_only_its_own_stones_from_one_in_every_mode() {
    // drawMoveNumbers while isTrying: the stones placed since 试下 began, numbered from its
    // first move (a pass counts) whatever 手数 shows; the record's stones have none.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.move_rank = -1);
    open(&mut wb, "(;SZ[9];B[aa];W[ba];B[ca])");
    wb.navigate(Navigation::Last);
    assert!(numbers(&mut wb).is_empty(), "手数 不显示");
    wb.edit(EditCommand::TryPlay).unwrap();
    assert!(numbers(&mut wb).is_empty(), "nothing tried yet");
    for at in ["gg", "hh"] {
        play(&mut wb, at);
    }
    wb.edit(EditCommand::Pass).unwrap();
    play(&mut wb, "ii");
    let tried = ["gg1", "hh2", "ii4*"];
    assert_eq!(numbers(&mut wb), tried, "手数 不显示");
    display(&mut wb, |s| s.move_numbers = -1);
    assert_eq!(numbers(&mut wb), tried, "全部");
    display(&mut wb, |s| s.move_numbers = 1);
    assert_eq!(numbers(&mut wb), tried, "最近 1 手");
    display(&mut wb, |s| s.move_numbers_from_one = true);
    assert_eq!(numbers(&mut wb), tried, "总是从1开始");
    display(&mut wb, |s| {
        s.move_numbers = 0;
        s.all_numbers_in_branch = true;
    });
    assert_eq!(numbers(&mut wb), tried, "分支显示全部手数");

    wb.navigate(Navigation::Back(2));
    assert_eq!(numbers(&mut wb), ["gg1", "hh2*"]);
    wb.navigate(Navigation::Back(3));
    assert!(numbers(&mut wb).is_empty(), "before 试下 began");
    wb.navigate(Navigation::Last);
    // moveOverlayOrder: 落子评价 replaces the numbers while 手数 is off, 试下 too.
    display(&mut wb, |s| s.move_rank = 1);
    assert!(numbers(&mut wb).is_empty());

    display(&mut wb, |s| s.move_numbers = -1);
    wb.edit(EditCommand::TryPlay).unwrap();
    assert_eq!(numbers(&mut wb), ["aa1", "ba2", "ca3*"], "the record's own numbers are back");
}

#[test]
fn invalid_display_settings_are_refused_and_valid_ones_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let before = wb.config().display.clone();
    for bad in [
        DisplaySettings { move_rank: -2, ..before.clone() },
        DisplaySettings { move_rank_custom: 0, ..before.clone() },
        DisplaySettings { suggestion_info_order: [1, 2, 4], ..before.clone() },
        DisplaySettings { replay_interval_seconds: f64::NAN, ..before.clone() },
        DisplaySettings { win_loss_thresholds: [-1.0, f64::INFINITY, -6.0, -12.0, -24.0], ..before.clone() },
    ] {
        assert!(wb.set_display_settings(bad).is_err());
        assert_eq!(wb.config().display, before);
    }
    let chosen = DisplaySettings {
        move_numbers: 7,
        move_rank: 0,
        move_rank_mode: MoveRankMode::Combined,
        suggestion_info_order: [3, 1, 2],
        sub_board: lizzie_core::settings::SubBoardMode::Visits,
        coordinates: false,
        ..before.clone()
    };
    assert!(wb.set_display_settings(chosen.clone()).unwrap());
    assert!(!wb.set_display_settings(chosen.clone()).unwrap(), "an unchanged value is no change");
    assert_eq!(workbench(dir.path()).config().display, chosen);
}

// ------------------------------------------------------------------ analysis-based marks

fn candidate(at: &str, order: u32, visits: u64, winrate: f64, score: Option<f64>) -> CandidateView {
    CandidateView {
        point: Some(p(at)),
        visits,
        allocation_visits: visits,
        winrate,
        score_lead: score,
        score_stdev: None,
        prior: 0.1,
        lcb: None,
        order,
        pv: vec![Some(p(at))],
        pv_visits: Vec::new(),
        pv_captures: vec![Vec::new()],
        shown: Default::default(),
        side_to_move: Default::default(),
        ownership: None,
        kept: false,
    }
}

/// A position's analysis: side to move, best win rate and score, candidates (first is best).
fn analysis(node: NodeId, to_play: Stone, candidates: Vec<CandidateView>) -> NodeAnalysisView {
    NodeAnalysisView {
        node,
        engine: "test".into(),
        to_play,
        visits: candidates.iter().map(|c| c.visits).sum(),
        root_visits: None,
        winrate: candidates[0].winrate,
        score_lead: candidates[0].score_lead,
        score_stdev: None,
        komi: 7.5,
        candidates,
        black: Default::default(),
    }
}

fn ranks(rec: &GameRecord, at: NodeId, s: &DisplaySettings, stored: &[NodeAnalysisView]) -> Vec<(String, MoveRank, bool)> {
    let path = rec.path_to(at);
    let numbering = display::numbering(rec, &path);
    display::rank_marks(rec, &path, &numbering, s, |n| stored.iter().find(|a| a.node == n))
        .into_iter()
        .map(|m| (sgf_point(m.point), m.rank, m.last))
        .collect()
}

#[test]
fn move_ranks_follow_the_loss_of_each_move_back_to_the_limit() {
    let rec = sgf::read("(;SZ[9];B[ee];W[gc];B[cg])").unwrap();
    let [ee, gc, cg] = [child(&rec, &[0]), child(&rec, &[0, 0]), child(&rec, &[0, 0, 0])];
    let stored = vec![
        analysis(ROOT, Stone::Black, vec![candidate("ee", 0, 100, 50.0, Some(0.0))]),
        analysis(ee, Stone::White, vec![candidate("dd", 0, 100, 50.0, Some(0.0))]),
        // After gc Black leads by 3 points with 53%: White lost 3% and 3 points.
        analysis(gc, Stone::Black, vec![candidate("cg", 0, 100, 53.0, Some(3.0))]),
        analysis(cg, Stone::White, vec![candidate("dd", 0, 100, 47.0, Some(-3.0))]),
    ];
    let s = DisplaySettings { move_rank: 0, ..DisplaySettings::default() };
    assert_eq!(
        ranks(&rec, cg, &s, &stored),
        [
            ("cg".into(), MoveRank::Best, true),
            ("gc".into(), MoveRank::Inaccuracy, false),
            ("ee".into(), MoveRank::Best, false),
        ]
    );
    let by_winrate = DisplaySettings { move_rank_mode: MoveRankMode::Winrate, ..s.clone() };
    assert_eq!(ranks(&rec, cg, &by_winrate, &stored)[1].1, MoveRank::Normal);
    let last_only = DisplaySettings { move_rank: 1, ..s.clone() };
    assert_eq!(ranks(&rec, cg, &last_only, &stored), [("cg".into(), MoveRank::Best, true)]);
    // A move is ranked only with the analysis of both positions.
    let without_gc: Vec<_> = stored.iter().filter(|a| a.node != gc).cloned().collect();
    assert_eq!(ranks(&rec, cg, &s, &without_gc), [("ee".into(), MoveRank::Best, false)]);
    // Move numbers on: no marks.
    let numbered = DisplaySettings { move_numbers: -1, ..s };
    assert!(ranks(&rec, cg, &numbered, &stored).is_empty());
}

#[test]
fn move_rank_modes_choose_which_loss_counts() {
    let s = DisplaySettings::default();
    let with = |mode| DisplaySettings { move_rank_mode: mode, ..s.clone() };
    // Auto with a score: the score decides, the win rate only from 恶手 on.
    assert_eq!(display::classify(&s, -5.0, Some(-0.2)), MoveRank::Best);
    assert_eq!(display::classify(&s, -30.0, Some(-0.2)), MoveRank::Blunder);
    // Auto without a score (Leela): the win rate.
    assert_eq!(display::classify(&s, -5.0, None), MoveRank::Normal);
    assert_eq!(display::classify(&with(MoveRankMode::Score), -30.0, Some(-0.2)), MoveRank::Best);
    assert_eq!(display::classify(&with(MoveRankMode::Winrate), -0.5, Some(-7.0)), MoveRank::Best);
    assert_eq!(display::classify(&with(MoveRankMode::Combined), -0.5, Some(-7.0)), MoveRank::Mistake);
}

/// 落子评价标记 符号: a best move is `!` when the second candidate, searched at least 20% as far
/// as the most searched one, loses as much as a 恶手 under the 判定依据; `!!` when the move's prior
/// was also under 5%. Anything else, and every mark under 色点, carries no note.
#[test]
fn only_and_brilliant_moves_are_singled_out_among_best_moves_under_symbols() {
    let rec = sgf::read("(;SZ[9];B[ee])").unwrap();
    let ee = child(&rec, &[0]);
    let glyphs = DisplaySettings { move_rank_style: MoveRankStyle::Glyphs, ..DisplaySettings::default() };
    // Black plays the first candidate ee; dd is the second. Scores and win rates are Black's.
    let note = |s: &DisplaySettings, prior: f64, second: CandidateView| {
        let first = CandidateView { prior, ..candidate("ee", 0, 100, 60.0, Some(5.0)) };
        let stored = [
            analysis(ROOT, Stone::Black, vec![first, second]),
            analysis(ee, Stone::White, vec![candidate("cc", 0, 100, 40.0, Some(-5.0))]),
        ];
        let path = rec.path_to(ee);
        let marks = display::rank_marks(&rec, &path, &display::numbering(&rec, &path), s, |n| stored.iter().find(|a| a.node == n));
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].rank, MoveRank::Best);
        marks[0].note
    };
    let loses_7 = || candidate("dd", 1, 40, 52.0, Some(-2.0));
    assert_eq!(note(&glyphs, 30.0, loses_7()), Some(BestNote::OnlyMove));
    assert_eq!(note(&glyphs, 3.0, loses_7()), Some(BestNote::Brilliant));
    assert_eq!(note(&glyphs, 0.0, loses_7()), Some(BestNote::OnlyMove), "a prior of 0 is not carried, not low");
    assert_eq!(note(&glyphs, 3.0, candidate("dd", 1, 19, 52.0, Some(-2.0))), None, "second searched under 20%");
    assert_eq!(note(&glyphs, 3.0, candidate("dd", 1, 20, 52.0, Some(-2.0))), Some(BestNote::Brilliant));
    assert_eq!(note(&glyphs, 3.0, candidate("dd", 1, 40, 58.0, Some(1.0))), None, "second loses 4 points: Best only");
    // Auto counts the win rate from 恶手 on: 12% lost is enough even with a small score loss.
    assert_eq!(note(&glyphs, 30.0, candidate("dd", 1, 40, 48.0, Some(4.0))), Some(BestNote::OnlyMove));
    let by_score = DisplaySettings { move_rank_mode: MoveRankMode::Score, ..glyphs.clone() };
    assert_eq!(note(&by_score, 30.0, candidate("dd", 1, 40, 48.0, Some(4.0))), None);
    // Without scores (Leela) the win rate decides.
    assert_eq!(note(&glyphs, 30.0, candidate("dd", 1, 40, 47.0, None)), Some(BestNote::OnlyMove));
    assert_eq!(note(&DisplaySettings::default(), 3.0, loses_7()), None, "色点 carries no notes");

    // A best move that is not the first candidate (within half a point of it) gets no note.
    let stored = [
        analysis(ROOT, Stone::Black, vec![candidate("dd", 0, 100, 60.0, Some(5.0)), candidate("ee", 1, 100, 59.8, Some(4.8))]),
        analysis(ee, Stone::White, vec![candidate("cc", 0, 100, 40.2, Some(-4.8))]),
    ];
    let path = rec.path_to(ee);
    let marks = display::rank_marks(&rec, &path, &display::numbering(&rec, &path), &glyphs, |n| stored.iter().find(|a| a.node == n));
    assert_eq!((marks[0].rank, marks[0].note), (MoveRank::Best, None));
}

#[test]
fn next_move_information_compares_the_record_move_with_the_best_candidate() {
    let rec = sgf::read("(;SZ[9];B[ee])").unwrap();
    let ee = child(&rec, &[0]);
    let s = DisplaySettings::default();
    let info = |ee_visits: Option<u64>, reply_winrate: f64, reply_score: f64| {
        let mut list = vec![candidate("dd", 0, 200, 55.0, Some(2.0))];
        if let Some(v) = ee_visits {
            list.push(candidate("ee", 1, v, 50.0, Some(1.0)));
        }
        let stored = [
            analysis(ROOT, Stone::Black, list),
            analysis(ee, Stone::White, vec![candidate("cc", 0, 100, reply_winrate, Some(reply_score))]),
        ];
        display::next_move_info(&rec, ROOT, &s, false, 0, |n| stored.iter().find(|a| a.node == n))
    };
    let good = info(None, 46.0, -2.0).unwrap();
    assert_eq!((good.point, good.verdict, good.hides_candidate), (p("ee"), NextMoveVerdict::Good, false));
    assert_eq!(good.winrate, 54.0, "the mover's result");
    assert_eq!(info(None, 50.0, -1.5).unwrap().verdict, NextMoveVerdict::Questionable);
    assert_eq!(info(None, 60.0, -2.0).unwrap().verdict, NextMoveVerdict::Bad);
    // A candidate searched less than the move afterwards is replaced by the information.
    assert!(info(Some(10), 46.0, -2.0).unwrap().hides_candidate);
    // A candidate searched enough is drawn instead.
    assert!(info(Some(40), 46.0, -2.0).is_none());
    let off = DisplaySettings { next_move_info: false, ..s.clone() };
    let stored = [
        analysis(ROOT, Stone::Black, vec![candidate("dd", 0, 200, 55.0, Some(2.0))]),
        analysis(ee, Stone::White, vec![candidate("cc", 0, 100, 46.0, Some(-2.0))]),
    ];
    assert!(display::next_move_info(&rec, ROOT, &off, false, 0, |n| stored.iter().find(|a| a.node == n)).is_none());
}

#[test]
fn next_move_hover_includes_the_played_move_then_the_reply_pv_and_captures() {
    let rec = sgf::read("(;SZ[9]PL[B]AB[ba]AW[aa];B[ab])").unwrap();
    let next = child(&rec, &[0]);
    let mut reply = candidate("cc", 0, 100, 45.0, Some(-2.0));
    reply.pv = vec![Some(p("cc")), None, Some(p("dd"))];
    let stored = [
        analysis(ROOT, Stone::Black, vec![candidate("ee", 0, 100, 55.0, Some(2.0))]),
        analysis(next, Stone::White, vec![reply]),
    ];
    let s = DisplaySettings::default();
    let info = |s: &DisplaySettings, no_capture, limit| {
        display::next_move_info(&rec, ROOT, s, no_capture, limit, |n| stored.iter().find(|a| a.node == n)).unwrap()
    };
    let preview = info(&s, false, 0);
    assert_eq!(preview.pv, [Some(p("ab")), Some(p("cc")), None, Some(p("dd"))]);
    assert_eq!(preview.pv_captures, [vec![p("aa")], vec![], vec![], vec![]]);
    assert_eq!(info(&s, false, 2).pv_captures, [vec![p("aa")], vec![]]);
    assert!(info(&s, true, 0).pv_captures.is_empty());
}

#[test]
fn negative_next_move_thresholds_are_signed_and_persisted() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    display(&mut wb, |s| s.next_move_min_playouts = i32::MIN);
    assert_eq!(workbench(dir.path()).config().display.next_move_min_playouts, i32::MIN);
    let rec = sgf::read("(;SZ[9];B[ee])").unwrap();
    let next = child(&rec, &[0]);
    let stored = [
        analysis(ROOT, Stone::Black, vec![candidate("dd", 0, 100, 55.0, None), candidate("ee", 1, 0, 50.0, None)]),
        analysis(next, Stone::White, vec![candidate("cc", 0, u64::MAX - 100, 45.0, None)]),
    ];
    assert!(display::next_move_info(&rec, ROOT, &wb.config().display, false, 0,
        |n| stored.iter().find(|a| a.node == n)).is_none(), "zero visits already exceeds a negative threshold");
}

#[test]
fn new_display_settings_validate_and_old_configs_receive_java_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    for settings in [
        DisplaySettings { suggestion_color_ratio: 0, ..Default::default() },
        DisplaySettings { suggestion_color_ratio: 4, ..Default::default() },
        DisplaySettings { entire_variation_first_seconds: f64::NAN, ..Default::default() },
        DisplaySettings { autoplay_main_seconds: f64::INFINITY, ..Default::default() },
        DisplaySettings { autoplay_main_seconds: 0.0, ..Default::default() },
        DisplaySettings { autoplay_sub_millis: 0, ..Default::default() },
    ] {
        assert!(wb.set_display_settings(settings).is_err());
    }
    let settings = DisplaySettings { autoplay_main_seconds: 1.25, autoplay_sub_millis: 300,
        entire_variation_first_seconds: -1.0, pv_visits_limit: -5, ..Default::default() };
    wb.set_display_settings(settings.clone()).unwrap();
    assert_eq!(workbench(dir.path()).config().display, settings);
    std::fs::write(storage(dir.path()).config_file, r#"{"display":{"coordinates":false}}"#).unwrap();
    assert_eq!(workbench(dir.path()).config().display, DisplaySettings { coordinates: false, ..Default::default() });
}
