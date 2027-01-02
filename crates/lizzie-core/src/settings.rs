//! Committed settings and application data owned by this product, and their files.
//!
//! The product keeps its own files in its own per-user directory (resolved by the platform
//! adapter from the application identifier). Java's `config.txt` / `persist` are never read or
//! written here; the explicit import ([`crate::java_import`]) only reads them.
//!
//! - `config.json` (Java `config.txt` role): domain settings and the recent-record list. Paths
//!   inside the resources directory are kept relative to it ([`resource_paths`]).
//! - `persist.json` (Java `persist` role): window placement and the last opened folder. "重置界面
//!   位置" deletes it and stops it being written again before the next start, like Java
//!   `Config.deletePersist`.

mod matches;
pub mod resource_paths;
pub use matches::*;
use resource_paths::PathForm;

use std::path::{Path, PathBuf};

use crate::humansl::{CoachLevel, Pace};
use crate::storage::folder::ResourcesFolder;
use crate::storage::location::FolderPlace;
use crate::storage::Platform;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// UI language (Java `AppLocale`, `ui.use-language`). Changing it takes effect after a restart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum Language {
    #[default]
    System,
    ZhCn,
    EnUs,
    KoKr,
    JaJp,
    ZhTw,
    ThTh,
}

impl Language {
    /// `AppLocale.fromSystemLocale`: unknown languages fall back to Simplified Chinese.
    pub fn from_system_locale(tag: Option<&str>) -> Language {
        let Some(tag) = tag else { return Language::ZhCn };
        let lower = tag.replace('_', "-").to_lowercase();
        let mut parts = lower.split('-');
        let lang = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        match lang {
            "zh" if rest.iter().any(|p| matches!(*p, "hant" | "tw" | "hk" | "mo")) => Language::ZhTw,
            "zh" => Language::ZhCn,
            "en" => Language::EnUs,
            "ja" => Language::JaJp,
            "ko" => Language::KoKr,
            "th" => Language::ThTh,
            _ => Language::ZhCn,
        }
    }

    /// Concrete language for a setting: `System` is `system`, the OS locale's language
    /// ([`Language::from_system_locale`]).
    pub fn resolve(self, system: Language) -> Language {
        match self {
            Language::System => system,
            other => other,
        }
    }
}

/// A step of the guide (初始化设置), in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OnboardingStep {
    /// 开始: the language and where the settings come from.
    #[default]
    Welcome,
    /// 导入设置 (when importing from LizzieYzy Next was chosen).
    Import,
    Engine,
    Rules,
    /// 界面主题.
    Interface,
    /// 棋盘与棋子.
    Board,
    /// 胜率图.
    Graph,
    /// 分析习惯.
    Analysis,
    /// 完成.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum OnboardingSource {
    Full,
    Engines,
    Fresh,
}

// Earlier versions saved a boolean: importing meant replacing the settings.
fn onboarding_source<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<OnboardingSource>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Choice {
        Source(OnboardingSource),
        Legacy(bool),
    }
    Ok(Option::<Choice>::deserialize(d)?.map(|choice| match choice {
        Choice::Source(source) => source,
        Choice::Legacy(true) => OnboardingSource::Full,
        Choice::Legacy(false) => OnboardingSource::Fresh,
    }))
}

/// Only the markers displayed on later guide pages. Cleared when the guide ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct GuideImport {
    pub engine_ids: Vec<String>,
    pub rules: bool,
    /// An explicit startup choice, even after the user changes it to 不指定. Never
    /// replace it with the language's initial suggestion when the guide resumes.
    #[serde(default)]
    pub rules_configured: bool,
    pub graph: bool,
    pub perspective: bool,
}

/// The first-use guide's progress. Settings written by a version without the guide hold none and
/// read as [`Onboarding::Completed`]; a first use (no settings file) starts it at
/// [`OnboardingStep::Welcome`]. Importing the LizzieYzy Next settings keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "state")]
pub enum Onboarding {
    /// Finished, skipped or closed: the guide does not open at start.
    #[default]
    Completed,
    /// Resume at `step` with the source chosen on 开始, if already known.
    InProgress {
        step: OnboardingStep,
        #[serde(default, deserialize_with = "onboarding_source")]
        import: Option<OnboardingSource>,
    },
}

impl Onboarding {
    /// The guide is still before its 引擎 step: settings written so far are its own progress and
    /// the language, nothing an import would take from the user.
    pub fn before_engine(self) -> bool {
        matches!(self, Onboarding::InProgress { step: OnboardingStep::Welcome | OnboardingStep::Import, .. })
    }
}

/// Record open/save settings (Java `read-komi` default true, `load-sgf-last` default false,
/// `ui.show-replace-file-hint` default true, `ui.auto-quick-analyze-on-load` default true).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecordSettings {
    pub read_komi: bool,
    pub load_sgf_last: bool,
    /// Java `ui.append-winrate-to-comment`.
    pub append_winrate_to_comment: bool,
    /// Ask before "保存" overwrites the record's own file.
    pub show_replace_file_hint: bool,
    /// 打开棋谱后自动快速分析 (`ui.auto-quick-analyze-on-load`): a loaded record's main trunk is
    /// analysed in the background where it has no analysis yet.
    pub auto_quick_analyze_on_load: bool,
}

impl Default for RecordSettings {
    fn default() -> Self {
        RecordSettings {
            read_komi: true,
            load_sgf_last: false,
            append_winrate_to_comment: true,
            show_replace_file_hint: true,
            auto_quick_analyze_on_load: true,
        }
    }
}

/// Java `AnalysisEngineCommandHelper.DEFAULT_ANALYSIS_COMMAND`.
pub const DEFAULT_ANALYSIS_COMMAND: &str =
    "katago analysis -model model.bin.gz -config analysis.cfg -quit-without-waiting";

/// 精析设置 (Java `AnalysisSettings`, `ui.analysis-*`): the KataGo analysis engine used by automatic
/// quick analysis and flash analysis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct AnalysisEngineSettings {
    /// 分析引擎命令 (`analysis-engine-command`).
    pub command: String,
    /// The command was written by the user rather than generated (`analysis-engine-command-customized`):
    /// a command that is not customized follows a managed engine.
    pub command_customized: bool,
    /// The engine entry (its id) 选择引擎 made a customized `command` from, while the command is
    /// still the one made: the analysis engine then has that entry's 引擎类别. `None` for a
    /// command the user wrote or changed, and for one saved before this was recorded.
    pub command_source: Option<String>,
    /// 单步计算量 (`analysis-max-visits`, at least 1): a request searches one more visit.
    pub max_visits: u32,
    /// 使用当前引擎规则 (`analysis-use-current-rules`) versus 使用指定规则 (`analysis-specific-rules`).
    pub use_current_rules: bool,
    pub specific_rules: String,
    /// 总是覆盖已有分析结果 (`analysis-always-override`).
    pub always_override: bool,
    /// 启动Lizzie时预加载引擎 (`analysis-engine-preload`).
    pub preload: bool,
    /// 结束分析后退出引擎 (`analysis-auto-quit`).
    pub auto_quit: bool,
    /// 复用当前前台引擎 (`analysis-reuse-current-engine`): borrow the foreground engine instead of
    /// starting an analysis process.
    pub reuse_current_engine: bool,
    /// 批量精析's 每手总计算量 (`batch-analysis-playouts`, default 100): a batch request searches
    /// at least 2 visits (`AnalysisEngine.targetAnalysisVisits`).
    pub batch_visits: u32,
    /// 远程引擎 (`analysis-engine-ssh-info.useJavaSSH`): the analysis command runs on the SSH
    /// host `ssh`. Turning it off keeps the connection settings, like Java.
    pub use_ssh: bool,
    pub ssh: crate::engine::ssh::SshSettings,
}

impl Default for AnalysisEngineSettings {
    fn default() -> Self {
        AnalysisEngineSettings {
            command: DEFAULT_ANALYSIS_COMMAND.to_string(),
            command_customized: false,
            command_source: None,
            max_visits: 1,
            use_current_rules: true,
            specific_rules: String::new(),
            always_override: false,
            preload: false,
            auto_quit: true,
            reuse_current_engine: false,
            batch_visits: 100,
            use_ssh: false,
            ssh: Default::default(),
        }
    }
}

/// 跑谱贡献 settings (Java `Config.contribute*`, `ui.contribute-*`, `ui.show-Contribute`,
/// `leelaz.contribute-engine-ssh-info`). The training password is not here: it is kept by the
/// platform credential storage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct ContributionSettings {
    /// KataGo引擎路径 (`contribute-engine-path`).
    pub engine_path: String,
    /// 配置文件路径(可选) (`contribute-config-path`).
    pub config_path: String,
    /// 用户名 (`contribute-user-name`).
    pub user_name: String,
    /// 同时对局数 (`contribute-batch-games`, text "6").
    pub batch_games: String,
    /// 启用领地 (`contribute-show-estimate`): `includeOwnership`, and Kata形势 shown while it runs.
    pub show_estimate: bool,
    /// 不进行评分对局 (`contribute-disable-rating-matches`): `maxRatingMatches=0`.
    pub disable_rating_matches: bool,
    /// 自定义命令行 (`contribute-use-command`) and its text (`contribute-command`).
    pub use_command: bool,
    pub command: String,
    /// 完全遵循自定义命令行,无视后续设置 (`contribute-use-pure-command`).
    pub use_pure_command: bool,
    /// 自动保存完成的棋谱 (`contribute-auto-save`).
    pub auto_save: bool,
    /// 远程SSH (`contribute-engine-ssh-info.useJavaSSH`), used only with the custom command.
    pub remote: bool,
    pub ssh: crate::engine::ssh::SshSettings,
    /// Settings > 显示跑谱贡献菜单 (`show-Contribute`).
    pub show_menu: bool,
    /// The contribution window's own choices.
    pub watch: ContributionWatchSettings,
}

impl Default for ContributionSettings {
    fn default() -> Self {
        ContributionSettings {
            engine_path: String::new(),
            config_path: String::new(),
            user_name: String::new(),
            batch_games: "6".into(),
            show_estimate: false,
            disable_rating_matches: false,
            use_command: false,
            command: String::new(),
            use_pure_command: false,
            auto_save: false,
            remote: false,
            ssh: Default::default(),
            show_menu: true,
            watch: ContributionWatchSettings::default(),
        }
    }
}

/// The contribution window's check boxes and fields (`ui.contribute-watch-*`,
/// `contribute-hide-console`, `contribute-hide-rules`, `contribute-always-top`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct ContributionWatchSettings {
    /// 总是跳转最新一手 (`contribute-watch-always-last-move`).
    pub always_last_move: bool,
    /// 自动播放 (`contribute-watch-auto-play`).
    pub auto_play: bool,
    /// 每手时间(秒) (`contribute-watch-auto-play-interval`, 2.0; only positive values apply).
    pub auto_play_interval: f64,
    /// 自动播放下一局 (`contribute-watch-auto-play-next-game`).
    pub auto_play_next_game: bool,
    /// 跳过非19x19 (`contribute-watch-skip-none-19`).
    pub skip_non19: bool,
    /// 隐藏控制台 (`contribute-hide-console`).
    pub hide_console: bool,
    /// 隐藏规则 (`contribute-hide-rules`).
    pub hide_rules: bool,
    /// 总在最前 (`contribute-always-top`).
    pub always_top: bool,
}

impl Default for ContributionWatchSettings {
    fn default() -> Self {
        ContributionWatchSettings {
            always_last_move: false,
            auto_play: true,
            auto_play_interval: 2.0,
            auto_play_next_game: true,
            skip_non19: false,
            hide_console: false,
            hide_rules: false,
            always_top: true,
        }
    }
}

/// 局部精析's move range (`ui.analysis-start-move`, `ui.analysis-end-move`; -1 leaves an end
/// open): moves from `start_move` up to, not including, `end_move`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct FlashRange {
    pub start_move: i32,
    pub end_move: i32,
}

impl Default for FlashRange {
    fn default() -> Self {
        FlashRange {
            start_move: -1,
            end_move: -1,
        }
    }
}

/// 强制计算区域's depth choices (Menu `selectAllowPopup` / `selectAvoidPopup`): how many moves
/// deep a region restricts the search (999 = 限制整个搜索过程, 1 = 仅限制第一手, otherwise the
/// custom number). Java sends at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct RegionSettings {
    /// `ui.select-allow-moves` [999].
    pub allow_moves: i32,
    /// `ui.select-avoid-moves` [999].
    pub avoid_moves: i32,
    /// `ui.select-allow-custom-moves` [5].
    pub allow_custom_moves: i32,
    /// `ui.select-avoid-custom-moves` [5].
    pub avoid_custom_moves: i32,
}

impl Default for RegionSettings {
    fn default() -> Self {
        RegionSettings {
            allow_moves: 999,
            avoid_moves: 999,
            allow_custom_moves: 5,
            avoid_custom_moves: 5,
        }
    }
}

impl RegionSettings {
    /// The depth a region of this kind is sent with.
    pub fn until_move(&self, allow: bool) -> u32 {
        (if allow { self.allow_moves } else { self.avoid_moves }).max(1) as u32
    }
}

/// 选点重点研究 (`ui.tracking-analysis-max-visits`, `show-tracking-point-outline`,
/// `tracking-point-outline-opacity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct TrackingSettings {
    /// Cumulative visits each tracked point is searched to [500]; 0 is stored as 500.
    pub max_visits: u32,
    /// The dashed quality outline around tracked points [true].
    pub show_outline: bool,
    /// Its opacity in percent, 0–100 [92].
    pub outline_opacity: u32,
}

impl Default for TrackingSettings {
    fn default() -> Self {
        TrackingSettings {
            max_visits: 500,
            show_outline: true,
            outline_opacity: 92,
        }
    }
}

impl TrackingSettings {
    /// Java's stored form: a target of 0 means the default, the opacity is clamped.
    pub fn normalized(self) -> Self {
        TrackingSettings {
            max_visits: if self.max_visits == 0 { 500 } else { self.max_visits },
            show_outline: self.show_outline,
            outline_opacity: self.outline_opacity.min(100),
        }
    }
}

/// Single-record 自动分析 and 波动过大时加强分析 (Java StartAnaDialog / SetDiffAnalyze).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoAnalysisSettings {
    pub start_move: i32,
    pub end_move: i32,
    pub time_enabled: bool,
    pub time_seconds: i32,
    pub visits_enabled: bool,
    pub visits: i32,
    pub first_visits_enabled: bool,
    pub first_visits: i32,
    pub black: bool,
    pub white: bool,
    pub all_branches: bool,
    pub auto_save: bool,
    pub exit_by_pause: bool,
    pub exit_tip: bool,
    pub diff_enable: bool,
    pub diff_black: bool,
    pub diff_white: bool,
    pub diff_use_win: bool,
    pub diff_use_score: bool,
    pub diff_win_threshold: f64,
    pub diff_score_threshold: f64,
    pub diff_time: i32,
    pub diff_visits: i32,
    pub diff_first_visits: i32,
}

impl Default for AutoAnalysisSettings {
    fn default() -> Self {
        Self {
            start_move: 1, end_move: -1,
            time_enabled: true, time_seconds: 2,
            visits_enabled: false, visits: -1,
            first_visits_enabled: false, first_visits: -1,
            black: true, white: true, all_branches: false, auto_save: true,
            exit_by_pause: true, exit_tip: true,
            diff_enable: false, diff_black: true, diff_white: true,
            diff_use_win: true, diff_use_score: false,
            diff_win_threshold: 10.0, diff_score_threshold: 3.0,
            diff_time: 10, diff_visits: -1, diff_first_visits: -1,
        }
    }
}

/// 整盘精析 (`ui.whole-game-analysis-deep-visits`). Invalid stored values use Java's 1000.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct WholeGameSettings {
    #[serde(deserialize_with = "stored_whole_game_visits")]
    pub deep_visits: u32,
}

impl WholeGameSettings {
    pub fn from_stored(visits: i64) -> Self {
        Self { deep_visits: if (500..=1_000_000).contains(&visits) { visits as u32 } else { 1000 } }
    }
}

impl Default for WholeGameSettings {
    fn default() -> Self { Self { deep_visits: 1000 } }
}

fn stored_whole_game_visits<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(WholeGameSettings::from_stored(value.as_i64().unwrap_or(1000)).deep_visits)
}

/// A stored switch that is not a boolean reads as its default (Java `optBoolean`), so one bad
/// value does not make the rest of the settings file unusable.
pub(crate) fn bool_or_false<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool().unwrap_or(false))
}

pub(crate) fn bool_or_true<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool().unwrap_or(true))
}

/// How the engine's time is set for a Genmove game (`DesktopTimeControl.Mode`; Java keeps it as
/// `ui.advance-time-settings`, `ui.kata-time-settings` and `ui.genmove-game-notime`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum AiTimeMode {
    /// AI每手用时: `kata-time_settings none` + `kata-set-param maxTime`, else `time_settings 0 s 1`.
    #[default]
    Fixed,
    /// 自定义高级时间: the user's GTP time command, sent as written.
    Advanced,
    /// KataGo专用时间: `kata-time_settings byoyomi|fischer|absolute`.
    KataGo,
    /// 引擎自带时间: no time command.
    EngineOwned,
}

/// `ui.kata-time-type`: 0 读秒, 1 加秒, 2 包干.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum KataTimeType {
    #[default]
    Byoyomi,
    Fischer,
    Absolute,
}

/// The engine's clock of a Genmove game (NewGameDialog AI time group, 修改AI用时).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct AiTimeSettings {
    pub mode: AiTimeMode,
    /// `leelaz.max-game-thinking-time-seconds`.
    pub fixed_seconds: u32,
    /// `ui.advance-time-txt`.
    pub advanced: String,
    pub kata_type: KataTimeType,
    /// `ui.kata-time-main-time-mins`.
    pub kata_main_minutes: u32,
    /// `ui.kata-time-byoyomi-secs`.
    pub kata_byoyomi_seconds: u32,
    /// `ui.kata-time-byoyomi-times`.
    pub kata_byoyomi_times: u32,
    /// `ui.kata-time-fisher-increment-secs`.
    pub kata_fischer_increment: u32,
}

impl Default for AiTimeSettings {
    fn default() -> Self {
        Self {
            mode: AiTimeMode::Fixed,
            fixed_seconds: 2,
            advanced: "time_settings 10 2 1".to_string(),
            kata_type: KataTimeType::Byoyomi,
            kata_main_minutes: 10,
            kata_byoyomi_seconds: 5,
            kata_byoyomi_times: 3,
            kata_fischer_increment: 5,
        }
    }
}

/// AI随机开局 (SetAnaGameRandomStart): within the first `moves` moves the engine picks among
/// candidates close to the best one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct RandomStartSettings {
    /// `ui.enable-anagame-randomstart`.
    pub enabled: bool,
    /// `ui.anagame-random-move`.
    pub moves: u32,
    /// `ui.anagame-random-winratediff` (percentage points).
    pub winrate_diff: f64,
    /// `ui.anagame-random-playoutdiff` (percent of the best candidate's playouts).
    pub playouts_diff: f64,
}

impl Default for RandomStartSettings {
    fn default() -> Self {
        Self { enabled: false, moves: 20, winrate_diff: 0.5, playouts_diff: 5.0 }
    }
}

/// 人机对弈 (NewGameDialog / NewAnaGameDialog / 修改AI用时): what the dialogs show and save.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct GameSettings {
    /// `ui.check-play-black`: 我执黑 (else 我执白).
    pub play_black: bool,
    /// `ui.check-continue-play`: 接着当前局面下.
    pub continue_play: bool,
    /// `ui.new-game-handicap`: 0 or 2–9.
    pub handicap: u32,
    /// `ui.use-free-handicap`: KataGo chooses the handicap points (`place_free_handicap`).
    pub free_handicap: bool,
    /// The komi of the last game the 新对局 dialogs started. The dialogs start from the chosen
    /// engine's 新局贴目, not from this; Java's `ui.new-game-komi` is not imported.
    pub komi: f64,
    /// `ui.limit-my-time`: 限制我的用时.
    pub limit_my_time: bool,
    /// `ui.my-save-time` index: 无, 5, 10, 20, 30, 60, 120, 180 minutes.
    pub my_save_time: u8,
    /// `ui.my-byoyomo-seconds` index: 无, 10, 15, 20, 30, 40, 60, 120 seconds.
    pub my_byoyomi_seconds: u8,
    /// `ui.my-byoyomo-times` index: 1, 2, 3, 5, 10, 20.
    pub my_byoyomi_times: u8,
    pub ai_time: AiTimeSettings,
    /// `ui.kata-visits-playouts-settings`: KataGo `maxVisits` / `maxPlayouts` for the game.
    pub kata_limits: bool,
    /// `ui.kata-visits-txt` (≤ 0: unlimited).
    pub kata_visits: i64,
    /// `ui.kata-playouts-txt` (≤ 0: unlimited).
    pub kata_playouts: i64,
    /// `leelaz.play-ponder`: the engine keeps thinking on the human's turn.
    pub play_ponder: bool,
    /// `ui.use-play-mode`: 对弈模式 hides the analysis while the game runs.
    pub use_play_mode: bool,
    /// `ui.new-game-show-black` / `ui.new-game-show-white`: candidates shown during the game.
    pub show_black: bool,
    pub show_white: bool,
    /// `ui.auto-save-played-game`: the finished game is saved to `MyGames`.
    pub auto_save: bool,
    /// `ui.use-pure-net-in-game`: AI只使用纯网络思考 (分析模式).
    pub pure_net: bool,
    /// `ui.anagame-resign-start-move`, `ui.anagame-resign-move`, `ui.anagame-resign-percent`.
    pub resign_start_move: u32,
    pub resign_move: u32,
    pub resign_percent: f64,
    /// `ui.disable-wrn-in-game`: 对局时不使用分析广度拓展 (KataGo `analysisWideRootNoise` 0).
    pub disable_wrn: bool,
    /// 开局库 of a game on a Gomoku record (an [`crate::openings::OpeningLibrary`] id): a new game
    /// (not 当前局面续弈) starts from one of its openings picked at random. `None`: 不用开局库.
    pub opening_library: Option<String>,
    pub random_start: RandomStartSettings,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            play_black: true,
            continue_play: false,
            handicap: 0,
            free_handicap: false,
            komi: 7.5,
            limit_my_time: false,
            my_save_time: 3,
            my_byoyomi_seconds: 4,
            my_byoyomi_times: 2,
            ai_time: AiTimeSettings::default(),
            kata_limits: false,
            kata_visits: -1,
            kata_playouts: -1,
            play_ponder: true,
            use_play_mode: true,
            show_black: false,
            show_white: false,
            auto_save: true,
            pure_net: false,
            resign_start_move: 150,
            resign_move: 2,
            resign_percent: 5.0,
            opening_library: None,
            disable_wrn: true,
            random_start: RandomStartSettings::default(),
        }
    }
}

impl GameSettings {
    /// `Config.getMySaveTime`: minutes, -1 for 无.
    pub fn save_minutes(&self) -> i32 {
        [-1, 5, 10, 20, 30, 60, 120, 180].get(usize::from(self.my_save_time)).copied().unwrap_or(-1)
    }

    /// `Config.getMyByoyomiSeconds`: seconds, -1 for 无.
    pub fn byoyomi_seconds(&self) -> i32 {
        [-1, 10, 15, 20, 30, 40, 60, 120].get(usize::from(self.my_byoyomi_seconds)).copied().unwrap_or(-1)
    }

    /// `Config.getMyByoyomiTimes`.
    pub fn byoyomi_times(&self) -> i32 {
        [1, 2, 3, 5, 10, 20].get(usize::from(self.my_byoyomi_times)).copied().unwrap_or(1)
    }
}

/// 自动落子's sides and conditions (Java keeps them in its detailed toolbar's fields,
/// `persistedUi.toolbar-parameter` 9–16): which sides the engine plays and when it plays. A value
/// ≤ 0 is an empty field. Whether 自动落子 is on is session state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoPlaySettings {
    pub black: bool,
    pub white: bool,
    /// 按时间(秒).
    pub time_enabled: bool,
    pub time_seconds: i32,
    /// 总计算量.
    pub playouts_enabled: bool,
    pub playouts: i32,
    /// 首位计算量.
    pub first_playouts_enabled: bool,
    pub first_playouts: i32,
}

impl Default for AutoPlaySettings {
    fn default() -> Self {
        Self {
            black: true,
            white: true,
            time_enabled: true,
            time_seconds: -1,
            playouts_enabled: false,
            playouts: -1,
            first_playouts_enabled: false,
            first_playouts: -1,
        }
    }
}

impl AutoPlaySettings {
    /// Whether any 落子条件 is set (`NewAnaGameDialog.wrongAiMoveSettings` otherwise).
    pub fn has_condition(&self) -> bool {
        (self.time_enabled && self.time_seconds > 0)
            || (self.playouts_enabled && self.playouts > 0)
            || (self.first_playouts_enabled && self.first_playouts > 0)
    }
}

/// 死活题 (Java `ui.tsume-go-*`, `capture-*`, `show-tsume-go-menu`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct TsumegoSettings {
    /// The 死活题 dialog's last confirmed choices.
    pub frame: TsumegoFrameSettings,
    /// 抓取死活题's 参数设置.
    pub capture: CaptureSettings,
    /// 自定义工具栏 > 死活: the 死活 button on the top toolbar (`show-tsume-go-menu`, on).
    pub show_button: bool,
    /// 抓取前隐藏主窗口: `None` until the user chooses, then the choice
    /// ([`TsumegoSettings::hides_main_window`]).
    pub hide_main_window: Option<bool>,
}

impl Default for TsumegoSettings {
    fn default() -> Self {
        Self {
            frame: TsumegoFrameSettings::default(),
            capture: CaptureSettings::default(),
            show_button: true,
            hide_main_window: None,
        }
    }
}

impl TsumegoSettings {
    /// Whether 抓取死活题 hides the main window before the screen is captured: as the user chose,
    /// else always. The window's own board would be found as the problem on whichever display it
    /// is, or cover the problem.
    pub fn hides_main_window(&self) -> bool {
        self.hide_main_window.unwrap_or(true)
    }
}

/// 死活围墙's parameters (`tsume-go-attaker` 1, `tsume-go-ko-threat` 1, `tsume-go-wall-distance`
/// 1) plus the modern `allow_box_only` option (default `false`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct TsumegoFrameSettings {
    pub attacker: crate::tsumego::TsumegoAttacker,
    pub ko_threat: crate::tsumego::TsumegoKoThreat,
    /// 墙面间距: empty lines between the problem stones and the enclosing wall (`>= 1`).
    pub wall_distance: i32,
    /// Restrict KataGo search to the problem interior and placed ko-threat points (`allow`).
    pub allow_box_only: bool,
}

impl Default for TsumegoFrameSettings {
    fn default() -> Self {
        Self {
            attacker: Default::default(),
            ko_threat: Default::default(),
            wall_distance: 1,
            allow_box_only: false,
        }
    }
}

/// 抓取死活题 参数设置: how picture pixels count as stones (`capture-black-offset` 120,
/// `capture-black-percent` 25, `capture-white-offset` 120, `capture-white-percent` 15 and the gray
/// offset Java keeps under `capture-gray-percent`, 80), and this product's 识别灵敏度 (50), how
/// far from the board's own colour a stone must be. Java takes any integers; each value here has
/// a range ([`CaptureSettings::out_of_range`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct CaptureSettings {
    /// 黑最大偏色: each channel of a black pixel is at most this.
    pub black_offset: i32,
    /// 黑最低占比: percent of black pixels around a point that makes a black stone.
    pub black_percent: i32,
    /// 白最大偏色: each channel of a white pixel is at least 255 minus this.
    pub white_offset: i32,
    /// 白最低占比.
    pub white_percent: i32,
    /// 最大灰度偏色: channels of a counted pixel differ by less than this.
    pub gray_offset: i32,
    /// 识别灵敏度: 0 (a stone must differ strongly from the board) to 100 (slightly).
    pub sensitivity: i32,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        Self {
            black_offset: 120,
            black_percent: 25,
            white_offset: 120,
            white_percent: 15,
            gray_offset: 80,
            sensitivity: 50,
        }
    }
}

/// A [`CaptureSettings`] value outside its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureSettingOutOfRange {
    /// The setting's camelCase name, as the settings file and the UI name it.
    pub setting: &'static str,
    pub min: i32,
    pub max: i32,
}

impl CaptureSettings {
    /// Each setting with its range, as 参数设置's Java labels give them: offsets are channel
    /// values, percentages and sensitivity percents (a percentage of 0 would read every point as
    /// that colour).
    pub const RANGES: [(&'static str, i32, i32); 6] = [
        ("blackOffset", 0, 255),
        ("blackPercent", 1, 100),
        ("whiteOffset", 0, 255),
        ("whitePercent", 1, 100),
        ("grayOffset", 0, 255),
        ("sensitivity", 0, 100),
    ];

    fn values(&self) -> [i32; 6] {
        [
            self.black_offset,
            self.black_percent,
            self.white_offset,
            self.white_percent,
            self.gray_offset,
            self.sensitivity,
        ]
    }

    /// The first value outside its range, if any.
    pub fn out_of_range(&self) -> Option<CaptureSettingOutOfRange> {
        Self::RANGES
            .iter()
            .zip(self.values())
            .find(|((_, min, max), v)| !(*min..=*max).contains(v))
            .map(|(&(setting, min, max), _)| CaptureSettingOutOfRange { setting, min, max })
    }

    /// Each value moved into its range: what recognition reads, whatever a settings file or a
    /// Java configuration kept from before the ranges.
    pub fn clamped(&self) -> Self {
        let [black_offset, black_percent, white_offset, white_percent, gray_offset, sensitivity] =
            std::array::from_fn(|i| self.values()[i].clamp(Self::RANGES[i].1, Self::RANGES[i].2));
        Self { black_offset, black_percent, white_offset, white_percent, gray_offset, sensitivity }
    }
}

/// 超级鹰眼 分支: which line it reads (`moveList-selected-branch`: 0 主干, 1 当前).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum HawkeyeBranch {
    #[default]
    Main,
    Current,
}

/// 超级鹰眼's 统计 range choice (`applyChkPeriod`; Java keeps it as `move-list-filter-current`
/// with `match-ai-firstmove` / `match-ai-lastmove`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum HawkeyePeriod {
    /// 当前: up to the browsing position.
    Current,
    /// 全局.
    #[default]
    All,
    /// 布局: up to the opening end.
    Opening,
    /// 中盘: after the opening end up to the middle end.
    Middle,
    /// 收官: after the middle end.
    End,
    /// 其他: the custom moves.
    Custom,
}

/// 超级鹰眼 (`MoveListFrame`, `SetThreshold`), Java `ui.*` keys and defaults (`Config.java`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct HawkeyeSettings {
    /// The window is open; reopened at the next start (`show-badmoves-frame`, off).
    pub show_frame: bool,
    /// 总在最前, Q (`badmoves-always-ontop`, off; Java wrote `badmoves-always-on-top` but read this
    /// key, so the choice was lost on restart).
    pub always_on_top: bool,
    /// Top page: 0 统计信息, 1 简易列表, 2 详细列表 (`movelist-selected-indextop`, 0).
    pub top_page: u8,
    /// Chart page as Java numbers it (`movelist-selected-index`, 0): 0 胜率吻合, 1 吻合度走势,
    /// 2 胜率损失分布, 3 目数损失分布, 4 分段吻合度, 5 胜率损失统计, 6 目数损失统计,
    /// 7 翻车现场(胜率), 8 翻车现场(目数).
    pub chart: u8,
    /// 分支 (`moveList-selected-branch`, 主干).
    pub branch: HawkeyeBranch,
    /// The lists and statistics are shown (`show-movelist-matchai`, on).
    pub show_list: bool,
    /// The chart is shown (`show-winrate-matchai`, on).
    pub show_graph: bool,
    /// 列表筛选: rows need this win-rate change, score change (KataGo) and visits on both
    /// positions (`move-list-winrate-threshold`, `-score-`, `-visits-`, all 0).
    pub winrate_threshold: u32,
    pub score_threshold: u32,
    pub visits_threshold: u32,
    /// 置顶当前手(仅详细列表) (`movelist-top-curnode`, off).
    pub top_current_move: bool,
    /// 统计 range (全局).
    pub period: HawkeyePeriod,
    /// 布局结束 / 中盘结束 (`opening-end-move` 60, `middle-end-move` 160).
    pub opening_end_move: i32,
    pub middle_end_move: i32,
    /// 其他 (`game-statistics-custom-start` 10, `-end` 200).
    pub custom_start: i32,
    pub custom_end: i32,
    /// 胜率损失 thresholds of the charts (`winrate-diff-range1` 3, `-range2` 10) and score
    /// (`score-diff-range1` 2, `-range2` 5).
    pub winrate_range1: i32,
    pub winrate_range2: i32,
    pub score_range1: i32,
    pub score_range2: i32,
    /// 损失分档 shows 胜率损失 rather than 目数损失 (`loss-panel-select-winrate`, off).
    pub loss_winrate: bool,
}

impl Default for HawkeyeSettings {
    fn default() -> Self {
        HawkeyeSettings {
            show_frame: false,
            always_on_top: false,
            top_page: 0,
            chart: 0,
            branch: HawkeyeBranch::Main,
            show_list: true,
            show_graph: true,
            winrate_threshold: 0,
            score_threshold: 0,
            visits_threshold: 0,
            top_current_move: false,
            period: HawkeyePeriod::All,
            opening_end_move: 60,
            middle_end_move: 160,
            custom_start: 10,
            custom_end: 200,
            winrate_range1: 3,
            winrate_range2: 10,
            score_range1: 2,
            score_range2: 5,
            loss_winrate: false,
        }
    }
}

impl HawkeyeSettings {
    /// `applyChkPeriod`: the 统计 range (`matchAiFirstMove`, `matchAiLastMove`) of the chosen
    /// period; 当前 ends at `current_move`.
    pub fn range(&self, current_move: u32) -> (i32, i32) {
        match self.period {
            HawkeyePeriod::Current => (-1, i32::try_from(current_move).unwrap_or(i32::MAX)),
            HawkeyePeriod::All => (-1, 1000),
            HawkeyePeriod::Opening => (-1, self.opening_end_move),
            HawkeyePeriod::Middle => (self.opening_end_move, self.middle_end_move),
            HawkeyePeriod::End => (self.middle_end_move, 1000),
            HawkeyePeriod::Custom => (self.custom_start - 1, self.custom_end),
        }
    }

    /// `setFilterStatus`: the period Java shows for a saved range.
    pub fn period_of(filter_current: bool, first: i32, last: i32, opening_end: i32, middle_end: i32) -> HawkeyePeriod {
        if filter_current {
            HawkeyePeriod::Current
        } else if first <= 1 && last == opening_end {
            HawkeyePeriod::Opening
        } else if first == opening_end && last == middle_end {
            HawkeyePeriod::Middle
        } else if first == middle_end && last >= 500 {
            HawkeyePeriod::End
        } else if first <= 1 && last >= 500 {
            HawkeyePeriod::All
        } else {
            HawkeyePeriod::Custom
        }
    }
}

/// 超级鹰眼's normal bounds in logical pixels with whether it is maximized over them, sort column
/// and 详细列表 column widths (Java `persistedUi.badmoves-list-position`: `[sortnum, x, y, width,
/// height, widths...]`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HawkeyePlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The scale of the screen the bounds were measured on: with it they name one place also where
    /// screens are scaled differently. Files written before this was kept have none.
    #[serde(default)]
    pub scale: Option<f64>,
    /// Files written before this was kept have no such field.
    #[serde(default)]
    pub maximized: bool,
    /// The sort column (`sortnum`).
    pub sort: i32,
    /// The 详细列表's 9 or 12 column widths; empty for Java's preferred widths.
    pub columns: Vec<u32>,
}

/// 快速曲线轻量模型 (`ui.quick-analysis-lightweight-model-enabled`, `katago-quick-analysis-model-path`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickModelSettings {
    /// 自动使用: quick analysis runs the lightweight model when it is installed.
    pub enabled: bool,
    /// A model file kept elsewhere (imported from Java); the resource folder's copy otherwise.
    pub path: Option<String>,
}

/// Java HumanSL training preferences; malformed fields fall back independently.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HumanSlSettings {
    pub model_path: Option<String>,
    pub training: HumanSlTrainingSettings,
    pub advanced_visible: bool,
    /// AI 陪练's 引擎: the id of the engine entry its companion is made from, as the last started
    /// game chose it; `None` follows the running engine (else the default entry).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub engine: Option<String>,
}

/// How an AI 陪练 game presents analysis (Java `TrainingMode`, in the order the setup offers them;
/// the first is the default for settings that never saved a choice).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum TrainingMode {
    /// 边下边提醒: analysis stays hidden and each of the player's moves is rated as it is played.
    #[default]
    #[serde(alias = "LIVE_FEEDBACK")]
    LiveFeedback,
    /// 实战后复盘: analysis stays hidden until the game ends.
    #[serde(alias = "POST_GAME_REVIEW")]
    PostGameReview,
    /// 边下边分析: the foreground engine analyses during the game.
    #[serde(alias = "LIVE_ANALYSIS", alias = "LIVE_CORRECTION")]
    LiveAnalysis,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PlayerColor {
    #[default]
    #[serde(alias = "RANDOM")]
    Random,
    #[serde(alias = "BLACK")]
    Black,
    #[serde(alias = "WHITE")]
    White,
}

/// The last started AI 陪练 game's choices. The komi is no choice: the game starts with the
/// even-game komi of the rules KataGo plays, or 0.5 with a handicap.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HumanSlTrainingSettings {
    pub mode: TrainingMode,
    /// The opponent; it alone decides how the AI picks its moves and its search budget.
    pub level: CoachLevel,
    pub player_color: PlayerColor,
    /// AI 思考时间: paces the AI's replies, nothing else.
    pub pace: Pace,
    pub handicap: u8,
}

impl Default for HumanSlTrainingSettings {
    fn default() -> Self {
        Self {
            mode: TrainingMode::default(),
            level: CoachLevel::default(),
            player_color: PlayerColor::Random,
            pace: Pace::Natural,
            handicap: 0,
        }
    }
}

impl HumanSlTrainingSettings {
    /// At most nine handicap stones; with a handicap the player takes Black and receives them
    /// (`HumanSlTrainingConfig.resolveHumanIsBlack`).
    pub fn normalized(mut self) -> Self {
        self.handicap = self.handicap.min(9);
        if self.handicap > 0 {
            self.player_color = PlayerColor::Black;
        }
        self
    }
}

/// Settings from before the 31 levels and AI 思考时间 still read (Java
/// `HumanSlTrainingPreferences.load`): the opponent was a preset with a numbered rank, and the
/// pace was 用时, the AI's time per move.
impl<'de> Deserialize<'de> for HumanSlTrainingSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let field = |key: &str| match value.get(key) {
            Some(serde_json::Value::String(s)) => serde_json::Value::String(s.trim().to_owned()),
            Some(v) => v.clone(),
            None => serde_json::Value::Null,
        };
        let number = |key: &str| {
            let v = field(key);
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
                .filter(|v| v.is_finite())
        };
        let boolean = |key: &str, default| {
            let v = field(key);
            v.as_bool().or_else(|| v.as_str().and_then(|s| {
                if s.eq_ignore_ascii_case("true") { Some(true) }
                else if s.eq_ignore_ascii_case("false") { Some(false) }
                else { None }
            })).unwrap_or(default)
        };
        // 职业棋风 and 网络 9 段 are gone; 9 dan, their strongest old rank, takes over. An old
        // number gives the plain level of that number, an unreadable one the default.
        let level = if serde_json::from_value::<RetiredPreset>(field("opponent")).is_ok() {
            CoachLevel::Dan9
        } else if !field("level").is_null() {
            serde_json::from_value(field("level")).unwrap_or_default()
        } else {
            number("rank").map_or_else(CoachLevel::default, |rank| {
                CoachLevel::for_rank(rank.trunc() as i64, boolean("danRank", true))
            })
        };
        // 用时's minute and no limit become 慢, anything shorter 自然.
        let pace = if field("pace").is_null() {
            let seconds = number("moveTimeSeconds").map(f64::trunc);
            if seconds == Some(60.0) || seconds == Some(86400.0) {
                Pace::Slow
            } else {
                Pace::Natural
            }
        } else {
            serde_json::from_value(field("pace")).unwrap_or_default()
        };
        Ok(Self {
            mode: serde_json::from_value(field("mode")).unwrap_or_default(),
            level,
            player_color: serde_json::from_value(field("playerColor")).unwrap_or_default(),
            pace,
            handicap: number("handicap").unwrap_or(0.0).clamp(0.0, 9.0) as u8,
        }.normalized())
    }
}

/// The opponent presets older settings may name besides `Rank`.
#[derive(Deserialize)]
enum RetiredPreset {
    #[serde(alias = "MODERN_PRO")]
    ModernPro,
    #[serde(alias = "ONLINE_9D")]
    Online9d,
}

impl<'de> Deserialize<'de> for HumanSlSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(Self {
            model_path: value.get("modelPath").and_then(|v| v.as_str()).map(str::to_owned),
            training: serde_json::from_value(value.get("training").cloned().unwrap_or_default()).unwrap_or_default(),
            advanced_visible: value.get("advancedVisible").and_then(|v| v.as_bool()).unwrap_or(false),
            engine: value.get("engine").and_then(|v| v.as_str()).filter(|id| !id.is_empty()).map(str::to_owned),
        })
    }
}

/// 问题手 side filter (`ui.problem-list-side-filter`; anything but `white` is Black).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ProblemSide {
    #[default]
    Black,
    White,
}

/// 问题手排序 (`ui.problem-list-sort`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ProblemSort {
    /// 失误最大优先: win rate loss, larger first; ties by move number.
    #[default]
    LossDesc,
    /// 手数从小到大.
    MoveAsc,
    /// 手数从大到小.
    MoveDesc,
}

/// The 评论/问题手 panel (Java `SidebarPanel`, `BlunderListPanel`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct ProblemListSettings {
    /// The 问题手 page is shown instead of 评论 (`is-showing-blunder-table`).
    pub showing: bool,
    pub side: ProblemSide,
    pub sort: ProblemSort,
    /// Moves losing less win rate are not listed (`problem-list-winrate-threshold`, 10 points).
    pub winrate_threshold: f64,
    /// Both positions need this many visits (`blunder-playouts-threshold`, 0).
    pub playouts_threshold: u64,
    /// 显示评论/问题手面板顶部控制条 is off (`hide-blunder-table-control-pane`).
    pub hide_control_pane: bool,
}

impl Default for ProblemListSettings {
    fn default() -> Self {
        ProblemListSettings {
            showing: false,
            side: ProblemSide::Black,
            sort: ProblemSort::LossDesc,
            winrate_threshold: 10.0,
            playouts_threshold: 0,
            hide_control_pane: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum IndependentBoard {
    Main,
    Sub,
}

/// The window-wide workbench presentation (`Config.java:1677-1683,1828,1939,1981`): the toolbars,
/// 总在最前, the title's win rate and the floating boards' windows. What the panels show belongs to
/// the current layout's definition (`crate::layout`). `showing_independent_main` is 浮动主棋盘's
/// window: the board itself in 浮动棋盘, 浮动主棋盘(保留原棋盘) in the other formats.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelSettings {
    pub showing_independent_main: bool,
    pub independent_main_locked: bool,
    pub independent_sub_locked: bool,
    pub independent_main_top: bool,
    pub independent_sub_top: bool,
    pub show_top_toolbar: bool,
    pub show_double_menu: bool,
    pub always_on_top: bool,
    pub show_winrate_in_title: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            showing_independent_main: false,
            independent_main_locked: false,
            independent_sub_locked: false,
            independent_main_top: false,
            independent_sub_top: false,
            show_top_toolbar: true,
            show_double_menu: true,
            always_on_top: false,
            show_winrate_in_title: true,
        }
    }
}

/// 显示 > 工具栏 > 顶部工具栏 > 自定义内容 (`Menu.customTopToolBar`, Menu.java:4639-4846): which
/// groups the top toolbar shows, and its 自动换行 (Menu.java:4457-4467). Each check writes at
/// once; Java defaults in brackets. The six choices without a Java key are this product's own,
/// with no Java counterpart, and default to shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct TopToolbarSettings {
    /// The ▲ button first in the row, which turns the row off (`ui.show-double-menu-btn` [false]).
    pub show_double_menu_button: bool,
    /// 新建 / 打开 / 保存 … 标记 (`ui.show-basic-btn` [true]).
    pub show_basic_buttons: bool,
    /// 落子工具 黑 / 白 / 交替 / 停一手 (`ui.show-edit-bar` [true]).
    pub show_edit_bar: bool,
    /// 强制计算工具 允许 / 排除 / 清除 (`ui.show-force-menu` [true]).
    pub show_force: bool,
    /// 对局控制 新对局 / 暂停 / 认输 (`ui.show-double-menu-game-control` [true]).
    pub show_game_controls: bool,
    /// AI 陪练 (this product's own, no Java counterpart [true]).
    pub show_ai_coach: bool,
    /// AI 解说 (this product's own, no Java counterpart [true]).
    pub show_commentary: bool,
    /// 贴目, the field alone; 激进度 / 广度 have their own switches (this product's own, no Java
    /// counterpart [true]).
    pub show_komi: bool,
    /// 限制: 时间 (`ui.show-time-control-in-menu` [false]).
    pub show_time_limit: bool,
    /// 限制: 计算 (`ui.show-playout-control-in-menu` [false]).
    pub show_visit_limit: bool,
    /// 限制: 候选点, the field of 综合设置's 候选点上限 (`ui.show-suggestion-limit-in-menu` [false],
    /// `SuggestionLimitField`). A stored value that is not a boolean reads as off.
    #[serde(deserialize_with = "bool_or_false")]
    pub show_suggestion_limit: bool,
    /// 分析: 黑 / 白 (`ui.show-analyze-controller` [false]).
    pub show_analyze_sides: bool,
    /// 选点 黑 / 白 (`ui.show-double-menu-var` [true]).
    pub show_candidate_sides: bool,
    /// 选点 胜率 / 计算量 / 目数 (`ui.show-double-menu-moveinfo` [false]).
    pub show_candidate_info: bool,
    /// 在线棋谱, shown while 基本按钮 is on as well (this product's own, no Java counterpart [true]).
    pub show_online_kifu: bool,
    /// 棋力评估, shown while 基本按钮 is on as well (this product's own, no Java counterpart [true]).
    pub show_strength: bool,
    /// 一键设置, shown while 基本按钮 is on as well (this product's own, no Java counterpart [true]).
    pub show_auto_setup: bool,
    /// 规则 (`ui.show-rule-menu` [true]).
    pub show_rules: bool,
    /// 参数 (`ui.show-param-menu` [true]).
    pub show_parameters: bool,
    /// 棋盘 (`ui.show-goban-menu` [true]).
    pub show_board_size: bool,
    /// 存档 (`ui.show-saveload-menu` [true]).
    pub show_save_load: bool,
    /// 自动换行: the row wraps; off, it stays one row and what does not fit is cut off
    /// (`ui.auto-wrap-tool-bar` [true], LizzieFrame.java:14488-14507).
    pub auto_wrap: bool,
}

impl Default for TopToolbarSettings {
    fn default() -> Self {
        Self {
            show_double_menu_button: false,
            show_basic_buttons: true,
            show_edit_bar: true,
            show_force: true,
            show_game_controls: true,
            show_ai_coach: true,
            show_commentary: true,
            show_komi: true,
            show_time_limit: false,
            show_visit_limit: false,
            show_suggestion_limit: false,
            show_analyze_sides: false,
            show_candidate_sides: true,
            show_candidate_info: false,
            show_online_kifu: true,
            show_strength: true,
            show_auto_setup: true,
            show_rules: true,
            show_parameters: true,
            show_board_size: true,
            show_save_load: true,
            auto_wrap: true,
        }
    }
}

/// 显示 > 工具栏 > 底部工具栏 > 自定义内容 (`Menu.customToolbarItem`, Menu.java:4896-5156): which
/// buttons the bottom toolbar shows (`BottomToolbar.setButtonVisiable`, 4659-4705). Each check
/// writes at once; Java defaults (Config.java:1909-1936) in brackets. 远程算力 and 更新官方权重 are
/// this product's own choices, with no Java counterpart, and default to shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct BottomButtonSettings {
    /// 同步 (`ui.liveButton` [true]).
    pub live: bool,
    /// Kata形势 (`ui.kataEstimate` [true]); shown only for a KataGo engine.
    pub kata_estimate: bool,
    /// 批量分析 (`ui.batchOpen` [true]).
    pub batch_open: bool,
    /// 远程算力 (this product's own, no Java counterpart [true]).
    pub remote_compute: bool,
    /// 更新官方权重 (this product's own, no Java counterpart [true]).
    pub download_weight: bool,
    /// 打开 (`ui.openfile` [false]).
    pub open_file: bool,
    /// 保存 (`ui.savefile` [false]).
    pub save_file: bool,
    /// 终局数子 (`ui.finalScore` [false]).
    pub final_score: bool,
    /// 纯网络 (`ui.heatMap` [true]).
    pub heat_map: bool,
    /// 超级鹰眼 (`ui.badMoves`). `None` until chosen: Java's default is off while the top toolbar
    /// and its double menu were both shown at start-up, on otherwise.
    pub bad_moves: Option<bool>,
    /// 选点列表 (`ui.analyze-list` [false]).
    pub analyze_list: bool,
    /// 刷新 (`ui.refresh` [false]).
    pub refresh: bool,
    /// 分析 (`ui.analyse` [true]).
    pub analyse: bool,
    /// 试下 (`ui.tryPlay` [false]).
    pub try_play: bool,
    /// 设为主分支 (`ui.setMain` [true]).
    pub set_main: bool,
    /// 返回主分支 (`ui.backMain` [false]).
    pub back_main: bool,
    /// 清空棋盘 (`ui.clearButton` [true]).
    pub clear_board: bool,
    /// 删除 (`ui.deleteMove` [true]).
    pub delete_move: bool,
    /// 手数评价 (`ui.move-rank` [false]).
    pub move_rank: bool,
    /// 手数 (`ui.move` [true]).
    pub move_numbers: bool,
    /// 坐标 (`ui.coords` [true]).
    pub coords: bool,
    /// 自动播放 (`ui.autoPlay` [true]).
    pub auto_play: bool,
}

impl Default for BottomButtonSettings {
    fn default() -> Self {
        Self {
            live: true,
            kata_estimate: true,
            batch_open: true,
            remote_compute: true,
            download_weight: true,
            open_file: false,
            save_file: false,
            final_score: false,
            heat_map: true,
            bad_moves: None,
            analyze_list: false,
            refresh: false,
            analyse: true,
            try_play: false,
            set_main: true,
            back_main: false,
            clear_board: true,
            delete_move: true,
            move_rank: false,
            move_numbers: true,
            coords: true,
            auto_play: true,
        }
    }
}

/// Java's in-frame shares (`LizzieFrame.java:7976-8035`), independent of panel visibility; part
/// of each layout's definition.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelSizes {
    pub leftover_left_share: Option<f64>,
    pub board_position_proportion: u8,
    pub comment_height_share: Option<f64>,
    pub variation_graph_share: Option<f64>,
}

impl Default for PanelSizes {
    fn default() -> Self {
        Self {
            leftover_left_share: None,
            board_position_proportion: 4,
            comment_height_share: None,
            variation_graph_share: None,
        }
    }
}

impl PanelSizes {
    /// The board position within 0..8 and every share a finite number within 0..1.
    pub fn is_valid(&self) -> bool {
        self.board_position_proportion <= 8
            && [self.leftover_left_share, self.comment_height_share, self.variation_graph_share]
                .into_iter()
                .flatten()
                .all(|n| n.is_finite() && (0.0..=1.0).contains(&n))
    }
}

/// 可排列面板 (GLOSSARY.md): the panels an arrangement places in its 停靠栏. Where the board has a
/// column on each side (默认, 精简, 浮动棋盘) the statistics strip and the win-rate graph share one
/// switch and move together as `Winrate`; 经典, 思考 and 四方图 place the strip alone as
/// `WinrateBar` (胜率条) and keep the graph where their format puts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ArrangeablePanel {
    Captured,
    Winrate,
    WinrateBar,
    Comment,
    SubBoard,
    VariationGraph,
    CandidateList,
}

impl ArrangeablePanel {
    /// The weight 恢复默认面板尺寸 gives the panel: its height in CSS px in the Java layout of a
    /// 1500×900 window (a 1500×749 workbench) with the default panel sizes and every panel
    /// shown. 提子 is a board side / 8, 胜率条 the statistics strip (side / 10), 胜率 that strip and
    /// the graph (side / 3), 评论 the rest of the left column above the status row, 变化图 and
    /// 选点列表 half each of the right column above the sub board, and 小棋盘 its square, as wide
    /// as the right column.
    const fn default_weight(self) -> f64 {
        match self {
            Self::Captured => 93.0,
            Self::Winrate => 323.0,
            Self::WinrateBar => 74.0,
            Self::Comment => 256.0,
            Self::SubBoard => 365.0,
            Self::VariationGraph => 191.0,
            Self::CandidateList => 191.0,
        }
    }
}

/// One panel of a 停靠栏 and its relative height among the column's shown panels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct ArrangedPanel {
    pub panel: ArrangeablePanel,
    pub weight: f64,
}

/// 排列 (GLOSSARY.md): the left and right 停靠栏, each from top to bottom; a format with one
/// 停靠栏 leaves the other empty. Which panels go where is the format's rule
/// ([`PanelArrangement::is_valid_for`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct PanelArrangement {
    pub left: Vec<ArrangedPanel>,
    pub right: Vec<ArrangedPanel>,
}

impl PanelArrangement {
    /// Every panel at its [default weight](ArrangeablePanel::default_weight); the columns and
    /// their order stay.
    pub(crate) fn with_default_weights(&self) -> Self {
        let reset = |column: &[ArrangedPanel]| column.iter().map(|a| ArrangedPanel { panel: a.panel, weight: a.panel.default_weight() }).collect();
        Self { left: reset(&self.left), right: reset(&self.right) }
    }
}

/// `main-window-other[0]`: Java toolbar heights 0 and 26 (`Menu.java:4532-4551`). This product
/// leaves out Java's 详细工具栏 (height 70); a saved `Detailed` reads as the shown toolbar, as Java
/// itself reads 70 outside the Chinese interface (LizzieFrame.java:974).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum BottomToolbar {
    Hidden,
    #[default]
    #[serde(alias = "Detailed")]
    Simple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum WorkbenchPanel {
    SubBoard,
    WinrateGraph,
    LargeWinrateGraph,
    Comment,
    VariationGraph,
    ListPane,
    Captured,
    Status,
    LargeSubBoard,
    AlwaysOnTop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UiSettings {
    pub language: Language,
    /// Java `ui.play-sound`, default true.
    pub play_sound: bool,
    /// 落子声 volume and imported files (this product's own; not in Java).
    pub stone_sounds: StoneSoundSettings,
    /// 读秒声 switch, volume, mode and imported files (this product's own; not in Java).
    pub byoyomi_sounds: ByoyomiSoundSettings,
    /// 独立棋局控制面板 was shown when the application last closed and opens again at start (Java
    /// `ui.is-ctrl-opened`, off; not imported). A configuration value as in Java, so 重置界面位置
    /// forgets the panel's bounds but not this.
    pub control_panel_open: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        UiSettings {
            language: Language::default(),
            play_sound: true,
            stone_sounds: StoneSoundSettings::default(),
            byoyomi_sounds: ByoyomiSoundSettings::default(),
            control_panel_open: false,
        }
    }
}

/// A 落子声 or 读秒声 file the user imported in place of the program's own: the copy the settings
/// keep (or, in an unsaved draft, the chosen file) and the name of the file the user chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CustomStoneSound {
    pub path: String,
    pub name: String,
}

/// 落子声: the volume of all three and, for each, an imported file or none (the program's own).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct StoneSoundSettings {
    /// Percent, 0–100; default 100 (the files as they are, as Java plays them).
    pub volume: u8,
    /// A plain move.
    pub stone: Option<CustomStoneSound>,
    /// A move capturing one or two stones.
    pub dead_stone: Option<CustomStoneSound>,
    /// A move capturing three or more stones.
    pub dead_stone_more: Option<CustomStoneSound>,
}

impl StoneSoundSettings {
    pub(crate) fn slots(&self) -> [&Option<CustomStoneSound>; 3] {
        [&self.stone, &self.dead_stone, &self.dead_stone_more]
    }

    pub(crate) fn slots_mut(&mut self) -> [&mut Option<CustomStoneSound>; 3] {
        [&mut self.stone, &mut self.dead_stone, &mut self.dead_stone_more]
    }
}

impl Default for StoneSoundSettings {
    fn default() -> Self {
        StoneSoundSettings { volume: 100, stone: None, dead_stone: None, dead_stone_more: None }
    }
}

/// How 读秒声 picks what plays during the last ten seconds (`9` down to `0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ByoyomiSoundMode {
    /// One custom file for all ten seconds, or the program's built-in 10-step tones when unset.
    #[default]
    Unified,
    /// Ten independent slots (`seconds[0]`..=`seconds[9]`), each falling back to its built-in tone.
    PerSecond,
}

fn deserialize_byoyomi_seconds<'de, D>(deserializer: D) -> Result<[Option<CustomStoneSound>; 10], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let items: Vec<Option<CustomStoneSound>> = Option::<Vec<Option<CustomStoneSound>>>::deserialize(deserializer)?
        .unwrap_or_default();
    let mut seconds: [Option<CustomStoneSound>; 10] = Default::default();
    for (slot, item) in seconds.iter_mut().zip(items) {
        *slot = item;
    }
    Ok(seconds)
}

/// 读秒声: switch, volume, replacement mode and imported files for both modes (kept when switching
/// modes; only the active mode plays).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct ByoyomiSoundSettings {
    /// Whether 读秒声 plays (default on, matching Java).
    pub enabled: bool,
    /// Percent, 0–100; default 100 (the files as they are, as Java plays them).
    pub volume: u8,
    pub mode: ByoyomiSoundMode,
    /// The custom file used for all ten seconds in [`ByoyomiSoundMode::Unified`].
    pub unified: Option<CustomStoneSound>,
    /// Per-second custom files indexed by remaining seconds (`0`..=`9`) in
    /// [`ByoyomiSoundMode::PerSecond`].
    #[serde(deserialize_with = "deserialize_byoyomi_seconds")]
    pub seconds: [Option<CustomStoneSound>; 10],
}

impl ByoyomiSoundSettings {
    pub(crate) fn slots(&self) -> Vec<&Option<CustomStoneSound>> {
        std::iter::once(&self.unified).chain(self.seconds.iter()).collect()
    }

    pub(crate) fn slots_mut(&mut self) -> Vec<&mut Option<CustomStoneSound>> {
        std::iter::once(&mut self.unified).chain(self.seconds.iter_mut()).collect()
    }
}

impl Default for ByoyomiSoundSettings {
    fn default() -> Self {
        ByoyomiSoundSettings {
            enabled: true,
            volume: 100,
            mode: ByoyomiSoundMode::Unified,
            unified: None,
            seconds: Default::default(),
        }
    }
}

/// Editing settings (Java `ui.*` keys; defaults from `Config.java`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct EditSettings {
    /// 启用双击找子 (`allow-double-click`, default on).
    pub allow_double_click: bool,
    /// 启用拖动棋子 (`allow-drag`, default off).
    pub allow_drag: bool,
    /// Right click opens the board context menu; off, it goes back one move
    /// (`show-right-menu`, default on).
    pub show_right_menu: bool,
    /// 显示新建棋盘确认对话框 (`show-new-board-hint`, default on).
    pub show_new_board_hint: bool,
    /// 标记工具 shown in the top toolbar (`show-markup-tools`, default off).
    pub show_markup_tools: bool,
    /// 设置棋盘大小 "其他" width and height (`other-size-width` / `-height`, default 21).
    pub other_size_width: u16,
    pub other_size_height: u16,
    /// 显示落子矩形 (`show-move-rect`, default 仅对局时).
    pub move_rect: MoveRect,
    /// 启用点击棋子回看 (`enable-click-review`, default off): holding a stone shows the position
    /// before it was played (`Board.setPressStoneInfo`). 右键 回看 works either way.
    pub click_review: bool,
    /// 自由涂鸦's pen when it opens: the one it was closed with (`last-painting-color`, blue).
    pub painting_color: PaintingColor,
}

/// 自由涂鸦's pens (`DrawPainting.PEN_COLOR`; Java `ui.last-painting-color` 0, 1, 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PaintingColor {
    #[default]
    Blue,
    Green,
    Red,
}

/// When the square under the pointer marks where a stone would go (`LizzieFrame.shouldShowRect`;
/// Java `ui.show-move-rect` 0, 1, anything else).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MoveRect {
    Always,
    /// In a game against the engine (人机对局 or 分析模式对局) on the human's turn.
    #[default]
    OnPlay,
    Never,
}

impl Default for EditSettings {
    fn default() -> Self {
        EditSettings {
            allow_double_click: true,
            allow_drag: false,
            show_right_menu: true,
            show_new_board_hint: true,
            show_markup_tools: false,
            other_size_width: 21,
            other_size_height: 21,
            move_rect: MoveRect::OnPlay,
            click_review: false,
            painting_color: PaintingColor::Blue,
        }
    }
}

/// 存档与读档 check boxes (Java `ui.auto-save-exit` default on, `ui.resume-previous-game` default
/// off, `ui.load-save-zoom` default on).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct RecoverySettings {
    /// 自动存档: the automatic slot is written on exit and every 60 seconds.
    pub auto_save_on_exit: bool,
    /// 启动时自动恢复: start with the automatic slot's record.
    pub resume_previous_game: bool,
    /// 鼠标悬停放大缩略棋盘.
    pub zoom_thumbnails: bool,
}

impl Default for RecoverySettings {
    fn default() -> Self {
        RecoverySettings {
            auto_save_on_exit: true,
            resume_previous_game: false,
            zoom_thumbnails: true,
        }
    }
}

/// How the boards and analysis numbers are shown (Java `ui.*` display keys; defaults are those of
/// a new Java profile, `Config.java` / `createDefaultConfig`). The two viewpoint settings convert
/// every number through [`crate::viewpoint::Viewpoint`], in the 带评论 export too; the others are
/// read by the board projection ([`crate::display`]) and the board painters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplaySettings {
    /// 总是显示黑胜率: win rates and score leads are Black's instead of the side to move's.
    pub winrate_always_black: bool,
    /// 目差显示 > 盘面: score leads are the board difference (KataGo's lead plus the komi for
    /// Black, minus it for White) instead of the lead after komi (目差).
    pub score_lead_with_komi: bool,
    /// 坐标 (`show-coordinates`, on).
    pub coordinates: bool,
    /// Exclusive special-coordinate mode (`ConfigDialog2.SpecialCoordsCbx`).
    pub coordinate_style: CoordinateStyle,
    /// 棋盘下方显示黑白名字 (`show-name-in-board`, on).
    pub names_on_board: bool,
    /// Both sides' live win rates beside the names under the board (`show-name-winrates`, off);
    /// a click on the names turns them on and off. A value this version cannot read is off.
    #[serde(deserialize_with = "lenient")]
    pub name_winrates: bool,
    /// 手数 (`allow-move-number`): 0 none, -1 every move, n the last n moves. A new Java profile
    /// has `show-move-number` off, so none.
    pub move_numbers: i32,
    /// 总是从1开始显示 (`movenumber-from-one`): the last n moves count 1..n.
    pub move_numbers_from_one: bool,
    /// 分支内从1开始显示 (`new-move-number-in-branch`, on) versus 分支内继续总手数. Only branches
    /// created afterwards follow a change (`Menu.moveNumberInBranchTips`).
    pub branch_numbers_from_one: bool,
    /// 分支内总是显示所有手数 (`show-moveall-inbranch`, off).
    pub all_numbers_in_branch: bool,
    /// 显示分支面板上的手数 (`show-var-move`, on).
    pub tree_move_numbers: bool,
    /// 分支面板设置 > 使用滚动面板拓展宽度 (`show-scroll-variation`, on): the variation tree scrolls;
    /// off, the whole tree is laid out in the panel around the current node.
    pub scroll_variation: bool,
    /// 设置最大宽度 (`max-tree-width`, 10000): a scrolled tree this wide is cut off there and
    /// counts as too wide.
    pub max_tree_width: i32,
    /// 超过宽度依然使用滚动条(超过部分将不显示) (`ignore-out-of-width`, off): a too wide tree keeps
    /// scrolling instead of being laid out in the panel.
    pub ignore_out_of_width: bool,
    /// 落子评价 (`move-rank-mark-last-move`): -1 none, 0 every move, n the last n moves (1).
    pub move_rank: i32,
    /// 显示最后多手 (`txt-move-rank-mark-last-move`, 3).
    pub move_rank_custom: u32,
    /// 判定依据 (`move-rank-evaluation-mode`).
    pub move_rank_mode: MoveRankMode,
    /// 落子评价 > 原棋盘不显示评价标记(棋盘同步时) (`disable-move-rank-in-origin`, off): the
    /// 棋盘同步工具 float board draws no rank marks (`FloatBoardRenderer.java:152-157`); the main
    /// board is unaffected.
    pub disable_move_rank_in_origin: bool,
    /// Win rate loss of rank levels 1–5 (`win-loss-threshold-1..5`), percentage points.
    pub win_loss_thresholds: [f64; 5],
    /// Score loss of rank levels 1–5 (`score-loss-threshold-1..5`), points.
    pub score_loss_thresholds: [f64; 5],
    /// 选点信息 > 胜率 / 计算量 / 目差 (`show-winrate-in-suggestion`, `-playouts-`,
    /// `-scoremean-`, all on).
    pub suggestion_winrate: bool,
    pub suggestion_playouts: bool,
    pub suggestion_score: bool,
    /// 目差显示为与最佳选点之差 (`show-score-as-diff`, off).
    pub score_as_diff: bool,
    /// 自定义信息顺序: rows of win rate, playouts and score (`suggestion-info-winrate`,
    /// `-playouts`, `-scorelead`; 1, 2, 3).
    pub suggestion_info_order: [u8; 3],
    /// 延迟显示候选点 (`delay-show-candidates`, off; `delay-candidates-seconds`, 10).
    pub delay_candidates: bool,
    pub delay_candidates_seconds: f64,
    /// 显示选点右上方角标 (`show-suggestion-order`, on).
    pub suggestion_order: bool,
    /// 候选点最高值红色高亮 (`show-suggestion-maxred`, off).
    pub suggestion_max_red: bool,
    /// 轮白下字体显示为白色 (`white-suggestion-white`, off).
    pub white_suggestion_white: bool,
    /// Blue best-candidate ring (`show-blue-ring`, on).
    pub blue_ring: bool,
    /// Candidate colour concentration, 1..=3 (`suggestion-color-ratio`, 2).
    pub suggestion_color_ratio: i32,
    pub white_suggestion_order_white: bool,
    /// Draw forbidden-analysis points (`leelaz.show-nosugg-circle`, off).
    pub no_sugg_circle: bool,
    pub pv_visits: PvVisitsMode,
    pub pv_visits_limit: i32,
    pub remove_dead_in_variation: bool,
    /// 鼠标悬停显示变化图 (`show-suggestion-variations`, on).
    pub suggestion_variations: bool,
    /// 鼠标悬停显示变化图时,变化图不刷新 (`norefresh-onmouse-move`, on).
    pub no_refresh_on_mouse: bool,
    /// 设置变化图回放间隔 (`replay-branch-interval-seconds`, 0.9 in a new profile).
    pub replay_interval_seconds: f64,
    pub auto_replay_branch: bool,
    pub entire_variation_first: bool,
    pub entire_variation_first_seconds: f64,
    pub continue_with_best_move: bool,
    pub directly_with_best_move: bool,
    /// Java `persist.ui-persist.toolbar-parameter[40]`; -1 means no interval entered.
    pub autoplay_main_seconds: f64,
    /// Java `persist.ui-persist.toolbar-parameter[41]`; -1 means no interval entered.
    pub autoplay_sub_millis: i32,
    /// Candidates below this share of the most visits show no numbers
    /// (`min-playout-ratio-for-stats`, 0).
    pub min_playout_ratio: f64,
    /// 下一手 (`show-next-moves`, on; `show-next-move-blunder`, on = 详细).
    pub next_moves: bool,
    pub next_move_info: bool,
    /// 下一手提示需要计算量 (`min-playouts-for-next-move`, 30).
    pub next_move_min_playouts: i32,
    /// 小棋盘设置 (`show-heat`, `show-heat-aftercalc`, `subboard-raw`).
    pub sub_board: SubBoardMode,
    /// The sub board keeps its variation while the pointer is over it (`no-refresh-on-sub`, on).
    pub no_refresh_on_sub: bool,
    /// 纯网络 ownership painter (Java's five `show-pure-estimate-*` exclusive menu choices).
    pub pure_estimate: EstimateStyle,
    /// 胜率图设置 > 显示胜率/目数曲线: the win-rate line (`show-win-rate-line`, on) and the score
    /// lead line (`show-score-lead-line`, on); 胜率 / 目数 / 全部.
    pub winrate_line: bool,
    pub score_lead_line: bool,
    /// 单曲线模式使用面积填充 (`show-winrate-graph-fill`, on): only while one line shows.
    pub winrate_graph_fill: bool,
    /// 显示恶手损失条 (`show-blunder-bar`, off).
    pub blunder_bar: bool,
    /// 显示鼠标悬停信息(仅限黑视角) (`show-mouse-over-winrate-graph`, on).
    pub mouse_over_winrate_graph: bool,
    /// 初始最大目数差 (`initial-max-score-lead`, 15): the score scale before larger leads widen it.
    pub initial_max_score_lead: f64,
    /// Kata形势显示 square style (`show-katago-estimate-small` / `-normal` / `-not-on-live` /
    /// `-big-below` / `-by-size`; small).
    pub kata_estimate_style: EstimateStyle,
    /// 按选点显示评估 (`use-moves-ownership`, on): a hovered candidate shows its own ownership.
    pub use_moves_ownership: bool,
    /// 使用快捷键(大键盘点) (`shortcut-kata-estimate`, off): `.` toggles Kata形势.
    pub kata_estimate_shortcut: bool,
    /// The user's Kata形势 choice (`show-katago-estimate`, `-onmainboard`, `-onsubbord`), saved
    /// with every change; a start begins with it.
    pub kata_estimate: KataEstimateState,
    /// 终局点目 counts territory (数目, `use-territory-in-score`, off) instead of area (数子).
    pub territory_scoring: bool,
    /// A move matches the AI when it is among the first `match-ai-moves` candidates (3) with at
    /// least `match-ai-percents-playouts` percent (20) of the most visited one's visits.
    pub match_ai_moves: u32,
    pub match_ai_percents_playouts: f64,
    /// 独立选点列表 (U) is open (`show-suggestions-frame`, off); reopened at the next start.
    pub suggestions_frame: bool,
    /// Its 总在最前 (`suggestions-always-ontop`, off; Q).
    pub suggestions_on_top: bool,
    /// Its 列表 / 柱状图 / 当前手 / 鼠标悬停 boxes (`show-bestmoves-list` on,
    /// `show-bestmoves-graph` off, `anaframe-show-next` on, `anaframe-use-mousemove` off).
    pub best_moves_list: bool,
    pub best_moves_graph: bool,
    pub frame_show_next: bool,
    pub frame_mouse_move: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        DisplaySettings {
            winrate_always_black: false,
            score_lead_with_komi: false,
            coordinates: true,
            coordinate_style: CoordinateStyle::Normal,
            names_on_board: true,
            name_winrates: false,
            move_numbers: 0,
            move_numbers_from_one: false,
            branch_numbers_from_one: true,
            all_numbers_in_branch: false,
            tree_move_numbers: true,
            scroll_variation: true,
            max_tree_width: 10000,
            ignore_out_of_width: false,
            move_rank: 1,
            move_rank_custom: 3,
            move_rank_mode: MoveRankMode::Auto,
            disable_move_rank_in_origin: false,
            win_loss_thresholds: [-1.0, -3.0, -6.0, -12.0, -24.0],
            score_loss_thresholds: [-0.5, -1.5, -3.0, -6.0, -12.0],
            suggestion_winrate: true,
            suggestion_playouts: true,
            suggestion_score: true,
            score_as_diff: false,
            suggestion_info_order: [1, 2, 3],
            delay_candidates: false,
            delay_candidates_seconds: 10.0,
            suggestion_order: true,
            suggestion_max_red: false,
            white_suggestion_white: false,
            blue_ring: true,
            suggestion_color_ratio: 2,
            white_suggestion_order_white: false,
            no_sugg_circle: false,
            pv_visits: PvVisitsMode::Off,
            pv_visits_limit: 0,
            remove_dead_in_variation: true,
            suggestion_variations: true,
            no_refresh_on_mouse: true,
            replay_interval_seconds: 0.9,
            auto_replay_branch: false,
            entire_variation_first: false,
            entire_variation_first_seconds: 3.0,
            continue_with_best_move: false,
            directly_with_best_move: false,
            autoplay_main_seconds: -1.0,
            autoplay_sub_millis: -1,
            min_playout_ratio: 0.0,
            next_moves: true,
            next_move_info: true,
            next_move_min_playouts: 30,
            sub_board: SubBoardMode::Variation,
            no_refresh_on_sub: true,
            pure_estimate: EstimateStyle::BigBelow,
            winrate_line: true,
            score_lead_line: true,
            winrate_graph_fill: true,
            blunder_bar: false,
            mouse_over_winrate_graph: true,
            initial_max_score_lead: 15.0,
            kata_estimate_style: EstimateStyle::Small,
            use_moves_ownership: true,
            kata_estimate_shortcut: false,
            kata_estimate: KataEstimateState::default(),
            territory_scoring: false,
            match_ai_moves: 3,
            match_ai_percents_playouts: 20.0,
            suggestions_frame: false,
            suggestions_on_top: false,
            best_moves_list: true,
            best_moves_graph: false,
            frame_show_next: true,
            frame_mouse_move: false,
        }
    }
}

/// Java's exclusive special-coordinate choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum CoordinateStyle {
    #[default]
    Normal,
    WithI,
    Fox,
    NumbersFromTop,
    NumbersFromBottom,
}

/// Variation visit labels (`show-pv-visits-last-move` / `-all-move`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum PvVisitsMode {
    #[default]
    Off,
    LastMove,
    AllMoves,
}

/// Ownership square style of the 纯网络 and the Kata形势 estimates (Java's five exclusive choices).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum EstimateStyle {
    Small,
    Transparent,
    TransparentNotOnLive,
    #[default]
    BigBelow,
    BySize,
}

/// Kata形势显示: the search ownership is requested (`shown`) and drawn on the main and/or sub
/// board. Shown with neither board is 隐藏 (`isHiddenKataEstimate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct KataEstimateState {
    pub shown: bool,
    pub on_main: bool,
    pub on_sub: bool,
}

impl Default for KataEstimateState {
    fn default() -> Self {
        KataEstimateState {
            shown: false,
            on_main: true,
            on_sub: true,
        }
    }
}

impl KataEstimateState {
    /// `isHiddenKataEstimate` (`Config.java:1759-1760`).
    pub fn hidden(&self) -> bool {
        self.shown && !self.on_main && !self.on_sub
    }
}

/// 落子评价 > 判定依据 (`MoveRankEvaluationMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MoveRankMode {
    /// 智能平衡: the score loss, and the win rate loss from 恶手 up; the win rate alone without a
    /// score.
    #[default]
    Auto,
    /// 仅目差 (no mark without a score).
    Score,
    /// 仅胜率.
    Winrate,
    /// 综合: whichever reaches the level.
    Combined,
}

/// 小棋盘设置: what the sub board shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum SubBoardMode {
    /// 变化图: the selected candidate's variation.
    #[default]
    Variation,
    /// 仅棋盘棋子: the position only.
    Raw,
    /// 第一感热点图: candidates sized by their policy prior.
    Policy,
    /// 计算后热点图: candidates sized by their search visits.
    Visits,
}

pub const RECENT_LIMIT: usize = 5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StrengthSettings {
    pub humansl_background: bool,
    /// The phases view's boundaries (Java `ui.strength-phase-bounds`): the last move of the
    /// opening and of the middle game. A stored value that is not usable is the default.
    #[serde(deserialize_with = "stored_phase_bounds")]
    pub phase_bounds: [u32; 2],
}

impl Default for StrengthSettings {
    fn default() -> Self {
        StrengthSettings {
            humansl_background: false,
            phase_bounds: crate::strength::DEFAULT_PHASE_BOUNDS,
        }
    }
}

fn stored_phase_bounds<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[u32; 2], D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(crate::strength::parse_phase_bounds(&value).unwrap_or(crate::strength::DEFAULT_PHASE_BOUNDS))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum CaptureConsent {
    #[default]
    Ask,
    Dismissed,
    Denied,
    Allowed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BoardCaptureSettings {
    pub consent: CaptureConsent,
    pub mib: u32,
    pub days: u16,
}

impl Default for BoardCaptureSettings {
    fn default() -> Self {
        Self { consent: CaptureConsent::Ask, mib: 2048, days: 7 }
    }
}

impl BoardCaptureSettings {
    pub(crate) fn valid(self) -> bool {
        (1..=1_048_576).contains(&self.mib) && (1..=365).contains(&self.days)
    }
}

/// 棋盘同步工具 (ReadBoard) options (Java `ui.*` keys; defaults from `Config.java`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct ReadBoardSettings {
    /// `Menu.alwaysKeepBoardStatSync` (`always-sync-boardstat`, default on): every sync shows
    /// the newest move instead of the node the user browsed to meanwhile.
    pub always_sync_board_stat: bool,
    /// `Menu.readBoardGetFocus` (`read-board-get-focus`, default on): the helper is sent `loss`
    /// after the floating board took the focus.
    pub get_focus: bool,
    /// `Menu.notPlaySoundInSync` (`not-play-sound-insync`, default on): no stone sounds while
    /// the board is synced.
    pub no_sound_in_sync: bool,
    /// `suppress-readboard-websocket-pondering-notice` (default off): 不再提示 was chosen on the
    /// notice that a custom WebSocket engine cannot ponder while GMA plays.
    pub suppress_websocket_pondering_notice: bool,
}

impl Default for ReadBoardSettings {
    fn default() -> Self {
        ReadBoardSettings {
            always_sync_board_stat: true,
            get_focus: true,
            no_sound_in_sync: true,
            suppress_websocket_pondering_notice: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub record: RecordSettings,
    pub ui: UiSettings,
    /// Oldest first, at most [`RECENT_LIMIT`] (Java `ui.recent-file-paths`).
    pub recent_files: Vec<String>,
    /// Engines and analysis (Java `leelaz.engine-settings-list` and analysis keys).
    pub engine: crate::engine::profile::EngineSettings,
    /// Editing (Java `ui.allow-*`, `show-new-board-hint`, ...).
    pub edit: EditSettings,
    /// Network access (Java `ui.network-proxy-*`).
    pub network: NetworkSettings,
    /// 下载源 (this product's own: nothing is imported from Java, whose 更新源 is not carried over).
    pub download: DownloadSettings,
    /// Web 旁观 (Java `web-board`).
    pub web_board: WebBoardSettings,
    /// 存档与读档 (Java `ui.auto-save-exit`, `resume-previous-game`, `load-save-zoom`).
    pub recovery: RecoverySettings,
    /// Analysis numbers (Java `ui.win-rate-always-black`, `show-katago-score-lead-with-komi`).
    pub display: DisplaySettings,
    /// 精析设置 (Java `ui.analysis-*`).
    pub analysis_engine: AnalysisEngineSettings,
    /// 快速曲线轻量模型.
    pub quick_model: QuickModelSettings,
    /// HumanSL model and durable training preferences.
    pub human_sl: HumanSlSettings,
    pub strength: StrengthSettings,
    pub commentary: crate::commentary::settings::CommentarySettings,
    pub cloud: crate::cloud::CloudSettings,
    /// 评论/问题手 panel.
    pub problems: ProblemListSettings,
    /// 局部精析's move range.
    pub flash_range: FlashRange,
    pub auto_analysis: AutoAnalysisSettings,
    pub whole_game: WholeGameSettings,
    /// 超级鹰眼.
    pub hawkeye: HawkeyeSettings,
    /// Window-wide workbench presentation: toolbars, 总在最前, floating board windows.
    pub panels: PanelSettings,
    /// The top toolbar's groups (自定义内容) and 自动换行.
    pub top_toolbar: TopToolbarSettings,
    /// The bottom toolbar's buttons (自定义内容).
    pub bottom_buttons: BottomButtonSettings,
    #[serde(deserialize_with = "crate::appearance::stored")]
    pub appearance: crate::appearance::AppearanceSettings,
    /// Default theme edits live in config; named themes have their own theme.txt.
    pub appearance_defaults: crate::appearance::ThemeSettings,
    /// 布局: every layout's definition and the one the workbench is in. Settings of earlier
    /// versions, which had none, are upgraded on loading (`LoadedConfig::legacy`).
    #[serde(deserialize_with = "lenient")]
    pub layouts: crate::layout::Layouts,
    /// 强制计算区域's depth choices.
    pub region: RegionSettings,
    /// 选点重点研究.
    pub tracking: TrackingSettings,
    /// 人机对弈.
    pub game: GameSettings,
    /// 引擎对战.
    #[serde(deserialize_with = "matches::stored")]
    pub matches: MatchSettings,
    /// 死活题.
    pub tsumego: TsumegoSettings,
    /// 跑谱贡献.
    pub contribution: ContributionSettings,
    /// 棋盘同步工具.
    pub read_board: ReadBoardSettings,
    /// 野狐棋谱 window.
    pub fox_kifu: FoxKifuSettings,
    /// 腾讯棋谱 window.
    pub tencent_kifu: TencentKifuSettings,
    /// OGS 棋谱 window.
    pub ogs_kifu: OgsKifuSettings,
    /// 同步 menu's live options.
    pub live: LiveSettings,
    /// 诊断与日志 (Java top-level `logging`).
    pub logging: crate::diagnostics::LoggingSettings,
    /// 快速启动 (Java `ui.show-quick-links`, `leelaz.program-name-list`, `program-command-list`).
    pub quick_links: crate::quick_links::QuickLinkSettings,
    /// 检查更新 (Java `ui.auto-check-update`, `ui.auto-download-update`, `ui.update-channel`).
    pub update: crate::update::UpdateSettings,
    /// 黑白胜率大字.
    #[serde(deserialize_with = "lenient")]
    pub big_winrate: BigWinrateSettings,
    /// The first-use guide's progress.
    #[serde(deserialize_with = "lenient")]
    pub onboarding: Onboarding,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient")]
    pub guide_import: Option<GuideImport>,
    /// The step the reopened guide (设置 > 初始化设置) opens at on the next start, once: set by
    /// its language change before the restart, cleared when the guide opens. The guide's
    /// progress (`onboarding`) stays as it is.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient")]
    pub onboarding_reopen: Option<OnboardingStep>,
}

/// A stored value read leniently: one this version cannot read is the default, and does not stop
/// the rest of the settings from loading.
fn lenient<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// 黑白胜率大字's look (Java `BigWinratePanel.Style`): a black and a white card, or seven-segment
/// digits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum BigWinrateStyle {
    #[default]
    Plain,
    Led,
}

/// What 黑白胜率大字 remembers between sessions (Java `BigWinrateSettings`, `ui.big-winrate-style`,
/// `ui.big-winrate-on-top`, `ui.big-winrate-bounds`): its look, whether it stays on top and
/// where it was. Configuration values as in Java, so 重置界面位置 leaves them. A value this
/// version cannot read is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct BigWinrateSettings {
    #[serde(deserialize_with = "lenient")]
    pub style: BigWinrateStyle,
    #[serde(deserialize_with = "lenient")]
    pub on_top: bool,
    /// The whole window's last bounds in logical pixels (x, y, width, height); none when none
    /// were kept or they are too small to use ([`BigWinrateSettings::usable`]).
    #[serde(deserialize_with = "stored_big_winrate_bounds")]
    pub bounds: Option<[i32; 4]>,
    /// Native frame measured at save time, retained for compatibility with decorated windows.
    #[serde(deserialize_with = "lenient")]
    pub frame: Option<[i32; 2]>,
}

impl BigWinrateSettings {
    /// Java `BigWinrateSettings.bounds`: bounds under 120 × 60 are too small to read and are not
    /// used.
    pub fn usable(bounds: [i32; 4]) -> bool {
        bounds[2] >= 120 && bounds[3] >= 60
    }

    /// The frame of a window whose whole size is `outer` while its content is `content`.
    pub fn frame_of(outer: [i32; 2], content: [i32; 2]) -> [i32; 2] {
        [(outer[0] - content[0]).max(0), (outer[1] - content[1]).max(0)]
    }

    /// The product bar is inside the saved whole window, even for bounds written by a
    /// version with a native title bar. Its former frame is not a client-area inset.
    pub fn window_bounds(&self) -> Option<[i32; 4]> {
        self.bounds.filter(|b| Self::usable(*b))
    }
}

fn stored_big_winrate_bounds<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[i32; 4]>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<[i32; 4]>(value).ok().filter(|b| BigWinrateSettings::usable(*b)))
}

/// 同步 menu's live options (Java `ui.always-gotolast-onlive`, `ui.open-html-onlive`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveSettings {
    /// 有新的一手时总是跳转到最新一手, default false.
    pub always_goto_last: bool,
    /// 允许弈客直播/大厅进入对局室, default true. Java stores and toggles it without reading it.
    pub open_html_on_live: bool,
}

impl Default for LiveSettings {
    fn default() -> Self {
        LiveSettings { always_goto_last: false, open_html_on_live: true }
    }
}

/// How this client reaches the network (Java `NetworkProxy`, `ui.network-proxy-mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum ProxyMode {
    /// `direct` (Java default): no proxy.
    #[default]
    Direct,
    /// `system`: the operating system's proxy settings.
    System,
    /// `manual`: an HTTP proxy at `proxy_host:proxy_port`.
    Manual,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkSettings {
    pub proxy_mode: ProxyMode,
    /// `network-proxy-host` (manual mode; non-empty when manual).
    pub proxy_host: String,
    /// `network-proxy-port` (manual mode; 1–65535 when manual).
    pub proxy_port: u16,
}

/// 下载源: where engine packages, the catalog's weights and program updates (with their update
/// manifests) are downloaded from. 网络设置 and 检查更新 show and save this one setting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
pub enum DownloadSource {
    /// 自动: the official addresses (GitHub and the project's own mirrors).
    #[default]
    Auto,
    /// 仅 GitHub: a file on GitHub comes only from GitHub, through no mirror or accelerator.
    GithubOnly,
    /// A built-in accelerator by its [`crate::resources::DownloadSite::id`]: GitHub files through
    /// it first, then from GitHub. One this version does not offer downloads from GitHub alone.
    Site { id: String },
    /// The custom accelerator address ([`DownloadSettings::custom_prefix`]): GitHub files through
    /// it first, then from GitHub. While the address has another format, from GitHub alone.
    Custom,
}

/// 网络设置's download options: 下载源 and the custom accelerator address, which stays while
/// another source is chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSettings {
    pub source: DownloadSource,
    /// The one custom accelerator address: an `https://` prefix put before a whole GitHub address
    /// ([`crate::resources::github_accelerator`]), empty for none. One saved before that format
    /// refused it is kept as it was, for the settings to show until it is corrected.
    pub custom_prefix: String,
}

/// [`DownloadSettings`] as stored. Earlier versions kept a GitHub download accelerator
/// (`githubAccelerator`) and an 更新源 order of 官网 or GitHub (`update.source`, ignored): without
/// a saved `source`, an accelerator address makes 自定义 with that address, as it was (also one
/// in another format, which is then not used), and none makes 自动. Nothing is written back until
/// the settings are next saved, so a start that cannot save keeps the earlier file.
impl<'de> Deserialize<'de> for DownloadSettings {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize, Default)]
        #[serde(default, rename_all = "camelCase")]
        struct Stored {
            #[serde(deserialize_with = "lenient")]
            source: Option<DownloadSource>,
            #[serde(deserialize_with = "lenient")]
            custom_prefix: String,
            #[serde(deserialize_with = "lenient")]
            github_accelerator: String,
        }
        let stored = Stored::deserialize(d)?;
        Ok(match stored.source {
            Some(source) => DownloadSettings { source, custom_prefix: stored.custom_prefix },
            None if stored.github_accelerator.trim().is_empty() => DownloadSettings::default(),
            None => DownloadSettings { source: DownloadSource::Custom, custom_prefix: stored.github_accelerator },
        })
    }
}

/// 野狐棋谱 (`ui.last-fox-name`, `last-fox-query-by-uid`, `fox-after-get`,
/// `fox-recent-searches`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FoxKifuSettings {
    /// The last searched account text and whether it was searched as a UID.
    pub last_name: String,
    pub last_query_by_uid: bool,
    pub after_get: KifuAfterGet,
    /// 近期搜索, newest first, at most [`KIFU_RECENT_LIMIT`].
    pub recent: Vec<FoxRecentSearch>,
}

/// The 近期搜索 buttons each kifu window keeps (`saveRecentSearches`).
pub const KIFU_RECENT_LIMIT: usize = 8;

/// 打开棋谱后此窗口 (`fox-after-get`, `tencent-after-get`: 0, 1, 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum KifuAfterGet {
    #[default]
    Minimize,
    Close,
    Keep,
}

/// A 近期搜索 button: a saved UID pins the account; a record without one searches its nickname.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct FoxRecentSearch {
    pub uid: String,
    pub nickname: String,
}

/// 腾讯棋谱 (`ui.last-tencent-name`, `tencent-after-get`, `tencent-recent-searches`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TencentKifuSettings {
    /// The last searched nickname or UID.
    pub last_name: String,
    /// 打开棋谱后此窗口; until chosen here, 野狐棋谱's choice applies
    /// (`optInt("tencent-after-get", foxAfterGet)`).
    pub after_get: Option<KifuAfterGet>,
    /// 近期搜索, newest first, at most [`KIFU_RECENT_LIMIT`].
    pub recent: Vec<TencentRecentSearch>,
}

/// A 腾讯棋谱 近期搜索 button: searches `query` (its UID when the query is empty).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct TencentRecentSearch {
    pub uid: String,
    pub query: String,
}

/// OGS 棋谱. Java keeps neither in its configuration (both live as long as the window); here they
/// are kept like 腾讯棋谱's. A stored value this version does not read is left out on its own: an
/// unknown choice is no choice, and only the texts of the searches are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OgsKifuSettings {
    /// 打开棋谱后此窗口; until chosen here, 野狐棋谱's choice applies.
    #[serde(deserialize_with = "choice_or_none")]
    pub after_get: Option<KifuAfterGet>,
    /// 近期搜索: the searched texts that found a player, newest first, at most
    /// [`KIFU_RECENT_LIMIT`].
    #[serde(deserialize_with = "texts_only")]
    pub recent: Vec<String>,
}

fn choice_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<KifuAfterGet>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).ok())
}

fn texts_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|item| match item {
                serde_json::Value::String(text) => Some(text),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// Web 旁观 (Java `config.txt` `web-board`, read by `WebBoardManager.start`; Java has no dialog
/// for it). Each port is the first one tried; the next nine are tried when it is taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WebBoardSettings {
    /// `http-port` (9998): the page.
    pub http_port: u16,
    /// `ws-port` (9999): the board stream.
    pub ws_port: u16,
    /// `max-connections` (20): viewers beyond it are closed when they connect.
    pub max_connections: u32,
}

impl Default for WebBoardSettings {
    fn default() -> Self {
        WebBoardSettings { http_port: 9998, ws_port: 9999, max_connections: 20 }
    }
}

impl Config {
    /// Commit the guide checkpoint in the same write as the import. The report is still
    /// available in the open guide, but restarting goes straight to the engine list.
    pub(crate) fn imported_in_guide(&mut self, source: OnboardingSource, markers: impl FnOnce(&Self) -> GuideImport) {
        if let Onboarding::InProgress { step: OnboardingStep::Import, .. } = self.onboarding {
            self.guide_import = Some(markers(self));
            self.onboarding = Onboarding::InProgress { step: OnboardingStep::Engine, import: Some(source) };
        }
    }

    /// Keep provenance for unchanged controls when a page saves the whole display draft.
    pub(crate) fn set_display(&mut self, display: DisplaySettings) {
        if let Some(guide) = &mut self.guide_import {
            guide.graph &= self.display.winrate_line == display.winrate_line && self.display.score_lead_line == display.score_lead_line;
            guide.perspective &= self.display.winrate_always_black == display.winrate_always_black;
        }
        self.display = display;
    }

    /// `Config.saveRecentFilePaths`: an existing entry moves to the newest position.
    pub fn remember_recent(&mut self, path: &str) {
        self.recent_files.retain(|p| p != path);
        if self.recent_files.len() >= RECENT_LIMIT {
            self.recent_files.remove(0);
        }
        self.recent_files.push(path.to_string());
    }

    /// Keeps the newest of recent entries that name one file: two old places of a record can have
    /// become one ([`crate::storage::arrangement`]).
    fn recent_once(&mut self) {
        let mut at = 0;
        while at < self.recent_files.len() {
            if self.recent_files[at + 1..].contains(&self.recent_files[at]) {
                self.recent_files.remove(at);
            } else {
                at += 1;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowPlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl WindowPlacement {
    /// The saved bounds of a tool window while at least `visible` (width, height) of them lies
    /// on one of `screens` (x, y, width, height), all in physical pixels; `None` when a screen
    /// was taken away or rearranged and the window would open where it cannot be seen.
    pub fn on_screens(self, screens: &[[i32; 4]], visible: [i32; 2]) -> Option<Self> {
        let (x, y) = (i64::from(self.x), i64::from(self.y));
        let (right, bottom) = (x + i64::from(self.width), y + i64::from(self.height));
        screens.iter().any(|&[sx, sy, sw, sh]| {
            let (sx, sy) = (i64::from(sx), i64::from(sy));
            let w = right.min(sx + i64::from(sw)) - x.max(sx);
            let h = bottom.min(sy + i64::from(sh)) - y.max(sy);
            w >= i64::from(visible[0]) && h >= i64::from(visible[1])
        }).then_some(self)
    }

    /// A tool window of `size` placed inside the bottom right corner of the main window `main`
    /// (x, y, width, height), `inset` (right, bottom) in from its edges, then moved onto `area`
    /// (the work area of the main window's screen) as far as it fits, its top left corner first.
    /// A size larger than the work area is cut to it.
    pub fn main_corner(main: [i32; 4], area: Option<[i32; 4]>, size: [u32; 2], inset: [i32; 2]) -> Self {
        let size = area.map_or(size, |[.., aw, ah]| [size[0].min(aw.max(1) as u32), size[1].min(ah.max(1) as u32)]);
        let (w, h) = (i64::from(size[0]), i64::from(size[1]));
        let mut x = i64::from(main[0]) + i64::from(main[2]) - w - i64::from(inset[0]);
        let mut y = i64::from(main[1]) + i64::from(main[3]) - h - i64::from(inset[1]);
        if let Some([ax, ay, aw, ah]) = area {
            let (ax, ay) = (i64::from(ax), i64::from(ay));
            x = x.min(ax + i64::from(aw) - w).max(ax);
            y = y.min(ay + i64::from(ah) - h).max(ay);
        }
        let clamp = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        WindowPlacement { x: clamp(x), y: clamp(y), width: size[0], height: size[1], maximized: false }
    }

    /// Java `LizzieFrame.fitWindowBounds`: the bounds moved onto the work area (x, y, width,
    /// height) they overlap most, the nearest centre deciding a tie, and cut to it where larger,
    /// so the whole window, its buttons and its dialogs show. Without a work area they stay as
    /// they are. All in physical pixels.
    pub fn fit(self, areas: &[[i32; 4]]) -> Self {
        self.fit_onto(areas).0
    }

    /// [`Self::fit`], also naming the work area the bounds went onto: its index in `areas`, `None`
    /// without one. The screen of that work area is the one the window lies on, also where a
    /// corner reaches past it or another screen's area overlaps it.
    pub fn fit_onto(self, areas: &[[i32; 4]]) -> (Self, Option<usize>) {
        let (width, height) = (self.width.max(1), self.height.max(1));
        let (x, y) = (i64::from(self.x), i64::from(self.y));
        let (w, h) = (i64::from(width), i64::from(height));
        let target = areas.iter().enumerate().filter(|(_, a)| a[2] > 0 && a[3] > 0).min_by_key(|&(_, area)| {
            let [ax, ay, aw, ah] = area.map(i64::from);
            let across = ((x + w).min(ax + aw) - x.max(ax)).max(0);
            let down = ((y + h).min(ay + ah) - y.max(ay)).max(0);
            // Centres doubled, so they stay whole numbers.
            let (dx, dy) = (i128::from(2 * x + w - 2 * ax - aw), i128::from(2 * y + h - 2 * ay - ah));
            (std::cmp::Reverse(across * down), dx * dx + dy * dy)
        });
        let Some((index, &[ax, ay, aw, ah])) = target else {
            return (WindowPlacement { width, height, ..self }, None);
        };
        let (width, height) = (width.min(aw as u32), height.min(ah as u32));
        let (ax, ay) = (i64::from(ax), i64::from(ay));
        let x = x.min(ax + i64::from(aw) - i64::from(width)).max(ax);
        let y = y.min(ay + i64::from(ah) - i64::from(height)).max(ay);
        let clamp = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        (WindowPlacement { x: clamp(x), y: clamp(y), width, height, ..self }, Some(index))
    }
}

/// A tool window's bounds and column widths (Java `persistedUi.suggestions-list-position-7/9`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FramePlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub columns: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Persisted {
    pub last_folder: Option<String>,
    /// Where the picture chooser starts (Java `filesystem.last-image-folder`, else `last-folder`).
    pub last_image_folder: Option<String>,
    pub window: Option<WindowPlacement>,
    /// 独立选点列表 with 7 columns (no score) and with 9 columns (KataGo / Sai).
    pub suggestions_frame_7: Option<FramePlacement>,
    pub suggestions_frame_9: Option<FramePlacement>,
    /// Column widths of the main window's 选点列表 (`persistedUi.main-window-list`, the five
    /// shown columns).
    pub main_list_columns: Option<Vec<u32>>,
    /// 超级鹰眼's last placement (primary window only, like Java).
    pub hawkeye: Option<HawkeyePlacement>,
    pub bottom_toolbar: BottomToolbar,
    /// Independent boards use physical outer-window bounds (Java's four-element arrays).
    pub independent_main_board: Option<WindowPlacement>,
    pub independent_sub_board: Option<WindowPlacement>,
    /// 自动落子's sides and conditions: the 落子条件 a 分析模式 人机对局 starts with (Java keeps them
    /// in its toolbar's fields, `toolbar-parameter` 9–16).
    pub autoplay: AutoPlaySettings,
    /// Java toolbar-parameter's engine-match values (not the folder/start-number session fields).
    #[serde(serialize_with = "matches::serialize_toolbar", deserialize_with = "matches::deserialize_toolbar")]
    pub matches: crate::api::MatchSessionSettings,
    /// The 弈客 web window (`persistedUi.main-window-other` 1–4, default −5, 0, 1240×750).
    pub yike_browser: Option<WindowPlacement>,
    /// 独立棋局控制面板's bounds (physical pixels; Java `persistedUi.ctrl-position`, not imported).
    pub control_panel: Option<WindowPlacement>,
    /// GTP 控制台's bounds (physical pixels, the content's size; Java
    /// `persistedUi.gtp-console-position`, not imported).
    pub gtp_console: Option<WindowPlacement>,
    /// GTP 控制台 was shown when the application last closed and opens again at start (Java
    /// `persistedUi.gtp-console-opened`, not imported).
    pub gtp_console_open: bool,
    /// Where the 死活分析 panel's window last was (physical pixels). Its height follows its content.
    pub tsumego_panel: Option<WindowPlacement>,
}

/// File locations inside the storage roots ([`crate::storage`]): which files belong to the
/// configuration root and which to the local data root.
#[derive(Clone, Debug)]
pub struct Storage {
    /// 配置根: the settings and what belongs with them ([`Storage::in_config_root`]).
    pub config_dir: PathBuf,
    /// 本机数据根: everything else.
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub persist_file: PathBuf,
    pub logs_dir: PathBuf,
    /// 引擎与棋谱文件夹: the engine resources, the strength-estimate models and the automatically
    /// saved games. What is where in it: [`Storage::resources`].
    pub resources_dir: PathBuf,
    /// How that folder's location is decided ([`crate::storage::location`]).
    pub folder_place: FolderPlace,
    /// 存档与读档 slots (Java `save/`).
    pub save_dir: PathBuf,
    /// 棋盘同步工具(简易版)'s working directory: its own settings and its help documents.
    pub readboard_java_dir: PathBuf,
}

impl Storage {
    /// The files of the configuration root `config_dir` and the local data root `data_dir`, the
    /// resources directory being `resources/` in the local data root.
    pub fn in_dirs(config_dir: &Path, data_dir: &Path) -> Storage {
        Storage {
            config_dir: config_dir.to_path_buf(),
            data_dir: data_dir.to_path_buf(),
            config_file: config_dir.join("config.json"),
            persist_file: config_dir.join("persist.json"),
            logs_dir: data_dir.join("logs"),
            resources_dir: data_dir.join("resources"),
            folder_place: FolderPlace::Default,
            save_dir: data_dir.join("save"),
            readboard_java_dir: data_dir.join("readboard_java"),
        }
    }

    /// The default 引擎与棋谱文件夹, wherever the one in use is.
    pub fn default_resources(&self) -> PathBuf {
        self.data_dir.join("resources")
    }

    /// The 引擎与棋谱文件夹, for whoever makes files in it.
    pub fn folder(&self) -> crate::storage::location::Folder {
        crate::storage::location::Folder { place: self.folder_place, path: self.resources_dir.clone() }
    }

    /// The places in the 引擎与棋谱文件夹.
    pub fn resources(&self) -> ResourcesFolder<'_> {
        ResourcesFolder::new(&self.resources_dir)
    }

    /// The imported 开局库.
    pub fn opening_libraries_file(&self) -> PathBuf {
        self.config_dir.join("opening-libraries.json")
    }

    /// The releases 检查更新 accepted ([`crate::update::AcceptedReleases`]).
    pub fn update_releases_file(&self) -> PathBuf {
        self.data_dir.join("update-releases.json")
    }

    /// The SSH host keys file of this configuration root: in a normal installation the one the
    /// program uses ([`crate::storage::StorageRoots::known_hosts`]); in a portable `user-data/`
    /// one of an earlier version, taken in by [`crate::storage::StorageRoots::trusted_host_keys`].
    pub fn ssh_known_hosts_file(&self) -> PathBuf {
        self.config_dir.join("ssh-known-hosts.json")
    }

    /// Whether the entry `name` directly in the configuration root of a program on `platform`
    /// belongs there: the settings file and the persist file with their backups (`config.json.…`,
    /// `persist.json.…`), the files above, the credential storage of a normal installation
    /// (`secure-credentials/`, [`crate::storage::StorageRoots::credentials`]), the user's themes
    /// (`themes/`, `hidden-themes.json`, [`crate::appearance::themes_dir`]) and 落子声 copies
    /// (`sounds/`, [`crate::stone_sound::sounds_dir`]). Every other entry is local data. Names
    /// compare as the system's file names do ([`Platform::same_name`]): on Windows and macOS
    /// `Themes` is `themes`.
    pub fn in_config_root(name: &str, platform: Platform) -> bool {
        const NAMES: [&str; 8] = [
            "config.json",
            "persist.json",
            "opening-libraries.json",
            "themes",
            "hidden-themes.json",
            "sounds",
            "secure-credentials",
            "ssh-known-hosts.json",
        ];
        NAMES.iter().any(|known| platform.same_name(name, known))
            || ["config.json.", "persist.json."].iter().any(|prefix| platform.name_starts_with(name, prefix))
    }
}

/// The settings file as start-up found it ([`load_config`]).
pub struct LoadedConfig {
    /// The exact file we read, before startup normalizes paths, groups or legacy layouts.
    pub(crate) bytes: Option<Vec<u8>>,
    pub config: Config,
    pub file: SettingsFile,
    /// What became of a file that could not be used, for the log.
    pub notice: Option<crate::diagnostics::journal::Notice>,
    /// The layout state of a settings file written by an earlier version (no `layouts`), which
    /// the workbench upgrades: written in the new form with the next write of the settings.
    pub(crate) legacy: Option<crate::layout::LegacyConfig>,
}

/// What start-up found where the settings are kept.
pub enum SettingsFile {
    /// Nothing: a first run.
    Missing,
    /// The settings, read or rebuilt: saving replaces the file.
    Usable,
    /// A file that could neither be read nor kept as a backup. It still holds the user's
    /// settings, so nothing is written over it in this run; the text says what went wrong.
    LeftAsItIs(String),
}

/// Reads the settings file at start-up, paths into the resources directory `resources_dir` made
/// actual ([`resource_paths`]). Only when nothing is there is it a first run, which yields the
/// defaults. A file that is there but cannot be used is the user's settings all the same:
/// - content that is not settings is kept beside the file as `<name>.unreadable-backup` and the
///   file is rebuilt from the defaults (Java `Config.backupUnreadableConfig`, `Config.java`
///   :1568-1574);
/// - a file that cannot be read (a link whose file is away included), or whose content cannot
///   be kept, is left as it is.
pub fn load_config(path: &Path, resources_dir: &Path) -> LoadedConfig {
    use std::io::ErrorKind::NotFound;
    let left = |cause: String| LoadedConfig {
        config: Config::default(),
        notice: Some(crate::diagnostics::journal::Notice::SettingsUnreadable),
        file: SettingsFile::LeftAsItIs(cause),
        bytes: None,
        legacy: None,
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == NotFound => {
            return match path.symlink_metadata() {
                Err(e) if e.kind() == NotFound => {
                    LoadedConfig { config: Config::default(), file: SettingsFile::Missing, notice: None, legacy: None, bytes: None }
                }
                _ => left("it is a link to a file that was not there when the program started".into()),
            };
        }
        Err(e) => return left(format!("it could not be read when the program started ({})", e.kind())),
    };
    if let Ok(mut config) = serde_json::from_slice::<Config>(&bytes) {
        config.convert_resource_paths(resources_dir, PathForm::Actual);
        config.recent_once();
        config.engine.note_earlier_families();
        let legacy = serde_json::from_slice(&bytes).ok().and_then(|raw| crate::layout::LegacyConfig::read(&raw));
        return LoadedConfig { config, file: SettingsFile::Usable, notice: None, legacy, bytes: Some(bytes) };
    }
    match keep_unusable(path, &bytes) {
        Ok(_) => {
            let config = Config::default();
            // The content is safe in the backup. A failed rebuild loses nothing: the next save
            // writes the file.
            let bytes = write_json(path, &config).ok();
            let notice = crate::diagnostics::journal::Notice::SettingsBackup;
            LoadedConfig { config, file: SettingsFile::Usable, notice: Some(notice), legacy: None, bytes }
        }
        Err(e) => left(format!(
            "it did not hold settings and could not be kept as a backup when the program started ({})",
            e.kind()
        )),
    }
}

/// Keeps `bytes`, the content of the unusable settings or record file `path`, beside it under the first
/// free name of `<name>.unreadable-backup`, `<name>.unreadable-backup.1`, …: an earlier backup is
/// never replaced. On Unix the copy is for its owner only, as the settings may hold a credential.
pub(crate) fn keep_unusable(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let base = format!("{}.unreadable-backup", path.file_name().unwrap_or_default().to_string_lossy());
    let mut name = base.clone();
    let mut suffix = 0u32;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    loop {
        let backup = path.with_file_name(&name);
        match options.open(&backup) {
            Ok(mut file) => {
                return match file.write_all(bytes) {
                    Ok(()) => Ok(backup),
                    Err(e) => {
                        drop(file);
                        let _ = std::fs::remove_file(&backup);
                        Err(e)
                    }
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
                name = format!("{base}.{suffix}");
            }
            Err(e) => return Err(e),
        }
    }
}

/// Reads a JSON file that may be rebuilt: a missing or unreadable one yields defaults (Java
/// recovers its `persist` file the same way). The settings file is read with [`load_config`] and
/// written with [`save_config`].
pub fn load_json<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Writes through a staged file and rename so a crash never leaves a partial file.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    write_json(path, value).map(drop)
}

fn write_json(path: &Path, value: &impl Serialize) -> std::io::Result<Vec<u8>> {
    let bytes = serde_json::to_vec_pretty(value)?;
    write_atomic(path, &bytes)?;
    Ok(bytes)
}

/// Writes the settings file ([`save_json`]) with paths into the resources directory
/// `resources_dir` in their stored form ([`resource_paths`]); `config` itself keeps actual paths.
pub fn save_config(path: &Path, config: &Config, resources_dir: &Path) -> std::io::Result<()> {
    write_config(path, config, resources_dir).map(drop)
}

pub(crate) fn write_config(path: &Path, config: &Config, resources_dir: &Path) -> std::io::Result<Vec<u8>> {
    let mut stored = config.clone();
    stored.convert_resource_paths(resources_dir, PathForm::Stored);
    write_json(path, &stored)
}

/// Reads the window state ([`load_json`]), paths into the resources directory made actual as
/// [`load_config`] does.
pub fn load_persisted(storage: &Storage) -> Persisted {
    let mut persisted: Persisted = load_json(&storage.persist_file);
    persisted.convert_resource_paths(&storage.resources_dir, PathForm::Actual);
    persisted
}

/// Writes the window state ([`save_json`]) with paths into the resources directory in their stored
/// form; `persisted` itself keeps actual paths.
pub fn save_persisted(storage: &Storage, persisted: &Persisted) -> std::io::Result<()> {
    let mut stored = persisted.clone();
    stored.convert_resource_paths(&storage.resources_dir, PathForm::Stored);
    save_json(&storage.persist_file, &stored)
}

/// Rewrites the settings file at `path` so that its paths into the resources directory
/// `resources_dir` take the stored form ([`resource_paths`]), except paths naming `keep` (paths
/// relative to `resources_dir`, and what is below them; an empty one is `resources_dir` itself),
/// which take their actual form: they name those files where they are, wherever the settings file
/// goes. Only those strings change: everything else in the file, an earlier version's layout state
/// included, stays as it was written. A missing file, or one that is not settings, is left as it
/// is.
pub fn store_resource_paths(path: &Path, resources_dir: &Path, keep: &[PathBuf]) -> std::io::Result<()> {
    rewrite::<Config>(path, |config| {
        config.convert_resource_paths(resources_dir, PathForm::Actual);
        config.store_resource_paths_keeping(resources_dir, keep);
    })
}

/// [`rewritten`] for the file at `path`; a missing file is left alone.
pub(crate) fn rewrite<T: Clone + Serialize + for<'de> Deserialize<'de>>(path: &Path, change: impl FnOnce(&mut T)) -> std::io::Result<()> {
    let Some(bytes) = read_previous(path)? else { return Ok(()) };
    let changed = rewritten::<T>(&bytes, |value| {
        change(value);
        Ok(())
    })?;
    changed.map_or(Ok(()), |bytes| write_atomic(path, &bytes))
}

/// The settings or window-state file `bytes` with the strings `change` changes in it, everything
/// else as it was written; `None` when `change` changes none or `bytes` is not such a file.
pub(crate) fn rewritten<T: Clone + Serialize + for<'de> Deserialize<'de>>(
    bytes: &[u8],
    change: impl FnOnce(&mut T) -> std::io::Result<()>,
) -> std::io::Result<Option<Vec<u8>>> {
    let (Ok(mut raw), Ok(written)) = (serde_json::from_slice::<serde_json::Value>(bytes), serde_json::from_slice::<T>(bytes)) else {
        return Ok(None);
    };
    let mut changed = written.clone();
    change(&mut changed)?;
    let patched = patch_strings(&mut raw, &serde_json::to_value(&written)?, &serde_json::to_value(&changed)?);
    Ok(if patched { Some(serde_json::to_vec_pretty(&raw)?) } else { None })
}

/// Puts into `raw` each string or number where `after` differs from `before` (both of one shape),
/// when `raw` has one at that place; true when one changed.
fn patch_strings(raw: &mut serde_json::Value, before: &serde_json::Value, after: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (raw, before, after) {
        (Value::Object(raw), Value::Object(before), Value::Object(after)) => after.iter().fold(false, |changed, (key, after)| {
            match (raw.get_mut(key), before.get(key)) {
                (Some(raw), Some(before)) => patch_strings(raw, before, after) | changed,
                _ => changed,
            }
        }),
        (Value::Array(raw), Value::Array(before), Value::Array(after)) => raw
            .iter_mut()
            .zip(before.iter().zip(after))
            .fold(false, |changed, (raw, (before, after))| patch_strings(raw, before, after) | changed),
        (raw @ Value::String(_), Value::String(before), Value::String(after)) if before != after => {
            *raw = Value::String(after.clone());
            true
        }
        (raw @ Value::Number(_), Value::Number(before), Value::Number(after)) if before != after => {
            *raw = Value::Number(after.clone());
            true
        }
        _ => false,
    }
}

/// Replaces `path` with `bytes` as a record is saved ([`crate::formats::write_file_atomic`]),
/// creating its folder first: on Unix a new file is for its owner only and a replaced one keeps
/// its permission bits; on failure `path` is unchanged.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::formats::write_file_atomic(path, bytes)
}

/// What `path` holds before a change that may have to be undone ([`put_back`]): its bytes, or
/// `None` when it does not exist. A file that exists but cannot be read is an error: it could not
/// be put back, so it must not be replaced.
pub fn read_previous(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Undoes a write of `path` after the change it belonged to failed with `failure`: `path` gets
/// its [`read_previous`] content back (or is removed if it did not exist). Returns `failure`,
/// naming the file when putting it back failed too.
pub fn put_back(path: &Path, previous: Option<&[u8]>, failure: std::io::Error) -> std::io::Error {
    let restored = match previous {
        Some(bytes) => write_atomic(path, bytes),
        None => std::fs::remove_file(path),
    };
    match restored {
        Ok(()) => failure,
        Err(r) => std::io::Error::new(failure.kind(), format!("{failure}; putting {} back failed: {r}", path.display())),
    }
}

/// Writes `config` ([`save_config`]) and, if given, `persisted` as one change: when the second
/// write fails, the first file is put back as it was ([`put_back`]). An existing settings file
/// that cannot be read (and so could not be put back) is not replaced at all.
pub fn save_both(storage: &Storage, config: &Config, persisted: Option<&Persisted>) -> std::io::Result<()> {
    let previous = read_previous(&storage.config_file)?;
    write_both(storage, config, persisted, previous.as_deref()).map(drop)
}

/// Return the bytes already serialized for the successful write. Never re-read after
/// publishing: that could adopt a different window's later settings as our own.
pub(crate) fn write_both(storage: &Storage, config: &Config, persisted: Option<&Persisted>, previous: Option<&[u8]>) -> std::io::Result<Vec<u8>> {
    let bytes = write_config(&storage.config_file, config, &storage.resources_dir)?;
    if let Some(p) = persisted {
        if let Err(e) = save_persisted(storage, p) {
            return Err(put_back(&storage.config_file, previous, e));
        }
    }
    Ok(bytes)
}
