//! Gomoku rule judgement through the 棋类规则 seam ([`GameRules`]): which fives win under each
//! 五子棋规则, Black's 禁手点 under 有禁手, the full-board draw, and Go answering neither. Expected
//! values come from independent sources named beside each group, never from this implementation:
//!
//! - RIF: International Rules of Renju (Renju International Federation, 1996/1998),
//!   <https://www.renju.net/rifrules/>, articles 3 (terms), 9.1-9.3 (win, forbidden moves, allowed
//!   double threes) and 10.1 (full board).
//! - Gom2026: KataGomo branch `Gom2026` (<https://github.com/hzyhhzy/KataGomo>, commit
//!   `9e65ca4124fe9d53be233fd41a94f7619b831497`), `cpp/game/gamelogic.cpp`
//!   `getMovePriorityOneDirectionAssumeLegal` (fives) and `cpp/forbiddenPoint/ForbiddenPointFinder.cpp`
//!   (禁手点). Every forbidden-point list below is that finder's output for the position (run
//!   verbatim on it), each reason its first true predicate of `IsOverline`, `IsDoubleFour`,
//!   `IsDoubleThree`.
//! - Caro2024: KataGomo branch `Caro2024` (commit `96e0bca2619566736b68251257d7999b33fa1dd9`),
//!   `cpp/game/gamelogic.cpp` `isFive_oneLine` with the default `Rules()` (`SIXWINRULE_ALWAYS`,
//!   `wallBlock` false).

use lizzie_core::api::OpenSource;
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::record::ForbiddenKind::{self, DoubleFour, DoubleThree, Overline};
use lizzie_core::record::{
    BoardSize, DrawReason, ForbiddenPoint, GameRules, GomokuRule, Point, Position, RecordFormat, RuleResult, Stone,
};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, Workbench};

use GomokuRule::{Caro, Freestyle, Renju, Standard};

/// A 15 x 15 position: rows from the top, `X` Black, `O` White, `.` empty; (x, y) counts from the
/// upper left.
fn position(rows: &[&str]) -> Position {
    let mut pos = Position::new(BoardSize { width: 15, height: 15 });
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            let p = Point {
                x: x as u16,
                y: y as u16,
            };
            match c {
                'X' => pos.put(Stone::Black, p),
                'O' => pos.put(Stone::White, p),
                _ => {}
            }
        }
    }
    pos
}

/// A position with `black` and `white` stones on lines given as (x, y) runs.
fn stones(black: &[(u16, u16)], white: &[(u16, u16)]) -> Position {
    let mut pos = Position::new(BoardSize { width: 15, height: 15 });
    for &(x, y) in black {
        pos.put(Stone::Black, Point { x, y });
    }
    for &(x, y) in white {
        pos.put(Stone::White, Point { x, y });
    }
    pos
}

fn row(xs: std::ops::Range<u16>, y: u16) -> Vec<(u16, u16)> {
    xs.map(|x| (x, y)).collect()
}

fn at(x: u16, y: u16) -> Point {
    Point { x, y }
}

/// Five boundaries: the stone at `last` has just been played; does it win under 无禁手, 无禁手六不胜,
/// 有禁手 and Caro? (Gom2026 for the first three: five or more / exactly five / exactly five for
/// Black and five or more for White; Caro2024 for Caro; RIF 9.1 for 有禁手.)
#[test]
fn which_fives_win_under_each_rule() {
    let cases: Vec<(&str, Position, Point, [bool; 4])> = vec![
        (
            "exactly five across",
            stones(&row(5..10, 7), &[]),
            at(9, 7),
            [true, true, true, true],
        ),
        (
            "exactly five on a diagonal",
            stones(&(0..5).map(|k| (3 + k, 3 + k)).collect::<Vec<_>>(), &[]),
            at(5, 5),
            [true, true, true, true],
        ),
        (
            "exactly five on the other diagonal",
            stones(&(0..5).map(|k| (10 - k, 2 + k)).collect::<Vec<_>>(), &[]),
            at(8, 4),
            [true, true, true, true],
        ),
        (
            "a four",
            stones(&row(5..9, 7), &[]),
            at(8, 7),
            [false, false, false, false],
        ),
        (
            "Black overline (six)",
            stones(&row(4..10, 7), &[]),
            at(9, 7),
            [true, false, false, true],
        ),
        (
            "White overline (six)",
            stones(&[], &row(4..10, 7)),
            at(9, 7),
            [true, false, true, true],
        ),
        (
            "White exactly five",
            stones(&[], &row(5..10, 7)),
            at(5, 7),
            [true, true, true, true],
        ),
        // Caro2024: a five with an opponent stone at both ends does not win ...
        (
            "five blocked by White at both ends",
            stones(&row(5..10, 7), &[(4, 7), (10, 7)]),
            at(7, 7),
            [true, true, true, false],
        ),
        // ... one end blocked still wins ...
        (
            "five blocked by White at one end",
            stones(&row(5..10, 7), &[(4, 7)]),
            at(9, 7),
            [true, true, true, true],
        ),
        // ... the board edge is no block (wallBlock false) ...
        (
            "five between the edge and White",
            stones(&row(0..5, 7), &[(5, 7)]),
            at(2, 7),
            [true, true, true, true],
        ),
        // ... and an overline wins even when blocked at both ends (SIXWINRULE_ALWAYS).
        (
            "Black overline blocked at both ends",
            stones(&row(4..10, 7), &[(3, 7), (10, 7)]),
            at(6, 7),
            [true, false, false, true],
        ),
    ];
    for (name, pos, last, expected) in cases {
        for (rule, expect) in [Freestyle, Standard, Renju, Caro].into_iter().zip(expected) {
            assert_eq!(
                GameRules::Gomoku(rule).five(&pos, last),
                expect,
                "{name} under {rule:?}"
            );
            let result = GameRules::Gomoku(rule).result(&pos, Some(last));
            let winner = pos.stones[last.y as usize * 15 + last.x as usize].unwrap();
            assert_eq!(
                result,
                expect.then_some(RuleResult::Win { winner }),
                "{name} under {rule:?}"
            );
        }
    }
}

/// A case: its name, the board's rows, and Black's 禁手点 with their kind.
type ForbiddenCase = (&'static str, [&'static str; 15], &'static [(u16, u16, ForbiddenKind)]);

/// Black's 禁手点 under 有禁手, the whole board each time (Gom2026 `ForbiddenPointFinder`; RIF 3,
/// 9.2 and 9.3 for the definitions the comments name).
#[test]
fn renju_forbidden_points_for_black() {
    let cases: Vec<ForbiddenCase> = vec![
        (
            "double_three",
            // two open threes through (7,7)
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "........XX.....",
                ".......X.......",
                ".......X.......",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(7, 7, DoubleThree)],
        ),
        (
            "double_four",
            // two fours on two lines through (7,7)
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "........XXX....",
                ".......X.......",
                ".......X.......",
                ".......X.......",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(7, 7, DoubleFour)],
        ),
        (
            "four_three_is_allowed",
            // a four and a three through (7,7): not forbidden
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "........XXX....",
                ".......X.......",
                ".......X.......",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[],
        ),
        (
            "double_four_on_one_line",
            // X_X(7,7)X_X: two fours on one line
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "....X.X.X.X....",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(7, 7, DoubleFour)],
        ),
        (
            "double_four_on_one_line_split",
            // XX_(7,7)X_XX: two fours on one line
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...XX.X..XX....",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(7, 7, DoubleFour)],
        ),
        (
            "overline",
            // (6,7) joins three and two into six
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...XXX.XX......",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(6, 7, Overline)],
        ),
        (
            "false_three_straight_four_point_is_double_four",
            // RIF 9.3 a): the across three through (7,7) only becomes a straight four at (10,7) (White holds (5,7)), and (10,7) then also makes a four down: a double four, so (7,7) makes one real three
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                ".....O..XX.....",
                ".......X..X....",
                ".......X..X....",
                "..........X....",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(7, 6, DoubleThree), (8, 8, DoubleThree), (9, 8, DoubleThree)],
        ),
        (
            "false_three_control",
            // the same without the Black stone at (10,10): (10,7) makes a four and a three, allowed, so (7,7) is a double three
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                ".....O..XX.....",
                ".......X..X....",
                ".......X..X....",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[
                (7, 6, DoubleThree),
                (10, 6, DoubleThree),
                (7, 7, DoubleThree),
                (10, 7, DoubleThree),
                (8, 8, DoubleThree),
                (9, 8, DoubleThree),
            ],
        ),
        (
            "false_three_straight_four_point_is_double_three",
            // RIF 9.3 b): (10,7), where the across three through (7,7) becomes a straight four, is itself a double three (down and diagonal), so (7,7) makes one real three
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                ".....O..XX.....",
                ".......X..XX...",
                ".......X..X.X..",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(10, 7, DoubleThree), (11, 9, DoubleThree)],
        ),
        (
            "false_three_judged_recursively",
            // RIF 9.3 b) one level further: the down three of (10,7) only becomes a straight four at (10,6) (White holds (10,11)), a double four with (11..13,6); so (10,7) makes one real three and is allowed, and (7,7) is a double three again
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...........XXX.",
                ".....O..XX.....",
                ".......X..XX...",
                ".......X..X.X..",
                "...............",
                "..........O....",
                "...............",
                "...............",
                "...............",
            ],
            &[
                (9, 6, DoubleThree),
                (7, 7, DoubleThree),
                (10, 7, DoubleThree),
                (11, 7, DoubleThree),
                (11, 9, DoubleThree),
            ],
        ),
        (
            "five_with_double_three_wins",
            // (7,7) makes five across and two threes: a five, not a 禁手点 (RIF 9.2)
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...XXXX........",
                ".......XX......",
                ".......X.X.....",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[(6, 8, DoubleThree), (8, 9, DoubleThree)],
        ),
        (
            "five_with_double_four_wins",
            // (7,7) makes five across and two fours
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...XXXX........",
                ".......XX......",
                ".......X.X.....",
                ".......X..X....",
                "...............",
                "...............",
                "...............",
                "...............",
            ],
            &[
                (5, 8, DoubleThree),
                (6, 8, DoubleThree),
                (6, 9, DoubleThree),
                (8, 9, DoubleThree),
                (8, 10, DoubleThree),
                (9, 10, DoubleThree),
            ],
        ),
        (
            "five_with_overline_wins",
            // (7,7) makes five across and six down
            [
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...............",
                "...XXXX........",
                ".......X.......",
                ".......X.......",
                ".......X.......",
                ".......X.......",
                ".......X.......",
                "...............",
                "...............",
            ],
            &[(7, 13, Overline)],
        ),
    ];
    for (name, rows, expected) in cases {
        let pos = position(&rows);
        let expected: Vec<ForbiddenPoint> = expected
            .iter()
            .map(|&(x, y, kind)| ForbiddenPoint { point: at(x, y), kind })
            .collect();
        assert_eq!(
            GameRules::Gomoku(Renju).forbidden_points(&pos, Stone::Black),
            expected,
            "{name}"
        );
        for f in &expected {
            assert_eq!(
                GameRules::Gomoku(Renju).forbidden(&pos, Stone::Black, f.point),
                Some(f.kind),
                "{name}"
            );
        }
        // White has no 禁手点, and no other rule has any (RIF 9.2 names Black only).
        assert!(
            GameRules::Gomoku(Renju).forbidden_points(&pos, Stone::White).is_empty(),
            "{name}"
        );
        for rule in [Freestyle, Standard, Caro] {
            assert!(
                GameRules::Gomoku(rule).forbidden_points(&pos, Stone::Black).is_empty(),
                "{name} under {rule:?}"
            );
        }
    }
}

/// A five made together with a double three, a double four or an overline wins (RIF 9.2: Black
/// loses by them only "without at the same time attaining five in a row"; Gom2026 `IsDoubleThree`,
/// `IsDoubleFour` and `IsOverline` answer false at a five).
#[test]
fn a_renju_five_wins_even_when_it_also_makes_a_double_three_double_four_or_overline() {
    let black = [(3, 7), (4, 7), (5, 7), (6, 7)];
    for (name, more) in [
        ("double three", vec![(7, 8), (7, 9), (8, 8), (9, 9)]),
        ("double four", vec![(7, 8), (7, 9), (7, 10), (8, 8), (9, 9), (10, 10)]),
        ("overline", vec![(7, 8), (7, 9), (7, 10), (7, 11), (7, 12)]),
    ] {
        let mut pos = stones(&[&black[..], &more].concat(), &[]);
        assert_eq!(
            GameRules::Gomoku(Renju).forbidden(&pos, Stone::Black, at(7, 7)),
            None,
            "{name}"
        );
        pos.put(Stone::Black, at(7, 7));
        assert_eq!(
            GameRules::Gomoku(Renju).result(&pos, Some(at(7, 7))),
            Some(RuleResult::Win { winner: Stone::Black }),
            "{name}"
        );
    }
}

/// A full 15 x 15 board where no colour has five in a row in any direction (runs of at most two).
fn full_board_without_five() -> Position {
    let rows: Vec<String> = (0..15)
        .map(|y| (0..15).map(|x| if (x + 2 * y) % 4 < 2 { 'X' } else { 'O' }).collect())
        .collect();
    position(&rows.iter().map(String::as_str).collect::<Vec<_>>())
}

/// A full board without a five is a draw under every rule (RIF 10.1; KataGomo ends such a game
/// without a winner).
#[test]
fn a_full_board_without_a_five_is_a_draw() {
    let pos = full_board_without_five();
    for rule in [Freestyle, Standard, Renju, Caro] {
        assert_eq!(
            GameRules::Gomoku(rule).result(&pos, Some(at(14, 14))),
            Some(RuleResult::Draw { reason: DrawReason::FullBoard }),
            "{rule:?}"
        );
        assert_eq!(
            GameRules::Gomoku(rule).result(&pos, None),
            Some(RuleResult::Draw { reason: DrawReason::FullBoard }),
            "{rule:?}"
        );
    }
    let mut open = pos.clone();
    open.stones[0] = None;
    assert_eq!(
        GameRules::Gomoku(Freestyle).result(&open, None),
        None,
        "an empty point left"
    );
}

/// Go games end by counting or resignation: the Go rules answer "not over" and "no 禁手点", five in
/// a row or a full board notwithstanding.
#[test]
fn go_never_ends_by_these_rules_and_has_no_forbidden_points() {
    let five = stones(&row(5..10, 7), &[]);
    assert!(!GameRules::Go.five(&five, at(9, 7)));
    assert_eq!(GameRules::Go.result(&five, Some(at(9, 7))), None);
    assert_eq!(GameRules::Go.result(&full_board_without_five(), None), None);
    let double_three = stones(&[(8, 7), (9, 7), (7, 8), (7, 9)], &[]);
    assert!(GameRules::Go.forbidden_points(&double_three, Stone::Black).is_empty());
    assert_eq!(GameRules::Go.forbidden(&double_three, Stone::Black, at(7, 7)), None);
}

// ---------------------------------------------------------------- the core view

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines here"))
    }
}

/// A workbench showing the end of the main line of `sgf`.
fn showing(dir: &std::path::Path, sgf: &str) -> Workbench {
    let mut wb = Workbench::new(
        Storage::in_dirs(&dir.join("config"), &dir.join("data")),
        None,
        Box::new(NoEngines),
        Vec::new(),
    );
    let t = wb.begin_open(OpenOrigin::File {
        path: "/x.sgf".into(),
        source: OpenSource::Drop,
    });
    assert!(wb.complete_open(
        t,
        formats::parse(RecordFormat::Sgf, sgf).map(|r| (RecordFormat::Sgf, r))
    ));
    wb.navigate(lizzie_core::browse::Navigation::Last);
    wb
}

/// Black (8,7), (9,7), (7,8), (7,9), White in the corners: Black to play has the double three at
/// (7,7) (Gom2026 `ForbiddenPointFinder` on this position).
const DOUBLE_THREE_MOVES: &str = ";B[ih];W[aa];B[jh];W[oa];B[hi];W[ao];B[hj];W[oo]";

#[test]
fn the_position_view_lists_forbidden_points_while_black_is_to_play_under_renju() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = showing(
        dir.path(),
        &format!("(;GM[4]RU[Gomoku Renju]SZ[15]{DOUBLE_THREE_MOVES})"),
    );
    let expected = vec![ForbiddenPoint {
        point: at(7, 7),
        kind: DoubleThree,
    }];
    assert_eq!(wb.view(false).position.forbidden_points, expected);
    // White to play: none.
    wb.navigate(lizzie_core::browse::Navigation::Back(1));
    assert_eq!(wb.view(false).position.to_play, Stone::White);
    assert!(wb.view(false).position.forbidden_points.is_empty());
    wb.navigate(lizzie_core::browse::Navigation::Last);
    // Another 五子棋规则: none, at once; back to 有禁手: there again.
    for rule in [Freestyle, Standard, Caro] {
        wb.edit(lizzie_core::api::EditCommand::ApplyGomokuRules {
            document: wb.document().id,
            rule,
            draw_bias: 0,
        })
        .unwrap();
        assert!(wb.view(false).position.forbidden_points.is_empty(), "{rule:?}");
    }
    wb.edit(lizzie_core::api::EditCommand::ApplyGomokuRules {
        document: wb.document().id,
        rule: Renju,
        draw_bias: 0,
    })
    .unwrap();
    assert_eq!(wb.view(false).position.forbidden_points, expected);
    // A Go record with the same stones has none.
    let mut go = showing(dir.path(), &format!("(;SZ[15]{DOUBLE_THREE_MOVES})"));
    assert!(go.view(false).position.forbidden_points.is_empty());
}

#[test]
fn the_position_view_shows_how_the_rules_ended_the_game() {
    let dir = tempfile::tempdir().unwrap();
    // Black completes five across at (9,7) with its fifth move; White plays in the corners.
    let five = ";B[fh];W[aa];B[gh];W[oa];B[hh];W[ao];B[ih];W[oo];B[jh]";
    let mut wb = showing(
        dir.path(),
        &format!("(;GM[4]RU[Gomoku Freestyle]SZ[15]{five};W[ha];B[ka])"),
    );
    let won = Some(RuleResult::Win { winner: Stone::Black });
    // Editing goes on after the five; the game stays won from there on.
    assert_eq!(wb.view(false).position.rule_result, won);
    wb.navigate(lizzie_core::browse::Navigation::Back(2));
    assert_eq!(wb.view(false).position.rule_result, won);
    wb.navigate(lizzie_core::browse::Navigation::Back(1));
    assert_eq!(wb.view(false).position.rule_result, None, "before the five");
    // Black's last move joins (4..6,7) and (8..9,7) into six: no win under 无禁手六不胜, a win once
    // the rule changes to 无禁手.
    let six = "(;GM[4]RU[Gomoku Standard]SZ[15];B[eh];W[aa];B[fh];W[oa];B[gh];W[ao];B[ih];W[oo];B[jh];W[ha];B[hh])";
    let mut wb = showing(dir.path(), six);
    assert_eq!(wb.view(false).position.rule_result, None);
    wb.edit(lizzie_core::api::EditCommand::ApplyGomokuRules {
        document: wb.document().id,
        rule: Freestyle,
        draw_bias: 0,
    })
    .unwrap();
    assert_eq!(wb.view(false).position.rule_result, won);
    // A full board without a five is a draw; Go never ends by these rules.
    let full = full_board_record();
    let mut wb = showing(dir.path(), &format!("(;GM[4]RU[Gomoku Renju]{full})"));
    assert_eq!(wb.view(false).position.rule_result, Some(RuleResult::Draw { reason: DrawReason::FullBoard }));
    assert_eq!(
        showing(dir.path(), &format!("(;{full})"))
            .view(false)
            .position
            .rule_result,
        None
    );
    assert_eq!(
        showing(dir.path(), &format!("(;SZ[15]{five})"))
            .view(false)
            .position
            .rule_result,
        None
    );
}

/// Both sides passing in a row (two adjacent moves are passes) is a draw under every Gomoku rule;
/// one pass is a move. The position stays marked as ended while editing goes on, as after a five;
/// Go is never ended by these rules.
#[test]
fn two_passes_in_a_row_are_a_draw_and_one_pass_is_a_move() {
    let dir = tempfile::tempdir().unwrap();
    let two_passes = Some(RuleResult::Draw { reason: DrawReason::TwoPasses });
    for rule in [Freestyle, Standard, Renju, Caro] {
        let ru = match rule {
            Freestyle => "Gomoku Freestyle",
            Standard => "Gomoku Standard",
            Renju => "Gomoku Renju",
            Caro => "Caro",
        };
        let sgf = format!("(;GM[4]RU[{ru}]SZ[15];B[hh];W[];B[ii];W[];B[])");
        let mut wb = showing(dir.path(), &sgf);
        assert_eq!(wb.view(false).document.gomoku_rule, rule, "{ru} is read as {rule:?}");
        assert_eq!(wb.view(false).position.rule_result, two_passes, "{rule:?}");
        wb.navigate(lizzie_core::browse::Navigation::Back(1));
        assert_eq!(wb.view(false).position.rule_result, None, "{rule:?}: pass, move, pass is no draw");
        wb.navigate(lizzie_core::browse::Navigation::Last);
        // A move after the draw is played; the line keeps its result.
        let played = wb.edit(lizzie_core::api::EditCommand::Play { point: at(3, 3), color: None }).unwrap();
        assert_eq!(played, lizzie_core::api::CommandResult::Done, "{rule:?}");
        assert_eq!(wb.view(false).position.rule_result, two_passes, "{rule:?}");
    }
    assert_eq!(showing(dir.path(), "(;GM[1]SZ[19];B[pd];W[];B[])").view(false).position.rule_result, None, "Go");
}

/// The draw needs each side to pass once in a row: the same side passing twice is no draw, and a
/// node that only sets who plays next (`PL`) between the two passes does not part them.
#[test]
fn two_passes_in_a_row_are_one_by_each_side_counting_moves_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut same_side = showing(dir.path(), "(;GM[4]RU[Gomoku Freestyle]SZ[15];B[hh];W[ii];B[];B[])");
    assert_eq!(same_side.view(false).position.rule_result, None, "Black passing twice");
    let mut across_pl = showing(dir.path(), "(;GM[4]RU[Gomoku Freestyle]SZ[15];B[hh];B[];PL[W];W[])");
    assert_eq!(across_pl.view(false).position.rule_result, Some(RuleResult::Draw { reason: DrawReason::TwoPasses }));
}

/// The first end on the way decides: two passes after a full board leave it a full-board draw.
#[test]
fn passes_after_a_full_board_keep_the_full_board_draw() {
    let dir = tempfile::tempdir().unwrap();
    let full = full_board_record();
    let next = if full.ends_with("B[oo]") { ["W", "B"] } else { ["B", "W"] };
    let mut wb = showing(dir.path(), &format!("(;GM[4]RU[Gomoku Freestyle]{full};{}[];{}[])", next[0], next[1]));
    let full_board = Some(RuleResult::Draw { reason: DrawReason::FullBoard });
    assert_eq!(wb.view(false).position.rule_result, full_board, "after both passes");
    wb.navigate(lizzie_core::browse::Navigation::Back(2));
    assert_eq!(wb.view(false).position.rule_result, full_board, "at the full board");
}

/// `SZ[15]`, every point but the last set up, then the last move filling the board without a five.
fn full_board_record() -> String {
    let pos = full_board_without_five();
    let setup = |color: Stone| {
        (0..225)
            .filter(|&k| k != 224 && pos.stones[k] == Some(color))
            .map(|k| format!("[{}{}]", (b'a' + (k % 15) as u8) as char, (b'a' + (k / 15) as u8) as char))
            .collect::<String>()
    };
    let last = if pos.stones[224] == Some(Stone::Black) { "B" } else { "W" };
    format!("SZ[15]AB{}AW{};{last}[oo]", setup(Stone::Black), setup(Stone::White))
}
