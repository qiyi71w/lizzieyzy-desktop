//! 开局库 through the public `Workbench`: importing KataGomo text and SGF libraries, the check of
//! every opening with the whole file rejected at its first problem (naming the line or game) and
//! nothing written, the built-in library, deleting, and keeping imported libraries across starts.
//!
//! Independent expectations: KataGomo `Gom2026` (9e65ca4124fe9d53be233fd41a94f7619b831497)
//! `cpp/configs/openings/README.md` (one opening per line, `size` then GTP moves with column I
//! skipped, Black first, `#` comments; occupied or off-board points, Renju forbidden moves and
//! finished positions are errors) and `renju5_982.txt` (982 lines); SGF FF[4] (`GM[4]`, the main
//! line is the first variation); RIF International Rules of Renju 9.2 (Black's double three is
//! forbidden).

use lizzie_core::api::{
    CommandResult, OpeningFault, OpeningLibraryCommand, OpeningLibraryView, OpeningPlace, OpeningProblem,
};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::record::{ForbiddenKind, GomokuRule};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::Workbench;

struct NoEngines;
impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in these tests"))
    }
}

fn bench(dir: &std::path::Path) -> Workbench {
    Workbench::new(Storage::in_dirs(&dir.join("config"), &dir.join("data")), Some("en-US"), Box::new(NoEngines), vec![])
}

fn import(wb: &mut Workbench, file: &str, text: &str, rule: Option<GomokuRule>) -> CommandResult {
    wb.opening_library(OpeningLibraryCommand::Import { file_name: file.into(), bytes: text.as_bytes().to_vec(), rule })
        .unwrap()
}

fn libraries(wb: &Workbench) -> Vec<OpeningLibraryView> {
    wb.inspect().settings.opening_libraries
}

fn rejected(place: OpeningPlace, fault: OpeningFault) -> CommandResult {
    CommandResult::OpeningLibraryRejected { problem: OpeningProblem { place, fault } }
}

fn line(line: u32) -> OpeningPlace {
    OpeningPlace::Line { line }
}

fn game(game: u32) -> OpeningPlace {
    OpeningPlace::Game { game }
}

fn point(text: &str) -> OpeningFault {
    OpeningFault::Point { text: text.into() }
}

/// Black's double three at H8 (G8 J8 across, H7 H9 down, all open), White far away on the A file.
const DOUBLE_THREE: &str = "15 G8 A1 J8 A3 H7 A5 H9 A7 H8";

#[test]
fn the_built_in_library_is_first_has_982_renju_openings_and_cannot_be_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    let all = libraries(&wb);
    assert_eq!(all.len(), 1);
    let builtin = &all[0];
    assert!(builtin.builtin);
    assert_eq!((builtin.rule, builtin.count, builtin.file.as_deref()), (GomokuRule::Renju, 982, None));
    let refused = wb.opening_library(OpeningLibraryCommand::Delete { id: builtin.id.clone() }).unwrap();
    assert_eq!(refused, CommandResult::Refused { message_key: "product.openingLibraryBuiltin".into() });
    assert_eq!(libraries(&wb), all);
}

#[test]
fn a_text_library_with_comments_blank_lines_and_any_case_is_imported() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    let text = "\u{feff}# my openings\r\n\r\n15 H8 J9 h9  # lower case\r\n  16 A1 B2 C3 D4\r\n# end\r\n";
    assert_eq!(import(&mut wb, "mine.txt", text, None), CommandResult::OpeningLibraryNeedsRule, "a text file names no rule");
    assert_eq!(libraries(&wb).len(), 1, "nothing is imported until the rule is chosen");
    assert_eq!(import(&mut wb, "mine.txt", text, Some(GomokuRule::Freestyle)), CommandResult::Done);
    let all = libraries(&wb);
    assert_eq!(all.len(), 2);
    let mine = &all[1];
    assert!(!mine.builtin);
    assert_eq!((mine.name.as_str(), mine.file.as_deref(), mine.rule, mine.count), ("mine", Some("mine.txt"), GomokuRule::Freestyle, 2));
}

#[test]
fn an_sgf_library_takes_each_games_main_line_and_its_rule() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    // Game 1's second variation replays H8 (hh): read, it would be an occupied point.
    let sgf = "(;GM[4]FF[4]RU[Gomoku Renju]SZ[15];B[hh];W[ig];B[ii](;W[gg];B[jj])(;W[hh]))\n\
               (;GM[4]FF[4]SZ[15]RU[renju];B[hh];W[ih])";
    assert_eq!(import(&mut wb, "games.SGF", sgf, None), CommandResult::Done, "the file names its rule");
    let games = &libraries(&wb)[1];
    assert_eq!((games.name.as_str(), games.rule, games.count), ("games", GomokuRule::Renju, 2));
    // Without GM[4] and RU the rule is the user's.
    let go = "(;FF[4]SZ[15];B[hh];W[ii])";
    assert_eq!(import(&mut wb, "plain.sgf", go, None), CommandResult::OpeningLibraryNeedsRule);
    assert_eq!(import(&mut wb, "plain.sgf", go, Some(GomokuRule::Standard)), CommandResult::Done);
    assert_eq!(libraries(&wb)[2].rule, GomokuRule::Standard);
}

#[test]
fn every_invalid_text_opening_rejects_the_whole_file_at_its_line() {
    let cases: Vec<(&str, GomokuRule, CommandResult)> = vec![
        ("14 H8", GomokuRule::Renju, rejected(line(3), OpeningFault::BoardSize { size: "14".into() })),
        ("21 H8", GomokuRule::Renju, rejected(line(3), OpeningFault::BoardSize { size: "21".into() })),
        ("x15 H8", GomokuRule::Renju, rejected(line(3), OpeningFault::Unreadable)),
        ("15", GomokuRule::Renju, rejected(line(3), OpeningFault::NoMoves)),
        ("15 I8", GomokuRule::Renju, rejected(line(3), point("I8"))),
        ("15 Q8", GomokuRule::Renju, rejected(line(3), point("Q8"))),
        ("15 H16", GomokuRule::Renju, rejected(line(3), point("H16"))),
        ("15 H8 pass", GomokuRule::Renju, rejected(line(3), point("pass"))),
        ("15 H8 J9 H8", GomokuRule::Renju, rejected(line(3), OpeningFault::Occupied { text: "H8".into() })),
        (
            "15 A1 A15 B1 B15 C1 C15 D1 D15 E1",
            GomokuRule::Freestyle,
            rejected(line(3), OpeningFault::Five { text: "E1".into() }),
        ),
        (
            DOUBLE_THREE,
            GomokuRule::Renju,
            rejected(line(3), OpeningFault::Forbidden { text: "H8".into(), forbidden: ForbiddenKind::DoubleThree }),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    assert_eq!(import(&mut wb, "good.txt", "15 H8 J9\n", Some(GomokuRule::Renju)), CommandResult::Done);
    let store = dir.path().join("config/opening-libraries.json");
    let stored = std::fs::read(&store).unwrap();
    let before = libraries(&wb);
    for (bad, rule, expected) in cases {
        // Valid openings before and after the bad one: none of them is kept.
        let text = format!("# two good ones around a bad one\n15 H8 J9\n{bad}\n15 K10 L11\n");
        assert_eq!(import(&mut wb, "bad.txt", &text, Some(rule)), expected, "{bad}");
        assert_eq!(libraries(&wb), before, "{bad}: nothing is imported");
        assert_eq!(std::fs::read(&store).unwrap(), stored, "{bad}: nothing is written");
    }
    assert_eq!(
        import(&mut wb, "empty.txt", "# only a comment\n\n", Some(GomokuRule::Renju)),
        rejected(OpeningPlace::File, OpeningFault::NoOpenings)
    );
}

#[test]
fn a_renju_forbidden_opening_is_rejected_and_fine_without_forbidden_points() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    assert!(matches!(import(&mut wb, "d3.txt", DOUBLE_THREE, Some(GomokuRule::Renju)), CommandResult::OpeningLibraryRejected { .. }));
    assert!(!dir.path().join("config/opening-libraries.json").exists(), "a rejected first import writes no file");
    assert_eq!(import(&mut wb, "d3.txt", DOUBLE_THREE, Some(GomokuRule::Freestyle)), CommandResult::Done);
    // The same moves from an SGF game that names Renju.
    let sgf = "(;GM[4]RU[Gomoku Renju]SZ[15];B[gh];W[ao];B[ih];W[am];B[hi];W[ak];B[hg];W[ai];B[hh])";
    assert_eq!(
        import(&mut wb, "d3.sgf", sgf, None),
        rejected(game(1), OpeningFault::Forbidden { text: "H8".into(), forbidden: ForbiddenKind::DoubleThree })
    );
}

#[test]
fn every_invalid_sgf_game_rejects_the_whole_file_at_its_game() {
    let good = "(;GM[4]RU[Gomoku Renju]SZ[15];B[hh];W[ii])";
    let cases: Vec<(&str, CommandResult)> = vec![
        ("(;GM[4]RU[Gomoku Renju]SZ[13];B[hh])", rejected(game(2), OpeningFault::BoardSize { size: "13".into() })),
        ("(;GM[4]RU[Gomoku Renju]SZ[15:16];B[hh])", rejected(game(2), OpeningFault::BoardSize { size: "15:16".into() })),
        ("(;GM[4]RU[Gomoku Renju]SZ[15]AB[hh];W[ii])", rejected(game(2), OpeningFault::NotAlternating)),
        ("(;GM[4]RU[Gomoku Renju]SZ[15];W[hh];B[ii])", rejected(game(2), OpeningFault::NotAlternating)),
        ("(;GM[4]RU[Gomoku Freestyle]SZ[15];B[hh])", rejected(game(2), OpeningFault::MixedRules)),
        ("(;GM[4]RU[Gomoku Renju]SZ[15])", rejected(game(2), OpeningFault::NoMoves)),
        ("(;GM[4]RU[Gomoku Renju]SZ[15];B[hh];W[])", rejected(game(2), point("pass"))),
        ("(;GM[4]RU[Gomoku Renju]SZ[15];B[hh];W[hh])", rejected(game(2), OpeningFault::Occupied { text: "H8".into() })),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    for (bad, expected) in cases {
        assert_eq!(import(&mut wb, "bad.sgf", &format!("{good}\n{bad}\n{good}"), None), expected, "{bad}");
        assert_eq!(libraries(&wb).len(), 1, "{bad}: nothing is imported");
    }
    assert_eq!(
        import(&mut wb, "bad.sgf", "no game here", Some(GomokuRule::Renju)),
        rejected(OpeningPlace::File, OpeningFault::Unreadable)
    );
    assert!(!dir.path().join("config/opening-libraries.json").exists());
}

#[test]
fn imported_libraries_are_kept_across_starts_until_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    import(&mut wb, "a.txt", "15 H8\n", Some(GomokuRule::Freestyle));
    import(&mut wb, "b.txt", "15 H8 J9\n15 A1\n", Some(GomokuRule::Caro));
    let all = libraries(&wb);
    drop(wb);
    let mut wb = bench(dir.path());
    assert_eq!(libraries(&wb), all, "a new start reads the imported libraries back");
    let a = all[1].id.clone();
    assert_eq!(wb.opening_library(OpeningLibraryCommand::Delete { id: a.clone() }).unwrap(), CommandResult::Done);
    assert_eq!(wb.opening_library(OpeningLibraryCommand::Delete { id: a }).unwrap(), CommandResult::Unchanged);
    let left: Vec<_> = libraries(&wb).into_iter().map(|l| l.name).collect();
    assert_eq!(left, ["renju5_982", "b"]);
    drop(wb);
    let wb = bench(dir.path());
    assert_eq!(libraries(&wb).len(), 2, "the deletion is kept");
}

#[test]
fn a_deleted_librarys_id_is_never_given_to_a_later_import() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    import(&mut wb, "a.txt", "15 H8\n", Some(GomokuRule::Renju));
    let a = libraries(&wb)[1].id.clone();
    assert_eq!(wb.opening_library(OpeningLibraryCommand::Delete { id: a.clone() }).unwrap(), CommandResult::Done);
    import(&mut wb, "b.txt", "15 J9\n", Some(GomokuRule::Renju));
    let b = libraries(&wb)[1].id.clone();
    assert_ne!(b, a, "the import after a deletion takes a new id");
    // Also after a restart: deleted, then imported again on the next start.
    assert_eq!(wb.opening_library(OpeningLibraryCommand::Delete { id: b.clone() }).unwrap(), CommandResult::Done);
    drop(wb);
    let mut wb = bench(dir.path());
    import(&mut wb, "c.txt", "15 K10\n", Some(GomokuRule::Renju));
    let c = libraries(&wb)[1].id.clone();
    assert!(c != a && c != b, "{c} is new ({a}, {b} were deleted)");
}

#[test]
fn an_sgf_game_whose_size_is_not_a_number_rejects_the_file_at_that_game() {
    let good = "(;GM[4]RU[Gomoku Renju]SZ[15];B[hh];W[ii])";
    let dir = tempfile::tempdir().unwrap();
    let mut wb = bench(dir.path());
    for size in ["abc", "0", "1", "15:x"] {
        let bad = format!("(;GM[4]RU[Gomoku Renju]SZ[{size}];B[hh];W[ii])");
        assert_eq!(
            import(&mut wb, "bad.sgf", &format!("{good}\n{bad}\n{good}"), None),
            rejected(game(2), OpeningFault::BoardSize { size: size.into() }),
            "SZ[{size}]"
        );
        assert_eq!(libraries(&wb).len(), 1, "SZ[{size}]: nothing is imported");
    }
    assert!(!dir.path().join("config/opening-libraries.json").exists());
    // Without SZ an SGF board has 19 lines (FF[4]); SZ[19] the same.
    for root in ["(;GM[4]RU[Gomoku Renju];B[jj];W[kk])", "(;GM[4]RU[Gomoku Renju]SZ[19];B[jj];W[kk])"] {
        assert_eq!(import(&mut wb, "fine.sgf", root, None), CommandResult::Done, "{root}");
        assert_eq!(libraries(&wb).last().unwrap().count, 1);
    }
}
