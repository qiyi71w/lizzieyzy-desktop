//! Persisted HumanSL preferences, independently validated training-model availability and the
//! opponents to choose from.
use crate::humansl::{CoachGrade, CoachLevel, CoachLevelKind};
use crate::settings::HumanSlTrainingSettings;
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HumanSlSettingsView {
    pub model: HumanSlModelView,
    pub training: HumanSlTrainingSettings,
    pub advanced_visible: bool,
    /// The komi an even game on a new board would start with now: the even-game komi of its
    /// 陪练规则 (`RulePreset.evenGameKomi`).
    pub even_komi: f64,
    /// The komi of a handicap game.
    pub handicap_komi: f64,
    /// The largest handicap a new board of the record's size takes:
    /// [`crate::humansl::handicap::max_handicap`].
    pub max_handicap: u8,
    /// Komi for continuing the record, available when the cursor is at or beyond the first move.
    pub continuation_komi: Option<f64>,
    /// 陪练规则 as a game starting now on a new board would take them: the startup rules such a
    /// board sets KataGo back to (启动时自动应用), else the running engine's rules or their fallback.
    pub rules: HumanSlRulesView,
    /// Rules for continuing the record, including those a tsumego session will restore.
    pub current_rules: HumanSlRulesView,
    /// 引擎: the chosen engine entry's id; `None` follows the running engine, also when the
    /// chosen entry is no longer in the list.
    pub engine: Option<String>,
    /// The engine entries to choose from, in the list's order.
    pub engines: Vec<HumanSlEngineOption>,
    /// The entry following the running engine runs now: the running engine, else the default
    /// one; `None` without either.
    pub follow: Option<HumanSlEngineOption>,
}

/// An engine AI 陪练 can be asked to run as its companion.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HumanSlEngineOption {
    /// The engine entry's id.
    pub id: String,
    pub name: String,
    /// It runs on another host (an SSH, 远程算力 or `ssh …` engine), where the HumanSL model is
    /// not: AI 陪练 cannot use it.
    pub remote: bool,
    /// The file name of the weights its command line names, when it names one.
    pub weight: Option<String>,
}

/// 陪练规则 as the setup shows them, with what they give White for handicap stones.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HumanSlRulesView {
    /// Their caption key (`LizzieFrame.currentRules.*`, or a rule set's short name), as the board
    /// names the same rules.
    pub caption_key: &'static str,
    pub source: HumanSlRulesSource,
    /// White's 让子补偿 by handicap on a new board, from none to
    /// [`crate::humansl::handicap::MAX_HANDICAP`] stones.
    pub bonus: Vec<u8>,
    /// White's 让子补偿 for the record's handicap stones up to the current position, which a game
    /// from there keeps; `None` when the record has no handicap stones.
    pub record_bonus: Option<u32>,
}

/// Where 陪练规则 come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum HumanSlRulesSource {
    /// Rules of the record set aside for tsumego, subject to engine confirmation on return.
    Origin,
    /// The rules the running engine reported, as the board shows them.
    Engine,
    /// A new board sets a ready KataGo in the foreground back to KataGo's startup rules
    /// (启动时自动应用).
    NewBoardStartup,
    /// No engine reported rules yet: KataGo's startup rules (启动时自动应用).
    Startup,
    /// Neither: the 2027 Chinese rules.
    Default,
}

/// An opponent as the interface names it: by its Fox / Tygem rank ("野狐 3D"), then its KataGo
/// level ("3段", "强3段", "10级"); the rank table adds its real-world grade ("业余3段", "职业顶尖").
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CoachLevelView {
    pub level: CoachLevel,
    pub fox: &'static str,
    pub kind: CoachLevelKind,
    pub rank: u8,
    pub grade: CoachGrade,
    /// The number of an amateur grade, 0 for the others.
    pub grade_number: u8,
}

impl From<CoachLevel> for CoachLevelView {
    fn from(level: CoachLevel) -> Self {
        Self {
            level,
            fox: level.fox(),
            kind: level.kind(),
            rank: level.rank(),
            grade: level.grade(),
            grade_number: level.grade_number(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HumanSlModelView {
    pub status: HumanSlModelStatus,
    pub path: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
pub enum HumanSlModelStatus {
    Missing,
    Installed,
}
