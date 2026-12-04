//! Saving through the public `Workbench` and format APIs. A saved record must reopen with the same
//! meaning as the record that was saved (fixed Java `SGFParser` save/parse contract and
//! `SNAPSHOT_NODE_KIND.md`), compared by structure rather than bytes; save receipts confirm only
//! the captured document revision.

use lizzie_core::api::{AnalysisScope, OpenSource, SaveOutcome};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats::{self, sgf, sgf_write};
use lizzie_core::layout::{Format, LayoutId};
use lizzie_core::record::{DocumentEdit, GameRecord, Mark, NodeId, RecordFormat, ROOT};
use lizzie_core::settings::Storage;
use lizzie_core::workbench::{OpenOrigin, SavePlan, Workbench, SAVE_FILE_FAILED};

#[cfg(unix)]
#[path = "support/permissions.rs"]
mod permissions;

const AP: &str = "LizzieYzy Next 2:test";

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn storage(dir: &std::path::Path) -> Storage {
    Storage::in_dirs(&dir.join("config"), &dir.join("data"))
}

/// Saving runs without engines; nothing is ever launched here.
struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in saving tests"))
    }
}

fn workbench(dir: &std::path::Path) -> Workbench {
    Workbench::new(storage(dir), None, Box::new(NoEngines), Vec::new())
}

/// Properties the record keeps as read (not represented by its own fields).
fn retained(rec: &GameRecord, id: NodeId) -> Vec<(String, Vec<String>)> {
    const MODELLED: &[&str] = &[
        "B", "W", "AB", "AW", "AE", "PL", "C", "DD", "LB", "TR", "SQ", "CR", "MA", "SZ", "KM", "KO", "HA", "PB", "PW",
        "BR", "WR", "RE", "DT", "RU", "CA", "AP",
    ];
    let mut v: Vec<_> = rec
        .node(id)
        .properties
        .iter()
        .filter(|p| !MODELLED.contains(&p.id.as_str()))
        .map(|p| (p.id.clone(), p.values.clone()))
        .collect();
    v.sort();
    v
}

fn marks(rec: &GameRecord, id: NodeId) -> Vec<String> {
    let mut v: Vec<String> = rec.node(id).marks.iter().map(|m: &Mark| format!("{m:?}")).collect();
    v.sort();
    v
}

/// Same meaning: game information, and per node (children in order) the kind, side to play, real
/// move number, resulting position and captures, comment, marks and retained properties.
fn assert_same_meaning(expected: &GameRecord, actual: &GameRecord) {
    assert_eq!(expected.size, actual.size);
    assert_eq!(expected.info, actual.info);
    fn node(e: &GameRecord, a: &GameRecord, ei: NodeId, ai: NodeId, path: &str) {
        let (en, an) = (e.node(ei), a.node(ai));
        assert_eq!(en.kind, an.kind, "kind at {path}");
        assert_eq!(en.to_play, an.to_play, "side to play at {path}");
        assert_eq!(en.move_number, an.move_number, "move number at {path}");
        assert_eq!(e.position(ei), a.position(ai), "position at {path}");
        assert_eq!(en.comment, an.comment, "comment at {path}");
        assert_eq!(marks(e, ei), marks(a, ai), "marks at {path}");
        assert_eq!(retained(e, ei), retained(a, ai), "properties at {path}");
        assert_eq!(en.children.len(), an.children.len(), "children at {path}");
        for (k, (&ec, &ac)) in en.children.iter().zip(&an.children).enumerate() {
            node(e, a, ec, ac, &format!("{path}/{k}"));
        }
    }
    node(expected, actual, ROOT, ROOT, "root");
}

fn reopen(rec: &GameRecord) -> GameRecord {
    sgf::read(&sgf_write::write(rec, AP, None)).expect("saved SGF reads back")
}

/// Setup in several places, an inferred initial side, mid-game replacement and removal, real and
/// placeholder passes, marks, escaped text and the analysis/display properties Java keeps.
const RICH: &str = "(;GM[1]FF[4]SZ[9]KM[6]PB[Black \\] \\\\ name]PW[W]RE[B+R]DT[2026-10-19]RU[Japanese]\
GN[g]LZOP[root analysis\nmove ee]\
(;AB[cc][gg];W[ee]C[first]MN[7]LZ[KataGo 55.0 100\nmove dd visits 10]LZ2[Leela 40.0 50]\
;B[dd]TR[ee]SQ[dd]LB[cc:A][gg:x\\]y:z];W[];AE[cc]AW[gg]AB[aa]PL[W];W[ff]C[after setup]\
(;B[gf])(;DD[true]C[placeholder])(;B[]))\
(;B[ef]))";

#[test]
fn saved_records_reopen_with_the_same_meaning() {
    let rich = sgf::read(RICH).unwrap();
    let (_, review19) = formats::read_file(&fixture("review-19x19-zh.sgf"), false).unwrap();
    let (_, review9) = formats::read_file(&fixture("review-9x9.sgf"), false).unwrap();
    let (_, gib) = formats::read_file(&fixture("handicap-2.gib"), false).unwrap();
    let rect = sgf::read("(;SZ[5:7]AB[aa]AW[ea]PL[W];W[eg];B[])").unwrap();
    for (name, rec) in [
        ("rich", rich),
        ("19", review19),
        ("9", review9),
        ("gib", gib),
        ("5x7", rect),
    ] {
        let once = reopen(&rec);
        assert_same_meaning(&rec, &once);
        // Saving the reopened record again changes nothing (no setup nodes grow, Java contract).
        let twice_text = sgf_write::write(&once, AP, None);
        assert_eq!(
            sgf_write::write(&sgf::read(&twice_text).unwrap(), AP, None),
            twice_text,
            "{name}"
        );
    }
}

#[test]
fn initial_side_to_play_is_written_explicitly() {
    // Inferred from the first move (White) and from a completed handicap; Java writes the PL it
    // determined at import so the reopened record cannot be re-inferred differently.
    for (text, white) in [
        ("(;SZ[9];W[ee];B[dd])", true),
        ("(;SZ[9]HA[2]AB[cc][gg])", true),
        ("(;SZ[9])", false),
    ] {
        let saved = sgf_write::write(&sgf::read(text).unwrap(), AP, None);
        assert!(
            saved.contains(if white { "PL[W]" } else { "PL[B]" }),
            "{text} -> {saved}"
        );
    }
}

#[test]
fn secondary_engine_analysis_keeps_its_own_property() {
    let rec = sgf::read("(;SZ[9];B[ee]LZ[a]LZ2[b];W[dd]LZOP2[c])").unwrap();
    let first = rec.main_child(ROOT).unwrap();
    let ids: Vec<&str> = rec.node(first).properties.iter().map(|p| p.id.as_str()).collect();
    assert!(ids.contains(&"LZ") && ids.contains(&"LZ2"), "{ids:?}");
    let saved = sgf_write::write(&rec, AP, None);
    assert!(saved.contains("LZ[a]LZ2[b]") && saved.contains("LZOP2[c]"), "{saved}");
}

#[test]
fn passes_are_empty_moves_and_text_is_escaped() {
    // PB is `a]b\`, the comment `x]y`.
    let rec = sgf::read(r"(;SZ[19]PB[a\]b\\];B[];W[tt]C[x\]y])").unwrap();
    assert_eq!(rec.info.black, r"a]b\");
    let saved = sgf_write::write(&rec, AP, None);
    assert!(saved.contains(";B[]") && saved.contains(";W[]"), "{saved}");
    assert!(saved.contains(r"PB[a\]b\\]") && saved.contains(r"C[x\]y]"), "{saved}");
    let reopened = sgf::read(&saved).unwrap();
    assert_eq!(reopened.info.black, rec.info.black);
    assert_eq!(reopened.node(reopened.line_end(ROOT)).comment, "x]y");
    assert!(saved.starts_with("(;CA[UTF-8]"), "{saved}");
    assert!(saved.contains(&format!("AP[{AP}]")), "{saved}");
}

#[test]
fn a_replaced_setup_stone_survives_java_style_save_and_reopen() {
    use lizzie_core::record::{Point, Stone};
    let gg = Point { x: 6, y: 6 };
    // Java writes a replaced stone as AE then AW in one node (appendSetupStoneDelta) and ignores
    // AB/AW on an occupied point (BoardHistoryList.addExtraStone).
    let java = sgf::read("(;SZ[9]AB[gg];B[aa];PL[W]AE[gg]AW[gg])").unwrap();
    let end = java.line_end(ROOT);
    assert_eq!(java.position(end).at(gg), Some(Stone::White));
    let ignored = sgf::read("(;SZ[9]AB[gg];B[aa];AW[gg])").unwrap();
    assert_eq!(ignored.position(ignored.line_end(ROOT)).at(gg), Some(Stone::Black));
    let saved = sgf_write::write(&java, AP, None);
    assert!(saved.contains("AE[gg]AW[gg]"), "{saved}");
    assert_same_meaning(&java, &sgf::read(&saved).unwrap());
}

#[test]
fn the_save_target_gains_sgf_unless_present() {
    assert_eq!(formats::save_target("/d/game"), "/d/game.sgf");
    assert_eq!(formats::save_target("/d/game.SGF"), "/d/game.SGF");
    assert_eq!(formats::save_target("/d/game.gib"), "/d/game.gib.sgf");
    assert_eq!(formats::save_target("/d.sgf/game"), "/d.sgf/game.sgf");
}

#[test]
fn a_failed_write_leaves_the_existing_file_and_no_staged_file() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("keep.sgf");
    std::fs::write(&target, "(;C[old])").unwrap();
    // A directory in the way of the rename.
    let blocked = dir.path().join("blocked.sgf");
    std::fs::create_dir(&blocked).unwrap();
    assert!(formats::write_record_file(&blocked, "(;C[new])").is_err());
    // A folder that does not exist.
    assert!(formats::write_record_file(&dir.path().join("missing/x.sgf"), "(;)").is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let ro = dir.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::write(ro.join("keep.sgf"), "(;C[old])").unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = permissions::obeying_permissions(|| formats::write_record_file(&ro.join("keep.sgf"), "(;C[new])"));
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(ro.join("keep.sgf")).unwrap(), "(;C[old])");
    }
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "(;C[old])");
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
    // A successful write replaces the content as UTF-8 and keeps the file's permissions.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
    }
    formats::write_record_file(&target, "(;C[新])").unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "(;C[新])");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640);
    }
}

#[test]
fn a_staged_name_left_by_another_run_is_neither_used_nor_removed() {
    // Staged names this process could pick are already taken (an earlier run that stopped
    // mid-save): the write must not fail on them and must not delete them.
    let dir = tempfile::tempdir().unwrap();
    let pid = std::process::id();
    for n in 0..2000 {
        std::fs::write(dir.path().join(format!(".lizzie-sgf-{pid}-{n}.tmp")), "keep").unwrap();
    }
    let target = dir.path().join("a.sgf");
    formats::write_record_file(&target, "(;C[x])").unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "(;C[x])");
    for n in 0..2000 {
        let p = dir.path().join(format!(".lizzie-sgf-{pid}-{n}.tmp"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "keep", "{p:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_new_record_file_is_private_like_java() {
    // Java stages through Files.createTempFile (owner-only) and moves it into place, so the
    // content is never readable by others while it is written; a new file stays owner-only.
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("new.sgf");
    formats::write_record_file(&target, "(;)").unwrap();
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn save_writes_the_own_file_under_its_own_name() {
    // LizzieFrame.saveOriFile → saveOriginal(curFile): the record's file is written as it is
    // named; `.sgf` is only added to names chosen in the save chooser.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let own = dir.path().join("game.txt");
    std::fs::copy(fixture("review-9x9.sgf"), &own).unwrap();
    let other = dir.path().join("game.txt.sgf");
    std::fs::write(&other, "(;C[other])").unwrap();
    open_file(&mut wb, own.to_str().unwrap());
    let SavePlan::Overwrite { path } = wb.save_plan(Some(wb.document().id)) else {
        panic!("own file");
    };
    wb.edit_document(DocumentEdit::SetComment {
        node: ROOT,
        comment: "edited".into(),
    })
    .unwrap();
    save(&mut wb, &path);
    assert_eq!(formats::read_file(&own, false).unwrap().1.node(ROOT).comment, "edited");
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "(;C[other])");
    let v = wb.view(false);
    assert_eq!(v.document.path.as_deref(), Some(own.to_str().unwrap()));
    assert!(!v.document.unsaved);
}

#[test]
fn a_cleared_root_comment_from_the_game_name_stays_cleared() {
    // Java turns a root N[] into the root comment without keeping N, so a cleared comment is
    // not restored on reopen. A node's own N[] stays (Java keeps it there).
    let rec = sgf::read("(;SZ[9]N[old];B[ee]N[mv])").unwrap();
    assert_eq!(rec.node(ROOT).comment, "old");
    let mut rec = rec;
    let first = rec.main_child(ROOT).unwrap();
    rec.apply(&DocumentEdit::SetComment {
        node: ROOT,
        comment: String::new(),
    })
    .unwrap();
    rec.apply(&DocumentEdit::SetComment {
        node: first,
        comment: String::new(),
    })
    .unwrap();
    let reopened = reopen(&rec);
    assert_eq!(reopened.node(ROOT).comment, "");
    assert_eq!(reopened.node(reopened.main_child(ROOT).unwrap()).comment, "mv");
}

fn open_file(wb: &mut Workbench, path: &str) {
    let t = wb.begin_open(OpenOrigin::File {
        path: path.to_string(),
        source: OpenSource::Drop,
    });
    assert!(wb.complete_open(t, formats::read_file(std::path::Path::new(path), false)));
}

/// Runs a save the way the platform adapter does.
fn save(wb: &mut Workbench, path: &str) -> u64 {
    let job = wb.begin_save(path, AP);
    let result = formats::write_record_file(&job.path, &job.text).map_err(|e| e.to_string());
    wb.complete_save(job.ticket, result);
    job.ticket
}

#[test]
fn save_overwrites_the_own_sgf_after_confirmation_and_chooses_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    assert_eq!(wb.save_plan(None), SavePlan::Choose, "a new record has no file");
    let gib = dir.path().join("h.GIB");
    std::fs::copy(fixture("handicap-2.gib"), &gib).unwrap();
    open_file(&mut wb, gib.to_str().unwrap());
    assert_eq!(wb.save_plan(None), SavePlan::Choose, "GIB is never written");
    let sgf_path = dir.path().join("a.sgf");
    std::fs::copy(fixture("review-9x9.sgf"), &sgf_path).unwrap();
    open_file(&mut wb, sgf_path.to_str().unwrap());
    let doc = wb.document().id;
    assert_eq!(
        wb.save_plan(None),
        SavePlan::Confirm {
            document: doc,
            file_name: "a.sgf".into()
        }
    );
    assert_eq!(
        wb.save_plan(Some(doc)),
        SavePlan::Overwrite {
            path: sgf_path.to_string_lossy().into_owned()
        }
    );
    // A confirmation given for another document is asked again.
    open_file(&mut wb, sgf_path.to_str().unwrap());
    assert!(matches!(wb.save_plan(Some(doc)), SavePlan::Confirm { .. }));
    // "不再提示" persists and is restored by "重置界面位置".
    wb.set_replace_file_hint(false).unwrap();
    assert!(matches!(wb.save_plan(None), SavePlan::Overwrite { .. }));
    assert!(!workbench(dir.path()).config().record.show_replace_file_hint);
    wb.reset_ui_position().unwrap();
    assert!(matches!(wb.save_plan(None), SavePlan::Confirm { .. }));
}

#[test]
fn save_as_of_a_gib_makes_the_written_sgf_the_document_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let gib = dir.path().join("in").join("h.gib");
    std::fs::create_dir_all(gib.parent().unwrap()).unwrap();
    std::fs::copy(fixture("handicap-2.gib"), &gib).unwrap();
    open_file(&mut wb, gib.to_str().unwrap());
    let before = wb.document().record.clone();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    // The chooser's name gains `.sgf` before the save starts, as the platform adapter does.
    let ticket = save(&mut wb, &formats::save_target(out.join("copy").to_str().unwrap()));
    let written = out.join("copy.sgf");
    let v = wb.view(false);
    assert_eq!(
        v.save_outcome,
        Some(SaveOutcome::Saved {
            ticket,
            document: v.document.id,
            revision: 0,
            path: written.to_string_lossy().into_owned(),
            export: None,
        })
    );
    assert_eq!(v.document.path.as_deref(), Some(written.to_str().unwrap()));
    assert_eq!(v.document.format, Some(RecordFormat::Sgf));
    assert!(!v.document.unsaved);
    assert_eq!(wb.persisted().last_folder.as_deref(), Some(out.to_str().unwrap()));
    assert!(
        wb.config().recent_files.is_empty(),
        "saving does not touch the recent list"
    );
    // Later "保存" overwrites the new file; the GIB is left alone.
    assert!(matches!(wb.save_plan(None), SavePlan::Confirm { ref file_name, .. } if file_name == "copy.sgf"));
    assert_eq!(
        std::fs::read(&gib).unwrap(),
        std::fs::read(fixture("handicap-2.gib")).unwrap()
    );
    let (format, reopened) = formats::read_file(&written, false).unwrap();
    assert_eq!(format, RecordFormat::Sgf);
    assert_same_meaning(&before, &reopened);
}

#[test]
fn a_receipt_confirms_only_the_captured_revision_of_its_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let path = dir.path().join("a.sgf");
    std::fs::copy(fixture("review-9x9.sgf"), &path).unwrap();
    open_file(&mut wb, path.to_str().unwrap());
    let v = wb.view(false);
    assert_eq!(
        (v.document.revision, v.document.saved_revision, v.document.unsaved),
        (0, Some(0), false)
    );

    // Edit, start saving, edit again before the write finishes.
    wb.edit_document(DocumentEdit::SetComment {
        node: ROOT,
        comment: "one".into(),
    })
    .unwrap();
    let job = wb.begin_save(path.to_str().unwrap(), AP);
    wb.edit_document(DocumentEdit::SetComment {
        node: ROOT,
        comment: "two".into(),
    })
    .unwrap();
    assert!(wb.has_pending_saves());
    formats::write_record_file(&job.path, &job.text).unwrap();
    wb.complete_save(job.ticket, Ok(()));
    assert!(!wb.has_pending_saves());
    let v = wb.view(false);
    assert_eq!(v.document.revision, 2);
    assert_eq!(v.document.saved_revision, Some(1));
    assert!(v.document.unsaved, "the later edit is still unsaved");
    assert!(matches!(v.save_outcome, Some(SaveOutcome::Saved { revision: 1, .. })));
    assert_eq!(formats::read_file(&path, false).unwrap().1.node(ROOT).comment, "one");
    // An edit that changes nothing does not create a new revision.
    assert!(!wb
        .edit_document(DocumentEdit::SetComment {
            node: ROOT,
            comment: "two".into()
        })
        .unwrap());
    assert!(wb
        .edit_document(DocumentEdit::SetComment {
            node: 9999,
            comment: "x".into()
        })
        .is_err());
}

#[test]
fn a_komi_change_is_unsaved_content_until_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let path = dir.path().join("a.sgf");
    std::fs::copy(fixture("review-9x9.sgf"), &path).unwrap();
    open_file(&mut wb, path.to_str().unwrap());
    let komi = wb.document().record.info.komi;
    assert!(wb.set_komi(komi + 1.0).unwrap());
    let v = wb.view(false);
    assert_eq!((v.document.revision, v.document.unsaved), (1, true));
    let job = wb.begin_save(path.to_str().unwrap(), AP);
    formats::write_record_file(&job.path, &job.text).unwrap();
    wb.complete_save(job.ticket, Ok(()));
    assert!(!wb.view(false).document.unsaved);
    assert_eq!(formats::read_file(&path, false).unwrap().1.info.komi, komi + 1.0);
}

#[test]
fn switching_documents_while_saving_leaves_the_new_document_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let a = dir.path().join("a.sgf");
    std::fs::copy(fixture("review-9x9.sgf"), &a).unwrap();
    open_file(&mut wb, a.to_str().unwrap());
    let first = wb.document().id;
    let job = wb.begin_save(dir.path().join("elsewhere").to_str().unwrap(), AP);
    // Another record is opened before the write finishes, then edited.
    let t = wb.begin_open(OpenOrigin::Clipboard);
    wb.complete_open(t, Workbench::read_clipboard_record("(;SZ[9];B[ee])", false));
    wb.edit_document(DocumentEdit::SetComment {
        node: ROOT,
        comment: "c".into(),
    })
    .unwrap();
    formats::write_record_file(&job.path, &job.text).unwrap();
    wb.complete_save(job.ticket, Ok(()));
    let v = wb.view(false);
    assert!(matches!(v.save_outcome, Some(SaveOutcome::Saved { document, .. }) if document == first));
    assert_ne!(v.document.id, first);
    assert_eq!(v.document.path, None, "the pasted record did not become the saved file");
    assert_eq!(v.document.saved_revision, None);
    assert!(v.document.unsaved);
    assert_eq!(
        wb.persisted().last_folder,
        None,
        "no effects for a document that is gone"
    );
}

#[test]
fn a_failed_save_reports_and_keeps_document_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let a = dir.path().join("a.sgf");
    std::fs::copy(fixture("review-9x9.sgf"), &a).unwrap();
    open_file(&mut wb, a.to_str().unwrap());
    wb.edit_document(DocumentEdit::SetComment {
        node: ROOT,
        comment: "edited".into(),
    })
    .unwrap();
    let ticket = save(&mut wb, dir.path().join("missing/x.sgf").to_str().unwrap());
    let v = wb.view(false);
    match v.save_outcome {
        Some(SaveOutcome::Failed {
            ticket: t,
            ref message_key,
            ..
        }) => {
            assert_eq!(t, ticket);
            assert_eq!(message_key, SAVE_FILE_FAILED);
        }
        ref other => panic!("{other:?}"),
    }
    assert_eq!(v.document.path.as_deref(), Some(a.to_str().unwrap()));
    assert!(v.document.unsaved);
    assert_eq!(
        std::fs::read(&a).unwrap(),
        std::fs::read(fixture("review-9x9.sgf")).unwrap()
    );
    assert!(
        !wb.complete_save(ticket, Ok(())),
        "a finished ticket is not completed twice"
    );
}

#[test]
fn java_saved_analysis_feeds_displays_and_round_trips_through_save() {
    use lizzie_core::api::KataEstimateMode;
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let ownership = vec!["0.125"; 81].join(" ");
    let text = format!("(;SZ[9]KM[6.5]LZOP[b11 45.0 120 1.5 0.8 0 rootVisits=125\n\
        move E5 visits 100 winrate 5500 prior 2000 scoreMean 9 order 1 pv E5 C3 pvVisits 100 40 info \
        move D4 visits 20 winrate 5000 prior 1000 scoreMean -1 order 0 pv D4 ownership {ownership}]\
        ;B[ee]LZ[b11 44.0 200 1.2 0.7 0.5 rootVisits=200\nmove C3 visits 150 winrate 5600 prior 3000 scoreMean 1.2 pv C3]\
        ;AB[aa]LZOP[LeelaZero 60.0 1.3k\nmove C7 visits 900 winrate 4000 pv C7])");
    let ticket = wb.begin_open(OpenOrigin::Clipboard);
    wb.complete_open(ticket, Workbench::read_clipboard_record(&text, false));
    wb.set_append_winrate_to_comment(false).unwrap();
    wb.set_kata_estimate(KataEstimateMode::Both).unwrap();
    let view = wb.view(false);
    let a = view.analysis.unwrap();
    assert_eq!(
        (a.visits, a.root_visits, a.winrate, a.score_lead, a.score_stdev, a.komi),
        (125, Some(125), 55.0, Some(1.5), Some(0.8), 6.5)
    );
    assert_eq!(
        a.candidates.iter().map(|c| (c.order, c.visits)).collect::<Vec<_>>(),
        [(1, 100), (0, 20)]
    );
    assert_eq!(
        (
            a.candidates[0].winrate,
            a.candidates[0].prior,
            a.candidates[0].lcb,
            a.candidates[0].score_lead,
            a.candidates[0].score_stdev
        ),
        (55.0, 20.0, Some(55.0), Some(9.0), Some(0.8))
    );
    assert_eq!(a.candidates[0].pv_visits, [100, 40]);
    assert!(
        a.candidates[0].ownership.is_none(),
        "Java never writes per-candidate movesOwnership"
    );
    assert_eq!(view.kata_estimate.ownership, Some(vec![0.125; 81]));
    assert_eq!(view.history.len(), 3);
    let first = wb.document().record.main_child(ROOT).unwrap();
    let setup = wb.document().record.main_child(first).unwrap();
    wb.goto_node(first).unwrap();
    let a = wb.view(false).analysis.unwrap();
    assert_eq!((a.winrate, a.score_lead, a.komi), (56.0, Some(1.2), 6.5));
    wb.goto_node(setup).unwrap();
    let a = wb.view(false).analysis.unwrap();
    assert_eq!((a.visits, a.winrate, a.score_lead), (1300, 40.0, None));
    let saved = wb.begin_save("roundtrip.sgf", AP).text;
    assert_eq!(saved.matches("LZOP[").count(), 2, "{saved}");
    assert_eq!(saved.matches("LZ[").count(), 1, "{saved}");
    let ticket = wb.begin_open(OpenOrigin::Clipboard);
    wb.complete_open(ticket, Workbench::read_clipboard_record(&saved, false));
    assert_eq!(wb.view(false).analysis.unwrap().candidates[0].pv_visits, [100, 40]);
    assert_eq!(wb.begin_save("again.sgf", AP).text, saved);
}

#[test]
fn a_save_writes_the_root_dz_of_what_the_record_is_now() {
    // SGFParser.java:1443-1470 rebuilds `DZ` on every save: the engine-game marks, `G` for a
    // KataGo record, else none. No engine runs here, so the record alone decides.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let open = |wb: &mut Workbench, text: &str| {
        let ticket = wb.begin_open(OpenOrigin::Clipboard);
        wb.complete_open(ticket, Workbench::read_clipboard_record(text, false));
    };
    let dz = |wb: &mut Workbench| -> Vec<String> {
        let saved = sgf::read(&wb.begin_save("marks.sgf", AP).text).unwrap();
        let root = &saved.node(ROOT).properties;
        root.iter().filter(|p| p.id == "DZ").flat_map(|p| p.values.clone()).collect()
    };
    // A saved engine game stays one until 清除Lizzie缓存 ends its marks; then it is a plain record.
    open(&mut wb, "(;SZ[9]DZ[KW];B[ee])");
    assert_eq!(dz(&mut wb), ["KW"]);
    wb.clear_analysis_cache(AnalysisScope::All);
    assert!(dz(&mut wb).is_empty());
    // A KataGo record keeps its mark with no data of its own, until the same clear.
    open(&mut wb, "(;SZ[9]DZ[G];B[ee])");
    assert_eq!(dz(&mut wb), ["G"]);
    wb.clear_analysis_cache(AnalysisScope::All);
    assert!(dz(&mut wb).is_empty());
    // KataGo data makes one (MoveData.java:543); Leela Zero data does not.
    open(&mut wb, "(;SZ[9];B[ee]LZ[b11 44.0 200 1.2 0.7 0.5 rootVisits=200\n\
        move C3 visits 150 winrate 5600 prior 3000 scoreMean 1.2 pv C3])");
    assert_eq!(dz(&mut wb), ["G"]);
    open(&mut wb, "(;SZ[9];B[ee]LZ[LeelaZero 60.0 1.3k\nmove C7 visits 900 winrate 4000 pv C7])");
    assert!(dz(&mut wb).is_empty());
}

#[test]
fn normal_save_mixes_java_comments_before_capturing_the_revision() {
    use lizzie_core::settings::Language;
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    wb.set_language(Language::EnUs).unwrap();
    // Language changes apply after restart, including the words used in saved comments.
    drop(wb);
    let mut wb = workbench(dir.path());
    let ticket = wb.begin_open(OpenOrigin::Clipboard);
    wb.complete_open(ticket, Workbench::read_clipboard_record("(;SZ[9]KM[7.5]C[root note]\
        LZOP[b11 45.0 120 1.5 0.8 0 rootVisits=120\nmove E5 visits 100 winrate 5500 scoreMean 1.5 pv E5]\
        ;B[ee]C[first]LZ[b11 44.0 200 1.2 0.7 0.5 rootVisits=200\nmove C3 visits 150 winrate 5600 scoreMean 1.2 pv C3])", false));
    assert!(wb.view(false).settings.append_winrate_to_comment);
    let first = wb.document().record.main_child(ROOT).unwrap();
    let job = wb.begin_save("comments.sgf", AP);
    let strings: serde_json::Value =
        serde_json::from_str(include_str!("../../../ui/src/i18n/javaStrings.json")).unwrap();
    let lead = strings["strings"]["EnUs"]["SGFParse.leadJustScore"].as_str().unwrap();
    let expected = format!(
        "first\n\nBlack win rate: 44.0% (-11.0%)\n{lead} -1.2 (-2.7) stdev: 0.7\n(b11 / 200 visits)\nkomi: 7.5 PDA:0.5"
    );
    assert_eq!(sgf::read(&job.text).unwrap().node(first).comment, expected);
    assert_eq!(
        wb.document().record.node(first).comment,
        expected,
        "Java updates the in-memory comment"
    );
    assert_eq!(
        wb.document().record.node(ROOT).comment,
        "root note",
        "snapshots are not mixed"
    );
    let revision = wb.document().revision;
    assert_eq!(revision, 1);
    wb.complete_save(job.ticket, Ok(()));
    assert!(!wb.view(false).document.unsaved);
    assert_eq!(wb.begin_save("comments.sgf", AP).text, job.text);
    assert_eq!(
        wb.document().revision,
        revision,
        "an unchanged summary is not another content edit"
    );
    wb.set_append_winrate_to_comment(false).unwrap();
    drop(wb);
    assert!(!workbench(dir.path()).view(false).settings.append_winrate_to_comment);
}

#[test]
fn changing_komi_drops_imported_analysis_without_resurrecting_read_in_tags() {
    const SECONDARY: &str = "LZ2[b6 42 90 1 0.5\nmove D4 visits 90 winrate 5800 scoreMean 1 pv D4]";
    let open = |wb: &mut Workbench| {
        let ticket = wb.begin_open(OpenOrigin::Clipboard);
        wb.complete_open(
            ticket,
            Workbench::read_clipboard_record(
                &format!(
                    "(;SZ[9]LZOP[b11 45 100 1.5 0.8\nmove E5 visits 100 winrate 5500 scoreMean 1.5 pv E5]\
        ;B[ee]LZ[b11 40 120 2 1\nmove C3 visits 120 winrate 6000 scoreMean 2 pv C3]{SECONDARY})"
                ),
                false,
            ),
        );
    };
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open(&mut wb);
    assert!(wb.view(false).analysis.is_some());
    wb.set_komi(6.5).unwrap();
    assert!(wb.view(false).history.is_empty());
    let text = wb.begin_save("new-komi.sgf", AP).text;
    assert!(!text.contains("LZ[") && !text.contains("LZOP["), "{text}");
    // Outside 双引擎模式 Java's `clearBestMovesAfter` leaves the secondary engine's results.
    assert!(text.contains("LZ2[b6 42.0 90"), "{text}");

    wb.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    open(&mut wb);
    wb.set_komi(5.5).unwrap();
    let text = wb.begin_save("dual-komi.sgf", AP).text;
    assert!(!text.contains("LZ[") && !text.contains("LZ2["), "{text}");
}

#[test]
fn legacy_saved_candidates_keep_java_scales_limits_and_side_to_move_ownership() {
    use lizzie_core::api::KataEstimateMode;
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let mut limits = wb.config().engine.analysis.clone();
    limits.limit_max_suggestion = 1;
    limits.limit_branch_length = 2;
    wb.set_analysis_settings(limits).unwrap();
    let ownership = vec!["0.25"; 81].join(" ");
    let ticket = wb.begin_open(OpenOrigin::Clipboard);
    wb.complete_open(ticket, Workbench::read_clipboard_record(&format!("(;SZ[9]KM[7.5]PL[W]\
        LZOP[b11 65.0 12.3k\nmove C3 visits 100 winrate 3456 prior 0.25 scoreMean -3.25 scoreStdev 9 order 3 edgeVisits 120 pv C3 D4 E5 pvVisits 100 50 40 info \
        move D4 visits 50 winrate 5000 pv D4 ownership {ownership}])"), false));
    wb.set_kata_estimate(KataEstimateMode::Both).unwrap();
    let view = wb.view(false);
    let a = view.analysis.unwrap();
    assert_eq!(
        (
            a.to_play,
            a.visits,
            a.root_visits,
            a.winrate,
            a.score_lead,
            a.score_stdev
        ),
        (lizzie_core::record::Stone::White, 12_300, None, 35.0, Some(-3.25), None)
    );
    assert_eq!(a.candidates.len(), 1);
    let c = &a.candidates[0];
    // The header has no uncertainty: unknown, not 0; the candidate keeps its own.
    assert_eq!(
        (c.winrate, c.lcb, c.prior, c.order, c.allocation_visits, c.score_stdev),
        (34.56, Some(34.56), 0.25, 3, 120, Some(9.0))
    );
    assert_eq!(c.pv.len(), 2);
    assert_eq!(
        c.pv_visits,
        [100, 50, 40],
        "Java limits PV moves, not their reported visit vector"
    );
    assert_eq!(
        view.kata_estimate.ownership,
        Some(vec![-0.25; 81]),
        "saved ownership is the side to move's (Java estimateArray): White's here"
    );
    let saved = wb.begin_save("white-to-play.sgf", AP).text;
    assert!(saved.contains(&format!(" ownership {ownership}]")), "written back as Java reads it: {saved}");
    open_text(&mut wb, &saved);
    wb.set_kata_estimate(KataEstimateMode::Both).unwrap();
    assert_eq!(wb.view(false).kata_estimate.ownership, Some(vec![-0.25; 81]));
}

fn open_text(wb: &mut Workbench, text: &str) {
    let ticket = wb.begin_open(OpenOrigin::Clipboard);
    assert!(wb.complete_open(ticket, Workbench::read_clipboard_record(text, false)));
}

/// A saved slot's breadth: `None` for no saved analysis, `Some(None)` for an unknown breadth.
type Slot = Option<Option<f64>>;

/// Each node's saved primary and secondary breadth in `text`, root first along the main line.
fn breadths(text: &str) -> Vec<(Slot, Slot)> {
    use lizzie_core::formats::saved_analysis::{primary, saved, SECONDARY};
    let rec = sgf::read(text).expect("saved SGF reads back");
    std::iter::successors(Some(ROOT), |&n| rec.main_child(n))
        .map(|n| {
            let props = &rec.node(n).properties;
            (primary(props).map(|a| a.wrn), saved(props, SECONDARY).map(|a| a.wrn))
        })
        .collect()
}

/// The header line of the saved `tag` payloads in `text`, in order.
fn headers(text: &str, tag: &str) -> Vec<String> {
    text.split(&format!("{tag}["))
        .skip(1)
        .map(|t| t.lines().next().unwrap_or_default().trim_end_matches(']').to_string())
        .collect()
}

/// Three kinds of analysis on one line: a known breadth of 0.5, a known 0 and none (the format
/// of the previous version), with the secondary engine's and the root's own.
const BREADTHS: &str = "(;SZ[9]KM[7.5]LZOP[KataGo 45 12.3k 2.5 1.2 -2 rootVisits=12345 wrn=0.1\n\
    move E5 visits 100 winrate 5500 scoreMean 2.5 pv E5]\
    ;B[ee]C[note]LZ[KataGo 44 200 1.2 0.7 0 rootVisits=200 wrn=0.5\nmove C3 visits 150 winrate 5600 scoreMean 1.2 pv C3]\
    LZ2[Second 55 230 -2.5 1.3 1 wrn=0 rootVisits=230\nmove D4 visits 230 winrate 4500 scoreMean -2.5 pv D4]\
    ;W[cc]LZ[KataGo 40 300 -1 0.8 1.5 wrn=0\nmove D4 visits 300 winrate 6000 scoreMean -1 pv D4]\
    ;B[dd]LZ[b11 44.0 200 1.2 0.7 0.5 rootVisits=200\nmove C3 visits 150 winrate 5600 scoreMean 1.2 pv C3])";

/// Java `SGFAnalysisWrnRoundTripTest`: every analysis slot keeps its own breadth through save and
/// reopen; a known 0 is written (`wrn=` after the six scalars and `rootVisits=`), an unknown one
/// is not, and the three never take each other's place. The summary shows only a known non-zero
/// breadth.
#[test]
fn known_zero_and_unknown_breadths_round_trip_apart() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open_text(&mut wb, BREADTHS);
    let saved = wb.begin_save("breadth.sgf", AP).text;
    let expected = [
        (Some(Some(0.1)), None),
        (Some(Some(0.5)), Some(Some(0.0))),
        (Some(Some(0.0)), None),
        (Some(None), None),
    ];
    assert_eq!(breadths(&saved), expected, "{saved}");
    assert_eq!(
        headers(&saved, "LZ"),
        [
            "KataGo 44.0 200 1.2 0.7 0 rootVisits=200 wrn=0.5",
            "KataGo 40.0 300 -1 0.8 1.5 wrn=0.0",
            "b11 44.0 200 1.2 0.7 0.5 rootVisits=200",
        ]
    );
    assert_eq!(
        headers(&saved, "LZ2"),
        ["Second 55.0 230 -2.5 1.3 1 rootVisits=230 wrn=0.0"]
    );
    assert_eq!(
        headers(&saved, "LZOP"),
        ["KataGo 45.0 12k 2.5 1.2 -2 rootVisits=12345 wrn=0.1"]
    );
    let rec = sgf::read(&saved).unwrap();
    let line: Vec<NodeId> = std::iter::successors(rec.main_child(ROOT), |&n| rec.main_child(n)).collect();
    let comment = |i: usize| rec.node(line[i]).comment.clone();
    assert!(
        comment(0).starts_with("note\n\n") && comment(0).ends_with("贴目: 7.5 广度:0.5"),
        "{}",
        comment(0)
    );
    assert!(
        comment(1).ends_with("贴目: 7.5 激进度:1.5"),
        "a known 0 is not shown: {}",
        comment(1)
    );
    assert!(
        comment(2).ends_with("贴目: 7.5 激进度:0.5"),
        "an unknown one is not shown: {}",
        comment(2)
    );

    // Read back, the same file again.
    open_text(&mut wb, &saved);
    assert_eq!(wb.begin_save("again.sgf", AP).text, saved);
}

/// Java `headerOnlyKnownZeroUnknownAndInvalidExtensionsSurviveTwoRounds`: a missing, empty,
/// unreadable or out-of-range `wrn=` (the last one counts) reads as unknown without an error and
/// leaves the rest of the analysis as it is; 0 to 2 is known.
#[test]
fn an_unreadable_or_out_of_range_breadth_reads_as_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let cases = [
        ("", None),
        (" wrn=", None),
        (" wrn=-0.1", None),
        (" wrn=2.01", None),
        (" wrn=3", None),
        (" wrn=NaN", None),
        (" wrn=Infinity", None),
        (" wrn=-Infinity", None),
        (" wrn=bad", None),
        (" wrn=0.5 wrn=bad", None),
        (" wrn=0", Some("0.0")),
        (" wrn=0.04", Some("0.04")),
        (" wrn=2", Some("2.0")),
        (" wrn=bad wrn=0.1", Some("0.1")),
    ];
    for (extension, known) in cases {
        open_text(
            &mut wb,
            &format!(
                "(;SZ[9];B[ee]LZ[KataGo 44 12.3k 1.2 0.7 -2 rootVisits=12345{extension}\n\
                 move C3 visits 150 winrate 5600 scoreMean 1.2 pv C3])"
            ),
        );
        wb.navigate(lizzie_core::browse::Navigation::Forward(1));
        let a = wb.view(false).analysis.expect("the analysis is read");
        assert_eq!(
            (a.visits, a.winrate, a.score_lead, a.score_stdev),
            (12345, 56.0, Some(1.2), Some(0.7)),
            "{extension}"
        );
        let saved = wb.begin_save("invalid.sgf", AP).text;
        let header = match known {
            Some(w) => format!("KataGo 44.0 12k 1.2 0.7 -2 rootVisits=12345 wrn={w}"),
            None => "KataGo 44.0 12k 1.2 0.7 -2 rootVisits=12345".into(),
        };
        assert_eq!(headers(&saved, "LZ"), [header], "{extension}");
    }
}

/// Records this product wrote before breadths were saved (`[scoreStdev [pda]] rootVisits=` or
/// fewer header fields) read with an unknown breadth and save as they were.
#[test]
fn records_without_a_breadth_read_and_save_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let old = "(;SZ[9]KM[7.5];B[ee]LZ[KataGo 44.0 200 1.2 0.7 0 rootVisits=200\n\
        move C3 visits 150 winrate 5600 prior 3000 scoreMean 1.20 order 0 pv C3 D4]\
        ;W[cc]LZ[KataGo 40.0 300 -1 0.8\nmove D4 visits 300 winrate 6000 prior 2000 scoreMean -1.00 order 0 pv D4]\
        ;B[dd]LZ[LeelaZero 60.0 1.3k\nmove C7 visits 900 winrate 4000 prior 1000 order 0 pv C7])";
    open_text(&mut wb, old);
    wb.set_append_winrate_to_comment(false).unwrap();
    let saved = wb.begin_save("old.sgf", AP).text;
    assert_eq!(
        breadths(&saved)[1..],
        [(Some(None), None), (Some(None), None), (Some(None), None)]
    );
    assert_eq!(
        headers(&saved, "LZ"),
        [
            "KataGo 44.0 200 1.2 0.7 0 rootVisits=200",
            "KataGo 40.0 300 -1 0.8",
            "LeelaZero 60.0 1.3k"
        ]
    );
    wb.navigate(lizzie_core::browse::Navigation::Forward(1));
    let a = wb.view(false).analysis.unwrap();
    assert_eq!(
        (a.visits, a.winrate, a.score_lead, a.score_stdev),
        (200, 56.0, Some(1.2), Some(0.7))
    );
    assert_eq!(
        a.candidates.iter().map(|c| (c.visits, c.pv.len())).collect::<Vec<_>>(),
        [(150, 2)]
    );
}

/// Copying the record (复制棋谱到剪贴板, then pasting it) keeps each breadth and whether it is
/// known; 清除分析信息 clears it with the analysis, of the current move or of all (both engines'
/// in 双引擎模式).
#[test]
fn copying_keeps_breadths_and_clearing_the_analysis_clears_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open_text(&mut wb, BREADTHS);
    let copied = wb.record_text(AP);
    let mut pasted = workbench(&dir.path().join("pasted"));
    open_text(&mut pasted, &copied);
    let saved = pasted.begin_save("pasted.sgf", AP).text;
    assert_eq!(breadths(&saved), breadths(&wb.begin_save("copied.sgf", AP).text));
    assert_eq!(
        breadths(&saved)[1..3],
        [(Some(Some(0.5)), Some(Some(0.0))), (Some(Some(0.0)), None)]
    );

    pasted.apply_layout(LayoutId::BuiltIn(Format::DoubleEngine)).unwrap();
    pasted.navigate(lizzie_core::browse::Navigation::Forward(1));
    pasted.clear_analysis_info(AnalysisScope::Current);
    let cleared = pasted.begin_save("cleared.sgf", AP).text;
    assert_eq!(
        breadths(&cleared),
        [
            (Some(Some(0.1)), None),
            (None, None),
            (Some(Some(0.0)), None),
            (Some(None), None)
        ],
        "the current move's analysis and breadth go, the others stay"
    );
    pasted.clear_analysis_info(AnalysisScope::All);
    let cleared = pasted.begin_save("cleared.sgf", AP).text;
    assert!(!cleared.contains("wrn="), "{cleared}");
}

/// The same header field by field: words equal, numbers and `name=` values equal as numbers.
fn same_fields(ours: &str, java: &str) -> bool {
    let (a, b): (Vec<_>, Vec<_>) = (ours.split_whitespace().collect(), java.split_whitespace().collect());
    let number = |t: &str| t.parse::<f64>().ok();
    a.len() == b.len()
        && a.iter()
            .zip(&b)
            .all(|(x, y)| match (x.split_once('='), y.split_once('=')) {
                (Some((k, v)), Some((l, w))) => k == l && number(v).is_some() && number(v) == number(w),
                (None, None) => x == y || number(x).is_some_and(|n| Some(n) == number(y)),
                _ => false,
            })
}

/// Interoperation with the fixed Java: `fixtures/analysis/java-breadth.sgf` was written by its
/// `SGFParser.saveToString` after `BoardData.adoptOrdinaryAnalysis` took results of engines
/// whose breadth was 0.5 and 0 (0.1 for the secondary engine), and a result published without a
/// source engine (`tryToSetBestMovesWithStatus(..., false, ...)`). The breadths read back as Java
/// wrote them, and saving writes every analysis header with the same fields in the same order.
#[test]
fn a_java_written_breadth_reads_the_same_and_saves_in_the_java_layout() {
    let java = include_str!("fixtures/analysis/java-breadth.sgf");
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    open_text(&mut wb, java);
    wb.set_append_winrate_to_comment(false).unwrap();
    let saved = wb.begin_save("java.sgf", AP).text;
    let expected = [
        (None, None),
        (Some(Some(0.5)), Some(Some(0.1))),
        (Some(Some(0.0)), None),
        (Some(None), None),
    ];
    assert_eq!(breadths(java), expected);
    assert_eq!(breadths(&saved), expected, "{saved}");
    for tag in ["LZ", "LZ2"] {
        let (ours, theirs) = (headers(&saved, tag), headers(java, tag));
        assert_eq!(ours.len(), theirs.len(), "{tag}");
        for (o, j) in ours.iter().zip(&theirs) {
            assert!(same_fields(o, j), "{tag}: {o} / {j}");
        }
    }
}
