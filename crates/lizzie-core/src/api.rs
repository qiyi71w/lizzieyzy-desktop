//! The cross-language contract: commands, results, errors and the workbench projection.
//!
//! These Rust types are the single authority. `ui/src/contract/generated.ts` is generated from
//! them (see `tests/contract.rs`); the UI, its shortcuts and the acceptance channel all send the
//! same [`Command`] values and read the same [`WorkbenchView`].

mod batch;
mod contribution;
mod editing;
mod export;
mod folder;
mod fox_kifu;
mod hawkeye;
mod fox;
mod humansl;
mod humansl_settings;
mod kifu_list;
mod matches;
mod readboard;
mod ogs_kifu;
mod openings;
mod online;
mod recovery;
mod resources;
mod tencent_kifu;
mod tsumego;
mod tuning;
mod update;
mod web_board;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use contribution::*;
pub use batch::*;
pub use editing::*;
pub use export::*;
pub use folder::*;
pub use fox_kifu::*;
pub use hawkeye::*;
pub use fox::*;
pub use humansl::*;
pub use humansl_settings::*;
pub use kifu_list::*;
pub use matches::*;
pub use openings::*;
pub use readboard::*;
pub use ogs_kifu::*;
pub use online::*;
pub use recovery::*;
pub use resources::*;
pub use tencent_kifu::*;
pub use tsumego::*;
pub use tuning::*;
pub use update::*;
pub use web_board::*;
pub use crate::strength::{
    PhaseBadge, PhaseReview, PhaseSide, PhaseVerdict, StrengthConfidence, StrengthContext, StrengthModelView,
    StrengthMoveCategory, StrengthPhase, StrengthPhases, StrengthReport, StrengthSample, StrengthSegment,
    StrengthSideReport, StrengthStage, StrengthSummary,
};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum StrengthCommand {
    Report,
    SelectModel { id: String },
    ImportModel { path: String },
    SetBackground { enabled: bool },
    /// 开始计算 (HumanSL 40). `resume`: the same request after the model download it needed; it prepares
    /// the game it was asked for, else is refused with `HumanSL40.gameChanged`.
    RunHumanSl { resume: bool },
    CancelHumanSl,
    /// The phases of the shown game split at `bounds` while a divider is dragged; nothing is kept.
    PreviewPhases { bounds: [u32; 2] },
    /// Keeps the phase boundaries for this and later games (a released divider, an arrow key,
    /// 重置) and answers the phases split at them. Unusable boundaries keep the defaults.
    SetPhaseBounds { bounds: [u32; 2] },
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct StrengthView {
    pub models: Vec<StrengthModelView>,
    pub active: String,
    pub background: bool,
    pub status: StrengthStatusView,
    pub manual: Option<StrengthManualView>,
    /// Changes with the HumanSL 40 preparation, the analysis of the first 210 moves and how many
    /// later main-line moves have analysis.
    pub stamp: u64,
    /// A whole-game, flash or automatic quick analysis is running (`StrengthDialogHost.analyzing`).
    pub analyzing: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct StrengthStatusView {
    pub key: String,
    pub completed: u32,
    pub total: u32,
    pub revision: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct StrengthManualView {
    /// Numbers each admitted 开始计算 (HumanSL 40); a dialog only takes the outcome of the run it started
    /// (an earlier run's outcome stays visible until the next run is admitted).
    pub run: u32,
    pub running: bool,
    pub outcome: Option<StrengthManualOutcome>,
}
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum StrengthManualOutcome {
    Ready,
    Cancelled,
    /// `diagnosis`: the policy engine was refused before it started, with its own explanation
    /// (a packaged engine too new for this macOS).
    Failed { message_key: String, detail: Option<String>, diagnosis: Option<crate::engine::diagnosis::StartupDiagnosis> },
}

use crate::browse::Navigation;
use crate::engine::profile::{
    AnalysisSettings, CustomPdaMode, CustomPdaSettings, EngineProfile, EngineStartup, KataParamSettings,
    LeelaOptionSettings,
};
use crate::engine::runtime::{KataParam, ThreadOverride};
use crate::record::{BoardSize, GameInfo, Mark, NodeId, Point, RecordFormat, Stone};
use crate::settings::{EditSettings, Language};

/// Where an open request came from. Java only records the recent list and last folder for the
/// chooser (`loadFile(file, fromTemp=false)`); recent entries, drops and the command line open
/// "from temp" and leave both unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OpenSource {
    Chooser,
    Recent,
    Drop,
    CommandLine,
}

/// 浮动棋盘模式's items (Menu.java:1912-1972), as Java runs them on the layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum FloatBoardModeItem {
    /// 浮动主棋盘: the built-in 浮动棋盘 layout with the sub board kept in the frame and no floating
    /// sub board.
    MainBoard,
    /// 浮动小棋盘: the built-in 默认 layout with its in-frame sub board switched and the floating
    /// sub board on; the floating main board's window closes.
    SubBoard,
    /// 额外浮动棋盘: the built-in 默认 layout with the floating sub board on, and the floating main
    /// board's window (浮动主棋盘(保留原棋盘)) open.
    ExtraBoard,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum Command {
    CloudAccount { op: crate::cloud::CloudCommand, owner: u64 },
    CloudActivate { settings: crate::cloud::CloudSettings, confirmed: bool },
    CloudLocal,
    CloudCancel,
    CloudCancelRequest { owner: u64 },
    CloudImportQr,
    OpenCloudLink { custom: bool },
    Fox { op: FoxCommand },
    /// 在线棋谱 / 弈客直播 (打开在线链接, 弈客直播中心, the 弈客 web window, 同步 options).
    Online { op: OnlineCommand },
    Strength { op: StrengthCommand },
    Commentary { op: CommentaryCommand },
    /// 棋盘同步工具 (Windows).
    ReadBoard { op: ReadBoardCommand },
    CommentaryConnection { op: ConnectionCommand },
    /// 野狐棋谱 window.
    FoxKifu { op: FoxKifuCommand },
    /// 腾讯棋谱 window.
    TencentKifu { op: TencentKifuCommand },
    /// OGS 棋谱 window.
    OgsKifu { op: OgsKifuCommand },
    /// Web 旁观: start, stop, 强制结束试下.
    WebBoard { op: WebBoardCommand },
    /// 检查更新: settings, checking, preparing and installing an update.
    Update { op: UpdateCommand },
    /// SSH passwords and trusted host keys of remote engines: kept by the platform adapter, never
    /// in the settings.
    SshCredential { op: SshCredentialCommand },
    /// 跑谱贡献 (KataGo distributed training).
    Contribution { op: ContributionCommand },
    /// 主题 drafts apply together only on 保存设置 (ConfigDialog2.java:6191-6286).
    SetAppearanceSettings {
        settings: crate::appearance::AppearanceSettings,
        theme: Box<crate::appearance::ThemeSettings>,
    },
    SetFrameFontSize { size: i32 },
    AddTheme { name: String },
    DeleteTheme { name: String },
    /// "打开棋谱(O)", toolbar open buttons, `O`: the system chooser, then open the choice.
    ChooseAndOpenRecord,
    /// Open a known path (recent entry, drop, command line, automation).
    OpenRecord {
        path: String,
        source: OpenSource,
    },
    /// "从剪贴板粘贴棋谱(Ctrl+V)". `confirmed` answers the replace prompt.
    PasteRecord {
        confirmed: bool,
    },
    /// "保存(Ctrl+S)", toolbar save (`LizzieFrame.saveOriFile`): a record that has its own SGF
    /// file overwrites it, after the replace prompt while that hint is on; any other record (new,
    /// pasted, opened from GIB) goes through the save chooser. `confirmed` carries the document
    /// the user confirmed the replacement for; a different current document is asked about again.
    /// `suggested_name` is the chooser's default file name.
    SaveRecord {
        confirmed: Option<u64>,
        suggested_name: String,
    },
    /// "另存为(S)", `S` (`LizzieFrame.saveFile(false)`): the save chooser, then save there.
    ChooseAndSaveRecord {
        suggested_name: String,
    },
    /// Save to a known path (after an overwrite confirmation, automation), written exactly as
    /// named; an existing file is replaced without asking.
    SaveRecordTo {
        path: String,
    },
    /// A 人机对局 game whose automatic save failed ([`FailedGameSaveView`]); the open record is
    /// neither saved nor changed.
    FailedGame {
        id: u64,
        op: FailedGameCommand,
    },
    /// File > "打开自动保存的棋谱": the folder of automatically saved games, made when missing.
    OpenGamesFolder,
    /// 存放位置: where the 引擎与棋谱文件夹 is.
    Folder {
        op: FolderCommand,
    },
    /// Settings > "保存时显示覆盖原文件确认" and the replace prompt's "不再提示".
    SetReplaceFileHint {
        enabled: bool,
    },
    /// 文件 > 更多保存 > 保存纯净棋谱 / 保存纯净棋谱(带评论) / 保存纯净分支 (Ctrl+Shift+S, Ctrl+Alt+S):
    /// the save chooser (last folder, `*.sgf`, `suggested_name`), then write that export.
    /// `labels` word the win-rate summaries of [`ExportKind::RawWithComments`].
    ExportRecord {
        kind: ExportKind,
        suggested_name: String,
        labels: CommentLabels,
    },
    /// Write export `kind` to a known path (after `NeedsExportOverwriteConfirmation`,
    /// automation), exactly as named.
    ExportRecordTo {
        kind: ExportKind,
        path: String,
        labels: CommentLabels,
    },
    /// 复制棋谱到剪贴板 (Ctrl+C): the record as "保存" writes it, as clipboard text.
    CopyRecord,
    /// 保存主棋盘截图 (Alt+S) / 保存小棋盘截图 (Shift+S) / 保存胜率图 (Shift+Alt+S): the picture
    /// chooser (PNG, JPG, GIF, BMP; last picture folder), then write `png` (base64 PNG of the
    /// panel as shown) in the format of the chosen name. Answers `Exported`,
    /// `NeedsImageOverwriteConfirmation` or `ExportFailed`.
    ExportImage {
        png: String,
    },
    /// Write a picture to a known path (after `NeedsImageOverwriteConfirmation`, automation).
    ExportImageTo {
        path: String,
        png: String,
    },
    /// 复制主棋盘到剪贴板 (Shift+C) / 复制小棋盘到剪贴板 (Alt+C): `png` as a clipboard picture.
    CopyImage {
        png: String,
    },
    /// 存档与读档.
    Recovery {
        op: RecoveryCommand,
    },
    Navigate {
        nav: Navigation,
    },
    /// Variation tree click.
    GotoNode {
        node: NodeId,
    },
    /// Bottom bar move field + "跳转".
    GotoMoveNumber {
        number: u32,
    },
    /// File > "自动加载棋谱中的贴目".
    SetReadKomi {
        enabled: bool,
    },
    /// 记录选点信息到评论中 (Java `ui.append-winrate-to-comment`).
    SetAppendWinrateToComment {
        enabled: bool,
    },
    /// Settings language menu; takes effect after restart.
    SetLanguage {
        language: Language,
    },
    /// Ends the program as 退出 does and starts it again (the guide's language change).
    Restart,
    /// The first-use guide's (初始化设置) progress ([`crate::settings::Onboarding`]).
    SetOnboarding {
        onboarding: crate::settings::Onboarding,
    },
    /// The step the reopened guide opens at on the next start, once (its language change), or
    /// none (it opened).
    SetOnboardingReopen {
        step: Option<crate::settings::OnboardingStep>,
    },
    /// Settings > "播放落子声".
    SetPlaySound {
        enabled: bool,
    },
    /// 综合设置 > 对局与操作 > 落子声: the volume and the imported files. A file outside the
    /// program's sounds folder is copied there and the settings name the copy.
    SetStoneSounds {
        settings: crate::settings::StoneSoundSettings,
    },
    /// 综合设置 > 对局与操作 > 读秒声: switch, volume, mode and the imported files. A file outside
    /// the program's sounds folder is copied there and the settings name the copy.
    SetByoyomiSounds {
        settings: crate::settings::ByoyomiSoundSettings,
    },
    /// Help > "清除所有个人数据" after confirmation.
    ClearPersonalData,
    /// View > "重置界面位置".
    ResetUiPosition,
    /// Help > 诊断与日志 > "打开日志文件夹".
    OpenLogFolder,
    /// Help > 诊断与日志 > "导出诊断包": the system save chooser, then write the package.
    ExportDiagnostics {
        selection: Option<DiagnosticSelection>,
        // Single-use preview ID and explicitly checked positions. Never file names.
        images: Option<(String, Vec<u32>)>,
    },
    ClearDiagnosticHistory,
    /// "开始/停止 分析(空格)", the bottom bar 分析 / 暂停分析 button, Space
    /// (`LizzieFrame.togglePonderMannul`). Not remembered across restarts.
    ToggleAnalysis,
    /// 综合设置 is open (`LizzieFrame.openConfigDialog2`'s `togglePonder` around the modal
    /// dialog): while `held` no engine analyses; a game, an engine match or 自动分析 stays on
    /// and goes on once released. Not the user's pause, never remembered.
    HoldAnalysis {
        held: bool,
    },
    /// 分析 > 清除Lizzie缓存(全局) (Shift+A) / (此手): the stored analysis stays shown and saved
    /// but gives way to the next live result, even a weaker one.
    ClearAnalysisCache {
        scope: AnalysisScope,
    },
    /// 分析 > 清除分析信息(全局) / (此手): the analysis is gone from the board and the saved
    /// record; then the current move is analysed afresh (`refreshCurrentMove`).
    ClearAnalysisInfo {
        scope: AnalysisScope,
    },
    /// The bottom bar's 刷新 (`LizzieFrame.refreshCurrentMove`): the current move's stored result
    /// gives way to the next live one and an analysing engine searches this move again.
    RefreshCurrentMove,
    /// Engine menu `[n] name`, Ctrl+1..9 / Ctrl+0: make engine `index` the foreground engine.
    SwitchEngine {
        index: u32,
    },
    /// "重启当前引擎".
    RestartEngine,
    /// "关闭引擎" > 当前 / 当前以外 / 所有.
    ShutdownEngines {
        scope: EngineScope,
    },
    /// 远程算力 > 断开智子引擎: ends every running 智子 engine (foreground, secondary or kept by
    /// fast engine change), and retires remote-compute switches still under way.
    /// Answers `Refused` with `RemoteCompute.zhiziSession.blocked` while one is busy
    /// ([`ZhiziConnection::Busy`]) for another reason than the reconnection of a lost session;
    /// nothing is ended then. A reconnection under way is ended with its engine.
    DisconnectZhizi,
    /// Applies a layout (Alt+1 to Alt+9, 布局 menus): the workbench shows its definition. A format
    /// other than the current one starts or stops the secondary engine as 双引擎 needs; a custom
    /// layout with 应用时恢复窗口位置 puts the windows where it recorded them.
    ApplyLayout {
        id: crate::layout::LayoutId,
    },
    /// 布局设置's 保存设置: the whole list and every definition as one write, then the selected
    /// layout is applied.
    SaveLayouts {
        draft: crate::layout::LayoutsDraft,
    },
    /// 另存为新布局…: a new custom layout `name` with `definition` at the end of the list, without
    /// recorded windows; applied when `apply`.
    SaveLayoutAs {
        name: String,
        definition: crate::layout::LayoutDefinition,
        apply: bool,
    },
    /// 恢复初始设置 of a built-in layout.
    RestoreBuiltInLayout {
        format: crate::layout::Format,
    },
    /// 浮动棋盘模式 > 浮动主棋盘 / 浮动小棋盘 / 额外浮动棋盘 (Java's menu actions on layouts).
    ChooseFloatBoardMode {
        item: FloatBoardModeItem,
    },
    ToggleIndependentBoard { board: crate::settings::IndependentBoard },
    CloseIndependentBoard { board: crate::settings::IndependentBoard },
    /// Secondary engine menu `[n] name` (`EngineManager.switchEngine(index, false)`), in 双引擎模式
    /// only: engine `index` becomes the secondary engine. The foreground engine is refused
    /// (`EngineManager.sameEngineHint`).
    SwitchSecondaryEngine {
        index: u32,
    },
    /// Secondary engine menu > "重启当前引擎" (`EngineManager.reStartEngine2`).
    RestartSecondaryEngine,
    /// Secondary engine menu > "关闭当前引擎" (`EngineManager.killThisEngines2`).
    ShutdownSecondaryEngine,
    /// Engine settings (MoreEngines) saved: the whole engine list and the start-up choice.
    /// Entries with an empty id are new. Running engines whose command changed restart.
    SaveEngineSettings {
        engines: Vec<EngineProfile>,
        startup: EngineStartup,
    },
    /// Engine list: its groups (by 引擎类别) in this order.
    SetEngineCategoryOrder {
        #[ts(as = "Vec<crate::engine::dialect::EngineCategory>")]
        order: crate::engine::dialect::CategoryOrder,
    },
    /// Analysis limits / interval (settings dialog, engine page).
    SetAnalysisSettings {
        settings: AnalysisSettings,
    },
    /// 初始化设置's 分析习惯 (`FirstUseSettings`): display and analysis saved together. The mode
    /// gates judge each changed part; one refusal refuses all and nothing is saved.
    SaveInitSettings {
        display: crate::settings::DisplaySettings,
        analysis: AnalysisSettings,
    },
    /// Toolbar komi field: the game komi, sent to the engine; stored analysis is cleared.
    SetKomi {
        komi: f64,
    },
    /// 和棋归属 (toolbar stepper, 五子棋规则 panel): the session's draw bias, clamped to −10…+10.
    /// Not part of the record and not saved.
    SetDrawBias {
        value: i32,
    },
    /// 规则面板 确定 (`Workbench::set_kata_rules`): KataGo takes `rules` (JSON object or preset
    /// name) and, outside a handicap game, the game `komi`; `rule_set` is the rule set the panel
    /// shows as chosen (自定义: none). `auto_load` (启动时自动应用) makes the rules KataGo's startup
    /// rules, the rule set's komi the 新局贴目 of engines that follow the rules and the komi of
    /// engine games. Answered with
    /// [`CommandResult::RulesApplied`] or a refusal.
    SetKataRules {
        rules: String,
        komi: f64,
        rule_set: Option<String>,
        auto_load: bool,
    },
    /// 初始化设置's 规则: KataGo's startup rules as the 规则面板 saves them with 启动时自动应用,
    /// without an engine: the rule set `rule_set` (an id of `RULE_SETS`), its komi the 新局贴目 of
    /// engines that follow the rules and the komi of engine games; none turns 启动时自动应用 off.
    /// The next engine start applies them.
    SaveStartupRules {
        rule_set: Option<String>,
    },
    /// Toolbar 激进度 / 广度 (`chkPDA` / `txtGfPDA`, `chkWRN` / `txtWRN`): the foreground KataGo
    /// uses `value` when `enabled`, else 0, and searches again; the check and the value are
    /// remembered (the value only while checked). A new 广度 lets every stored result give way.
    SetKataParam {
        param: KataParam,
        enabled: bool,
        value: f64,
    },
    /// Toolbar 激进度's 黑方／白方: the side the 激进度 favours is saved and the foreground ordinary
    /// KataGo gets it at once (`playoutDoublingAdvantagePla`) and searches again; nothing changes
    /// while the 激进度 is refused.
    SetKataPdaSide {
        side: Stone,
    },
    /// 引擎参数 window (`SetKataEngines`) 确定: the settings are saved, then the foreground
    /// KataGo gets each parameter's value (0 when unchecked).
    SaveKataEngineParams {
        params: KataEngineParamsEdit,
    },
    /// 顶部工具栏 > 自定义内容's 激进度 / 广度 (`ToolbarParameterToggles`): whether the toolbar shows
    /// the group, the same choice as the 引擎参数 window's 在工具栏中控制. A display choice only:
    /// it needs no engine and sends nothing.
    SetKataParamShown {
        param: KataParam,
        shown: bool,
    },
    /// 引擎参数 window's 搜索线程数（本次运行） (`SetKataEngines`, Java `RuntimeSearchThreads`):
    /// each step answers [`CommandResult::SearchThreads`]; its progress and end arrive as
    /// [`EngineView::search_threads_operation`].
    SearchThreads {
        op: SearchThreadsCommand,
    },
    /// Leela Zero / Sai 引擎参数 window (`SetLeelaEngines`) 确定: the four rows are saved as they
    /// are, then each row with 修改 checked and a value goes to the foreground engine
    /// (`lz-setoption`), which searches again.
    SaveLeelaEngineOptions {
        options: LeelaOptionSettings,
    },
    /// KataGoPda 激进参数PDA设置 (`SetKataPDA`) 确定: the mode, its value and 自动套用 are saved
    /// (an empty value is kept and sends nothing); only a `KataGoPda` engine receives the
    /// private `pda` / `dympdacap` commands.
    SaveCustomPda {
        settings: CustomPdaSettings,
    },
    /// 优先分析此点 (`RightClickMenu.priority`): an empty point of the current position is
    /// recorded and the foreground `KataGoCustom` / `KataGoPda` engine gets
    /// `setmaxpolicy <vertex> 1.1`, its analysis started first if it was paused.
    SetPriorityPoint {
        point: Point,
    },
    /// 清除优先分析 (`RightClickMenu.clearPriority`): `clearpolicy` and the recorded points.
    ClearPriorityPoints,
    /// GtpConsolePane: send a raw command to the foreground engine.
    SendGtpCommand {
        command: String,
    },
    /// The GTP console was shown or hidden: with `always-gtp` off, a hidden console does not
    /// record ready engines.
    SetConsoleVisible {
        visible: bool,
    },
    /// 诊断与日志 > 完整日志 on or off; "停止完整日志" turns it off. On starts a session for
    /// `scopes` (saved as the preference; none chosen means all), or for the saved preference
    /// without them; a running session keeps its scopes.
    SetFullTrace {
        enabled: bool,
        #[serde(default)]
        #[ts(optional)]
        scopes: Option<Vec<crate::diagnostics::TraceScope>>,
    },
    /// 诊断与日志 > 应用: 诊断记录, its modules and the 完整日志 scope preference, saved and in
    /// effect at once.
    SetLogging {
        settings: crate::diagnostics::LoggingSettings,
    },
    /// 显示快速启动 (综合设置 > 棋盘与显示) and the 快速启动设置 program list, saved together.
    SetQuickLinks {
        settings: crate::quick_links::QuickLinkSettings,
    },
    /// A 快速启动 menu item: starts the saved program at `index` without waiting for it.
    /// Answers `Refused` with `product.quickLinkFailed` when it cannot be started.
    LaunchQuickLink {
        index: u32,
    },
    /// 快速启动设置 > 自动生成 (`OtherPrograms.getEngineLine`): the system file chooser titled
    /// `title`, on Windows limited to `filter_name` (`*.jar`, `*.exe`, `*.bat`). Answers
    /// `QuickLinkProgramChosen`.
    ChooseQuickLinkProgram {
        title: String,
        filter_name: String,
    },
    /// The "不再提示" box of the analysis-limit notice (`show-ponder-limited-tips`).
    SetPonderLimitTips {
        enabled: bool,
    },
    /// 分析 黑 / 白 on the top toolbar: which sides ordinary analysis goes on for after the
    /// user's moves and browsing. Session only.
    SetAnalyzeSides {
        black: bool,
        white: bool,
    },
    /// Answer to a rules prompt: continue with the engine's current rules, or pause analysis.
    AnswerRulesPrompt {
        prompt: u64,
        accept: bool,
    },
    /// Java import: the system folder chooser for the Java configuration folder (the one holding
    /// `config.txt`) or, with `program`, the Java program folder. Answers `FolderChosen`.
    ChooseJavaFolder {
        program: bool,
    },
    /// Java import: read the Java configuration in `config_dir` (or a `config.txt` path) without
    /// changing anything; relative engine paths are also looked up under `program_dir`. Answers
    /// `JavaImportPreview` or `JavaImportFailed`. A new preview replaces the previous one.
    PreviewJavaImport {
        config_dir: String,
        program_dir: Option<String>,
    },
    /// Refreshes can match unchanged entries against a previous preview of this source.
    PreviewJavaEngines {
        config_dir: String,
        program_dir: Option<String>,
        previous: Option<u64>,
    },
    ChooseJavaFile { title: String },
    RepairJavaEngines { preview: u64, repair: JavaEngineRepair },
    PlanJavaEngines { preview: u64, selected: Vec<u32>, configs: Vec<String> },
    CancelJavaEngineCopy { plan: u64 },
    CheckJavaCredential { preview: u64, choice: JavaEngineChoice, kind: JavaCredentialKind },
    RevokeJavaCredential { preview: u64, token: u64 },
    /// Commit the checked entries of this preview. Replacements require explicit confirmation.
    AppendJavaEngines {
        preview: u64,
        selected: Vec<JavaEngineChoice>,
        credentials: Vec<JavaCredentialConsent>,
        confirmed: bool,
        plan: u64,
        copy_files: bool,
    },
    /// Java import: commit preview `preview`. `copy_credentials` lists the Java engine indexes whose
    /// credentials the user agreed to copy (other engines with credentials are left out);
    /// `replace` confirms replacing the settings listed in the preview's `replaces`; `recovery`
    /// is present when the user chose to import the Java 存档与读档 slots.
    ApplyJavaImport {
        preview: u64,
        copy_credentials: Vec<u32>,
        /// Separate, unchecked-by-default consent for Java's commentary API key.
        #[serde(default)]
        copy_commentary_key: bool,
        /// Separate, unchecked-by-default consent for the password of 精析设置's 远程引擎.
        #[serde(default)]
        copy_analysis_ssh_password: bool,
        /// Independent consent; neither account secret follows engine selection.
        #[serde(default)]
        copy_cloud_token: bool,
        #[serde(default)]
        copy_cloud_password: bool,
        /// Separate, unchecked-by-default consent for the 跑谱贡献 account, its password, a custom
        /// command's passwords and its 远程SSH password.
        #[serde(default)]
        copy_contribution_credentials: bool,
        /// Separate, unchecked-by-default consent for 快速启动 commands that carry credentials.
        #[serde(default)]
        copy_quick_link_credentials: bool,
        replace: bool,
        recovery: Option<RecoveryImport>,
        /// Copy the engine programs, weights and engine configs the engines use from the Java
        /// folders into this product first (the preview's `engine_copy_bytes`), with progress in
        /// [`JavaImportView::copy`]. The interface's switch starts on; a command without this
        /// field copies nothing.
        #[serde(default)]
        copy_engines: bool,
        file_revision: Option<u64>,
    },
    /// Java import: stop the copy of the engine files ([`JavaImportView::copy`]); the import then
    /// changes nothing and its preview stays usable. Answers `Unchanged`.
    CancelJavaImportCopy,
    /// Engine resources: KataGo auto setup (detection, recommendation, download, offline import,
    /// reuse, verification, applying a setup), weights and acceleration components.
    Resource {
        op: ResourceCommand,
    },
    /// Engine performance: thread policy, benchmark, measured tuning, GTP configuration.
    Tuning {
        op: TuningCommand,
    },
    /// Document editing (Edit / Game menus, board input, edit toolbars, dialogs).
    Edit {
        op: EditCommand,
    },
    /// Edit menu check items and editing prompts (启用双击找子, 启用拖动棋子, 显示新建棋盘确认对话框,
    /// 标记工具, right-click menu, other board size).
    SetEditSettings {
        settings: EditSettings,
    },
    /// 点击棋子回看 / 右键 回看 (`Board.setPressStoneInfo`): what the board shows while a stone at
    /// `point` is reviewed. Reads only; the current node, the record and the analysis stay as
    /// they are.
    ClickReview {
        point: Point,
    },
    /// 显示 > 总是显示黑胜率 and 目差显示 (盘面 / 目差).
    SetDisplaySettings {
        settings: crate::settings::DisplaySettings,
    },
    /// 界面 > 面板 and its Java keyboard shortcuts: into the current layout (总在最前 is
    /// window-wide).
    TogglePanel { panel: crate::settings::WorkbenchPanel },
    /// The window-wide presentation (toolbars, 总在最前, title win rate, floating board windows).
    SetPanelSettings { settings: crate::settings::PanelSettings },
    /// The current layout's panels as a whole (综合设置's panel rows, 保存设置).
    SetLayoutPanels { panels: crate::layout::LayoutPanels },
    /// 黑白胜率大字's right-click menu: 简洁 / 数码管 and 窗口置顶, kept at once.
    SetBigWinrate { style: crate::settings::BigWinrateStyle, on_top: bool },
    /// A finished in-frame separator drag, into the current layout; motion drafts never enter
    /// the core.
    SetPanelSizes { sizes: crate::settings::PanelSizes },
    NudgeBoardPosition { delta: i32 },
    RestoreDefaultPanelSizes,
    /// The current layout's 排列, `None` to lay its format out as it is. A divider drag or an
    /// edit session commits its finished draft once.
    SetPanelArrangement { arrangement: Option<crate::settings::PanelArrangement> },
    SetBottomToolbar { mode: crate::settings::BottomToolbar },
    /// 纯网络 (H): Off → Policy → Ownership → Off for KataGo, Off ↔ Policy otherwise.
    ToggleRawNet,
    /// Turn pure network off, resuming ordinary analysis (policy T).
    StopRawNet,
    /// 显示 > KataGo相关设置 > Kata形势显示: 关闭 / 隐藏 / 显示在大棋盘上 / 显示在小棋盘上 /
    /// 显示在大小棋盘上.
    SetKataEstimate {
        mode: KataEstimateMode,
    },
    /// `.` (with 使用快捷键) and the bottom bar Kata形势 (`LizzieFrame.toggleShowKataEstimate`);
    /// only with a KataGo foreground engine.
    ToggleKataEstimate,
    /// 终局点目 (Ctrl+Q, 棋局 menu, bottom bar) and its dialog.
    Score {
        op: ScoreCommand,
    },
    /// 设置 > 加载棋谱后快速刷新胜率曲线 (`ui.auto-quick-analyze-on-load`). Turning it off cancels a
    /// running automatic quick analysis.
    SetAutoQuickAnalyze {
        enabled: bool,
    },
    /// 设置 > 打开后跳到最后一手 (`ui.load-sgf-last`).
    SetLoadSgfLast {
        enabled: bool,
    },
    /// 精析设置 > 确定 (`AnalysisSettings.saveConfig`). `shown_command` is the command the dialog
    /// showed when it opened; `edited` is set once 自动生成 / 选择引擎 changed the command. A command
    /// becomes customized when it differs from what was shown, or was edited, unless the current
    /// engine is reused. Answers `Refused { AnalysisSettings.commandRequired }` for an empty
    /// command without reuse; `command_customized` in `settings` is ignored. `command_source` in
    /// `settings` names the entry 选择引擎 made the command from; it is kept only while the
    /// command is the one that entry makes (or the saved one it was kept for).
    SaveAnalysisEngineSettings {
        settings: crate::settings::AnalysisEngineSettings,
        shown_command: String,
        edited: bool,
    },
    /// 精析设置 > 选择引擎, and opening the dialog while the command is not customized: the
    /// analysis command made from the entry with id `engine` (`None`: the foreground engine, else
    /// the default one) by turning `gtp` into `analysis` and its config into the `analysis.cfg`
    /// beside it, which is created from KataGo's example when missing (`AnalysisEngineCommandHelper`).
    /// Answers `AnalysisCommand` or `Refused` with the helper's message key, or
    /// `product.chosenEngineGone` when the entry is no longer in the list.
    GenerateAnalysisCommand {
        engine: Option<String>,
    },
    /// 快速曲线轻量模型 > 自动使用.
    SetQuickModelEnabled {
        enabled: bool,
    },
    /// The 评论/问题手 panel: page, side filter, sort, control bar.
    SetProblemList {
        settings: crate::settings::ProblemListSettings,
    },
    /// A 问题手 row (click, Enter, Space; `jumpToProblemMove`): browse to the position before the
    /// move at `node` and mark the move that was played there.
    JumpToProblemMove {
        node: NodeId,
    },
    /// 闪电分析 (`LizzieFrame.flashAnalyzeGame`): 整盘速览, 局部精析 (saving the move range, as
    /// `AnalysisPartGame` does) or 全部分支精析. An automatic quick analysis hands its engine over
    /// first (`MANUAL_FLASH`). Answers `Refused` with `LizzieFrame.analysisCommandMissing` when no
    /// analysis command is set and the current engine is not reused, or with
    /// `AnalysisSettings.reuseStatus.<availability>` when the foreground engine cannot be borrowed.
    StartFlashAnalysis {
        target: FlashTarget,
    },
    /// The progress dialog's 取消分析 (`destroyAnalysisEngine`): completed results stay.
    CancelFlashAnalysis,
    /// 精析设置 > 确定并重新计算: the running flash analysis stops and the last one starts again.
    RedoFlashAnalysis,
    /// 强制计算区域 (toolbar 设置计算区域 / 设置不计算区域 / 清除区域, Alt+drag and Alt+click, and the
    /// board's right-click 只分析此点 … 清除分析与不分析). The region belongs to the session, not the
    /// record: it never changes the game.
    Region {
        op: RegionCommand,
    },
    /// 强制计算区域's depth choices (`selectAllowPopup` / `selectAvoidPopup`); an analysis running
    /// with a region is asked again with the new depth.
    SetRegionSettings {
        settings: crate::settings::RegionSettings,
    },
    /// 选点重点研究 (right-click 评估此点 / 取消评估 / 清除所有评估选点) on the current position. A
    /// point that cannot be tracked now (engine without `focus`, analysis paused or stopped by a
    /// limit, occupied, outside a kept region, already tracked) answers `Unchanged`.
    Tracking {
        op: TrackingCommand,
    },
    /// Settings > 选点重点研究累计计算量目标 and 选点评估关注外框; a changed target ends the tracking of
    /// the current position (`invalidateTrackingAnalysis`).
    SetTrackingSettings {
        settings: crate::settings::TrackingSettings,
    },
    StartAutoAnalysis { settings: crate::settings::AutoAnalysisSettings },
    StopAutoAnalysis,
    AnswerAutoAnalysisDiff { accept: bool },
    SaveAutoAnalysisSettings { settings: crate::settings::AutoAnalysisSettings },
    DismissAutoAnalysisTip { never_again: bool },
    /// 整盘精析 (Ctrl+Shift+B): two-stage main-trunk analysis.
    StartWholeGameAnalysis { visits: u32 },
    PauseWholeGameAnalysis,
    ResumeWholeGameAnalysis,
    StopWholeGameAnalysis,
    /// Pre-start estimate using the current engine's stored benchmark.
    EstimateWholeGameAnalysis { visits: u32 },
    /// 超级鹰眼: open/close, the side boxes and navigation from its lists and charts.
    Hawkeye {
        op: HawkeyeCommand,
    },
    /// 超级鹰眼's remembered choices: pages, 分支, 统计 range, list thresholds, chart thresholds,
    /// 总在最前 (`ui.*` keys of `MoveListFrame`, `SetThreshold`). Values outside the dialog's
    /// ranges are an `InvalidArgument` error with nothing changed; the open state is `Toggle`'s.
    SetHawkeyeSettings {
        settings: crate::settings::HawkeyeSettings,
    },
    /// A 超级鹰眼 list's 导出为xls (`Utils.exportTable`): the save chooser (`(*.xls)`), `.xls`
    /// appended to the chosen name (a name containing `.xlsx` writes nothing), then the cells as
    /// tab-separated UTF-16LE text with a byte-order mark, header row first. Answers `Exported`,
    /// `ExportFailed` or `Unchanged`.
    ExportTable {
        rows: Vec<Vec<String>>,
    },
    /// 批量分析 / 批量精析 and their 进度表.
    Batch {
        op: BatchCommand,
    },
    /// 人机对弈 (棋局 menu, 新对局 dialogs, N / Alt+N / Enter / Alt+Enter / P / Alt+, and the
    /// double-menu game buttons).
    Game {
        op: GameCommand,
    },
    /// 引擎对战.
    Match { op: MatchCommand },
    /// 开局库: import and delete libraries.
    OpeningLibrary { op: OpeningLibraryCommand },
    /// 本局规则详情 (a click on the rules caption, Shift+D): the text of the rules the caption
    /// shows; `Unchanged` when it shows no 本局规则. Only reads the frozen record.
    InspectMatchRules,
    HumanSl { op: HumanSlCommand },
    /// 死活分析 reversible session commands.
    Tsumego { op: TsumegoCommand },
    /// 抓取死活题 参数设置 确定 (`CaptureTsumeGoSettings.saveSettings`).
    SetCaptureSettings {
        settings: crate::settings::CaptureSettings,
    },
    /// 识别灵敏度 tuned in the calibration, kept for the next picture: only 灵敏度 is checked and
    /// changed, so a 参数设置 value kept from before the ranges does not hold it back.
    SetCaptureSensitivity {
        sensitivity: i32,
    },
    /// 抓取前隐藏主窗口 switched in 抓取死活题 or its 参数设置; `None` goes back to the default, on
    /// (恢复默认).
    SetCaptureHideMainWindow {
        hide: Option<bool>,
    },
    /// 自定义工具栏 > 死活 (`show-tsume-go-menu`).
    SetTsumegoButtonShown {
        shown: bool,
    },
    /// 自定义内容 of the top toolbar (its groups) and its 自动换行.
    SetTopToolbarSettings {
        settings: crate::settings::TopToolbarSettings,
    },
    /// 自定义内容 of the bottom toolbar (its buttons).
    SetBottomButtons {
        settings: crate::settings::BottomButtonSettings,
    },
    /// Recalculate the same preview's file destinations for the credential choices.
    PlanJavaImportFiles { preview: u64, copy_credentials: Vec<u32>, configs: Vec<String> },
}

/// 人机对弈's two modes (`isPlayingAgainstLeelaz` / `isAnaPlayingAgainstLeelaz`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum GameKind {
    /// Genmove模式: the engine chooses its move (`genmove`).
    Genmove,
    /// 分析模式: the engine's analysis is played when a 落子条件 is met.
    Analysis,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum GameCommand {
    /// The 新对局 dialog's 确定: `settings` (and for 分析模式 the 落子条件 `autoplay`) are saved,
    /// the entry with id `engine` becomes the foreground engine when it is another one, and the
    /// game is accepted; it starts once the engine is ready and set up. An entry no longer in the
    /// list is refused (`product.chosenEngineGone`): the list regroups when an entry's 引擎类别
    /// becomes known, so only the id names the entry chosen.
    Start {
        kind: GameKind,
        settings: crate::settings::GameSettings,
        autoplay: Option<crate::settings::AutoPlaySettings>,
        engine: Option<String>,
    },
    /// 人机续弈 from the current position. `human` plays that colour; `None` (Enter / Alt+Enter)
    /// lets the engine play the side to move now.
    Continue {
        kind: GameKind,
        human: Option<Stone>,
    },
    /// 暂停 / 继续.
    Pause,
    /// 认输: the engine wins (`Leelaz.whiteWin` / `Leelaz.blackWin`).
    Resign,
    /// 结束对局 / 终止人机对局 (Space).
    End,
    /// 悔棋: back to the human's previous turn.
    Regret,
    /// 修改AI用时: the engine's time, 后台思考 and the 分析模式 落子条件, applied to a running game.
    SetAiTime {
        time: crate::settings::AiTimeSettings,
        ponder: bool,
        autoplay: crate::settings::AutoPlaySettings,
    },
    /// AI随机开局's 确定.
    SetRandomStart {
        settings: crate::settings::RandomStartSettings,
    },
    /// Alt+, (`LizzieFrame.genmove`): the engine plays one move for the side to move.
    EngineMove,
}

/// A game's progress. `Starting` is accepted, not started: the engine is still loading or
/// answering the game's setup, and the board takes no move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum GamePhase {
    Starting,
    Playing,
    Paused,
    /// Over: the engine is being given back; other modes wait until it confirms.
    Ending,
}

/// The human's clock (限制我的用时): main time, then 读秒 seconds and periods (-1: none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct GameClockView {
    pub minutes: i32,
    pub seconds: i32,
    pub byo_seconds: i32,
    pub byo_times: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct GameView {
    pub id: u64,
    pub kind: GameKind,
    pub phase: GamePhase,
    pub human: Stone,
    /// The engine is choosing its move.
    pub thinking: bool,
    /// 对弈模式 (`isInPlayMode`): analysis hidden while the game runs.
    pub play_mode: bool,
    /// Candidates shown when the game started (显示黑/白棋候选点; both off for 续弈).
    pub show_black: bool,
    pub show_white: bool,
    /// AI只使用纯网络思考.
    pub pure_net: bool,
    pub clock: Option<GameClockView>,
}

/// How a game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum GameEnd {
    EngineResigned,
    HumanResigned,
    HumanTimeout,
    /// Ended by the user with a result recorded (终局点目 确认结果).
    Completed,
    /// Ended by the user without a result, or by another record replacing the game.
    Terminated,
    /// The engine was lost or did not confirm its restore.
    Retired,
    /// A Gomoku record's rules ended it: a winning five (`B+` / `W+`).
    Five,
    /// A Gomoku board filled up without a winning five (`0`).
    Draw,
    /// The black engine chose a 禁手点 of a 有禁手 record: nothing was played, no result written.
    ForbiddenMove,
    /// The engine, once ready, was found to be of another 引擎类别 than the record needs (its entry
    /// was not identified when the game began, or known as of the record's category): nothing was
    /// asked of it, no result written.
    CategoryMismatch,
}

/// The 禁手点 an engine chose for Black, which ended its game without a result: the move it would
/// have been, where and why it is forbidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct ForbiddenMoveView {
    pub move_number: u32,
    pub point: crate::record::Point,
    pub kind: crate::record::ForbiddenKind,
}

/// A game's engine found, once ready, to be of another 引擎类别 than the record needs: its entry's
/// name, the category it reported and the one the record needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct CategoryStopView {
    pub engine: String,
    pub engine_category: crate::engine::dialect::EngineCategory,
    pub record_category: crate::engine::dialect::EngineCategory,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct GameOutcomeView {
    pub game: u64,
    pub end: GameEnd,
    /// `RE` written by the game (B+R, W+R, B+T, W+T; B+, W+ and 0 on a Gomoku record).
    pub result: Option<String>,
    /// Where the finished game is saved (自动保存棋谱), once the save is under way.
    pub saved: Option<String>,
    /// [`GameEnd::ForbiddenMove`]: the move that was refused.
    pub forbidden: Option<ForbiddenMoveView>,
    /// [`GameEnd::CategoryMismatch`]: the engine and the categories.
    pub category_stop: Option<CategoryStopView>,
    /// [`GameEnd::Draw`]: why the Gomoku game is a draw.
    pub draw: Option<crate::record::DrawReason>,
}

/// A Java message of 人机对弈 (`message_key` text, `prefix` before it when set, e.g. the engine
/// name of `Leelaz.resign`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct GameNotice {
    pub message_key: String,
    pub prefix: Option<String>,
}

/// 自动落子: on for a 分析模式 game's engine or by 棋盘同步工具 (session only), with its sides and
/// 落子条件 (remembered).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct AutoPlayView {
    pub enabled: bool,
    pub settings: crate::settings::AutoPlaySettings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
pub struct AutoAnalysisView {
    pub active: bool,
    pub starting: bool,
    pub diff: bool,
    pub confirmation: bool,
    pub diff_moves: u32,
    pub diff_nodes: u32,
    pub pause_tip: bool,
    pub notice: Option<AutoAnalysisNotice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct AutoAnalysisNotice {
    pub id: u32,
    pub message_key: String,
    pub directory: Option<String>,
    pub timed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
pub enum WholeGameState {
    #[default]
    Idle,
    Preparing,
    Baseline,
    Deep,
    Pausing,
    Paused,
    Complete,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct WholeGameAnalysisView {
    pub run: u64,
    pub state: WholeGameState,
    pub completed: u32,
    pub total: u32,
    pub baseline_completed: u32,
    pub deep_completed: u32,
    pub target_visits: u32,
    pub visits: u32,
    pub percent: u32,
    pub remaining_ms: Option<u64>,
    pub mode_key: Option<String>,
    pub detail_key: String,
    /// Force result display for this document/node without changing saved display settings.
    pub show_results: bool,
    pub save_failed: bool,
}

/// What a flash analysis analyses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "kind")]
pub enum FlashTarget {
    /// 整盘速览（闪电）: every main-trunk move.
    WholeGame,
    /// 局部精析: main-trunk moves from `start_move` up to, not including, `end_move` (counted in
    /// moves and passes; -1 leaves that end open).
    MoveRange { start_move: i32, end_move: i32 },
    /// 全部分支精析: every move of every branch.
    AllBranches,
}

/// 强制计算区域 operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum RegionCommand {
    /// A rectangle chosen by dragging (`selectForceAllowAvoid`): its intersections from `from` to
    /// `to` join the region of that kind (a region of the other kind is replaced); the region is
    /// kept across positions.
    Select { allow: bool, from: Point, to: Point },
    /// The toolbar region button was pressed (`isKeepingForce`): the region is kept across
    /// positions from now on.
    Keep,
    /// 只分析此点: only this empty point is analysed, its first request one move deep.
    AllowPoint { point: Point },
    /// 增加分析此点.
    AddAllowPoint { point: Point },
    /// 去除分析此点.
    RemoveAllowPoint { point: Point },
    /// 不分析此点.
    AvoidPoint { point: Point },
    /// 持续分析/不分析 (`isKeepForcing`): every region is kept across positions while on.
    ToggleKeepForcing,
    /// 清除分析与不分析: the region is removed and analysis resumes.
    ClearForcing,
    /// Toolbar 清除区域 / Alt+click: the region is removed and no longer kept.
    Clear,
}

/// 选点重点研究 operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum TrackingCommand {
    Track { point: Point },
    Untrack { point: Point },
    Clear,
}

/// 强制计算区域 of this session.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct RegionView {
    /// The region analyses only these points (`allow`), or never these (`avoid`).
    pub allow: bool,
    /// Empty when there is no region.
    pub points: Vec<Point>,
    /// 持续分析/不分析 is on.
    pub keep_forcing: bool,
}

/// 选点重点研究 on the current position and the foreground engine's `focus` capability.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FocusView {
    /// What the foreground engine's own start-up probe found (`Unknown` without one).
    pub capability: crate::engine::runtime::FocusCapability,
    /// Why no point can be tracked now; `None` when one can (`canStartTrackingAnalysis`).
    pub unavailable: Option<TrackingUnavailable>,
    pub target_visits: u32,
    /// Tracked points, in the order they were chosen.
    pub points: Vec<TrackedPointView>,
    /// The engine still searches focus points the user no longer tracks (the change is sent,
    /// not yet accepted).
    pub cancellation_pending: bool,
}

/// Why 评估此点 takes no point now (`RightClickMenu.trackingUnavailableKey`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TrackingUnavailable {
    /// The foreground KataGo rejected the `focus` option.
    EngineUnsupported,
    /// Checking the foreground KataGo for `focus` failed.
    ProbeFailed,
    /// Only the user's pause, an analysis limit's stop or 分析 黑／白 keeps the foreground engine
    /// from analysing this position; resuming the analysis makes points trackable.
    AnalysisPaused,
    /// No local KataGo that supports `focus` analyses this position for the user: still
    /// starting, lent to a background task, 双引擎模式, the pure network or 摆子.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TrackedPointView {
    pub point: Point,
    /// Still searched extra (below the target, progressing).
    pub active: bool,
    /// The highest visits seen for this candidate.
    pub visits: u64,
    /// 落子评价 of the candidate against the best one, when both are in the analysis.
    pub rank: Option<crate::display::MoveRank>,
}

/// Kata形势显示 menu choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum KataEstimateMode {
    Close,
    Hide,
    Main,
    Sub,
    Both,
}

/// 终局点目 operations.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum ScoreCommand {
    /// Enter (pausing analysis) or leave (resuming it) scoring at the current position.
    Toggle,
    /// Left click in scoring: an empty point toggles 不计入; a stone toggles its connected
    /// stones as dead.
    Point { point: Point },
    /// 重新计算: start again from the position's stones.
    Recalculate,
    /// 确认结果: write the result into the game information (RE).
    Confirm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum EngineScope {
    Current,
    Others,
    All,
}

/// Which stored analysis a 清除 menu item applies to: every node of the game (全局) or the
/// current move (此手).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
pub enum AnalysisScope {
    All,
    Current,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum CommandResult {
    /// Applied; the new state arrives as a [`WorkbenchView`].
    Done,
    Cloud { reply: Box<crate::cloud::CloudReply> },
    CloudError { failure: crate::cloud::CloudFailure },
    CloudUrl { url: String },
    /// `CloudActivate` / `CloudLocal` committed: the foreground seat was given to the engine
    /// profile `profile`. Every view with `seq > after` was built after the commit and shows the
    /// switch's outcome; earlier views, an old failure included, do not.
    CloudSwitch { profile: String, after: u64 },
    /// 对局参数 took the values ([`MatchCommand::ReviseParameters`]): every view with
    /// `seq > after` was built after it and shows what came of them; earlier views do not.
    ParametersRevised { after: u64 },
    /// 规则面板 确定 gave the rules to the foreground engine process `instance`
    /// ([`Command::SetKataRules`]). Every view with `seq > after` was built after it: while that
    /// process is still the foreground engine, `session_rules` says how it took them; another
    /// process, also one started after it ended, answers for itself and not for this 确定.
    RulesApplied { after: u64, instance: u64 },
    /// The estimate for the active strength model, with what the dialog shows instead of or beside
    /// it, and its phases split at the kept boundaries.
    Strength { report: Box<StrengthReport>, context: StrengthContext, phases: Box<StrengthPhases> },
    /// [`StrengthCommand::PreviewPhases`], [`StrengthCommand::SetPhaseBounds`].
    StrengthPhases { phases: Box<StrengthPhases> },
    CommentaryModels { models: Vec<String> },
    /// Where the password of an SSH account is kept ([`SshCredentialCommand`]).
    SshPassword { state: SshPasswordState },
    /// Where the training password of a 跑谱贡献 user is kept.
    ContributionPassword { state: SshPasswordState },
    /// 已配置引擎… candidates ([`ContributionCommand::SavedEngines`]).
    ContributionSavedEngines { candidates: Vec<SavedEngineCandidate> },
    /// [`OpeningLibraryCommand::Import`] of a file that names no 五子棋规则, without one.
    OpeningLibraryNeedsRule,
    /// [`OpeningLibraryCommand::Import`] found `problem`; nothing was imported.
    OpeningLibraryRejected { problem: OpeningProblem },
    /// [`ContributionCommand::Qualify`].
    ContributionQualification { qualification: ContributionQualification },
    StrengthImportFailed { detail: String },
    WholeGameEstimate { millis: Option<u64> },
    /// Nothing to do (no movement, chooser or prompt cancelled, clipboard without SGF).
    Unchanged,
    /// Reading started; its end arrives as [`OpenOutcome`] in a later view.
    OpenStarted { ticket: u64 },
    /// The current record would be replaced; ask, then resend with `confirmed: true`.
    NeedsConfirmation,
    /// An edit would discard moves or the record; ask, then resend it with `confirmed: target`.
    NeedsEditConfirmation { target: EditTarget },
    /// AI 陪练 cannot start beside a running batch analysis; ask, then resend `HumanSl` `Start`
    /// with `stop_batch: true`, which stops the batch first.
    NeedsBatchStop,
    /// A file was written (diagnostics package, picture).
    Exported { path: String },
    /// A picture could not be written (`LizzieFrame.saveImageErrorHint1`); nothing was replaced.
    ExportFailed { path: String, detail: String },
    /// Not done, with the Java resource key of the explanation.
    Refused { message_key: String },
    /// The record content was captured and is being written; the result arrives as
    /// [`SaveOutcome`] in a later view.
    SaveStarted { ticket: u64 },
    /// A [`Command::SearchThreads`] step was taken as operation `ticket`; its progress and end
    /// arrive as [`EngineView::search_threads_operation`].
    SearchThreads { ticket: u64 },
    /// "保存" would overwrite the record's own file; ask (`LizzieFrame.replaceFileTitle`), then
    /// resend `SaveRecord` with `confirmed: Some(document)`.
    NeedsReplaceConfirmation { document: u64, file_name: String },
    /// The chosen name gained `.sgf` and that file exists (`LizzieFrame.prompt.sgfExists`); ask,
    /// then send `SaveRecordTo` with this path. The system chooser itself confirms replacing the
    /// file the user picked.
    NeedsOverwriteConfirmation { path: String },
    /// Like `NeedsOverwriteConfirmation`, for an export: ask, then send `ExportRecordTo`.
    NeedsExportOverwriteConfirmation { kind: ExportKind, path: String },
    /// The picture name gained the chosen format's extension and that file exists
    /// (`LizzieFrame.fileExists`); ask, then send `ExportImageTo` with this path.
    NeedsImageOverwriteConfirmation { path: String },
    /// Answer to a [`Command::Folder`].
    Folder { result: Box<FolderResult> },
    /// A folder was chosen ([`Command::ChooseJavaFolder`], [`FolderCommand::Pick`]).
    FolderChosen { path: String },
    /// A file was chosen ([`SshCredentialCommand::ChooseKeyFile`]).
    FileChosen { path: String },
    /// A program was chosen for the 快速启动 list ([`Command::ChooseQuickLinkProgram`]): the
    /// entry that starts it ([`crate::quick_links::QuickLinkProgram::chosen`]).
    QuickLinkProgramChosen { program: crate::quick_links::QuickLinkProgram },
    /// What an import would do; nothing has changed yet.
    JavaImportPreview { preview: ImportPreviewView },
    JavaEnginesPreview { preview: JavaEnginesPreview },
    JavaEngineInvalidRoots { old: bool, new: bool },
    JavaEnginesPlan { plan: u64, rows: Vec<JavaEngineRow>, bytes: Option<u64>, error: Option<String> },
    JavaEnginesAppended { rows: Vec<JavaEngineRow> },
    JavaCredentialChecked { token: u64, overwrite: bool },
    /// The Java configuration could not be read; nothing has changed.
    JavaImportFailed { failure: ImportFailure },
    /// The import was written and applied.
    JavaImported { report: ImportReportView },
    /// Answer to a [`Command::Resource`].
    Resource { result: ResourceResult },
    /// Answer to a [`Command::Tuning`].
    Tuning { result: TuningResult },
    /// A generated analysis engine command ([`Command::GenerateAnalysisCommand`]);
    /// `generated_config` is the `analysis.cfg` created for it, if one was; `unchecked_config` is
    /// the `analysis.cfg` it names, as it writes it, when that is a Windows engine's file that
    /// could not be reached from here to be checked or created.
    AnalysisCommand {
        command: String,
        generated_config: Option<String>,
        unchecked_config: Option<String>,
    },
    /// 死活围墙 does not fit the problem: what was in place stays, or a problem just changed in
    /// 改题 goes on without the wall it had.
    TsumegoNotFramed { reason: TsumegoFrameFailure },
    /// Structured outcome of entering 死活分析 ([`TsumegoCommand::Enter`]).
    TsumegoEntered { outcome: TsumegoEnterOutcome },
    /// 死活分析 put the problem inside a wall, or changed the one it has.
    TsumegoFrameApplied {
        attacker: Stone,
        komi: f64,
        no_room: Vec<Stone>,
        /// True when trial moves went with the board they were played on.
        variations_reset: bool,
    },
    /// Choosing a file for 仅导出原题面 SGF appended `.sgf` and that file already exists; ask,
    /// then send `TsumegoCommand::ExportProblemSgfTo` with this path.
    NeedsTsumegoProblemOverwriteConfirmation { path: String },
    /// 隔离为死活题 without a chosen region on a position no wall fits as a whole: a local region has
    /// to be chosen first. The study stays as it is.
    TsumegoStudyNeedsRegion,
    /// `TsumegoCommand::SelectTarget` on a stone that cannot join the selection.
    TsumegoTargetRefused { reason: TsumegoTargetRefusal },
    /// 试下 of the problem, or 局部研究 after 切换先手, began again from its start position;
    /// `variations_reset` when trial moves went with it.
    TsumegoRestarted { variations_reset: bool },
    /// 平衡贴目 locked `komi` (the lead it was computed from was already there or just arrived).
    TsumegoKomiBalanced { komi: f64 },
    /// Answer to [`Command::ClickReview`]; `None` when no move on the current line, the current
    /// node included, was played at the point.
    ClickReview { review: Option<ClickReviewView> },
    /// Answer to [`Command::InspectMatchRules`]: the 本局规则详情 text, as the saved record's
    /// 本局规则 block has it.
    MatchRulesDetails { text: String },
    /// Per-row files in preview order, followed by the separate local analysis command.
    JavaImportFiles {
        revision: u64,
        files: Vec<Vec<ImportFileView>>,
        analysis_files: Vec<ImportFileView>,
        bytes: Option<u64>,
        /// Why the import cannot be submitted with the files copied.
        error: Option<String>,
        /// Why it cannot be submitted with every file left where it is.
        uncopied_error: Option<String>,
    },
}

/// Structured reason why a 死活围墙 could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
pub enum TsumegoFrameFailure {
    /// The board contains no stones.
    EmptyBoard,
    /// Stones plus the required wall gap reach all four board edges.
    AllEdgesTouched,
    /// `wall_distance` is outside the legal range `[min, max]` for the board size (`max < min`
    /// means the board is too small to build any wall).
    InvalidWallDistance { min: i32, max: i32 },
}

/// What one command sent by the page is answered with.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CommandReply {
    pub result: CommandResult,
    /// The command made a new record in place of the one that was open (a new board or record,
    /// a framed problem, a game on a new board).
    pub replaced: Option<RecordReplaced>,
    /// `result` is the `Unchanged` of a command that did nothing because the record it was sent
    /// for is no longer the open one ([`crate::workbench::Workbench::record_gate`]).
    pub other_record: bool,
}

/// The record a command made in place of the open one. Until a view with `seq > after` arrives,
/// the page sends its commands for `document`: the views it holds may still show the record
/// that was replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct RecordReplaced {
    pub document: u64,
    pub after: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ErrorKind {
    InvalidArgument,
    Io,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ApiError {
    pub kind: ErrorKind,
    pub message: String,
}

impl ApiError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> ApiError {
        ApiError {
            kind,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct DocumentView {
    /// Identity of the open document; changes on every adopted record.
    pub id: u64,
    pub format: Option<RecordFormat>,
    pub path: Option<String>,
    pub file_name: Option<String>,
    /// The file name shown when the record has no file of its own: a 存档与读档 slot it was
    /// loaded from (Java shows `game2.sgf` in the title; saving goes through the chooser).
    pub origin_name: Option<String>,
    pub size: BoardSize,
    pub info: GameInfo,
    /// 棋类 of the record.
    pub game_type: crate::record::GameType,
    /// 五子棋规则 of the record (what a Gomoku record follows; kept for a Go record too).
    pub gomoku_rule: crate::record::GomokuRule,
    /// Content version; every content change increases it.
    pub revision: u64,
    /// The revision known to be the content of the file at `path` (read from it or confirmed
    /// written to it); `None` while the content was never on disk (new or pasted record).
    pub saved_revision: Option<u64>,
    /// The current content is not confirmed on disk: `saved_revision != Some(revision)`.
    pub unsaved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum TreeNodeKind {
    Root,
    Snapshot,
    Black,
    White,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TreeNodeView {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    /// Children in order, without dummy placeholders.
    pub children: Vec<NodeId>,
    pub kind: TreeNodeKind,
    pub pass: bool,
    pub move_number: u32,
    pub has_comment: bool,
}

/// The whole variation tree; sent once per document, not on every navigation.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TreeView {
    pub document: u64,
    pub nodes: Vec<TreeNodeView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct LastAction {
    pub color: Stone,
    /// `None` for a pass.
    pub point: Option<Point>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct PositionView {
    pub document: u64,
    pub node: NodeId,
    /// Row-major, `size.width * size.height`.
    pub stones: Vec<Option<Stone>>,
    pub last_action: Option<LastAction>,
    pub snapshot: bool,
    pub move_number: u32,
    pub to_play: Stone,
    pub black_captures: u32,
    pub white_captures: u32,
    pub marks: Vec<Mark>,
    pub comment: String,
    /// Display text only; the comment editor continues using `comment` verbatim.
    pub user_comment: String,
    pub ai_commentary: Option<String>,
    /// Root to current node.
    pub path: Vec<NodeId>,
    /// End of the current line through first children (Java `history.getEnd()`).
    pub line_end: NodeId,
    pub main_trunk: bool,
    /// Points of the move children, first child first (Java `drawNextMoves`: passes and dummies
    /// are not shown).
    pub next_moves: Vec<Point>,
    /// Colour of the first move child; the next-move rings use it.
    pub next_color: Option<Stone>,
    /// 禁手点 of the position, row by row: where Black, to play under 有禁手, would make a double
    /// three, a double four or an overline. Empty with White to play, under any other rules and
    /// for Go.
    pub forbidden_points: Vec<crate::record::ForbiddenPoint>,
    /// How the record's rules have ended the game by this position (a winning five, or a full
    /// board); `None` while it goes on, and always for Go.
    pub rule_result: Option<crate::record::RuleResult>,
}

/// The position a click review shows (`Board.mouseOnNode`, drawn by `BoardRenderer.java:313-326`):
/// the parent of the latest move at the point on the current line, with its first candidate's
/// variation replayed over it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ClickReviewView {
    pub document: u64,
    pub revision: u64,
    /// The current node the move was looked up from.
    pub from: NodeId,
    /// The node shown: the position before that move.
    pub node: NodeId,
    /// Row-major, `size.width * size.height`.
    pub stones: Vec<Option<Stone>>,
    pub last_action: Option<LastAction>,
    pub snapshot: bool,
    pub to_play: Stone,
    /// Its stored analysis, as the displays show it.
    pub analysis: Option<NodeAnalysisView>,
    /// 落子评价 marks of that position (`drawMoveRankMark`, move numbers ignored), or `None`
    /// while 落子评价 is off and only its last move is marked (`drawLastMoveMark`).
    pub ranks: Option<Vec<crate::display::RankMark>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum OpenOutcome {
    Adopted {
        ticket: u64,
        document: u64,
        /// The record holds secondary-engine analysis (`LZ2`/`LZOP2`) and 双引擎模式 is off: ask
        /// whether to switch to it (`SGFParse.doubleEngineHint`), then apply the built-in layout.
        double_engine_hint: bool,
    },
    /// Reading failed; the previous document is unchanged. `message_key` is the Java resource
    /// key of the user message, or a product key: `fileNotFound` (a file open whose file is not
    /// there; `detail` is its full path) and `ogsRecordRateLimited`.
    Failed {
        ticket: u64,
        message_key: String,
        detail: String,
    },
}

/// Receipt of one save. It confirms exactly the document and revision that were captured when
/// the save started; edits made meanwhile, or another document opened meanwhile, stay unsaved.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum SaveOutcome {
    Saved {
        ticket: u64,
        document: u64,
        revision: u64,
        path: String,
        /// The write was an export; it does not make the record saved.
        export: Option<ExportKind>,
    },
    /// Nothing was replaced; an existing file at `path` is unchanged. `message_key` is the Java
    /// resource key of the user message.
    Failed {
        ticket: u64,
        document: u64,
        path: String,
        message_key: String,
        detail: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct PendingOpen {
    pub ticket: u64,
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SettingsView {
    pub cloud: crate::cloud::CloudSettings,
    pub language: Language,
    /// The first-use guide's (初始化设置) progress: it opens at start while in progress.
    pub onboarding: crate::settings::Onboarding,
    /// The step the reopened guide opens at on this start, once (see [`Command::SetOnboardingReopen`]).
    pub onboarding_reopen: Option<crate::settings::OnboardingStep>,
    /// Language the UI is displaying in this session (resolved at start).
    pub active_language: Language,
    /// The language 系统默认 (`System`) starts with: the system locale resolved as at start.
    pub system_language: Language,
    /// Whether the saved language or frame font size differs from this session until restart.
    pub restart_required: bool,
    pub read_komi: bool,
    /// 打开后跳到最后一手 (`ui.load-sgf-last`).
    pub load_sgf_last: bool,
    /// 打开棋谱后自动快速分析 (`ui.auto-quick-analyze-on-load`).
    pub auto_quick_analyze_on_load: bool,
    pub append_winrate_to_comment: bool,
    /// Settings > "播放落子声" (Java `ui.play-sound`, default on).
    pub play_sound: bool,
    /// 落子声 volume and imported files.
    pub stone_sounds: crate::settings::StoneSoundSettings,
    /// 读秒声 switch, volume, mode and imported files.
    pub byoyomi_sounds: crate::settings::ByoyomiSoundSettings,
    /// Ask before "保存" overwrites the record's own file (Java `ui.show-replace-file-hint`).
    pub replace_file_hint: bool,
    /// 布局: every layout, its definition and the current one.
    pub layouts: crate::layout::LayoutsView,
    /// The window-wide presentation; what the panels show is the current definition's.
    pub panels: crate::settings::PanelSettings,
    /// The top toolbar's groups (自定义内容) and 自动换行.
    pub top_toolbar: crate::settings::TopToolbarSettings,
    pub bottom_toolbar: crate::settings::BottomToolbar,
    /// The bottom toolbar's buttons (自定义内容).
    pub bottom_buttons: crate::settings::BottomButtonSettings,
    /// 双引擎 shows no comment: its menu item is unavailable.
    pub comment_panel_auto_hidden: bool,
    pub independent_main_board: Option<crate::settings::WindowPlacement>,
    pub independent_sub_board: Option<crate::settings::WindowPlacement>,
    pub engine: EngineSettingsView,
    /// 诊断与日志's saved switches and 完整日志 scope preference.
    pub logging: crate::diagnostics::LoggingSettings,
    /// 显示快速启动 and the 快速启动 program list.
    pub quick_links: crate::quick_links::QuickLinkSettings,
    pub edit: EditSettings,
    pub display: crate::settings::DisplaySettings,
    /// 精析设置 as saved.
    pub analysis_engine: crate::settings::AnalysisEngineSettings,
    /// 快速曲线轻量模型 on the weights page.
    pub quick_model: QuickModelView,
    pub human_sl: HumanSlSettingsView,
    /// 评论/问题手 panel state.
    pub problems: crate::settings::ProblemListSettings,
    /// 局部精析's move range (`analysis-start-move`, `analysis-end-move`).
    pub flash_range: crate::settings::FlashRange,
    pub auto_analysis: crate::settings::AutoAnalysisSettings,
    pub whole_game: crate::settings::WholeGameSettings,
    /// 超级鹰眼's remembered choices.
    pub hawkeye: crate::settings::HawkeyeSettings,
    pub appearance: crate::appearance::AppearanceSettings,
    pub theme: crate::appearance::ThemeSettings,
    /// Increases whenever theme folders are rewritten in place (a Java import replacing them):
    /// the same theme values may then name different image files' contents.
    pub theme_files_revision: u32,
    /// Frame size in use until the next start (LizzieFrame.java:20766-20768).
    pub active_frame_font_size: i32,
    /// 强制计算区域's depth choices.
    pub region: crate::settings::RegionSettings,
    /// 选点重点研究.
    pub tracking: crate::settings::TrackingSettings,
    /// 人机对弈 dialog settings.
    pub game: crate::settings::GameSettings,
    /// 开局库: the built-in library, then the imported ones.
    pub opening_libraries: Vec<OpeningLibraryView>,
    /// 自动落子 (a 分析模式 game's or 棋盘同步工具's).
    pub autoplay: AutoPlayView,
    pub matches: MatchSettingsView,
    /// 死活题 dialog choices, 抓取死活题 参数设置 and the 死活 toolbar button.
    pub tsumego: crate::settings::TsumegoSettings,
    /// 跑谱贡献 settings and the contribution window's choices.
    pub contribution: crate::settings::ContributionSettings,
    /// 黑白胜率大字's look, whether it stays on top and its last bounds.
    pub big_winrate: crate::settings::BigWinrateSettings,
}

/// 快速曲线轻量模型 card (`KataGoAutoSetupDialog`, `QuickAnalysisModelStatus`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct QuickModelView {
    pub status: QuickModelStatus,
    /// The installed model file.
    pub path: Option<String>,
    /// 自动使用 is on.
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum QuickModelStatus {
    /// 未下载: download offered.
    Missing,
    /// Installed, but the engine that would run it is not KataGo 1.17 or later.
    RequiresKataGo117,
    /// 已安装.
    Installed,
    /// 自动使用.
    Enabled,
}

/// Automatic quick analysis (自动棋谱快析) of the open record.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct QuickAnalysisView {
    /// A task is active (waiting, starting, running or giving its engine back).
    pub running: bool,
    /// An attempt failed and the task retries in the background
    /// (`LizzieFrame.quickAnalysis.retrying`).
    pub retrying: bool,
    /// The task borrows the foreground engine instead of running an analysis process.
    pub borrowed: bool,
    /// The analysis engine does not analyse this record, so no task runs or retries until the
    /// record or 精析设置 changes.
    pub unfit: Option<AnalysisUnfit>,
}

/// Why 精析设置's analysis engine (its own process) does not analyse a record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type")]
pub enum AnalysisUnfit {
    /// 棋类不符: its command was made from the engine entry `name`, of 引擎类别 `engine`, and the
    /// record needs `record`. It is not started.
    Category {
        record: crate::engine::dialect::EngineCategory,
        engine: crate::engine::dialect::EngineCategory,
        name: String,
    },
    /// Its command is the user's own, and it refused the record's rules: it may be an engine of
    /// another 棋类.
    RulesRefused,
}

/// A manual flash analysis in progress (`WaitForAnalysis`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FlashAnalysisView {
    /// Identity of this run; the UI's 隐藏界面 applies to one run.
    pub run: u64,
    /// The engine is still starting or being borrowed (进度: 引擎加载中...).
    pub loading: bool,
    /// Positions answered so far, of `total`.
    pub done: u32,
    pub total: u32,
    /// The foreground engine is borrowed instead of an analysis process.
    pub borrowed: bool,
}

/// How a flash analysis ended, once.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum FlashOutcome {
    /// Every position was answered (分析完毕).
    Completed { run: u64 },
    /// Stopped with the key of the explanation (`AnalysisEngine.requestDispatchFailed`,
    /// `AnalysisEngine.foregroundRestoreFailed`, `AnalysisSettings.reuseStatus.*`, or the
    /// `product.*` reason a borrowed foreground engine is held for).
    Failed { run: u64, message_key: String },
    /// The analysis engine does not analyse the record: not started (棋类不符), or stopped because
    /// it refused the record's rules. Nothing of it is stored.
    Unfit { run: u64, unfit: AnalysisUnfit },
    /// The analysis process failed (reported in `engine_failures`); 精析设置 opens with
    /// 确定并重新计算 (`AnalysisSettings(true, true)`).
    EngineFailed { run: u64 },
}

/// 问题手 list and its progress badge (`ProblemListSnapshot`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ProblemListView {
    /// Moves of each side over the win-rate threshold, in the chosen order.
    pub black: Vec<ProblemMoveView>,
    pub white: Vec<ProblemMoveView>,
    /// Main-trunk moves from move 2 whose position before and after are analysed.
    pub analyzed: u32,
    /// Main-trunk moves from move 2.
    pub total: u32,
    /// Background analysis is running (`评估中`).
    pub running: bool,
    /// The move a jump marked on the board (`clickbadmove`), while browsing the position before it.
    pub mark: Option<Point>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ProblemMoveView {
    /// The move's node.
    pub node: NodeId,
    pub move_number: u32,
    pub mover: Stone,
    pub point: Point,
    /// Win rate lost by the mover, percentage points.
    pub winrate_loss: f64,
    /// Points lost, when both positions have KataGo scores.
    pub score_loss: Option<f64>,
    /// Visits of the position after the move.
    pub playouts: u64,
    /// 1–5 by the 落子评价 win-rate thresholds; 5 is shown in the loss colour.
    pub tier: u8,
    /// The browsing position is this move, or the position before it with the move marked.
    pub current: bool,
}

/// Whether the foreground engine can be borrowed (`AnalysisSettings.reuseStatus.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum LeaseAvailabilityView {
    Available,
    NoForegroundEngine,
    EngineNotReady,
    NotKatago,
    MissingCapability,
    ExistingLease,
    EngineStateUnrestored,
    /// 人机对弈 holds the engine (`AnalysisSettings.reuseStatus.play_mode`).
    PlayMode,
    /// Web 试下 follows the engine (`AnalysisSettings.reuseStatus.application_exclusive_mode`).
    ApplicationExclusive,
    HumanSlGame,
    /// ReadBoard GMA holds the engine (`AnalysisSettings.reuseStatus.readboard_gma`).
    ReadBoardGma,
}

/// Why the foreground engine was not given back (`LizzieFrame.foregroundUnrestored.reason.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum UnrestoredReason {
    /// 停止失败.
    Stop,
    /// 恢复失败.
    Restore,
}

/// Committed engine settings, for the engine settings dialog and the settings pages.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct EngineSettingsView {
    pub engines: Vec<EngineProfile>,
    /// The order of the list's groups, every 引擎类别 once.
    #[ts(as = "Vec<crate::engine::dialect::EngineCategory>")]
    pub category_order: crate::engine::dialect::CategoryOrder,
    /// Default entry in `engines`; null when no entry can start.
    pub default_index: Option<u32>,
    pub startup: EngineStartup,
    pub analysis: AnalysisSettings,
    /// `kata-rules` as saved (JSON or preset name; empty = the engine's own).
    pub kata_rules: String,
    pub auto_load_kata_rules: bool,
    /// The rule set new games follow ([`crate::engine::rules::RuleSet::chosen`]), by id: engines
    /// whose komi follows the rules start new games with its komi.
    pub chosen_rule_set: Option<String>,
    /// The 新局贴目 of engines that follow the rules: the chosen rule set's komi, else 7.5.
    pub rules_komi: f64,
    /// Settings > Advanced: run the official benchmark after start-up (`ui.enable-startup-benchmark`).
    pub startup_benchmark: bool,
    /// The toolbar's 激进度 (`ui.txt-kata-engine-pda`, `ui.chk-kata-engine-pda`).
    pub kata_pda: Option<f64>,
    pub kata_pda_enabled: bool,
    pub kata_params: KataParamSettings,
    /// The Leela Zero / Sai 引擎参数 window's rows.
    pub leela_options: LeelaOptionSettings,
    /// KataGoPda 激进参数PDA设置 (`SetKataPDA`): mode, value and 自动套用.
    pub custom_pda: CustomPdaSettings,
}

/// One parameter row of the 引擎参数 window: 修改, the value field (`None` when it is not a
/// number) and 自动加载, with what the user changed since the window loaded them
/// (`SetKataEngines.applyExistingSettings` applies only that).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize, TS)]
pub struct KataParamEdit {
    pub enabled: bool,
    pub value: Option<f64>,
    pub auto_load: bool,
    /// 修改 or the value changed: they are saved and the engine gets the row's value.
    pub edited: bool,
    /// 自动加载 or the value changed: 自动加载 and its value are saved.
    pub auto_load_edited: bool,
}

/// The 引擎参数 window's choices. `pda` is `None` for a `KataGoPda` engine, whose PDA row is
/// replaced by a hint (`SetKataEngines.lblPdaEngineUseMenu`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize, TS)]
pub struct KataEngineParamsEdit {
    pub pda: Option<KataParamEdit>,
    /// The 激进度 row's 黑方／白方 when the user changed it in the window; `None` leaves the saved side.
    pub pda_side: Option<Stone>,
    pub wrn: KataParamEdit,
    /// 在工具栏中控制 (`show-pda-in-menu`, `show-wrn-in-menu`).
    pub show_pda: bool,
    pub show_wrn: bool,
}

/// The foreground KataGo's PDA and WRN for the toolbar.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct KataParamsView {
    /// What the engine last confirmed (read after start-up, or a set it accepted).
    pub pda: Option<f64>,
    pub wrn: Option<f64>,
    /// Why the toolbar cannot change each now (a Java message key), `None` when it can.
    pub pda_unavailable: Option<String>,
    pub wrn_unavailable: Option<String>,
    /// Change with every start-up read-back of the foreground engine (`readKataParameters`)
    /// and with another foreground engine; the toolbar shows each value then
    /// (`LizzieFrame.setPdaAndWrn`), not after each set it made itself. 广度's also changes when
    /// a game gives back a 广度 the user changed during it (`restoreWRN`). `None` before any.
    pub pda_read_back: Option<String>,
    pub wrn_read_back: Option<String>,
}

/// The 引擎参数 window's 搜索线程数 row of one foreground KataGo process (`process`). Every step
/// names the process the window was opened for; another process (a restart, another engine)
/// makes the step stale (`SetKataEngines.threadStale`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum SearchThreadsCommand {
    /// The window opened: read the process's `numSearchThreads` (`kata-get-param`).
    Read { process: u64 },
    /// 确定 (`confirmSettings`). Checked: `text` must be a whole number 1–1024
    /// (`threadInvalid`); unless the process already holds that override and the field was not
    /// `edited`, it is set (`kata-set-param`), and once the engine confirmed it the other rows
    /// (`params`) are saved as [`Command::SaveKataEngineParams`]. Unchecked while the process's
    /// override is on: a local engine's restore asks for confirmation
    /// ([`SearchThreadsStatus::ConfirmRestore`]), a remote one is refused
    /// (`threadRemoteRestoreUnsupported`). Otherwise only the other rows are saved.
    Confirm {
        process: u64,
        enabled: bool,
        text: String,
        edited: bool,
        params: KataEngineParamsEdit,
    },
    /// The user confirmed restore operation `ticket`: the engine restarts from its saved launch
    /// source through the restart of a failed foreground engine (position, komi, rules, analysis
    /// unless paused), the new process's value is read, then the other rows are saved.
    Restore { ticket: u64 },
}

/// Where a restarted KataGo takes its search threads from (`SetKataEngines.threadSource*`):
/// its configuration file, the saved benchmark recommendation or its launch command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ThreadRestoreSource {
    CFG,
    BENCHMARK,
    COMMAND,
}

/// The foreground KataGo process's 搜索线程数 (Java `RuntimeSearchThreads`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SearchThreadsView {
    /// The process; another value is another process.
    pub process: u64,
    pub state: ThreadOverride,
    /// What the process last confirmed to this row (a read or a set), `None` before that.
    pub confirmed: Option<u32>,
    /// It runs on another host (SSH, 远程算力): its source cannot be restored from here.
    pub remote: bool,
}

/// The latest [`Command::SearchThreads`] operation.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SearchThreadsOperationView {
    pub ticket: u64,
    pub status: SearchThreadsStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum SearchThreadsStatus {
    /// Waiting for the engine (or its restart); the window takes no other action meanwhile.
    Running,
    /// Restoring needs the user's confirmation (`SetKataEngines.threadRestoreConfirm`); send
    /// [`SearchThreadsCommand::Restore`] to go on. `recommended` is the benchmark's threads.
    ConfirmRestore { source: ThreadRestoreSource, recommended: Option<u32> },
    /// Done; `threads` is the value the engine confirmed, if it was asked.
    Done { threads: Option<u32> },
    /// Not done: a Java message key and the engine's or runtime's reason.
    Failed { message_key: String, detail: Option<String> },
}

/// The foreground KataGoPda's PDA as its private `getpda` / `getdympdacap` answers (or its
/// unsolicited `pda:` / `PDACap:` lines) last reported, with the saved dialog mode.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct CustomPdaView {
    pub pda: Option<f64>,
    pub cap: Option<f64>,
    pub mode: CustomPdaMode,
}

/// Stone sound for a forward step onto a node (`Utils.playVoiceFile`): a capture of three or more
/// stones, a smaller capture, or a plain stone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum StoneSound {
    Stone,
    DeadStone,
    DeadStoneMore,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct WorkbenchView {
    /// Increases with every published view.
    pub seq: u64,
    pub document: DocumentView,
    /// Present when the document changed since the previous view, and in full snapshots.
    pub tree: Option<TreeView>,
    pub position: PositionView,
    pub pending_open: Option<PendingOpen>,
    /// The latest finished open, once.
    pub open_outcome: Option<OpenOutcome>,
    /// The latest finished save, once.
    pub save_outcome: Option<SaveOutcome>,
    /// Sounds of the browsing step that produced this view, one per node entered forward, in
    /// order (Java plays one per `moveHistoryForward`); handed over once, empty while sound is off.
    pub sounds: Vec<StoneSound>,
    pub settings: SettingsView,
    /// Newest first.
    pub recent_files: Vec<String>,
    pub game_folders: GameFoldersView,
    /// Current session komi (toolbar komi field).
    pub komi: f64,
    /// 和棋归属 of this session, −10…+10 (0 at start); not part of the record.
    pub draw_bias: i8,
    pub engine: EngineView,
    /// The scopes of the running 完整日志 session; empty while none runs.
    pub full_trace: Vec<crate::diagnostics::TraceScope>,
    /// Automatic quick analysis of the open record.
    pub quick: QuickAnalysisView,
    /// Manual flash analysis in progress.
    pub flash: Option<FlashAnalysisView>,
    pub auto_analysis: AutoAnalysisView,
    /// 批量分析 / 批量精析 and their 进度表.
    pub batch: BatchView,
    /// How a flash analysis ended, once.
    pub flash_outcome: Option<FlashOutcome>,
    /// 强制计算区域 of this session.
    pub region: RegionView,
    /// 选点重点研究 of the current position.
    pub focus: FocusView,
    /// Session projection, retained after completion/cancel/failure.
    pub whole_game: WholeGameAnalysisView,
    /// 问题手 list and its progress badge.
    pub problems: ProblemListView,
    /// Stored analysis of the current node (whether or not the engine is analysing it now).
    pub analysis: Option<NodeAnalysisView>,
    /// Move numbers, 落子评价 and 下一手 详细 of the current position, as the display settings
    /// choose them.
    pub board: crate::display::BoardOverlayView,
    /// Foreground engine's pure-network result, never from another position or instance.
    #[serde(rename = "rawNet")]
    pub raw_net: Option<crate::engine::raw_net::RawNetView>,
    /// Stored results along the current line, its continuation and the main trunk, root first
    /// (the win-rate graph's data).
    pub history: Vec<HistoryPoint>,
    /// Coloured analysed tree nodes, including branches outside the graph's current line.
    pub theme_nodes: Vec<crate::appearance::ThemeNodeColor>,
    /// Each move's result against the analysis of the position it was played in, and the AI
    /// match score (统计 panel, captured panel, 超级鹰眼).
    pub statistics: StatisticsView,
    /// 超级鹰眼 while its window is open (computed only then).
    pub hawkeye: Option<HawkeyeView>,
    /// Kata形势显示 and the ownership it draws.
    pub kata_estimate: KataEstimateView,
    /// 终局点目, while scoring.
    pub score: Option<ScoreView>,
    /// 双引擎模式's right board: the secondary engine's results for the current node. Present
    /// only in 双引擎模式.
    pub secondary: Option<SecondaryView>,
    /// The comment pane's text when it is not `position.comment` unchanged. 记录选点信息到评论中:
    /// the current comment as Java shows it while an engine analyses, with the analysis summary
    /// appended (Java writes it into the node, `appendComment`). While a game of an engine match
    /// is on in the open document: always the pane's text, possibly empty (the game's summary of
    /// the current search, else the comment or the previous position's summary).
    pub comment_with_analysis: Option<String>,
    /// Engines that failed to start or stopped unexpectedly since the last view, oldest first,
    /// each once: engine output between two views is coalesced into one, and every failure keeps
    /// its own window (Java shows an EngineFailedMessage per failure).
    pub engine_failures: Vec<EngineFailureView>,
    /// A notice about analysis, once.
    pub engine_notice: Option<EngineNotice>,
    /// Start-up could not finish moving version 0.1.0's data to the local data root (a Roaming
    /// folder that cannot be read, or a failed step); it continues at the next start. Once.
    pub data_move_unfinished: bool,
    /// Failed to save settings after moving passwords at startup. Once.
    pub migration_save_error: Option<String>,
    /// The portable program's first-start copy in this start did not bring these entries of the
    /// installed program's folders, which stay where they are ([`crate::storage::portable`]);
    /// empty when it brought everything. Once.
    pub portable_not_copied: Vec<PortableNotCopiedView>,
    /// What start-up left in its old place instead of bringing it into the 引擎与棋谱文件夹
    /// ([`crate::storage::arrangement`]); empty when nothing new stays there. Once.
    pub arrangement_left: Vec<ArrangementLeftView>,
    /// 存放位置 of the 引擎与棋谱文件夹.
    pub folder: FolderView,
    /// The 人机对局 games whose automatic save failed, until each is saved elsewhere or given up.
    pub failed_game_saves: Vec<FailedGameSaveView>,
    /// The empty record followed the foreground engine into its 引擎类别, once (not at start-up).
    pub record_followed: Option<RecordFollowedView>,
    /// The running 人机对弈 (also while it gives the engine back).
    pub game: Option<GameView>,
    pub fox: FoxView,
    /// How the last game ended, once.
    pub game_outcome: Option<GameOutcomeView>,
    /// 人机对弈 messages, once each, in order.
    pub game_notices: Vec<GameNotice>,
    pub engine_match: Option<MatchView>,
    /// The rules caption's 本局规则 summary (`EngineGamePresentation.matchRulesCaption`): while the
    /// open document has a game's 本局规则 record, a match runs, or the last start is preparing or
    /// failed. It replaces the foreground engine's rules caption; `None` otherwise.
    pub match_rules_caption: Option<String>,
    /// The open document is an engine game (Java `Board.isPkBoard` with `isPkBoardKataB` /
    /// `isPkBoardKataW`; `WinrateGraph.isEngineOrPkGraphMode`): always while a match exists, its
    /// score side from the match's engines; else a document a match game was played on
    /// (`EngineManager` 2918, kata side 15801-15805), a 跑谱贡献 rating game being watched
    /// (`ContributeEngine` 965-971) or a record whose root `DZ` is `Y` / `KB` / `KW`
    /// (`SGFParser` 775-791, also after 转换为初始局面, `Board` 1320), until 清除Lizzie缓存(全局),
    /// the start of 自动分析 or a fully answered flash analysis, 自动棋谱快析 attempt or 整盘精析
    /// pass ends it (`clearBoardStat` / `clearPkBoardStat` in `AnalysisEngine.setResult`). Saves
    /// write its `DZ` (`SGFParser` 1443-1462). `None` for any other
    /// document.
    pub pk_board: Option<PkBoardView>,
    pub match_outcome: Option<MatchOutcomeView>,
    pub match_notices: Vec<MatchNotice>,
    pub match_winrate_image: Option<MatchWinrateImageRequest>,
    pub human_sl: Option<HumanSlView>,
    pub strength: StrengthView,
    /// 在线棋谱 / 弈客直播.
    pub online: OnlineView,
    pub commentary: CommentaryView,
    /// 野狐棋谱 window.
    pub fox_kifu: FoxKifuView,
    /// 腾讯棋谱 window.
    pub tencent_kifu: TencentKifuView,
    /// OGS 棋谱 window.
    pub ogs_kifu: OgsKifuView,
    /// Web 旁观 and a viewer's 试下.
    pub web_board: WebBoardView,
    /// 检查更新.
    pub update: UpdateView,
    pub human_sl_notices: Vec<HumanSlNotice>,
    /// 跑谱贡献 session, until its window is closed after it ended.
    pub contribution: Option<ContributionView>,
    /// 跑谱贡献 messages, once each, in order.
    pub contribution_notices: Vec<ContributionNotice>,
    pub human_sl_continuation: Option<HumanSlContinuation>,
    /// Active 死活分析 reversible session projection (`None` outside 死活分析).
    pub tsumego: Option<TsumegoSessionView>,
    /// 回到上一题 has a problem to go back to ([`TsumegoCommand::PreviousProblem`]).
    pub previous_problem: bool,
    /// 读秒 countdown voices to play (`sound/<n>.wav`), once each.
    pub byoyomi_voices: Vec<u8>,
    /// The session rules could not be applied to an engine taking part; ask whether to analyse
    /// with the engines' current rules, once.
    pub rules_prompt: Option<RulesPromptView>,
    pub java_import: JavaImportView,
    /// Engine resources (auto setup); present when changed since the previous view, and in full
    /// snapshots.
    pub resources: Option<ResourcesView>,
    /// 权重管理's official table: the loaded katagotraining network list in its order, without the
    /// networks the recommendation cards offer unless katagotraining marks one its strongest or
    /// latest, each with where it is here. Present when it changed since the previous view (a list
    /// load, or an identity input: weights folder, weight in use, recommendation), and in full
    /// snapshots; task progress never resends it.
    pub official_weights: Option<Vec<OfficialWeightView>>,
    /// Engine performance (thread policy, benchmark); present when changed since the previous
    /// view, and in full snapshots.
    pub tuning: Option<TuningView>,
    /// Every HumanSL opponent, weakest first: a fixed catalogue, present in full snapshots only;
    /// the UI keeps the last one it received.
    pub human_sl_levels: Option<Vec<CoachLevelView>>,
    pub editing: EditingView,
    /// 存档与读档.
    pub recovery: RecoveryView,
    /// 棋盘同步工具.
    pub readboard: ReadBoardView,
}

/// Java import availability.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaImportView {
    pub guide: Option<crate::settings::GuideImport>,
    /// Java configuration folders found in Java's conventional per-user / shared locations.
    pub candidates: Vec<String>,
    /// Whether the Java import applied in this run brought KataGo's startup rules (`kata-rules`
    /// or `auto-load-kata-rules` imported); null while none was applied in this run.
    pub rules_imported: Option<bool>,
    /// The copy of the Java engine files an import is making ([`Command::ApplyJavaImport`] with
    /// `copy_engines`); null when none is running.
    pub copy: Option<JavaImportCopyView>,
}

/// The copy of the Java engine files in progress: `bytes` of `total` written.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaImportCopyView {
    pub plan: Option<u64>,
    pub object: String,
    pub bytes: u64,
    pub total: u64,
    /// [`Command::CancelJavaImportCopy`] was sent: the copy stops and nothing is imported.
    pub cancelling: bool,
}

/// Where an imported engine's files are, as to the LizzieYzy Next (Java) folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum JavaEngineFiles {
    /// The command names no file in the Java work or program folder.
    Elsewhere,
    /// The command uses files in the Java work or program folder: the engine stops working when
    /// they are gone (the Java program uninstalled or moved). In the report its other files may
    /// have been copied (`files`).
    InJavaFolders,
    /// Report only: all those files were copied into this product and the command uses the copies.
    /// Such an engine is not managed here (no 引擎包 updates or repairs).
    Copied,
}

/// What happens to one Java setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ImportStatus {
    /// Taken over into this product's settings.
    Imported,
    /// Present, but its value cannot be used here.
    Incompatible,
    /// Left out: its feature is not in this product yet, or it needs a confirmation not given.
    NotMigrated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ImportReason {
    /// The feature it belongs to is not available in this product yet.
    NotYetAvailable,
    /// It holds credentials; its value is not read.
    Credential,
    /// The value has a type or range Java would not use either.
    InvalidValue,
    /// Java window coordinates use Java's own scaling and layout, not this window's.
    WindowCoordinates,
    /// The credentials (in the command, or an SSH password) were not confirmed for copying.
    CredentialNotConfirmed,
    /// The system credential storage is unavailable: the password is kept for this run only.
    SessionOnly,
    /// The file could not be read as Java writes it.
    Unreadable,
    /// The user did not choose to import it.
    NotChosen,
    /// Java keeps the key but no longer uses it.
    Obsolete,
    /// Java still uses it, but this product deliberately does not carry it over (an approved
    /// product decision, e.g. the Swing look or 新对局's own komi).
    NotCarriedOver,
    /// Java's own bookkeeping (a one-time migration marker, first-start or machine marker, a window
    /// left open), not a setting.
    JavaState,
    /// Java's 五子棋无提子规则 was on: this product has no such setting, Gomoku is a record of its
    /// own 棋类.
    GomokuRecord,
}

/// One Java setting in the import preview / report. Credential values are never included.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ImportItemView {
    /// Java location: `config.txt` section and key (`ui.read-komi`), `persist` key
    /// (`persist:filesystem.last-folder`) or a file in the Java folder (`file:save`).
    pub key: String,
    pub status: ImportStatus,
    /// This product's setting it maps to.
    pub target: Option<ImportTarget>,
    /// The value taken over, for imported settings; the rejected value for incompatible ones.
    pub value: Option<String>,
    pub reason: Option<ImportReason>,
    pub detail: Option<String>,
    pub credential: bool,
}

/// This product's settings that can be imported from Java.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
pub enum ImportTarget {
    Appearance,
    /// Java's theme folders (`theme/<name>/`), each one this product's theme.
    Themes,
    Commentary,
    Cloud,
    ReadKomi,
    LoadSgfLast,
    ReplaceFileHint,
    AppendWinrateToComment,
    Language,
    PlaySound,
    /// 黑白胜率大字's style, 窗口置顶 and bounds (`ui.big-winrate-*`).
    BigWinrate,
    /// `ui.not-play-sound-insync`.
    NoSoundInSync,
    /// `ui.always-sync-boardstat`.
    ReadBoardStatSync,
    /// `ui.read-board-get-focus`.
    ReadBoardGetFocus,
    /// `ui.suppress-readboard-websocket-pondering-notice`.
    ReadBoardPonderingNotice,
    /// 诊断与日志 (`logging.diagnostics-enabled`, `diagnostic-modules`,
    /// `preferred-full-trace-scopes`).
    Diagnostics,
    RecentFiles,
    LastFolder,
    Engines,
    EngineStartup,
    LastEngine,
    AnalysisInterval,
    LimitTime,
    MaxAnalyzeTime,
    LimitPlayout,
    LimitPlayouts,
    LimitMaxSuggestion,
    LimitBranchLength,
    FastEngineChange,
    PonderLimitTips,
    /// `ui.auto-check-engine-alive`.
    AutoCheckEngineAlive,
    /// `leelaz.enable-lizzie-cache`.
    LizzieCache,
    /// `leelaz.stop-at-empty-board`.
    StopAtEmptyBoard,
    /// `ui.always-gtp`.
    AlwaysGtp,
    KataRules,
    AutoLoadKataRules,
    /// `ui.txt-kata-engine-pda` / `ui.chk-kata-engine-pda`.
    KataPda,
    /// `ui.txt-kata-engine-wrn` / `ui.chk-kata-engine-wrn`.
    KataWrn,
    /// `ui.autoload-kata-engine-pda` / `-wrn` and `ui.auto-load-txt-kata-engine-pda` / `-wrn`.
    KataParamAutoLoad,
    /// `ui.show-pda-in-menu` / `ui.show-wrn-in-menu`.
    KataParamToolbar,
    /// `ui.chk-lzsai-engine*`, `ui.autoload-Lzsai-engine*` and `ui.txt-lzsai-engine*`.
    LeelaOptions,
    /// `ui.chk-dym-pda`, `ui.chk-static-pda`, `ui.chk-auto-pda`, `ui.dym-pda-cap`,
    /// `ui.static-pda-cur` and `ui.auto-pda` (KataGoPda 激进参数PDA设置).
    CustomPda,
    /// `ui.enable-startup-benchmark`.
    StartupBenchmark,
    /// `ui.network-proxy-mode` / `-host` / `-port`.
    NetworkProxy,
    /// `web-board.http-port` / `ws-port` / `max-connections` (Web 旁观).
    WebBoard,
    /// `ui.allow-double-click`.
    AllowDoubleClick,
    /// `ui.always-gotolast-onlive`.
    LiveAlwaysGotoLast,
    /// `ui.open-html-onlive`.
    LiveOpenHtml,
    /// `ui.allow-drag`.
    AllowDrag,
    /// `ui.show-right-menu`.
    RightClickMenu,
    /// `ui.show-new-board-hint`.
    NewBoardHint,
    /// `ui.show-markup-tools`.
    MarkupTools,
    /// `ui.other-size-width` / `ui.other-size-height`.
    OtherBoardSize,
    /// `ui.show-move-rect`.
    MoveRect,
    /// `ui.enable-click-review`.
    ClickReview,
    /// `ui.last-painting-color`.
    PaintingColor,
    /// `ui.auto-save-exit`.
    AutoSaveOnExit,
    /// `ui.resume-previous-game`.
    ResumePreviousGame,
    /// `ui.load-save-zoom`.
    ZoomThumbnails,
    /// `persist:filesystem.last-image-folder`.
    LastImageFolder,
    /// `ui.win-rate-always-black`.
    WinrateAlwaysBlack,
    /// `ui.show-katago-score-lead-with-komi`.
    ScoreLeadWithKomi,
    /// `ui.show-coordinates`.
    Coordinates,
    /// `ui.show-name-in-board`.
    NamesOnBoard,
    /// 手数: `ui.allow-move-number` (or the older `show-move-number` / `only-last-move-number`),
    /// `movenumber-from-one`, `new-move-number-in-branch`, `show-moveall-inbranch`,
    /// `show-var-move`.
    MoveNumbers,
    /// 分支面板设置: `ui.show-scroll-variation`, `max-tree-width`, `ignore-out-of-width`.
    VariationTree,
    /// 落子评价: `ui.move-rank-mark-last-move`, `txt-move-rank-mark-last-move`,
    /// `move-rank-evaluation-mode` (or the older `use-win-loss-in-move-rank` /
    /// `use-score-loss-in-move-rank`), `win-loss-threshold-1..5`, `score-loss-threshold-1..5`.
    MoveRank,
    /// 选点信息: `ui.show-winrate-in-suggestion`, `-playouts-`, `-scoremean-`,
    /// `show-score-as-diff`, `suggestion-info-*`, `delay-show-candidates`,
    /// `delay-candidates-seconds`, `show-suggestion-order`, `show-suggestion-maxred`,
    /// `white-suggestion-white`, `show-suggestion-variations`, `norefresh-onmouse-move`,
    /// `replay-branch-interval-seconds`, `min-playout-ratio-for-stats`.
    Suggestions,
    /// 下一手: `ui.show-next-moves`, `show-next-move-blunder`, `min-playouts-for-next-move`.
    NextMoves,
    /// 小棋盘设置: `ui.show-heat`, `show-heat-aftercalc`, `subboard-raw`, `no-refresh-on-sub`.
    SubBoard,
    /// 纯网络 ownership painter: Java's five `ui.show-pure-estimate-*` choice flags.
    PureNetwork,
    /// 胜率图设置: `ui.show-win-rate-line`, `show-score-lead-line`, `show-winrate-graph-fill`,
    /// `show-blunder-bar`, `show-mouse-over-winrate-graph`, `initial-max-score-lead`.
    WinrateGraph,
    /// Kata形势显示: `ui.show-katago-estimate*`, `use-moves-ownership`, `shortcut-kata-estimate`.
    KataEstimate,
    /// 终局点目 rules: `ui.use-territory-in-score`.
    Scoring,
    /// AI match: `ui.match-ai-moves`, `match-ai-percents-playouts`.
    MatchAi,
    /// 独立选点列表: `ui.show-suggestions-frame`, `suggestions-always-ontop`,
    /// `show-bestmoves-list`, `show-bestmoves-graph`, `anaframe-show-next`,
    /// `anaframe-use-mousemove`.
    SuggestionsFrame,
    /// Java layout selection (`ui.extra-mode`: 0, 1, 2, 3, 7, 8, with `ui.is-classic-mode`): the
    /// built-in layout the import makes current.
    ExtraMode,
    /// Workbench panel/toolbar flags, floating board bounds and custom layout snapshots.
    WorkbenchPanels,
    PanelSizes,
    BottomToolbar,
    /// 快速启动: `ui.show-quick-links`, `leelaz.program-name-list`, `program-command-list`.
    QuickLinks,
    /// 检查更新: `ui.auto-check-update`, `ui.auto-download-update`, `ui.update-channel`.
    Update,
    /// 加载棋谱后快速刷新胜率曲线: `ui.auto-quick-analyze-on-load`.
    AutoQuickAnalysis,
    /// 精析设置: `ui.analysis-engine-command`, `-command-customized`, `analysis-max-visits`,
    /// `analysis-use-current-rules`, `analysis-specific-rules`, `analysis-always-override`,
    /// `analysis-engine-preload`, `analysis-auto-quit`, `analysis-reuse-current-engine`.
    AnalysisEngine,
    /// 快速曲线轻量模型: `ui.quick-analysis-lightweight-model-enabled`,
    /// `katago-quick-analysis-model-path`.
    QuickModel,
    HumanSlTraining,
    HumanSlModel,
    StrengthBackground,
    /// 棋力评估's phase boundaries: `ui.strength-phase-bounds`.
    StrengthPhaseBounds,
    /// The model directories of `strength-models` (棋力评估 导入模型).
    StrengthModels,
    /// 死活题: `ui.tsume-go-attaker`, `tsume-go-ko-threat`, `tsume-go-wall-distance`,
    /// `show-tsume-go-menu`.
    Tsumego,
    /// 抓取死活题 参数设置: `ui.capture-black-offset`, `capture-black-percent`,
    /// `capture-white-offset`, `capture-white-percent`, `capture-gray-percent`.
    CaptureTsumego,
    /// 顶部工具栏 自定义内容 and 自动换行: `ui.show-double-menu-btn`, `show-basic-btn`,
    /// `show-edit-bar`, `show-force-menu`, `show-double-menu-game-control`,
    /// `show-time-control-in-menu`, `show-playout-control-in-menu`, `show-analyze-controller`,
    /// `show-double-menu-var`, `show-double-menu-moveinfo`, `show-rule-menu`, `show-param-menu`,
    /// `show-goban-menu`, `show-saveload-menu`, `auto-wrap-tool-bar`.
    TopToolbar,
    /// 底部工具栏 自定义内容: `ui.liveButton`, `kataEstimate`, `batchOpen`, `openfile`, `savefile`,
    /// `finalScore`, `heatMap`, `badMoves`, `analyze-list`, `refresh`, `analyse`, `tryPlay`,
    /// `setMain`, `backMain`, `clearButton`, `deleteMove`, `move-rank`, `move`, `coords`,
    /// `autoPlay`.
    BottomButtons,
    /// 问题手: `ui.is-showing-blunder-table`, `problem-list-side-filter`, `problem-list-sort`,
    /// `problem-list-winrate-threshold`, `blunder-playouts-threshold`,
    /// `hide-blunder-table-control-pane`.
    ProblemList,
    /// 局部精析: `ui.analysis-start-move`, `analysis-end-move`.
    FlashRange,
    AutoAnalysis,
    /// 人机对弈: `ui.check-play-black`, `check-continue-play`, `new-game-handicap`,
    /// `use-free-handicap`, `limit-my-time`, `my-save-time`,
    /// `my-byoyomo-seconds`, `my-byoyomo-times`, `kata-visits-playouts-settings`,
    /// `kata-visits-txt`, `kata-playouts-txt`, `use-play-mode`, `new-game-show-black`,
    /// `new-game-show-white`, `auto-save-played-game`, `use-pure-net-in-game`,
    /// `anagame-resign-start-move`, `anagame-resign-move`, `anagame-resign-percent`,
    /// `disable-wrn-in-game`; `leelaz.play-ponder`.
    HumanEngineGame,
    /// AI用时: `ui.advance-time-settings`, `advance-time-txt`, `kata-time-settings`,
    /// `kata-time-type`, `kata-time-main-time-mins`, `kata-time-byoyomi-secs`,
    /// `kata-time-byoyomi-times`, `kata-time-fisher-increment-secs`, `genmove-game-notime`;
    /// `leelaz.max-game-thinking-time-seconds`.
    GameAiTime,
    /// AI随机开局: `ui.enable-anagame-randomstart`, `anagame-random-move`,
    /// `anagame-random-winratediff`, `anagame-random-playoutdiff`.
    GameRandomStart,
    /// 自动落子: `persist:ui-persist.toolbar-parameter` slots 9–16.
    AutoPlay,
    /// 引擎对战 dialog and toolbar values.
    EngineMatch,
    /// 整盘精析: `ui.whole-game-analysis-deep-visits`.
    WholeGameVisits,
    /// 强制计算区域: `ui.select-allow-moves`, `select-avoid-moves`, `select-allow-custom-moves`,
    /// `select-avoid-custom-moves`.
    AnalysisRegion,
    /// 选点重点研究: `ui.tracking-analysis-max-visits` (older `tracking-engine-max-visits`),
    /// `show-tracking-point-outline`, `tracking-point-outline-opacity`.
    Tracking,
    /// 超级鹰眼: `ui.show-badmoves-frame`, `badmoves-always-ontop`, `movelist-selected-indextop`,
    /// `movelist-selected-index`, `moveList-selected-branch`, `show-movelist-matchai`,
    /// `show-winrate-matchai`, `move-list-winrate-threshold`, `move-list-score-threshold`,
    /// `move-list-visits-threshold`, `movelist-top-curnode`, `move-list-filter-current`,
    /// `match-ai-firstmove`, `match-ai-lastmove`, `opening-end-move`, `middle-end-move`,
    /// `game-statistics-custom-start`, `game-statistics-custom-end`, `winrate-diff-range1/2`,
    /// `score-diff-range1/2`, `loss-panel-select-winrate`.
    Hawkeye,
    /// 野狐棋谱: `ui.last-fox-name`, `last-fox-query-by-uid`, `fox-after-get`,
    /// `fox-recent-searches`.
    FoxKifu,
    /// 腾讯棋谱: `ui.last-tencent-name`, `tencent-after-get`, `tencent-recent-searches`.
    TencentKifu,
    /// 跑谱贡献: `ui.contribute-*`, `ui.show-Contribute`, `leelaz.contribute-engine-ssh-info`.
    Contribution,
}

/// A problem found with an imported engine without starting it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum EngineProblem {
    /// The program was found neither at its path, under the Java folders, nor on `PATH`.
    ProgramNotFound {
        path: String,
    },
    /// A `-model` / `-config` / … file does not exist.
    FileNotFound {
        option: String,
        path: String,
    },
    EmptyCommand,
    /// A field Java would not use (`width`, `height`, `komi`); this product's default is used.
    InvalidValue {
        field: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ImportFileKind {
    Program,
    Config,
    Weight,
    Certificate,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub enum ConfigChange {
    Unchanged,
    Source,
    Local,
    Both,
    Equal,
    Missing,
    Unavailable,
    Restored,
    Reused,
    Copied,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ConfigVersionView {
    pub path: String,
    pub users: Vec<String>,
    pub change: ConfigChange,
    pub choice: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ConfigHistoryView {
    pub identity: String,
    /// A new Java copy, or one of the current local versions. None requires a decision.
    pub source_choice: String,
    pub selected: Option<String>,
    pub versions: Vec<ConfigVersionView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ImportFileView {
    pub config: Option<ConfigHistoryView>,
    pub kind: ImportFileKind,
    pub source: String,
    pub destination: Option<String>,
    pub reuse: bool,
    pub users: Vec<u32>,
    pub analysis: bool,
    pub original_users: Vec<u32>,
    pub original_analysis: bool,
}

/// One Java engine entry (`leelaz.engine-settings-list`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ImportEngineView {
    /// Position in the Java engine list.
    pub index: u32,
    pub name: String,
    /// The command as it will be used (Java-relative paths resolved), credentials masked.
    pub command: String,
    pub status: ImportStatus,
    pub reason: Option<ImportReason>,
    /// The command or initial commands hold credentials: imported only when confirmed.
    pub credential: bool,
    pub is_default: bool,
    pub problems: Vec<EngineProblem>,
    /// Java fields of this entry this product does not use yet.
    pub unmigrated_fields: Vec<String>,
    /// Java fields that do not apply here: Java's management of its own bundled KataGo package
    /// (`managedProfileType`, `managedProfileCommand`); this client manages only resources it
    /// downloaded or imported itself.
    pub incompatible_fields: Vec<String>,
    pub java_files: JavaEngineFiles,
    /// The program, or a file it names, was in a LizzieYzy Next (Java) macOS app
    /// (`….app/Contents/app/`) and is gone: that app was replaced, moved or deleted.
    pub java_app_missing: bool,
    pub files: Vec<ImportFileView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub enum JavaEngineSkip {
    Credentials,
    /// The program chosen in a repair is not one that is started with a saved iKataGo password.
    Client,
    Repair,
    Conflict,
    Unselected,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct JavaEngineChoice {
    pub index: u32,
    /// None keeps both, with the name shown in the preview.
    pub replace_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub enum JavaEngineDifference {
    Name, Command, Initial, Board, Komi, Category, Threads, Gtp, Connection, Preload, Managed,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaEngineConflict {
    /// Earlier entries in this batch have no local identity and cannot be replaced.
    pub target_id: Option<String>,
    pub position: u32,
    pub name: String,
    pub command: String,
    pub category: crate::engine::dialect::EngineCategory,
    pub board: [u16; 2],
    pub komi: crate::engine::profile::EngineKomi,
    pub differences: Vec<JavaEngineDifference>,
    /// Source fields before the report adopts the saved name and retained category.
    pub source_name: String,
    pub source_category: crate::engine::dialect::EngineCategory,
    /// Changed setting, source value and previous value. Never raw profile objects.
    pub values: Vec<(JavaEngineDifference, String, String)>,
    pub previous_import: bool,
    pub occupied: bool,
    pub replacement_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum JavaCredentialKind { Ssh, Ikatago }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub enum JavaCredentialResult { Copied, Shared, Existing, SessionOnly, SessionOverride, SessionUnverified, Missing, Unavailable }

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaCredentialView {
    pub kind: JavaCredentialKind,
    pub account: String,
    pub available: bool,
    pub local: Vec<(u32, String)>,
    pub batch: Vec<u32>,
    pub analysis: bool,
    pub contribution: bool,
    pub result: Option<JavaCredentialResult>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct JavaCredentialConsent {
    pub token: u64,
    pub shared: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
pub enum JavaEngineRepair {
    File { index: u32, reference: u32, path: String, only: bool },
    Root { old: String, new: String },
    Program { path: String },
}

/// One local command operand. Unlike the copy plan this also covers missing and unchecked files.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaEngineReference {
    pub kind: ImportFileKind,
    pub path: String,
    pub missing: bool,
    pub users: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaEngineRow {
    pub credentials: Vec<JavaCredentialView>,
    pub references: Vec<JavaEngineReference>,
    pub can_keep_missing: bool,
    pub previous_index: Option<u32>,
    pub files: Vec<ImportFileView>,
    pub copied_bytes: u64,
    pub reused_files: u32,
    pub index: u32,
    pub name: String,
    pub command: String,
    pub summary: String,
    pub shared_with: Vec<u32>,
    pub problems: Vec<EngineProblem>,
    pub depends_on_java: bool,
    pub skip: Option<JavaEngineSkip>,
    pub category: crate::engine::dialect::EngineCategory,
    pub board: [u16; 2],
    pub komi: crate::engine::profile::EngineKomi,
    pub append_name: String,
    pub conflicts: Vec<JavaEngineConflict>,
    /// Only a successful import sets one of these two identities.
    pub added_id: Option<String>,
    pub replaced_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct JavaEnginesPreview {
    pub id: u64,
    // Old and fresh receipt numbers for unchanged approvals after a local repair.
    pub renewed: Vec<(u64, u64)>,
    pub rows: Vec<JavaEngineRow>,
    pub program_dir_refused: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ImportPreviewView {
    /// Answer with [`Command::ApplyJavaImport`].
    pub id: u64,
    pub config_file: String,
    pub persist_file: Option<String>,
    pub program_dir: Option<String>,
    /// Windows: Java remembered a 智子 token or password that was not found, and the work
    /// directory is outside Java's portable package, whose older credential folders are searched
    /// only when `program_dir` names its folder. The preview offers the program folder for that.
    pub program_dir_for_credentials: bool,
    pub items: Vec<ImportItemView>,
    pub engines: Vec<ImportEngineView>,
    pub commentary_credential: Option<ImportCommentaryCredential>,
    pub cloud_credentials: Option<crate::java_import::CloudImportCredentials>,
    /// The SSH account (`user@host:port`) whose Java password 精析设置's 远程引擎 would copy
    /// when confirmed.
    pub analysis_ssh_credential: Option<String>,
    /// Java has a 跑谱贡献 account, password or SSH password to copy when confirmed.
    pub contribution_credential: bool,
    /// A Java 快速启动 command carries credentials: the program list comes over only when confirmed.
    pub quick_link_credential: bool,
    /// Settings already chosen in this product that the import would replace.
    pub replaces: Vec<ImportTarget>,
    /// This product's themes that the Java theme folders of the same name would replace
    /// (listed under [`ImportTarget::Themes`] in `replaces`).
    pub replaced_themes: Vec<String>,
    /// Java 存档与读档 slots; imported only when the user chooses to.
    pub recovery: Vec<ImportSlotView>,
    /// The bytes copying the engines' files from the Java folders takes (`copy_engines` of
    /// [`Command::ApplyJavaImport`]) for the current credential selection. A planning error
    /// is distinct from a selection without Java files.
    pub engine_copy_bytes: Option<u64>,
    /// The program folder chosen, left out because it is (or is inside) this product's own
    /// program or app folder.
    pub program_dir_refused: Option<String>,
    pub engine_copy_error: Option<String>,
    pub analysis_files: Vec<ImportFileView>,
}

/// Non-secret Java API-key import choice. The credential never enters a core view or config.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ImportCommentaryCredential {
    pub source: String,
    pub base_url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ImportReportView {
    pub config_file: String,
    pub items: Vec<ImportItemView>,
    pub engines: Vec<ImportEngineView>,
    /// Where the files of the imported customized local 精析 command are: `Elsewhere` when it uses
    /// none in the Java folders (or no such command was imported).
    pub analysis_java_files: JavaEngineFiles,
    /// The imported language applies after a restart.
    pub restart_required: bool,
    pub recovery: Vec<ImportSlotView>,
    pub analysis_files: Vec<ImportFileView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum ImportFailure {
    /// No `config.txt` in the chosen folder.
    NoConfig { path: String },
    /// `config.txt` could not be read.
    Unreadable { path: String, detail: String },
    /// `config.txt` is not a JSON object (line and column in `detail`).
    Invalid { path: String, detail: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct RulesPromptView {
    /// Answer with [`Command::AnswerRulesPrompt`].
    pub prompt: u64,
    /// The rules as the record writes them (SGF `RU`); `None` for rules chosen in the rules panel.
    pub declared: Option<String>,
    /// The declared rules' name (`LizzieFrame.currentRules.*` or a rule set's short name, as the
    /// board names rules with the game's komi); `None` when the declaration is no rules KataGo
    /// reads.
    pub target_key: Option<&'static str>,
    /// The name of the rules the engine that could not take them reports now, if it reported any.
    pub observed_key: Option<&'static str>,
    /// That engine is 双引擎模式's secondary engine.
    pub secondary: bool,
    /// `SessionRulesSynchronizer.Failure` name.
    pub failure: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum EngineState {
    /// Running, identification or initial commands not answered yet.
    Loading,
    Ready,
}

/// One configured engine as the engine menu lists it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct EngineEntryView {
    pub name: String,
    pub command: String,
    /// `None` when not running.
    pub state: Option<EngineState>,
}

/// The foreground engine (前台引擎): not a preloaded or background engine.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ForegroundEngineView {
    /// Position in the engine list.
    pub index: u32,
    /// The running engine process: another start, also of the same engine, is another instance.
    /// The title measures the search speed of one instance only.
    pub instance: u64,
    /// The analysis search this instance runs for the current position, or ran last: it changes
    /// whenever the instance begins searching again — another position, komi or rules, a
    /// changed search parameter, 重算 or 清除分析信息, a resumed analysis — and stays while a
    /// search goes on. Totals of different searches are not one sequence, so the title
    /// measures a search speed within one search only.
    pub search: u64,
    /// The configured name, else the GTP name.
    pub name: String,
    pub gtp_name: String,
    pub version: String,
    pub katago: bool,
    /// Leela Zero or Sai: its 引擎参数 window is the Leela one (`lz-setoption`).
    pub leela_sai: bool,
    /// Speaks `kata-analyze` / `lz-analyze`.
    pub can_analyse: bool,
    /// Identified and synced to the current position. A remote switch may still await recovery.
    pub ready: bool,
    pub switch_refused: bool,
    pub switch_pending: bool,
    /// `list_commands` (GtpConsolePane 常用命令).
    pub commands: Vec<String>,
    /// This engine process loads an official B11 model (Java `Leelaz.usesB11ForSpeedNotice`):
    /// the title adds `B11SpeedNotice.title` after the speed. False until its model is known.
    pub b11: bool,
    /// While the process is still starting (引擎正在加载中): what the loading hint shows of it.
    pub startup: Option<EngineStartupView>,
}

/// How far a foreground engine that is still starting got. Engines report no percentage, so the
/// loading hint shows the time since the start and the engine's own last line instead.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct EngineStartupView {
    /// When the start was asked for, in milliseconds since the Unix epoch.
    pub started_ms: u64,
    /// The last line it printed on stderr (KataGo: loading the model, tuning), KataGo's log
    /// time stamp removed and credentials masked; none before its first line.
    pub line: Option<String>,
    /// It tunes for this GPU before it can answer (KataGo OpenCL autotuning it announced, or a
    /// TensorRT KataGo without a tuning cache): a first run does, and that can take several minutes.
    pub tuning: bool,
}

/// Why the foreground engine is down, and which failure that is: 引擎未成功加载 when it failed before
/// it was ready, 引擎异常关闭 when it failed after.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct EngineDownView {
    /// Every failure of the foreground seat has a new number: a dismissed one does not hide the
    /// next, also with the same reason.
    pub failure: u64,
    /// Its text fields have credentials masked like the failure dialog's.
    pub reason: crate::engine::runtime::DownReason,
    /// The failed engine's position in the engine list; `None` once it is no longer listed.
    pub index: Option<u32>,
    /// It failed before it was ready (未成功加载: it could not be launched, ended while starting,
    /// or its connection or 智子 session failed before ready), as the failure dialog's
    /// [`EngineFailureView::during_startup`]; otherwise it failed after (异常关闭).
    pub during_startup: bool,
}

/// The secondary engine (副引擎, Java `Lizzie.leelaz2`) of 双引擎模式: it analyses the same
/// position as the foreground engine but is never the foreground engine. The seat is kept while
/// 双引擎模式 is off (its analysis stops); it is not remembered across restarts.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SecondaryEngineView {
    /// Position in the engine list.
    pub index: u32,
    /// The configured name, else the GTP name.
    pub name: String,
    pub katago: bool,
    /// Speaks `kata-analyze` / `lz-analyze`.
    pub can_analyse: bool,
    /// Identified and synced to the current position.
    pub ready: bool,
    /// It is analysing the current node (its own 思考 开/关).
    pub analysing: bool,
    /// An analysis limit stopped its analysis of the current node.
    pub stopped_by_limit: bool,
    /// Why it does not analyse the open record until that changes; `None` while it may.
    pub mismatch: Option<MismatchReason>,
}

/// 双引擎模式's right board (Java `boardRenderer2`): the secondary engine's stored results for the
/// current node and the board marks drawn from them. The position itself is `position`.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SecondaryView {
    /// Stored secondary analysis of the current node (`BoardData.bestMoves2` and summary).
    pub analysis: Option<NodeAnalysisView>,
    /// Move numbers, 落子评价 and 下一手 详细 drawn from the secondary analysis.
    pub board: crate::display::BoardOverlayView,
    /// The secondary engine's pure-network result for the current position.
    #[serde(rename = "rawNet")]
    pub raw_net: Option<crate::engine::raw_net::RawNetView>,
    /// Kata形势 of the secondary engine (`estimateArray2`): Black-positive ownership of the current
    /// node, else of its parent; absent while Kata形势 is off or nothing was reported.
    pub ownership: Option<Vec<f64>>,
    /// The secondary engine's stored results on the current line and the main trunk, like
    /// `history` (`winrate2`, `scoreMean2` of each node): the 副引擎 独立选点列表's actual-move row
    /// and its score columns (`isContainsKataData2`).
    pub history: Vec<HistoryPoint>,
}

/// How an engine took the session rules (`EngineRulesResult.Status`, reduced to what the 规则面板
/// shows).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum RulesStatus {
    /// Sent and not answered yet (`SetKataRules.status.pending`).
    Pending,
    /// The engine reported exactly these rules.
    Confirmed,
    /// The engine refused them or reported other rules (`SetKataRules.status.setFailed`).
    Failed,
}

/// The rules the game asks for and how the foreground engine took them.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SessionRulesView {
    /// The rules (JSON), so the 规则面板 knows they are the ones it applied.
    pub rules: String,
    pub status: RulesStatus,
}

/// The analysis state the status line names (Java `StatusOverlay.state`): an automatic quick
/// analysis of the record comes first, then the foreground engine's own analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum AnalysisStatus {
    /// An automatic quick analysis task is active (`hasActiveAutomaticQuickAnalysis`): waiting
    /// for, starting or running its attempts, not while it gives a borrowed engine back.
    AutoAnalyzing,
    /// The foreground engine is analysing the current node (`isPondering`).
    Analyzing,
    /// Neither: paused by the user, stopped by a limit, or no engine analyses.
    Paused,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct EngineView {
    pub engines: Vec<EngineEntryView>,
    pub foreground: Option<ForegroundEngineView>,
    /// The 双引擎模式 secondary engine, while one is chosen.
    pub secondary: Option<SecondaryEngineView>,
    /// The user paused analysis (Space); not remembered across restarts.
    pub paused: bool,
    /// The foreground engine is analysing the current node (Java `isPondering`).
    pub analysing: bool,
    /// An analysis limit stopped the analysis of the current node.
    pub stopped_by_limit: bool,
    /// What the status line says the analysis is doing.
    pub status: AnalysisStatus,
    /// 分析 黑 / 白: ordinary analysis goes on for these sides (session only, both at start).
    pub analyze_black: bool,
    pub analyze_white: bool,
    /// Captured-panel rules caption key (`RulePreset.captionKey`): the rule set the reported
    /// rules and the game's komi are (a draw rule when it is the chosen rule set), else the
    /// rules' summary; when KataGo reported its rules.
    pub rules_key: Option<String>,
    /// Rules the foreground KataGo reported (JSON), for the rules dialog.
    pub rules: Option<String>,
    /// The rules the game asks for, while it asks for any, and how the foreground engine took
    /// them (the 规则面板 closes once they are confirmed and shows a failure).
    pub session_rules: Option<SessionRulesView>,
    /// Last console line; the console fetches newer lines.
    pub console_seq: u64,
    /// 复用当前前台引擎 target status (`AnalysisSettings.reuseStatus`).
    pub lease: LeaseAvailabilityView,
    /// The foreground engine was not given back after it was borrowed: it does not analyse until
    /// it is restarted (`LizzieFrame.display.foregroundUnrestored`).
    pub unrestored: Option<UnrestoredReason>,
    /// The foreground engine failed and nothing took its seat since (`LizzieFrame.display.down`
    /// before it was ready, 引擎异常关闭 after; Java `isDownWithError`), and why.
    pub down: Option<EngineDownView>,
    /// The foreground KataGo's PDA and WRN (toolbar 激进度 / 广度).
    pub kata_params: KataParamsView,
    /// The foreground KataGo process's 搜索线程数, while one is ready.
    pub search_threads: Option<SearchThreadsView>,
    /// The latest 搜索线程数 operation (it outlives the process a restore replaces).
    pub search_threads_operation: Option<SearchThreadsOperationView>,
    /// The foreground KataGoPda's current PDA and cap and the saved dialog mode.
    pub custom_pda: CustomPdaView,
    /// Points recorded with 优先分析此点 for the current position; a recorded point stays
    /// visible beyond 最大候选点数. Session only.
    pub priority_points: Vec<Point>,
    /// The 主/对比智子引擎 connections, whatever engine or account is chosen (远程算力's status
    /// line and 断开智子引擎).
    pub zhizi: ZhiziConnection,
    /// The foreground engine's 引擎类别 is not the one the open record needs: the analysis is paused
    /// until they match (another engine or another record); the record stays as it is.
    pub mismatch: Option<CategoryMismatchView>,
}

/// Why an engine holds its analysis of the open record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum MismatchReason {
    /// 棋类不符: its 引擎类别 is not the one the record needs.
    Category,
    /// 智子模型不适用: the categories agree, but it is a 智子 engine whose weight is not for the
    /// record's 五子棋规则 or board size.
    Weight,
}

/// 棋类不符: the open record and the foreground engine, and the engine that would match.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CategoryMismatchView {
    /// The 引擎类别 the record needs.
    pub record: crate::engine::dialect::EngineCategory,
    /// The foreground engine's.
    pub engine: crate::engine::dialect::EngineCategory,
    /// The record needs this 默认引擎 (its position in the engine list and name); `None` when no
    /// other entry has the category.
    pub default_index: Option<u32>,
    pub default_name: Option<String>,
    /// The categories agree, but the foreground engine is a 智子 engine whose weight (named here)
    /// is not for the record's 五子棋规则 or board size.
    pub weight: Option<String>,
}

/// An empty record became another game to follow the foreground engine's 引擎类别: what it is now
/// and the engine it follows.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct RecordFollowedView {
    pub game_type: crate::record::GameType,
    /// Its 五子棋规则 when it is a Gomoku record.
    pub gomoku_rule: Option<crate::record::GomokuRule>,
    pub width: u16,
    pub height: u16,
    pub engine: String,
}

/// Where each kind of automatically saved game goes (full paths).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct GameFoldersView {
    /// 人机对局.
    pub play: String,
    /// 引擎对局.
    pub engine_match: String,
    /// 自动分析, for a record without a file of its own.
    pub analysis: String,
    /// 跑谱贡献.
    pub contribution: String,
}

/// A finished 人机对局 game that could not be saved automatically.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FailedGameSaveView {
    pub id: u64,
    /// The file the last attempt was to write.
    pub path: String,
    /// What the system said.
    pub reason: String,
    /// Another attempt is being written.
    pub saving: bool,
}

/// What to do with a game of [`FailedGameSaveView`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
pub enum FailedGameCommand {
    /// "另存为": the save chooser, then save there.
    ChooseAndSave,
    /// Save to a known path (after an overwrite confirmation, automation), as
    /// [`Command::SaveRecordTo`].
    SaveTo { path: String },
    /// Closes the notice without saving.
    Discard,
}

/// An entry still in its old place after the start-up arrangement.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ArrangementLeftView {
    /// Its full path.
    pub path: String,
    pub why: ArrangementLeftWhy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ArrangementLeftWhy {
    /// A step failed; the next start goes on.
    Unfinished,
    /// The new place has a different file of that name.
    Different,
    /// A link: links are not followed.
    Link,
}

/// An entry of the installed program's folders the portable first-start copy did not bring.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct PortableNotCopiedView {
    /// Its full path.
    pub path: String,
    pub why: PortableNotCopiedWhy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum PortableNotCopiedWhy {
    /// A link: links are not copied.
    Link,
    /// The 0.1.0 data migration left it in the Roaming folder.
    KeptByMove,
}

/// Java `ZhiziEngineConnections.State`: no 智子 engine runs (`Disconnected`), one keeps its
/// connection (`Connected`), or one is starting, being switched to or from, held by a task or
/// reconnecting a lost session (`Busy`). 断开智子引擎 is refused while busy, except that it ends
/// a reconnection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ZhiziConnection {
    Disconnected,
    Connected,
    Busy,
}

/// One candidate (`MoveData`). Percentages 0–100 from the side to move.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CandidateView {
    /// `None` for a pass.
    pub point: Option<Point>,
    pub visits: u64,
    /// Root allocation (`edgeVisits` when reported, else `visits`).
    pub allocation_visits: u64,
    pub winrate: f64,
    pub score_lead: Option<f64>,
    pub score_stdev: Option<f64>,
    /// 和棋率, 0–100, the same for both sides: reported by a Gomoku or Caro engine, where the
    /// score is absent; `None` from a Go engine.
    pub draw_rate: Option<f64>,
    pub prior: f64,
    pub lcb: Option<f64>,
    pub order: u32,
    /// Principal variation; `None` entries are passes.
    pub pv: Vec<Option<Point>>,
    /// KataGo `pvVisits`, one count per reported variation move; empty when absent.
    pub pv_visits: Vec<u64>,
    /// For each `pv` move, the stones it captures when played out from the node's position
    /// (`Branch`; none in a Gomoku record); the board removes them with `remove-dead-in-variation`.
    pub pv_captures: Vec<Vec<Point>>,
    /// Win rate and score lead as the board and the candidate table show them (总是显示黑胜率,
    /// 目差显示); set by the view projection.
    pub shown: crate::viewpoint::ShownValues,
    /// The side to move's numbers with 盘面 applied, ignoring 总是显示黑胜率 (独立选点列表).
    pub side_to_move: crate::viewpoint::ShownValues,
    /// KataGo `movesOwnership` after this move, Black-positive, row-major from the top-left
    /// (按选点显示评估); absent unless requested and reported.
    pub ownership: Option<Vec<f64>>,
    /// Kept among the candidates beyond 最大候选点数 (`MoveData.lastTimeUnlimited`,
    /// BoardData.tryToLimitMoves): it was within the limit at the node's previous result and is
    /// still searched (more visits, or within 3 seconds).
    pub kept: bool,
}

/// One move's result against the analysis of the position it was played in (Java
/// `Board.updateMovelist` / `NodeInfo`). Present for a move whose previous position has analysis
/// (`analyzedMatchValue`). The changes are the raw differences (the lists show them); statistics
/// count a `best` move as losing nothing (`NodeInfo.getWinrateDiff`, 一选免罚).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct MoveEvaluation {
    /// The node the move leads to.
    pub node: NodeId,
    pub move_number: u32,
    /// The side that played the move.
    pub mover: Stone,
    pub point: Point,
    /// 1-based rank of the move among the previous position's candidates, if it is one.
    pub matched: Option<u32>,
    /// 1 for the first candidate, else its visits over the most visits; 0 when not a candidate.
    pub share: f64,
    /// Among the first `match_ai_moves` candidates with at least `match_ai_percents_playouts`.
    pub match_ai: bool,
    pub best: bool,
    /// The position after the move is analysed too (`NodeInfo.analyzed`); the fields below that
    /// need it are `None` otherwise.
    pub analyzed: bool,
    /// Win-rate change for the mover, percentage points (negative is a loss); both positions
    /// analysed.
    pub winrate_change: Option<f64>,
    /// Score-lead change for the mover (KataGo), points.
    pub score_change: Option<f64>,
    /// The mover's win rate after the move (实战胜率).
    pub winrate: Option<f64>,
    /// The mover's score lead after the move (实战目数).
    pub score: Option<f64>,
    /// The previous position's best candidate for the mover (一选胜率 / 一选目数).
    pub best_winrate: f64,
    pub best_score: Option<f64>,
    /// Visits of the position before the move (此手计算量) and after it (下一手计算量, 0 when not
    /// analysed).
    pub visits_before: u64,
    pub visits_after: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
pub struct StatisticsView {
    /// Moves of the current line (to its end) and of the main trunk, in path order.
    pub moves: Vec<MoveEvaluation>,
    /// AI总评分 of Black and White, percent: the mean match share of their evaluated moves up to
    /// the current position and the move played from it.
    pub ai_score_black: Option<f64>,
    pub ai_score_white: Option<f64>,
    /// 统计 上一手 change for the move leading to the current node, the current node analysed:
    /// against its parent's analysis, else (Java `drawMoveStatistics`) its grandparent's, two
    /// moves back.
    pub last_move: Option<MoveChange>,
    /// Black's win rate at the current position as the statistics show it; the one reading the
    /// statistics bar, 黑白胜率大字 and the win rates beside the players' names take.
    pub reading: Option<WinrateReading>,
}

/// Black's win rate at the current position (Java `WinrateReading.of`): the position's own
/// analysis, or while that is missing the last of the two positions before it that was analysed
/// (parent, then grandparent). `None` when none of the three was analysed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct WinrateReading {
    /// The position the reading comes from.
    pub node: NodeId,
    /// Black's win rate, 0–100 (a node's win rate is the side to move's; it is turned round
    /// when White is to move there).
    pub black: f64,
    /// Whether it comes from the current position itself rather than an earlier one.
    pub current: bool,
}

/// A change for the side that played the move (negative is a loss).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct MoveChange {
    /// Percentage points.
    pub winrate: f64,
    /// Points (KataGo).
    pub score: Option<f64>,
    /// 和棋率 change, percentage points (Gomoku or Caro engine).
    pub draw_rate: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct KataEstimateView {
    /// What is shown now: the saved choice
    /// ([`crate::settings::DisplaySettings::kata_estimate`]), except that it is off on a record
    /// whose 棋类 cannot use it and that a watched contribution may show it meanwhile.
    pub state: crate::settings::KataEstimateState,
    /// 隐藏 is in effect: `.` shows and hides the boards instead of turning Kata形势 on and off.
    /// Whether it is drawn now is `state`'s.
    pub hidden: bool,
    /// Black-positive ownership of the current node, else (none yet) of its parent, row-major
    /// from the top-left; absent while Kata形势 is off or nothing was reported.
    pub ownership: Option<Vec<f64>>,
}

/// One intersection while scoring (`GroupStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub struct ScorePoint {
    /// Whose area the point counts for; `None` for neutral (dame).
    pub owner: Option<Stone>,
    /// A stone marked dead.
    pub dead: bool,
    /// An empty point marked 不计入.
    pub excluded: bool,
}

/// 终局点目 result (`Board.showGroupResult`, `ScoreResult.setScore`).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ScoreView {
    pub node: NodeId,
    /// Row-major from the top-left.
    pub points: Vec<ScorePoint>,
    /// 数目 (territory) instead of 数子 (area).
    pub territory: bool,
    /// Living stones (less the handicap White's handicap bonus takes back under area scoring).
    pub black_alive: u32,
    pub white_alive: u32,
    /// Counted points that are not the side's own living stones.
    pub black_points: u32,
    pub white_points: u32,
    /// Prisoners each side took, dead stones included.
    pub black_captures: u32,
    pub white_captures: u32,
    pub komi: f64,
    pub black_total: f64,
    pub white_total: f64,
    /// Who won and by how much, or a draw (`CountVerdict`).
    pub verdict: ScoreVerdict,
    /// SGF result written by 确认结果: `B+3.5`, `W+4`, `0` for a draw, `B+` / `W+` for a draw
    /// the rules give to the first player to pass.
    pub result: String,
}

/// 终局点目's verdict (`CountVerdict`). Equal totals are a draw unless KataGo's button rules give
/// a drawn count to the player who passed first on the way to the position.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
pub enum ScoreVerdict {
    /// 和棋.
    Draw,
    /// 黑胜（和棋，黑方最先放弃着手）: equal totals given to `winner`, who passed first.
    DrawToFirstPasser { winner: Stone },
    /// 黑胜3.5目: `margin` without a trailing `.0` (`4`, `3.5`).
    Win { winner: Stone, margin: String },
}

/// Analysis stored for a node (`BoardData.bestMoves` and summary).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct NodeAnalysisView {
    pub node: NodeId,
    pub engine: String,
    pub to_play: Stone,
    /// Total visits of the candidates (`playouts`).
    pub visits: u64,
    pub root_visits: Option<u64>,
    /// The best candidate's win rate, side to move.
    pub winrate: f64,
    /// The best candidate's score lead, side to move (KataGo).
    pub score_lead: Option<f64>,
    pub score_stdev: Option<f64>,
    /// The best candidate's 和棋率, 0–100 (Gomoku or Caro engine).
    pub draw_rate: Option<f64>,
    pub komi: f64,
    /// In `order`.
    pub candidates: Vec<CandidateView>,
    /// Black's numbers as the statistics panel and the title show them (the lead with the komi
    /// under 盘面); set by the view projection.
    pub black: crate::viewpoint::ShownValues,
}

/// One analysed node for the win-rate graph.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HistoryPoint {
    pub node: NodeId,
    pub move_number: u32,
    pub to_play: Stone,
    pub visits: u64,
    /// Side to move, 0–100.
    pub winrate: f64,
    pub score_lead: Option<f64>,
    /// Black's numbers as the win-rate graph shows them (the lead with the komi under 盘面).
    pub black: crate::viewpoint::ShownValues,
    /// This position's result as a candidate of the previous position (the candidate table's
    /// actual-move row).
    pub as_candidate: crate::viewpoint::AsCandidate,
    /// The best candidate's score uncertainty (KataGo), for the actual-move row's 目数标准差.
    pub score_stdev: Option<f64>,
    /// The best candidate's 和棋率, 0–100 (Gomoku or Caro engine).
    pub draw_rate: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct EngineFailureView {
    pub engine_name: String,
    /// Launch command with credentials masked.
    pub command: String,
    pub during_startup: bool,
    pub message: String,
    /// Last lines the engine printed.
    pub output: Vec<String>,
    /// Missing store-owned NVIDIA runtime components, if this managed profile can be repaired.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub repair: Option<ResourceRepairView>,
    /// A remote engine's connection failure or end (`SSHController` messages).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remote: Option<crate::engine::ssh::RemoteFailure>,
    /// Why a 智子 engine never became ready (Java `ZhiziGtpTransport` startup failures).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cloud: Option<crate::engine::cloud::CloudStartFailure>,
    /// The specific explanation of a failed start: Windows error 206 in the engine's start-up
    /// output, or a packaged engine refused on too old a macOS.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub diagnosis: Option<crate::engine::diagnosis::StartupDiagnosis>,
    /// The configured engine that failed (empty for the analysis engine), so the dialog can
    /// start it again (Java opens 更多引擎 after a remote login failure).
    pub profile_id: String,
    /// It was started for or held the 双引擎模式 secondary seat: starting it again (信任新密钥并重试)
    /// takes that seat, not the foreground one.
    pub secondary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum EngineNotice {
    /// The time or visit limit stopped the analysis (`leelaz.stopByLimit`); shown once per
    /// engine start while `show-ponder-limited-tips` is on.
    StoppedByLimit,
    /// No foreground engine starts while 起始局面设置模式 is on (`EngineManager.setupModeActive`).
    SetupModeActive,
    /// In 双引擎模式 the foreground and the secondary engine must differ
    /// (`EngineManager.sameEngineHint`); the switch was not made.
    SameEngine,
}

/// GtpConsolePane line.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ConsoleLineView {
    pub seq: u64,
    pub engine: String,
    pub kind: ConsoleLineKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum ConsoleLineKind {
    Sent,
    Output,
    Error,
}

/// Unix milliseconds; the UI converts local civil time before sending the half-open interval.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct DiagnosticSelection {
    pub start_ms: u64,
    pub end_ms: u64,
    pub details: bool,
}

/// Local-only bounds of readable text, grouped by run. Never serialized into the ZIP.
#[derive(Default, Serialize, TS)]
pub struct DiagnosticHistory {
    pub selected: u64,
    pub daily: Vec<[u64; 2]>,
    pub details: Vec<[u64; 2]>,
    pub losses: Vec<[u64; 2]>,
    pub inventory_incomplete: u64,
    pub inventory_unreadable: u64,
    pub incomplete: u64,
    pub unreadable: u64,
    pub uncertain_files: u64,
    pub omitted: u64,
    pub missing_frames: u64,
    pub missing_connections: u64,
    pub pending_or_failed_writes: bool,
}

/// Help > 诊断与日志: where the logs are and their sizes (`None` when a log does not exist).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct LogsStatus {
    pub directory: String,
    pub app_log_bytes: Option<u64>,
    pub crash_log_bytes: Option<u64>,
}

pub use crate::commentary::prompt::Mode as CommentaryMode;
pub use crate::commentary::settings::{CommentarySettings, Preferences as CommentaryPreferences, Provider as CommentaryProvider};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum CommentaryCommand {
    Open, Close, Start { mode: CommentaryMode, first: u32, last: u32 }, Ask { question: String }, Stop,
    SetWriteToSgf { enabled: bool }, SavePreferences { preferences: CommentaryPreferences }, ReloadKnowledge,
}
/// Adapter-only operations. Never log this command: API keys are transient input, not state.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum ConnectionCommand {
    /// Whether `base_url` is an address the API-key connection accepts
    /// (`commentary::settings::validate_base_url`): the settings dialog asks before it lists models
    /// or saves, so it reports with the rule the connection uses.
    CheckApiAddress { base_url: String },
    ListApiModels { base_url: String, api_key: String },
    SaveApiKeyConnection { base_url: String, model: String, api_key: String, remember: bool },
    ForgetApiKey, OpenApiKeyTab,
    ChatGptSignIn { #[serde(default)] account: Option<String> },
    ChatGptCancelSignIn,
    ChatGptSelectAccount { account: String }, ChatGptSignOut { account: String }, ChatGptRefreshModels,
    SaveChatGptConnection { account: String, model: String, effort: Option<String> },
    SelectProvider { provider: CommentaryProvider }, OpenUsage,
}

/// Adapter-only operations on SSH credentials. Never log this command: passwords are transient
/// input, not state.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum SshCredentialCommand {
    /// Where the password of `ssh`'s account is kept.
    PasswordState { ssh: crate::engine::ssh::SshSettings },
    /// Remembers `password` for `ssh`'s account while the settings that use it are saved (in
    /// the system credential storage, else for this run only), so an engine the save starts
    /// finds it. The previous password is kept until [`SshCredentialCommand::SettlePassword`].
    StagePassword { ssh: crate::engine::ssh::SshSettings, password: String },
    /// Ends a [`SshCredentialCommand::StagePassword`]: `keep` once the settings were saved,
    /// otherwise the account gets its previous password back.
    SettlePassword { ssh: crate::engine::ssh::SshSettings, keep: bool },
    /// Trusts the key `host:port` offered when its connection was refused for a changed key,
    /// if it is still the key with the fingerprint `offered` the user was shown.
    TrustHostKey { host: String, port: u16, offered: String },
    /// 浏览: the key file chooser (`MoreEngines.chooseKeygen`), titled `title`.
    ChooseKeyFile { title: String },
}

/// Where an SSH account's password is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum SshPasswordState {
    None,
    /// In the system credential storage.
    Stored,
    /// For this run only (the system credential storage is unavailable).
    Session,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentaryAccount { pub id: String, pub email: String, pub signed_in: bool, pub authorized: bool, pub model: String, pub effort: Option<String>, pub credentials_unavailable: bool, pub session_only: bool }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentaryModel { pub slug: String, pub display_name: String, pub efforts: Vec<String>, pub default_effort: Option<String> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentarySecureStorage { pub available: bool, pub backend: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentaryChatGptFacts { pub accounts: Vec<CommentaryAccount>, pub active: Option<String>, pub signing_in: bool, pub models: Vec<CommentaryModel>, pub status_key: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentaryConnectionFacts { pub loaded: bool, pub settings_usable: bool, pub secure_storage: CommentarySecureStorage, pub api_key_present: bool, pub chatgpt: CommentaryChatGptFacts }
impl Default for CommentaryConnectionFacts { fn default() -> Self { Self { loaded: false, settings_usable: true, secure_storage: CommentarySecureStorage::default(), api_key_present: false, chatgpt: CommentaryChatGptFacts::default() } } }
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
/// Java `TeacherDialogView.StatusTone`.
pub enum CommentaryTone { #[default] Neutral, Running, Success, Warning, Error }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentaryText { pub key: String, pub args: Vec<String> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct CommentaryStatus { pub key: String, pub args: Vec<String>, pub tone: CommentaryTone, pub detail_key: String }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub enum CommentaryOutputState { Empty, Loading, Output }
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CommentaryView {
    pub open: bool, pub running: bool, pub mode: CommentaryMode, pub scope: CommentaryText,
    pub current_move: u32, pub main_line_last_move: u32, pub output: String, pub output_state: CommentaryOutputState,
    pub evidence: String, pub status: CommentaryStatus, pub model_status: CommentaryText,
    pub connection_ready: bool, pub settings_loaded: bool, pub settings_usable: bool, pub chatgpt_usage_visible: bool,
    pub controls_enabled: bool, pub start_enabled: bool, pub settings_enabled: bool, pub stop_enabled: bool,
    pub write_to_sgf: bool, pub preferences: CommentaryPreferences, pub connection: CommentarySettings,
    pub facts: CommentaryConnectionFacts, pub restore_question: Option<String>, pub target_changed: bool,
}
