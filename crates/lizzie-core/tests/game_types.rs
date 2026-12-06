//! 棋类 and 五子棋规则 of a record: how SGF states them (`GM`, `RU`), how every read-in path takes
//! them from the record it reads, and how they travel with undo/redo and saving.

use lizzie_core::api::{CommandResult, CommentLabels, EditCommand, ExportKind, OnlineCommand, OnlineJob, OpenSource};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats::{self, gib, sgf, sgf_write};
use lizzie_core::record::{GameRecord, GameType, GomokuRule, RecordFormat, Stone};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, Workbench};

const AP: &str = "LizzieYzy Next 2:test";

/// White's move into the corner: suicide (skipped) in Go, an ordinary stone in Gomoku.
const CORNER: &str = "SZ[15]AB[ba][ab];W[aa]";

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines here"))
    }
}

fn workbench(dir: &std::path::Path) -> Workbench {
    Workbench::new(
        Storage::in_dirs(&dir.join("config"), &dir.join("data")),
        None,
        Box::new(NoEngines),
        Vec::new(),
    )
}

fn kind(rec: &GameRecord) -> (GameType, GomokuRule) {
    (rec.game_type(), rec.gomoku_rule())
}

/// Whether white's corner stone stands at the end of the main line.
fn corner_stone(rec: &GameRecord) -> bool {
    let end = rec.line_end(lizzie_core::record::ROOT);
    rec.position(end).stones[0] == Some(Stone::White)
}

#[test]
fn gm_4_reads_as_gomoku_with_the_rule_ru_names() {
    use GomokuRule::*;
    for (ru, rule) in [
        ("RU[Gomoku Freestyle]", Freestyle),
        ("RU[gomoku standard]", Standard),
        ("RU[GOMOKU RENJU]", Renju),
        ("RU[caro]", Caro),
        ("RU[Freestyle]", Freestyle),
        ("RU[standard]", Standard),
        ("RU[Renju]", Renju),
        ("RU[Japanese]", Freestyle),
        ("", Freestyle),
    ] {
        let rec = sgf::read(&format!("(;GM[4]{ru}{CORNER})")).unwrap();
        assert_eq!(kind(&rec), (GameType::Gomoku, rule), "{ru}");
        assert!(corner_stone(&rec), "{ru}: a Gomoku record removes nothing");
    }
}

#[test]
fn any_other_or_missing_gm_reads_as_go() {
    for gm in ["", "GM[1]", "GM[2]", "GM[x]"] {
        let rec = sgf::read(&format!("(;{gm}RU[Gomoku Renju]{CORNER})")).unwrap();
        assert_eq!(rec.game_type(), GameType::Go, "{gm}");
        assert!(!corner_stone(&rec), "{gm}: a Go record keeps its rules");
    }
}

#[test]
fn a_gomoku_record_writes_gm_4_and_its_rule_and_reads_back_the_same() {
    for rule in [GomokuRule::Freestyle, GomokuRule::Standard, GomokuRule::Renju, GomokuRule::Caro] {
        let mut rec = sgf::read(&format!("(;GM[4]RU[Japanese]{CORNER})")).unwrap();
        rec.apply(&lizzie_core::record::DocumentEdit::SetGomokuRule { rule }).unwrap();
        let text = sgf_write::write(&rec, AP, None);
        let ru = match rule {
            GomokuRule::Freestyle => "Gomoku Freestyle",
            GomokuRule::Standard => "Gomoku Standard",
            GomokuRule::Renju => "Gomoku Renju",
            GomokuRule::Caro => "Caro",
        };
        assert!(text.starts_with("(;GM[4]"), "{text}");
        assert_eq!(text.matches("GM[").count(), 1, "{text}");
        assert_eq!(text.matches("RU[").count(), 1, "{text}");
        assert!(text.contains(&format!("RU[{ru}]")), "{text}");
        let back = sgf::read(&text).unwrap();
        assert_eq!(kind(&back), (GameType::Gomoku, rule));
        assert!(corner_stone(&back));
        assert_eq!(sgf_write::write(&back, AP, None), text, "saving again changes nothing");
    }
}

#[test]
fn a_go_record_writes_no_gm_of_its_own() {
    let text = sgf_write::write(&sgf::read("(;SZ[9]RU[Chinese];B[ee])").unwrap(), AP, None);
    assert!(!text.contains("GM["), "{text}");
    assert!(text.contains("RU[Chinese]"), "{text}");
}

#[test]
fn undo_and_redo_carry_the_game_type_and_the_rule() {
    // Undo and redo swap whole kept records (`cleanedit` / `reedit`), 棋类 and 五子棋规则 included.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let t = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    let text = format!("(;GM[4]RU[Renju]{CORNER})");
    assert!(wb.complete_open(t, formats::parse(RecordFormat::Sgf, &text).map(|r| (RecordFormat::Sgf, r))));
    let edit = |wb: &mut Workbench, op| wb.edit(op).unwrap();
    let shown = |wb: &mut Workbench| {
        wb.navigate(lizzie_core::browse::Navigation::Last);
        let v = wb.view(false);
        (v.document.game_type, v.document.gomoku_rule, v.position.stones[0])
    };
    let with_move = (GameType::Gomoku, GomokuRule::Renju, Some(Stone::White));
    wb.navigate(lizzie_core::browse::Navigation::Last);
    let delete = EditCommand::DeleteMove { confirmed: None };
    assert_eq!(edit(&mut wb, delete), CommandResult::Done);
    let doc = wb.document().id;
    assert_eq!(edit(&mut wb, EditCommand::ApplyGomokuRules { document: doc, rule: GomokuRule::Caro, draw_bias: 0 }), CommandResult::Done);
    assert_eq!(shown(&mut wb), (GameType::Gomoku, GomokuRule::Caro, None));
    edit(&mut wb, EditCommand::UndoEdit);
    assert_eq!(shown(&mut wb), with_move);
    edit(&mut wb, EditCommand::RedoEdit);
    assert_eq!(shown(&mut wb), (GameType::Gomoku, GomokuRule::Caro, None));
    edit(&mut wb, EditCommand::UndoEdit);
    assert_eq!(shown(&mut wb), with_move);
}

#[test]
fn every_read_in_path_takes_the_rules_from_the_record_it_reads() {
    let gomoku = format!("(;GM[4]RU[Caro]{CORNER})");
    // Files (also what batch analysis and the 存档与读档 slots read).
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("g.sgf");
    std::fs::write(&file, &gomoku).unwrap();
    let (_, rec) = formats::read_file(&file).unwrap();
    assert_eq!(kind(&rec), (GameType::Gomoku, GomokuRule::Caro));
    assert!(corner_stone(&rec));
    // Clipboard.
    let (_, rec) = Workbench::read_clipboard_record(&gomoku).unwrap();
    assert_eq!(kind(&rec), (GameType::Gomoku, GomokuRule::Caro));
    assert!(corner_stone(&rec));
    // Online sources only serve Go, whatever the text says.
    let rec = formats::parse_go_sgf(&gomoku).unwrap();
    assert_eq!(rec.game_type(), GameType::Go);
    assert!(!corner_stone(&rec));
    // GIB is a Go format.
    let rec = gib::read(&std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/handicap-2.gib"),
    ).unwrap())
    .unwrap();
    assert_eq!(rec.game_type(), GameType::Go);

    // Opening a Gomoku record after a Go one shows the Gomoku record's own rules, and back.
    let mut wb = workbench(dir.path());
    for (text, expect) in [(gomoku.as_str(), GameType::Gomoku), ("(;SZ[9])", GameType::Go)] {
        let t = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
        assert!(wb.complete_open(t, formats::parse(RecordFormat::Sgf, text).map(|r| (RecordFormat::Sgf, r))));
        assert_eq!(wb.view(false).document.game_type, expect);
    }
}

#[test]
fn a_go_only_source_record_stays_go_after_saving_and_exporting() {
    // A plain link is a Go-only source: its `GM[4]` neither makes it Gomoku when read nor when the
    // saved or exported file is opened again.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.online(OnlineCommand::Open { url: "https://example.com/a.sgf".into(), refresh_seconds: 0 }).unwrap();
    let [OnlineJob::Get { request, .. }] = wb.take_online_jobs()[..] else { panic!("one read") };
    let body = "(;GM[4]SZ[15]AB[ba]AW[aa];B[ab])".to_string();
    assert!(wb.online_http(request, lizzie_core::online::HttpReply::Ok { status: 200, body }));
    assert_eq!(wb.view(false).document.game_type, GameType::Go);
    let labels = CommentLabels {
        black: String::new(),
        white: String::new(),
        winrate: String::new(),
        lead: String::new(),
        lead_with_komi: String::new(),
        stdev: String::new(),
        playouts: String::new(),
        komi: String::new(),
        pda: String::new(),
        wrn: String::new(),
    };
    let saved = wb.begin_save(dir.path().join("s.sgf").to_str().unwrap(), AP).text;
    let exported = wb.export_text(ExportKind::Raw, &labels);
    for (name, text) in [("save", saved), ("raw export", exported)] {
        let rec = sgf::read(&text).unwrap();
        assert_eq!(rec.game_type(), GameType::Go, "{name}: {text}");
        let end = rec.line_end(lizzie_core::record::ROOT);
        assert_eq!(rec.position(end).stones[0], None, "{name}: the white stone is captured");
    }
}

fn open(wb: &mut Workbench, text: &str) {
    let t = wb.begin_open(OpenOrigin::File { path: "/x.sgf".into(), source: OpenSource::Drop });
    assert!(wb.complete_open(t, formats::parse(RecordFormat::Sgf, text).map(|r| (RecordFormat::Sgf, r))));
}

/// The value of the `KM` a saved text carries, as written.
fn km(text: &str) -> Option<&str> {
    let rest = &text[text.find("KM[")? + 3..];
    Some(&rest[..rest.find(']').unwrap()])
}

#[test]
fn a_new_gomoku_record_is_saved_without_a_komi() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    // The Go record the session starts with states the session's komi.
    let komi = wb.view(false).komi;
    assert_eq!(km(&wb.record_text(AP)).map(|k| k.parse::<f64>().unwrap()), Some(komi));
    wb.edit(EditCommand::NewRecord { game_type: GameType::Gomoku, gomoku_rule: GomokuRule::Renju, size: None, confirmed: None }).unwrap();
    wb.edit(EditCommand::Play { point: lizzie_core::record::Point { x: 7, y: 7 }, color: None }).unwrap();
    let saved = wb.begin_save(dir.path().join("new.sgf").to_str().unwrap(), AP).text;
    assert_eq!(km(&saved), None, "{saved}");
}

#[test]
fn a_gomoku_records_km_is_written_back_as_read_and_none_is_added() {
    for (read, written) in [("KM[0]", Some("0")), ("KM[5.5]", Some("5.5")), ("KM[650]", Some("650")), ("", None)] {
        let dir = tempfile::tempdir().unwrap();
        let mut wb = workbench(dir.path());
        let session = wb.view(false).komi;
        open(&mut wb, &format!("(;GM[4]FF[4]{read}PB[a]PW[b]RU[Gomoku Renju]SZ[15];B[hh];W[hi])"));
        let saved = wb.begin_save(dir.path().join("s.sgf").to_str().unwrap(), AP).text;
        assert_eq!(km(&saved), written, "{saved}");
        assert_eq!(saved.matches("KM[").count(), written.iter().count(), "{saved}");
        assert_eq!(wb.view(false).komi, session, "{read}: the session's komi is a Go komi");
        // Read again from what was saved, it is written the same.
        open(&mut wb, &saved);
        assert_eq!(wb.record_text(AP), saved);
        assert_eq!(wb.view(false).komi, session, "{read}");
    }
}

#[test]
fn game_information_of_a_gomoku_record_takes_the_names_and_no_komi() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let session = wb.view(false).komi;
    open(&mut wb, "(;GM[4]FF[4]KM[0]PB[a]PW[b]RU[Gomoku Renju]SZ[15];B[hh];W[hi])");
    // The dialog sends no komi; one sent all the same is not a Gomoku record's either.
    for (black, komi) in [("甲", None), ("丙", Some(3.5))] {
        let info = EditCommand::SetGameInfo { black: black.into(), white: "乙".into(), komi };
        assert_eq!(wb.edit(info).unwrap(), CommandResult::Done);
        let v = wb.view(false);
        assert_eq!((v.document.info.black.as_str(), v.komi), (black, session));
        let saved = wb.record_text(AP);
        assert!(saved.contains(&format!("PB[{black}]")) && saved.contains("PW[乙]"), "{saved}");
        assert_eq!(km(&saved), Some("0"), "{saved}");
    }
    // A Go record's komi still follows the dialog, and stays without one sent.
    open(&mut wb, "(;SZ[9]KM[6.5];B[ee])");
    wb.edit(EditCommand::SetGameInfo { black: "a".into(), white: "b".into(), komi: None }).unwrap();
    assert_eq!(wb.view(false).komi, 6.5);
    wb.edit(EditCommand::SetGameInfo { black: "a".into(), white: "b".into(), komi: Some(5.5) }).unwrap();
    assert_eq!((wb.view(false).komi, km(&wb.record_text(AP))), (5.5, Some("5.5")));
}

#[test]
fn an_empty_go_record_turned_into_a_gomoku_record_leaves_its_komi_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open(&mut wb, "(;SZ[15]KM[6.5])");
    assert_eq!(wb.edit(EditCommand::SetGameType { game_type: GameType::Gomoku }).unwrap(), CommandResult::Done);
    let saved = wb.record_text(AP);
    assert!(saved.contains("GM[4]") && km(&saved).is_none(), "{saved}");
}
