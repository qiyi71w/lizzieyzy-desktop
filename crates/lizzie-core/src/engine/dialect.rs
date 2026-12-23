//! 引擎方言 by 引擎类别: what the engine session says to an engine of each category and how it
//! reads what the engine reports. The session asks these questions and holds no game knowledge
//! of its own; the command-set dialects of Go engines ([`super::gtp::Dialect`]: KataGo, the
//! Leela family) stay as they are, and a Go engine is spoken to exactly as before.
//!
//! KataGomo's builds speak KataGo's GTP with a different game behind it (source read:
//! `hzyhhzy/KataGomo`, branch `Gom2026` at `9e65ca4124fe9d53be233fd41a94f7619b831497`, branch
//! `Caro2024` at `96e0bca2619566736b68251257d7999b33fa1dd9`):
//! - `kata-get-rules` answers `{"basicrule":…,"vcnrule":…,"firstpasswin":…,"maxmoves":…}`
//!   (Gom2026) or the same with `sixwinrule` in place of `basicrule` (Caro2024);
//! - `freestyle`, `standard` and `renju` change only the basic rule (Gom2026); the VCN rule,
//!   `mm` and `fpw` the user set in the GTP console stay. `kata-set-rules` replaces every field
//!   with its default, so it is never sent to such an engine;
//! - `komi` sets the draw utility for White (−10…+10, divided by 10): the session's 和棋归属;
//! - `kata-analyze` reports the draw rate (0–100) as `scoreMean` and `scoreLead` and refuses
//!   `ownership`, `movesOwnership` and `rootInfo` arguments;
//! - the analysis engine (`analysis` subcommand) reads `rules` with `Rules::tryParseRules`: a JSON
//!   object of rule fields (an unknown field is refused) and no `komi`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ts_rs::TS;

use crate::record::{GameRecord, GameType, GomokuRule};

/// 引擎类别 of an engine entry: the game its engine plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub enum EngineCategory {
    /// Go: KataGo, the Leela family and every other GTP engine.
    #[default]
    Go,
    /// Gomoku (KataGomo `Gom2026`): Freestyle, Standard and Renju.
    Gomoku,
    /// Caro (KataGomo `Caro2024`).
    Caro,
}

/// Where an entry's 引擎类别 came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum CategorySource {
    /// The user chose it; the engine's report never replaces it.
    User,
    /// The engine's `kata-get-rules` answer has `sixwinrule`.
    Sixwinrule,
    /// The engine's `kata-get-rules` answer has `basicrule`.
    Basicrule,
    /// The engine reported neither field, or no rules at all (Leela Zero and similar).
    Rules,
    /// The 智子模型 chosen in 远程算力: a 智子 entry plays its weight's game (the open record's
    /// for a weight this program does not know). The next choice there replaces it.
    Weight,
}

impl CategorySource {
    /// 自动识别: the engine's own report, which each start renews. The user's choice and a 智子
    /// weight's game are not replaced by it.
    pub fn is_reported(self) -> bool {
        matches!(self, CategorySource::Sixwinrule | CategorySource::Basicrule | CategorySource::Rules)
    }
}

/// An entry's 引擎类别 and its source. An entry without one has not been identified yet: its
/// engine is spoken to as a Go engine until its first start identifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CategoryChoice {
    pub category: EngineCategory,
    pub source: CategorySource,
}

impl CategoryChoice {
    /// The category a `kata-get-rules` answer reports: `sixwinrule` is Caro (it wins when both
    /// fields appear), else `basicrule` is Gomoku, else Go. `None` when the answer is no JSON
    /// object (no rules were reported).
    pub fn detect(answer: &str) -> Option<CategoryChoice> {
        let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(answer.trim()) else {
            return None;
        };
        let (category, source) = if fields.contains_key("sixwinrule") {
            (EngineCategory::Caro, CategorySource::Sixwinrule)
        } else if fields.contains_key("basicrule") {
            (EngineCategory::Gomoku, CategorySource::Basicrule)
        } else {
            (EngineCategory::Go, CategorySource::Rules)
        };
        Some(CategoryChoice { category, source })
    }

    /// The category of an engine that reports no rules: a Go engine.
    pub const UNREPORTED: CategoryChoice = CategoryChoice { category: EngineCategory::Go, source: CategorySource::Rules };
}

impl EngineCategory {
    /// The width and height an entry of this category has unless the user chose another size.
    pub fn default_board(self) -> u16 {
        match self {
            EngineCategory::Go => 19,
            EngineCategory::Gomoku | EngineCategory::Caro => 15,
        }
    }

    /// The category a record needs (棋谱所需类别): Go for a Go record, Caro for a Caro record,
    /// Gomoku for any other Gomoku record.
    pub fn of_record(record: &GameRecord) -> EngineCategory {
        match (record.game_type(), record.gomoku_rule()) {
            (GameType::Go, _) => EngineCategory::Go,
            (GameType::Gomoku, GomokuRule::Caro) => EngineCategory::Caro,
            (GameType::Gomoku, _) => EngineCategory::Gomoku,
        }
    }

    /// Spoken to as a Go engine: KataGo rules (`kata-set-rules`), komi, ownership, score
    /// fields as points and capabilities judged by the KataGo version.
    pub fn is_go(self) -> bool {
        self == EngineCategory::Go
    }

    /// The command that gives the engine `record`'s rule: a Gomoku engine takes the basic rule
    /// of a Freestyle, Standard or Renju record. A Caro engine takes none (its rule is built in),
    /// and a Go engine takes KataGo rules instead.
    pub fn rule_command(self, record: &GameRecord) -> Option<&'static str> {
        if self != EngineCategory::Gomoku || record.game_type() != GameType::Gomoku {
            return None;
        }
        match record.gomoku_rule() {
            GomokuRule::Freestyle => Some("freestyle"),
            GomokuRule::Standard => Some("standard"),
            GomokuRule::Renju => Some("renju"),
            GomokuRule::Caro => None,
        }
    }

    /// What the `komi` channel carries for a record of `game`: the 和棋归属 for a Gomoku record
    /// or a Gomoku / Caro engine, the record's komi otherwise. A Gomoku record never sends a Go
    /// komi.
    pub fn komi(self, game: GameType, komi: f64, draw_bias: i8) -> KomiChannel {
        if self.is_go() && game == GameType::Go {
            KomiChannel::Komi(komi)
        } else {
            KomiChannel::DrawBias(draw_bias)
        }
    }
}

/// The order of the engine list's groups: every 引擎类别 once. A stored or requested list that
/// repeats or misses some keeps the first of each and ends with the missing ones; anything else
/// reads as the usual order (Go, Gomoku, Caro).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct CategoryOrder([EngineCategory; 3]);

impl Default for CategoryOrder {
    fn default() -> Self {
        CategoryOrder([EngineCategory::Go, EngineCategory::Gomoku, EngineCategory::Caro])
    }
}

impl CategoryOrder {
    pub fn new(wanted: &[EngineCategory]) -> Self {
        let mut order = CategoryOrder::default();
        order.0.sort_by_key(|c| wanted.iter().position(|w| w == c).unwrap_or(wanted.len()));
        order
    }

    /// The place of `category`'s group in the list.
    pub fn rank(self, category: EngineCategory) -> usize {
        self.0.iter().position(|&c| c == category).unwrap_or(self.0.len())
    }
}

impl<'de> Deserialize<'de> for CategoryOrder {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let stored = Value::deserialize(d)?;
        let wanted: Vec<EngineCategory> =
            stored.as_array().into_iter().flatten().filter_map(|c| EngineCategory::deserialize(c).ok()).collect();
        Ok(CategoryOrder::new(&wanted))
    }
}

/// A value of the `komi` command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KomiChannel {
    /// A Go komi, written as Java writes a double ([`super::runtime::komi_text`]).
    Komi(f64),
    /// The 和棋归属 (−10…+10), written as the whole number it is.
    DrawBias(i8),
}

impl KomiChannel {
    /// The `komi` command's argument.
    pub fn text(self) -> String {
        match self {
            KomiChannel::Komi(komi) => super::runtime::komi_text(komi),
            KomiChannel::DrawBias(bias) => bias.to_string(),
        }
    }

    /// Its value, for telling whether the engine already holds it.
    pub fn value(self) -> f64 {
        match self {
            KomiChannel::Komi(komi) => komi,
            KomiChannel::DrawBias(bias) => f64::from(bias),
        }
    }
}

/// The 五子棋规则 of a basic rule as a Gomoku engine names it: `kata-get-rules`'s `basicrule`
/// (`FREESTYLE`, `STANDARD`, `RENJU`) or the basic-rule command (`freestyle`, …).
pub fn basic_rule(name: &str) -> Option<GomokuRule> {
    match name.to_ascii_lowercase().as_str() {
        "freestyle" => Some(GomokuRule::Freestyle),
        "standard" => Some(GomokuRule::Standard),
        "renju" => Some(GomokuRule::Renju),
        _ => None,
    }
}

/// The basic rule a `kata-get-rules` answer reports (Gom2026's `basicrule`).
pub fn reported_basic_rule(answer: &str) -> Option<GomokuRule> {
    let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(answer.trim()) else {
        return None;
    };
    fields.get("basicrule")?.as_str().and_then(basic_rule)
}

/// The `rules` of an analysis engine query for `record` when it is a Gomoku record, in the form
/// KataGomo's `Rules::tryParseRules` reads: the basic rule as `kata-get-rules` writes it
/// (`FREESTYLE`, `STANDARD`, `RENJU`), or Caro2024's default six-in-a-row rule. Such a query has no
/// `komi`. `None` for a Go record, whose query is KataGo's.
pub fn analysis_rules(record: &GameRecord) -> Option<Value> {
    if record.game_type() != GameType::Gomoku {
        return None;
    }
    Some(match record.gomoku_rule() {
        GomokuRule::Freestyle => json!({ "basicrule": "FREESTYLE" }),
        GomokuRule::Standard => json!({ "basicrule": "STANDARD" }),
        GomokuRule::Renju => json!({ "basicrule": "RENJU" }),
        GomokuRule::Caro => json!({ "sixwinrule": "SIXWINRULE_ALWAYS" }),
    })
}
