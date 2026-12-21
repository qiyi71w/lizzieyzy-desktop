//! 功能可用性表: the features a record's 棋类 cannot use, with the reason. It is the only source
//! for which features are unavailable on a 五子棋 record: the core refuses their commands with
//! the reason ([`refusal`]), and the menus, toolbars and function search grey their entries with
//! the same reason (the table reaches the UI through the generated contract, by function id).
//! A feature without a row is available on every 棋类. Every command is judged here
//! ([`feature_of`] names no catch-all), so a new command cannot skip the judgement.

use crate::api::{
    Command, CommentaryCommand, ContributionCommand, EditCommand, FoxCommand, FoxKifuCommand, HawkeyeCommand,
    HumanSlCommand, KataEstimateMode, OgsKifuCommand, OnlineCommand, ScoreCommand, StrengthCommand, TencentKifuCommand,
    TsumegoCommand,
};
use crate::record::GameType;

/// A feature that depends on Go: on score lead, on territory or on Go knowledge, or one whose
/// sources only have Go games.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feature {
    /// AI 陪练.
    AiCoach,
    /// AI 解说.
    AiCommentary,
    /// 在线棋谱: 野狐棋谱, 腾讯棋谱, OGS棋谱 and 弈客 (直播, 网页版, 大厅).
    OnlineKifu,
    /// 野狐 AI 直连.
    FoxAi,
    /// 棋力评估.
    StrengthEstimate,
    /// 死活题 and 抓取死活题.
    Tsumego,
    /// 形势判断 (Kata形势).
    KataEstimate,
    /// 终局点目.
    FinalScore,
    /// 超级鹰眼.
    Hawkeye,
    /// 跑谱贡献.
    Contribution,
    /// 征子 (自动补完征子).
    Ladder,
}

/// One row of the table: the feature, the function ids of its entries (menu items and submenus,
/// toolbar controls, function search targets; a menu item without an id by its resource key),
/// and the 棋类 it is unavailable on with the reason (a product message key).
#[derive(Clone, Copy, Debug)]
pub struct FeatureRow {
    pub feature: Feature,
    pub functions: &'static [&'static str],
    pub unavailable: &'static [(GameType, &'static str)],
}

const GOMOKU: GameType = GameType::Gomoku;

pub const TABLE: &[FeatureRow] = &[
    FeatureRow {
        feature: Feature::AiCoach,
        functions: &["game.ai-coach", "menu.newHumanSlGame", "humansl.training-mode"],
        unavailable: &[(GOMOKU, "gomokuUnavailableAiCoach")],
    },
    FeatureRow {
        feature: Feature::AiCommentary,
        functions: &["analysis.commentary"],
        unavailable: &[(GOMOKU, "gomokuUnavailableCommentary")],
    },
    FeatureRow {
        feature: Feature::OnlineKifu,
        functions: &[
            "toolbar.online-kifu",
            "menu.foxKifu",
            "fox.after-get",
            "menu.tencentKifu",
            "tencent.after-get",
            "menu.ogsKifu",
            "ogs.after-get",
            "menu.yikeLive",
            "menu.yikeLiveWeb",
            "menu.yikeRoom",
        ],
        unavailable: &[(GOMOKU, "gomokuUnavailableOnline")],
    },
    FeatureRow {
        feature: Feature::FoxAi,
        functions: &["Fox.title"],
        unavailable: &[(GOMOKU, "gomokuUnavailableFoxAi")],
    },
    FeatureRow {
        feature: Feature::StrengthEstimate,
        functions: &["menu.playerStrengthEstimate", "strength.phase-bounds"],
        unavailable: &[(GOMOKU, "gomokuUnavailableStrength")],
    },
    FeatureRow {
        feature: Feature::Tsumego,
        functions: &[
            "game.tsumego",
            "game.local-study",
            "menu.captureTsumeGo",
            "menu.pasteTsumegoImage",
            "menu.openTsumegoImage",
        ],
        unavailable: &[(GOMOKU, "gomokuUnavailableTsumego")],
    },
    FeatureRow {
        feature: Feature::KataEstimate,
        functions: &[
            "menu.kataEstimate",
            "kataEstimate.Close",
            "kataEstimate.Hide",
            "kataEstimate.Main",
            "kataEstimate.Sub",
            "kataEstimate.Both",
            "menu.kataEstimateSaveState",
            "menu.kataEstimateByTransparentSmall",
            "kataEstimate.Transparent",
            "kataEstimate.TransparentNotOnLive",
            "kataEstimate.BigBelow",
            "kataEstimate.BySize",
            "menu.kataEstimateInPureNet",
            "pureEstimate.Small",
            "pureEstimate.Transparent",
            "pureEstimate.TransparentNotOnLive",
            "pureEstimate.BigBelow",
            "pureEstimate.BySize",
            "menu.useMovesOwnership",
            "menu.useKataEstimateShortcut",
        ],
        unavailable: &[(GOMOKU, "gomokuUnavailableEstimate")],
    },
    FeatureRow {
        feature: Feature::FinalScore,
        functions: &["menu.scoreGame"],
        unavailable: &[(GOMOKU, "gomokuUnavailableScore")],
    },
    FeatureRow {
        feature: Feature::Hawkeye,
        functions: &["analysis.bad-moves"],
        unavailable: &[(GOMOKU, "gomokuUnavailableHawkeye")],
    },
    FeatureRow {
        feature: Feature::Contribution,
        functions: &[
            "Menu.contributeMenu",
            "menu.kataGoDistributedTraining",
            "menu.kataGoTrainingSettings",
            "menu.kataGoOfficialWebsite",
        ],
        unavailable: &[(GOMOKU, "gomokuUnavailableContribution")],
    },
    FeatureRow {
        feature: Feature::Ladder,
        functions: &["menu.continueLadder"],
        unavailable: &[(GOMOKU, "gomokuUnavailableLadder")],
    },
];

/// Why `feature` is unavailable on a record of `game_type` (a product message key), or `None`
/// when it is available.
pub fn unavailable(game_type: GameType, feature: Feature) -> Option<&'static str> {
    TABLE
        .iter()
        .filter(|row| row.feature == feature)
        .flat_map(|row| row.unavailable)
        .find(|(t, _)| *t == game_type)
        .map(|(_, reason)| *reason)
}

/// The refusal's message key when `command` belongs to a feature unavailable on a record of
/// `game_type`: `product.` and the reason's key.
pub fn refusal(game_type: GameType, command: &Command) -> Option<String> {
    feature_of(command)
        .and_then(|feature| unavailable(game_type, feature))
        .map(|reason| format!("product.{reason}"))
}

/// The feature a command starts or acts in, for the commands a record's 棋类 can refuse: what
/// opens, starts or applies a feature. Closing, stopping and settings of a feature are judged
/// available, so a feature that was running can always end.
pub fn feature_of(command: &Command) -> Option<Feature> {
    use Command as C;
    match command {
        C::HumanSl { op } => match op {
            HumanSlCommand::Start { .. } => Some(Feature::AiCoach),
            HumanSlCommand::CancelPreparation
            | HumanSlCommand::Pass
            | HumanSlCommand::TakeBack
            | HumanSlCommand::Resign
            | HumanSlCommand::RetryAi
            | HumanSlCommand::Hint
            | HumanSlCommand::Decide { .. }
            | HumanSlCommand::Finish
            | HumanSlCommand::Abort
            | HumanSlCommand::AbortThen { .. }
            | HumanSlCommand::ReviewFrom { .. } => None,
        },
        C::Commentary { op } => match op {
            CommentaryCommand::Open | CommentaryCommand::Start { .. } | CommentaryCommand::Ask { .. } => {
                Some(Feature::AiCommentary)
            }
            CommentaryCommand::Close
            | CommentaryCommand::Stop
            | CommentaryCommand::SetWriteToSgf { .. }
            | CommentaryCommand::SavePreferences { .. }
            | CommentaryCommand::ReloadKnowledge => None,
        },
        C::FoxKifu { op } => match op {
            FoxKifuCommand::Open
            | FoxKifuCommand::Search { .. }
            | FoxKifuCommand::Page { .. }
            | FoxKifuCommand::OpenGame { .. } => Some(Feature::OnlineKifu),
            FoxKifuCommand::SetAfterGet { .. } | FoxKifuCommand::ClearRecent => None,
        },
        C::TencentKifu { op } => match op {
            TencentKifuCommand::Open
            | TencentKifuCommand::Search { .. }
            | TencentKifuCommand::Page { .. }
            | TencentKifuCommand::OpenGame { .. } => Some(Feature::OnlineKifu),
            TencentKifuCommand::SetAfterGet { .. } | TencentKifuCommand::ClearRecent => None,
        },
        C::OgsKifu { op } => match op {
            OgsKifuCommand::Open
            | OgsKifuCommand::Search { .. }
            | OgsKifuCommand::Page { .. }
            | OgsKifuCommand::OpenGame { .. } => Some(Feature::OnlineKifu),
            OgsKifuCommand::SetAfterGet { .. } | OgsKifuCommand::ClearRecent | OgsKifuCommand::Close => None,
        },
        // 弈客直播's list and following a game from it, and 弈客's web pages. 打开在线链接 (`Open`)
        // reads a link of any source into a new Go record: available.
        C::Online { op } => match op {
            OnlineCommand::FollowLive { .. }
            | OnlineCommand::LoadLiveList { .. }
            | OnlineCommand::BrowserLoad { .. } => Some(Feature::OnlineKifu),
            OnlineCommand::Open { .. }
            | OnlineCommand::Stop
            | OnlineCommand::SetAlwaysGotoLast { .. }
            | OnlineCommand::SetOpenHtmlOnLive { .. }
            | OnlineCommand::BrowserStopSync => None,
        },
        C::Fox { op } => match op {
            FoxCommand::Prepare | FoxCommand::Start { .. } => Some(Feature::FoxAi),
            FoxCommand::Stop | FoxCommand::ReturnLive | FoxCommand::SetPda { .. } => None,
        },
        C::Strength { op } => match op {
            StrengthCommand::Report | StrengthCommand::RunHumanSl { .. } | StrengthCommand::PreviewPhases { .. } => {
                Some(Feature::StrengthEstimate)
            }
            StrengthCommand::SelectModel { .. }
            | StrengthCommand::ImportModel { .. }
            | StrengthCommand::SetBackground { .. }
            | StrengthCommand::CancelHumanSl
            | StrengthCommand::SetPhaseBounds { .. } => None,
        },
        C::SetKataEstimate { mode } => match mode {
            KataEstimateMode::Close => None,
            KataEstimateMode::Hide | KataEstimateMode::Main | KataEstimateMode::Sub | KataEstimateMode::Both => {
                Some(Feature::KataEstimate)
            }
        },
        C::ToggleKataEstimate => Some(Feature::KataEstimate),
        C::Score { op } => match op {
            ScoreCommand::Toggle | ScoreCommand::Point { .. } | ScoreCommand::Recalculate | ScoreCommand::Confirm => {
                Some(Feature::FinalScore)
            }
        },
        C::Hawkeye { op } => match op {
            HawkeyeCommand::Toggle => Some(Feature::Hawkeye),
            HawkeyeCommand::SetSides { .. }
            | HawkeyeCommand::GotoRow { .. }
            | HawkeyeCommand::GotoMove { .. }
            | HawkeyeCommand::GotoMoveNumber { .. } => None,
        },
        C::Contribution { op } => match op {
            ContributionCommand::Start => Some(Feature::Contribution),
            ContributionCommand::SaveSettings { .. }
            | ContributionCommand::SetPassword { .. }
            | ContributionCommand::PasswordState { .. }
            | ContributionCommand::PauseResume
            | ContributionCommand::SlowQuit
            | ContributionCommand::ForceQuit
            | ContributionCommand::CloseView
            | ContributionCommand::WatchGame { .. }
            | ContributionCommand::SaveAllGames
            | ContributionCommand::SetWatchSettings { .. }
            | ContributionCommand::ToggleResultHidden
            | ContributionCommand::SetShowMenu { .. }
            | ContributionCommand::SavedEngines
            | ContributionCommand::Qualify { .. }
            | ContributionCommand::ChooseFile { .. }
            | ContributionCommand::OpenLink { .. } => None,
        },
        C::Edit { op } => edit_feature(op),
        C::Tsumego { op } => match op {
            TsumegoCommand::Exit { .. } => None,
            TsumegoCommand::Enter
            | TsumegoCommand::PickTarget { .. }
            | TsumegoCommand::StartProof { .. }
            | TsumegoCommand::SetProofThreats { .. }
            | TsumegoCommand::StopProof { .. }
            | TsumegoCommand::TryProof { .. }
            | TsumegoCommand::ReadPosition { .. }
            | TsumegoCommand::ReadReplies { .. }
            | TsumegoCommand::DeepRead { .. }
            | TsumegoCommand::SelectReply { .. }
            | TsumegoCommand::StopReading { .. }
            | TsumegoCommand::SetImportReading { .. }
            | TsumegoCommand::SkipImportReading { .. }
            | TsumegoCommand::ImportProblem { .. }
            | TsumegoCommand::SelectReading { .. }
            | TsumegoCommand::TryReading { .. }
            | TsumegoCommand::RequestReference { .. }
            | TsumegoCommand::TryReference { .. }
            | TsumegoCommand::BrowseProof { .. }
            | TsumegoCommand::TryBranch { .. }
            | TsumegoCommand::ClearTarget { .. }
            | TsumegoCommand::SelectTarget { .. }
            | TsumegoCommand::EnterLocalStudy
            | TsumegoCommand::EnterCaptured { .. }
            | TsumegoCommand::CheckImport
            | TsumegoCommand::ToggleProblemStone { .. }
            | TsumegoCommand::SetProblemStone { .. }
            | TsumegoCommand::ClearProblem
            | TsumegoCommand::SetProblemToPlay { .. }
            | TsumegoCommand::AlignProblem { .. }
            | TsumegoCommand::NudgeProblem { .. }
            | TsumegoCommand::SetFrameSettings { .. }
            | TsumegoCommand::StartAnalysis
            | TsumegoCommand::SwitchToEditing
            | TsumegoCommand::KeepOnMainBoard
            | TsumegoCommand::ExportProblemSgf { .. }
            | TsumegoCommand::ExportProblemSgfTo { .. }
            | TsumegoCommand::SwitchMode { .. }
            | TsumegoCommand::AddStudyRegion { .. }
            | TsumegoCommand::UndoStudyRegion
            | TsumegoCommand::ClearStudyRegions
            | TsumegoCommand::SetStudyDepth { .. }
            | TsumegoCommand::FlipStudyToPlay
            | TsumegoCommand::BalanceKomi
            | TsumegoCommand::CancelBalanceKomi
            | TsumegoCommand::SetStudyKomi { .. }
            | TsumegoCommand::ResetStudyKomi => Some(Feature::Tsumego),
        },
        C::CloudAccount { .. }
        | C::CloudActivate { .. }
        | C::CloudLocal
        | C::CloudCancel
        | C::CloudCancelRequest { .. }
        | C::CloudImportQr
        | C::OpenCloudLink { .. }
        | C::ReadBoard { .. }
        | C::CommentaryConnection { .. }
        | C::WebBoard { .. }
        | C::Update { .. }
        | C::SshCredential { .. }
        | C::SetAppearanceSettings { .. }
        | C::SetFrameFontSize { .. }
        | C::AddTheme { .. }
        | C::DeleteTheme { .. }
        | C::ChooseAndOpenRecord
        | C::OpenRecord { .. }
        | C::PasteRecord { .. }
        | C::SaveRecord { .. }
        | C::ChooseAndSaveRecord { .. }
        | C::SaveRecordTo { .. }
        | C::SetReplaceFileHint { .. }
        | C::ExportRecord { .. }
        | C::ExportRecordTo { .. }
        | C::CopyRecord
        | C::ExportImage { .. }
        | C::ExportImageTo { .. }
        | C::CopyImage { .. }
        | C::Recovery { .. }
        | C::Navigate { .. }
        | C::GotoNode { .. }
        | C::GotoMoveNumber { .. }
        | C::SetReadKomi { .. }
        | C::SetAppendWinrateToComment { .. }
        | C::SetLanguage { .. }
        | C::Restart
        | C::SetOnboarding { .. }
        | C::SetOnboardingReopen { .. }
        | C::SetPlaySound { .. }
        | C::SetStoneSounds { .. }
        | C::ClearPersonalData
        | C::ResetUiPosition
        | C::OpenLogFolder
        | C::ExportDiagnostics
        | C::ToggleAnalysis
        | C::HoldAnalysis { .. }
        | C::ClearAnalysisCache { .. }
        | C::ClearAnalysisInfo { .. }
        | C::RefreshCurrentMove
        | C::SwitchEngine { .. }
        | C::RetryEngine { .. }
        | C::RestartEngine
        | C::ShutdownEngines { .. }
        | C::DisconnectZhizi
        | C::ApplyLayout { .. }
        | C::SaveLayouts { .. }
        | C::SaveLayoutAs { .. }
        | C::RestoreBuiltInLayout { .. }
        | C::ChooseFloatBoardMode { .. }
        | C::ToggleIndependentBoard { .. }
        | C::CloseIndependentBoard { .. }
        | C::SwitchSecondaryEngine { .. }
        | C::RestartSecondaryEngine
        | C::ShutdownSecondaryEngine
        | C::SaveEngineSettings { .. }
        | C::SetAnalysisSettings { .. }
        | C::SaveInitSettings { .. }
        | C::SetKomi { .. }
        | C::SetKataRules { .. }
        | C::SetDrawBias { .. }
        | C::SaveStartupRules { .. }
        | C::SetKataParam { .. }
        | C::SetKataPdaSide { .. }
        | C::SaveKataEngineParams { .. }
        | C::SetKataParamShown { .. }
        | C::SearchThreads { .. }
        | C::SaveLeelaEngineOptions { .. }
        | C::SaveCustomPda { .. }
        | C::SetPriorityPoint { .. }
        | C::ClearPriorityPoints
        | C::SendGtpCommand { .. }
        | C::SetConsoleVisible { .. }
        | C::SetFullTrace { .. }
        | C::SetLogging { .. }
        | C::SetQuickLinks { .. }
        | C::LaunchQuickLink { .. }
        | C::ChooseQuickLinkProgram { .. }
        | C::SetPonderLimitTips { .. }
        | C::SetAnalyzeSides { .. }
        | C::AnswerRulesPrompt { .. }
        | C::ChooseJavaFolder { .. }
        | C::PreviewJavaImport { .. }
        | C::ApplyJavaImport { .. }
        | C::CancelJavaImportCopy
        | C::Resource { .. }
        | C::Tuning { .. }
        | C::SetEditSettings { .. }
        | C::ClickReview { .. }
        | C::SetDisplaySettings { .. }
        | C::TogglePanel { .. }
        | C::SetPanelSettings { .. }
        | C::SetLayoutPanels { .. }
        | C::SetBigWinrate { .. }
        | C::SetPanelSizes { .. }
        | C::NudgeBoardPosition { .. }
        | C::RestoreDefaultPanelSizes
        | C::SetPanelArrangement { .. }
        | C::SetBottomToolbar { .. }
        | C::ToggleRawNet
        | C::StopRawNet
        | C::SetAutoQuickAnalyze { .. }
        | C::SetLoadSgfLast { .. }
        | C::SaveAnalysisEngineSettings { .. }
        | C::GenerateAnalysisCommand { .. }
        | C::SetQuickModelEnabled { .. }
        | C::SetProblemList { .. }
        | C::JumpToProblemMove { .. }
        | C::StartFlashAnalysis { .. }
        | C::CancelFlashAnalysis
        | C::RedoFlashAnalysis
        | C::Region { .. }
        | C::SetRegionSettings { .. }
        | C::Tracking { .. }
        | C::SetTrackingSettings { .. }
        | C::StartAutoAnalysis { .. }
        | C::StopAutoAnalysis
        | C::AnswerAutoAnalysisDiff { .. }
        | C::SaveAutoAnalysisSettings { .. }
        | C::DismissAutoAnalysisTip { .. }
        | C::StartWholeGameAnalysis { .. }
        | C::PauseWholeGameAnalysis
        | C::ResumeWholeGameAnalysis
        | C::StopWholeGameAnalysis
        | C::EstimateWholeGameAnalysis { .. }
        | C::SetHawkeyeSettings { .. }
        | C::ExportTable { .. }
        | C::Batch { .. }
        | C::Game { .. }
        | C::Match { .. }
        // 开局库 management: settings, kept whatever the open record's 棋类 (仅五子棋 tag).
        | C::OpeningLibrary { .. }
        | C::InspectMatchRules
        | C::SetCaptureSettings { .. }
        | C::SetCaptureSensitivity { .. }
        | C::SetCaptureHideMainWindow { .. }
        | C::SetTsumegoButtonShown { .. }
        | C::SetTopToolbarSettings { .. }
        | C::SetBottomButtons { .. } => None,
    }
}

/// [`feature_of`] for an editing command.
fn edit_feature(op: &EditCommand) -> Option<Feature> {
    use EditCommand as E;
    match op {
        E::ContinueLadder => Some(Feature::Ladder),
        E::Play { .. }
        | E::Pass
        | E::Insert { .. }
        | E::EditStone { .. }
        | E::DeleteMove { .. }
        | E::DeleteMoveNoHint
        | E::DeleteBranch { .. }
        | E::MoveBranch { .. }
        | E::SetAsMain
        | E::UndoEdit
        | E::RedoEdit
        | E::ClearEditCache
        | E::ChangeTurn
        | E::PlayBestMove
        | E::PlayVariation { .. }
        | E::AddVariationAsBranch { .. }
        | E::FindMove { .. }
        | E::SetComment { .. }
        | E::ToggleMark { .. }
        | E::ClearMarks
        | E::SetGameInfo { .. }
        | E::NewBoard { .. }
        | E::ClearBoard
        | E::SetBoardSize { .. }
        | E::NewRecord { .. }
        | E::SetGameType { .. }
        | E::ApplyGomokuRules { .. }
        | E::Transform { .. }
        | E::SetSetupMode { .. }
        | E::SetupStone { .. }
        | E::SetupClearAll
        | E::SetupSideToPlay { .. }
        | E::ConvertToStartingPosition { .. }
        | E::TryPlay => None,
    }
}
