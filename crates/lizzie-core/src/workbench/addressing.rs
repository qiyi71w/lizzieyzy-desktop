//! The record a command was sent for. The page sends, with every command, the id of the record
//! it meant: the one a dialog was opened on, or the one it showed when the user clicked or typed.
//! Another record may be open by the time the command arrives (a file dropped while the dialog
//! was open, a read that finished before its view reached the page); a command that reads or
//! changes the open record, its browsing position or its analysis does nothing then. Commands
//! that belong to no record (settings, engines, layouts, services) run whatever is open.

use super::Workbench;
use crate::api::{
    Command, CommandReply, CommandResult, CommentaryCommand, GameCommand, HumanSlCommand, MatchCommand,
    RecordReplaced, RecoveryCommand, StrengthCommand, TsumegoCommand,
};

/// Whether `command` acts on the open record: it changes the record, its browsing position or
/// its analysis results, reads the record into a file, a slot, the clipboard or a request to a
/// service, or starts something on it (a game, an analysis run over a range of its moves).
/// Every command is judged here; a new one that acts on the open record belongs in the first
/// arm.
///
/// Stopping, pausing and answering what already runs, and the moves of a running game, are not
/// held to a record: no other record is opened while a game runs, and what runs can always end.
fn addresses_record(command: &Command) -> bool {
    use Command as C;
    match command {
        C::Edit { .. }
        | C::Navigate { .. }
        | C::GotoNode { .. }
        | C::GotoMoveNumber { .. }
        | C::JumpToProblemMove { .. }
        | C::SetKomi { .. }
        | C::SetDrawBias { .. }
        | C::SetKataRules { .. }
        | C::ClearAnalysisCache { .. }
        | C::ClearAnalysisInfo { .. }
        | C::RefreshCurrentMove
        | C::PasteRecord { .. }
        | C::SaveRecord { .. }
        | C::ChooseAndSaveRecord { .. }
        | C::SaveRecordTo { .. }
        | C::ExportRecord { .. }
        | C::ExportRecordTo { .. }
        | C::CopyRecord
        | C::StartFlashAnalysis { .. }
        | C::RedoFlashAnalysis
        | C::StartAutoAnalysis { .. }
        | C::StartWholeGameAnalysis { .. }
        | C::Region { .. }
        | C::Tracking { .. }
        | C::SetPriorityPoint { .. }
        | C::ClearPriorityPoints
        | C::Score { .. } => true,
        C::Game { op } => match op {
            GameCommand::Start { .. } | GameCommand::Continue { .. } | GameCommand::EngineMove => true,
            GameCommand::Pause
            | GameCommand::Resign
            | GameCommand::End
            | GameCommand::Regret
            | GameCommand::SetAiTime { .. }
            | GameCommand::SetRandomStart { .. } => false,
        },
        C::Match { op } => match op {
            MatchCommand::Start { .. } | MatchCommand::StartToolbar => true,
            MatchCommand::Stop
            | MatchCommand::Pause
            | MatchCommand::SetValues { .. }
            | MatchCommand::ReviseBatchLimit { .. }
            | MatchCommand::Intervention { .. }
            | MatchCommand::ReplaceOpenings { .. }
            | MatchCommand::WinrateImageDone { .. }
            | MatchCommand::ConfirmRules { .. }
            | MatchCommand::ReviseParameters { .. } => false,
        },
        C::HumanSl { op } => match op {
            HumanSlCommand::Start { .. } => true,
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
            | HumanSlCommand::ReviewFrom { .. } => false,
        },
        C::Tsumego { op } => match op {
            // Asking whether a picture could come in changes nothing.
            TsumegoCommand::Exit { .. } | TsumegoCommand::CheckImport => false,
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
            | TsumegoCommand::ResetStudyKomi => true,
        },
        // 存档与读档 writes the open record into a slot; what names its slot, the panel's
        // settings and the automatic saves (the record open at their moment) are of no record.
        C::Recovery { op } => match op {
            RecoveryCommand::NewSlot { .. } | RecoveryCommand::OverwriteSlot { .. } => true,
            RecoveryCommand::RenameSlot { .. }
            | RecoveryCommand::LoadSlot { .. }
            | RecoveryCommand::DeleteSlot { .. }
            | RecoveryCommand::DeleteAllSlots
            | RecoveryCommand::SetSettings { .. }
            | RecoveryCommand::AutoSave { .. }
            | RecoveryCommand::ExitAutoSave { .. } => false,
        },
        // AI 讲解 sends the open record's positions to the service and writes its comments.
        C::Commentary { op } => match op {
            CommentaryCommand::Start { .. } | CommentaryCommand::Ask { .. } => true,
            CommentaryCommand::Open
            | CommentaryCommand::Close
            | CommentaryCommand::Stop
            | CommentaryCommand::SetWriteToSgf { .. }
            | CommentaryCommand::SavePreferences { .. }
            | CommentaryCommand::ReloadKnowledge => false,
        },
        // 棋力评估's 开始计算 prepares the open record's game; its resumption after the model
        // download names no record and is held to the game it was asked for by the core.
        C::Strength { op } => match op {
            StrengthCommand::RunHumanSl { .. } => true,
            StrengthCommand::Report
            | StrengthCommand::SelectModel { .. }
            | StrengthCommand::ImportModel { .. }
            | StrengthCommand::SetBackground { .. }
            | StrengthCommand::CancelHumanSl
            | StrengthCommand::PreviewPhases { .. }
            | StrengthCommand::SetPhaseBounds { .. } => false,
        },
        // Opening replaces whatever is open; the rest belongs to no record, names the record
        // itself (超级鹰眼's jumps, 野狐 start, a rules prompt's answer) or ends what runs.
        C::CloudAccount { .. }
        | C::CloudActivate { .. }
        | C::CloudLocal
        | C::CloudCancel
        | C::CloudCancelRequest { .. }
        | C::CloudImportQr
        | C::OpenCloudLink { .. }
        | C::Fox { .. }
        | C::Online { .. }
        | C::ReadBoard { .. }
        | C::CommentaryConnection { .. }
        | C::FoxKifu { .. }
        | C::TencentKifu { .. }
        | C::OgsKifu { .. }
        | C::WebBoard { .. }
        | C::Update { .. }
        | C::SshCredential { .. }
        | C::Contribution { .. }
        | C::SetAppearanceSettings { .. }
        | C::SetFrameFontSize { .. }
        | C::AddTheme { .. }
        | C::DeleteTheme { .. }
        | C::ChooseAndOpenRecord
        | C::OpenRecord { .. }
        | C::SetReplaceFileHint { .. }
        | C::ExportImage { .. }
        | C::ExportImageTo { .. }
        | C::CopyImage { .. }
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
        | C::SaveStartupRules { .. }
        | C::SetKataParam { .. }
        | C::SetKataPdaSide { .. }
        | C::SaveKataEngineParams { .. }
        | C::SetKataParamShown { .. }
        | C::SearchThreads { .. }
        | C::SaveLeelaEngineOptions { .. }
        | C::SaveCustomPda { .. }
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
        | C::SetKataEstimate { .. }
        | C::ToggleKataEstimate
        | C::SetAutoQuickAnalyze { .. }
        | C::SetLoadSgfLast { .. }
        | C::SaveAnalysisEngineSettings { .. }
        | C::GenerateAnalysisCommand { .. }
        | C::SetQuickModelEnabled { .. }
        | C::SetProblemList { .. }
        | C::CancelFlashAnalysis
        | C::SetRegionSettings { .. }
        | C::SetTrackingSettings { .. }
        | C::StopAutoAnalysis
        | C::AnswerAutoAnalysisDiff { .. }
        | C::SaveAutoAnalysisSettings { .. }
        | C::DismissAutoAnalysisTip { .. }
        | C::PauseWholeGameAnalysis
        | C::ResumeWholeGameAnalysis
        | C::StopWholeGameAnalysis
        | C::EstimateWholeGameAnalysis { .. }
        | C::Hawkeye { .. }
        | C::SetHawkeyeSettings { .. }
        | C::ExportTable { .. }
        | C::Batch { .. }
        | C::OpeningLibrary { .. }
        | C::InspectMatchRules
        | C::SetCaptureSettings { .. }
        | C::SetCaptureSensitivity { .. }
        | C::SetCaptureHideMainWindow { .. }
        | C::SetTsumegoButtonShown { .. }
        | C::SetTopToolbarSettings { .. }
        | C::SetBottomButtons { .. } => false,
    }
}

impl Workbench {
    /// The record `command` is held to: `document`, the record its sender meant, when the
    /// command acts on the open record; none for a command of no record, and for a sender that
    /// names none (acceptance automation, the command line).
    pub fn command_record(command: &Command, document: Option<u64>) -> Option<u64> {
        document.filter(|_| addresses_record(command))
    }

    /// Whether a command held to `record` ([`Self::command_record`]) may run: `record` is the
    /// open record, or the command is held to none. Asked under the lock the command runs in,
    /// before anything else the command does.
    pub fn is_open_record(&self, record: Option<u64>) -> bool {
        record.is_none_or(|id| id == self.doc.id)
    }

    /// What `command`, sent for the record `document`, is answered instead of running, before
    /// the mode gates ([`Self::game_gate`]) and everything the command does: `Unchanged` when
    /// the command acts on the open record and another one than `document` is open by now.
    /// Nothing changes then: the record keeps its content and its saved mark, its analysis
    /// stays, no setting is saved and no engine is told anything.
    pub fn record_gate(&self, command: &Command, document: Option<u64>) -> Option<CommandResult> {
        (!self.is_open_record(Self::command_record(command, document))).then_some(CommandResult::Unchanged)
    }

    /// The record a command made in place of `document` (a new board or record, a board of
    /// another size, a framed or captured problem, a game on a new board), while it is the open
    /// one, with the number of the last view built: the page that sent the command sends its
    /// next ones for that record until a later view shows it. A record that was read (a file,
    /// the clipboard, a slot, a download) is told by its own view only.
    pub fn replacement_of(&self, document: u64) -> Option<RecordReplaced> {
        self.made
            .filter(|&(from, made)| from == document && made == self.doc.id)
            .map(|(_, made)| RecordReplaced { document: made, after: self.seq })
    }

    /// What the sender of a command is answered. `result`: what the command ended with;
    /// `record`: the record it was held to ([`Self::command_record`]); `open`: the record that
    /// was open when it began. The sender is told when `result` is the `Unchanged` of a command
    /// whose record is no longer the open one (`other_record`): its dialog closes without a
    /// word, where an `Unchanged` on its own record leaves it as it is.
    pub fn reply(&self, result: CommandResult, record: Option<u64>, open: u64) -> CommandReply {
        let replaced = self.replacement_of(open);
        let other_record = result == CommandResult::Unchanged && replaced.is_none() && !self.is_open_record(record);
        CommandReply { result, replaced, other_record }
    }
}
