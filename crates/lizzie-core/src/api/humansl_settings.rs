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
    /// The komi an even game would start with now: the even-game komi of the rules KataGo plays
    /// (`RulePreset.evenGameKomi`).
    pub even_komi: f64,
    /// The komi of a handicap game.
    pub handicap_komi: f64,
    /// The largest handicap the current board takes when a game starts on a new board:
    /// [`crate::humansl::handicap::max_handicap`].
    pub max_handicap: u8,
    /// How the rules the companion is asked under give White points for the handicap stones
    /// (KataGo `whiteHandicapBonus`), and the rules' name; `None` while those rules are not
    /// known yet (the foreground engine has not reported its own).
    pub handicap_bonus: Option<HandicapBonusView>,
    /// 引擎: the chosen engine entry's id; `None` follows the analysis engine, also when the
    /// chosen entry is no longer in the list.
    pub engine: Option<String>,
    /// The engine entries to choose from, in the list's order.
    pub engines: Vec<HumanSlEngineOption>,
    /// What following the analysis engine runs.
    pub follow: HumanSlEngineOption,
}

/// An engine AI 陪练 can be asked to run as its companion.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HumanSlEngineOption {
    /// The engine entry's id; empty for following the analysis engine.
    pub id: String,
    /// The entry's name; empty for following the analysis engine.
    pub name: String,
    /// It runs on another host (an SSH, 远程算力 or `ssh …` engine; for following, 精析设置's
    /// 远程引擎), where the HumanSL model is not: AI 陪练 cannot use it.
    pub remote: bool,
    /// The file name of the weights its command line names, when it names one.
    pub weight: Option<String>,
}

/// White's points for the handicap stones under the rules the companion is asked under.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct HandicapBonusView {
    /// The rules' caption key (`LizzieFrame.currentRules.*`, or a rule set's short name); `None`
    /// for rules with no name of their own.
    pub rules_key: Option<&'static str>,
    /// White's points by handicap, from none to [`crate::humansl::handicap::MAX_HANDICAP`] stones.
    pub points: Vec<u8>,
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
