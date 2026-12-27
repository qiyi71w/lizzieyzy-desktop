//! 功能可用性表: on a 五子棋 record the core refuses the commands of the features the table lists,
//! with the table's reason, and ends such a feature that was running when the record became one;
//! on a Go record everything runs as before.

use lizzie_core::api::{
    Command, CommandResult, CommentaryCommand, ContributionCommand, EditCommand, FoxCommand, FoxKifuCommand,
    HawkeyeCommand, HumanSlCommand, KataEstimateMode, OgsKifuCommand, OnlineCommand, OpenSource, ScoreCommand,
    StrengthCommand, TencentKifuCommand, TsumegoCommand,
};
use lizzie_core::availability::{unavailable, Feature, TABLE};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::online::yike::LiveCategory;
use lizzie_core::record::{GameType, GomokuRule, RecordFormat};
use lizzie_core::settings::{HumanSlTrainingSettings, Storage, TsumegoFrameSettings};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::workbench::{OpenOrigin, Workbench};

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

/// A new empty record of `game_type`, confirmed when the open one has content.
fn new_record(wb: &mut Workbench, game_type: GameType) {
    let op = |confirmed| EditCommand::NewRecord {
        game_type,
        gomoku_rule: GomokuRule::Renju,
        size: None,
        confirmed,
    };
    let mut result = wb.edit(op(None)).unwrap();
    if let CommandResult::NeedsEditConfirmation { target } = result {
        result = wb.edit(op(Some(target))).unwrap();
    }
    assert_eq!(result, CommandResult::Done);
    assert_eq!(wb.view(false).document.game_type, game_type);
}

fn open(wb: &mut Workbench, sgf: &str) {
    let t = wb.begin_open(OpenOrigin::File {
        path: "/x.sgf".into(),
        source: OpenSource::Drop,
    });
    assert!(wb.complete_open(
        t,
        formats::parse(RecordFormat::Sgf, sgf).map(|r| (RecordFormat::Sgf, r))
    ));
}

fn refused(key: &str) -> Option<CommandResult> {
    Some(CommandResult::Refused {
        message_key: format!("product.{key}"),
    })
}

/// The entries of every greyed feature the spec lists, each with the reason it is refused with.
fn listed_commands() -> Vec<(Command, &'static str)> {
    use Command as C;
    let online = "gomokuUnavailableOnline";
    let estimate = "gomokuUnavailableEstimate";
    let tsumego = "gomokuUnavailableTsumego";
    vec![
        (
            C::HumanSl {
                op: HumanSlCommand::Start {
                    settings: HumanSlTrainingSettings::default(),
                    from_current: false,
                    advanced_visible: false,
                    stop_batch: false,
                    engine: None,
                },
            },
            "gomokuUnavailableAiCoach",
        ),
        (
            C::Commentary {
                op: CommentaryCommand::Open,
            },
            "gomokuUnavailableCommentary",
        ),
        (
            C::Commentary {
                op: CommentaryCommand::Ask { question: "?".into() },
            },
            "gomokuUnavailableCommentary",
        ),
        (
            C::FoxKifu {
                op: FoxKifuCommand::Open,
            },
            online,
        ),
        (
            C::FoxKifu {
                op: FoxKifuCommand::OpenGame { chessid: "1".into() },
            },
            online,
        ),
        (
            C::TencentKifu {
                op: TencentKifuCommand::Open,
            },
            online,
        ),
        (
            C::OgsKifu {
                op: OgsKifuCommand::Open,
            },
            online,
        ),
        (
            C::Online {
                op: OnlineCommand::LoadLiveList {
                    category: LiveCategory::default(),
                    more: false,
                },
            },
            online,
        ),
        (
            C::Online {
                op: OnlineCommand::FollowLive {
                    url: "https://home.yikeweiqi.com/".into(),
                },
            },
            online,
        ),
        (
            C::Fox {
                op: FoxCommand::Prepare,
            },
            "gomokuUnavailableFoxAi",
        ),
        (
            C::Strength {
                op: StrengthCommand::Report,
            },
            "gomokuUnavailableStrength",
        ),
        (
            C::Tsumego {
                op: TsumegoCommand::SetFrameSettings {
                    settings: TsumegoFrameSettings::default(),
                },
            },
            tsumego,
        ),
        (
            C::Tsumego {
                op: TsumegoCommand::EnterCaptured {
                    problem: CapturedProblem {
                        size: lizzie_core::record::BoardSize::STANDARD,
                        whole_board: false,
                        x: Some(0),
                        y: Some(0),
                        width: 2,
                        height: 2,
                        stones: vec![1, 2, 0, 0],
                    },
                },
            },
            tsumego,
        ),
        (
            C::Tsumego {
                op: TsumegoCommand::Enter,
            },
            tsumego,
        ),
        (
            C::Tsumego {
                op: TsumegoCommand::EnterLocalStudy,
            },
            tsumego,
        ),
        (C::ToggleKataEstimate, estimate),
        (
            C::SetKataEstimate {
                mode: KataEstimateMode::Main,
            },
            estimate,
        ),
        (
            C::Score {
                op: ScoreCommand::Toggle,
            },
            "gomokuUnavailableScore",
        ),
        (
            C::Hawkeye {
                op: HawkeyeCommand::Toggle,
            },
            "gomokuUnavailableHawkeye",
        ),
        (
            C::Contribution {
                op: ContributionCommand::Start,
            },
            "gomokuUnavailableContribution",
        ),
        (
            C::Edit {
                op: EditCommand::ContinueLadder,
            },
            "gomokuUnavailableLadder",
        ),
    ]
}

#[test]
fn the_table_lists_every_feature_greyed_on_gomoku_with_a_reason_and_none_on_go() {
    let listed = [
        Feature::AiCoach,
        Feature::AiCommentary,
        Feature::OnlineKifu,
        Feature::FoxAi,
        Feature::StrengthEstimate,
        Feature::Tsumego,
        Feature::KataEstimate,
        Feature::FinalScore,
        Feature::Hawkeye,
        Feature::Contribution,
        Feature::Ladder,
    ];
    for feature in listed {
        let rows = TABLE.iter().filter(|r| r.feature == feature).count();
        assert_eq!(rows, 1, "{feature:?} has one row");
        assert!(
            unavailable(GameType::Gomoku, feature).is_some_and(|r| !r.is_empty()),
            "{feature:?} on Gomoku"
        );
    }
    for row in TABLE {
        assert!(
            listed.contains(&row.feature),
            "{:?} is not a greyed feature of the spec",
            row.feature
        );
        assert!(!row.functions.is_empty(), "{:?} has entries", row.feature);
        assert_eq!(
            unavailable(GameType::Go, row.feature),
            None,
            "{:?} is available on Go",
            row.feature
        );
    }
}

#[test]
fn a_gomoku_record_refuses_the_listed_commands_with_the_reason_and_a_go_record_runs_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    new_record(&mut wb, GameType::Gomoku);
    for (command, reason) in listed_commands() {
        assert_eq!(wb.game_gate(&command), refused(reason), "{command:?}");
    }
    // What ends or sets a feature up is never refused, so a feature can always be closed.
    for command in [
        Command::SetKataEstimate {
            mode: KataEstimateMode::Close,
        },
        Command::Commentary {
            op: CommentaryCommand::Close,
        },
        Command::Hawkeye {
            op: HawkeyeCommand::SetSides {
                black: true,
                white: false,
            },
        },
        Command::Strength {
            op: StrengthCommand::SetBackground { enabled: true },
        },
        Command::Online {
            op: OnlineCommand::Stop,
        },
        Command::Fox { op: FoxCommand::Stop },
        Command::Edit { op: EditCommand::Pass },
    ] {
        assert_eq!(wb.game_gate(&command), None, "{command:?}");
    }
    // Back on a Go record nothing is refused.
    new_record(&mut wb, GameType::Go);
    for (command, _) in listed_commands() {
        assert_eq!(wb.game_gate(&command), None, "{command:?}");
    }
    // A Go record opened from a file, too.
    open(&mut wb, "(;GM[1]SZ[19];B[pd])");
    for (command, _) in listed_commands() {
        assert_eq!(wb.game_gate(&command), None, "{command:?}");
    }
}

#[test]
fn running_features_end_when_the_record_becomes_gomoku() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    let start = |wb: &mut Workbench| {
        assert!(wb.hawkeye(HawkeyeCommand::Toggle).unwrap());
        assert!(wb.score(ScoreCommand::Toggle).unwrap());
        wb.commentary(CommentaryCommand::Open).unwrap();
        wb.set_kata_estimate(KataEstimateMode::Main).unwrap();
        let v = wb.view(false);
        assert!(v.hawkeye.is_some() && v.score.is_some() && v.commentary.open && v.kata_estimate.state.shown);
    };
    let ended = |wb: &mut Workbench| {
        let v = wb.view(false);
        assert_eq!(v.document.game_type, GameType::Gomoku);
        assert!(v.hawkeye.is_none(), "超级鹰眼 closes");
        assert!(!v.settings.hawkeye.show_frame, "as its toggle closes it");
        assert!(v.score.is_none(), "终局点目 ends");
        assert!(!v.commentary.open, "AI 解说 closes");
        assert!(!v.kata_estimate.state.shown, "Kata形势 is not shown");
        assert!(v.settings.display.kata_estimate.shown, "the choice stays");
    };
    // Opening a Gomoku file.
    start(&mut wb);
    open(&mut wb, "(;GM[4]RU[Renju]SZ[15];B[hh])");
    ended(&mut wb);
    // A new Gomoku record.
    new_record(&mut wb, GameType::Go);
    assert!(wb.view(false).kata_estimate.state.shown, "a Go record shows Kata形势 as chosen again");
    start(&mut wb);
    new_record(&mut wb, GameType::Gomoku);
    ended(&mut wb);
    // The empty record changing its 棋类.
    new_record(&mut wb, GameType::Go);
    start(&mut wb);
    assert_eq!(
        wb.edit(EditCommand::SetGameType {
            game_type: GameType::Gomoku
        })
        .unwrap(),
        CommandResult::Done
    );
    ended(&mut wb);
    // A Go record keeps them running.
    new_record(&mut wb, GameType::Go);
    start(&mut wb);
    open(&mut wb, "(;SZ[19];B[pd])");
    let v = wb.view(false);
    assert!(v.hawkeye.is_some() && v.score.is_some() && v.commentary.open && v.kata_estimate.state.shown);
}

/// Imports Java settings that open 超级鹰眼 and show Kata形势.
fn import_java_showing_hawkeye_and_estimate(wb: &mut Workbench, root: &std::path::Path) {
    let java = root.join("java");
    std::fs::create_dir_all(&java).unwrap();
    let ui = serde_json::json!({ "ui": { "show-badmoves-frame": true, "show-katago-estimate": true } });
    std::fs::write(java.join("config.txt"), ui.to_string()).unwrap();
    let candidate = lizzie_core::java_import::read(&lizzie_core::java_import::JavaSource::new(&java, None)).unwrap();
    let preview = wb.preview_java_import(candidate);
    wb.apply_java_import(preview.id, &[], false, false, true, None)
        .unwrap()
        .unwrap();
}

#[test]
fn imported_settings_do_not_bring_back_features_a_gomoku_record_cannot_use() {
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    new_record(&mut wb, GameType::Gomoku);
    import_java_showing_hawkeye_and_estimate(&mut wb, dir.path());
    let v = wb.view(false);
    assert!(v.hawkeye.is_none(), "超级鹰眼 stays closed");
    assert!(!v.kata_estimate.state.shown, "Kata形势 stays off");
    new_record(&mut wb, GameType::Go);
    assert!(wb.view(false).kata_estimate.state.shown, "imported as shown, on a Go record");
    // On a Go record the same import opens them.
    let dir = tempfile::tempdir().unwrap();
    let mut wb = workbench(dir.path());
    import_java_showing_hawkeye_and_estimate(&mut wb, dir.path());
    let v = wb.view(false);
    assert!(v.hawkeye.is_some() && v.kata_estimate.state.shown);
}

#[cfg(unix)]
#[test]
fn hawkeye_closes_on_a_gomoku_record_even_when_the_settings_cannot_be_saved() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let config_dir = dir.path().join("config");
    let mut wb = workbench(dir.path());
    assert!(wb.hawkeye(HawkeyeCommand::Toggle).unwrap());
    assert!(wb.view(false).hawkeye.is_some());
    let set = |mode| std::fs::set_permissions(&config_dir, std::fs::Permissions::from_mode(mode)).unwrap();
    set(0o555);
    open(&mut wb, "(;GM[4]RU[Renju]SZ[15];B[hh])");
    set(0o755);
    let v = wb.view(false);
    assert_eq!(v.document.game_type, GameType::Gomoku);
    assert!(v.hawkeye.is_none(), "超级鹰眼 closes although remembering that failed");
}
