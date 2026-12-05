//! What a 智子 weight is for (its 适用范围 in 智子模型): the game, 五子棋规则 and board sizes of the
//! weights this program knows by name. The service's list decides which weights exist; a weight
//! not named here is not checked.
use crate::engine::dialect::EngineCategory;
use crate::record::{BoardSize, GameRecord, GomokuRule};

/// The records a known weight analyses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeightScope {
    /// Its 引擎类别: a 智子 entry with this weight starts in it.
    pub category: EngineCategory,
    /// The one 五子棋规则 it plays, or every rule of its category.
    pub rule: Option<GomokuRule>,
    /// The square board sizes (lines, inclusive) it plays, or every size.
    pub lines: Option<(u16, u16)>,
}

const fn scope(category: EngineCategory, rule: Option<GomokuRule>, lines: Option<(u16, u16)>) -> WeightScope {
    WeightScope { category, rule, lines }
}

const GO: WeightScope = scope(EngineCategory::Go, None, None);

/// The weights known by name, in the service's spelling (compared without case).
pub const WEIGHT_SCOPES: [(&str, WeightScope); 14] = [
    ("renju", scope(EngineCategory::Gomoku, Some(GomokuRule::Renju), Some((15, 15)))),
    ("freestyle", scope(EngineCategory::Gomoku, Some(GomokuRule::Freestyle), Some((15, 15)))),
    ("standard", scope(EngineCategory::Gomoku, Some(GomokuRule::Standard), Some((15, 15)))),
    ("bigboard", scope(EngineCategory::Gomoku, None, Some((16, 20)))),
    ("caro", scope(EngineCategory::Caro, None, Some((15, 20)))),
    // KataGo weights: the built-in list and those the service has retired.
    ("20b", GO),
    ("10b384t", GO),
    ("10b512t", GO),
    ("11b768t", GO),
    ("18bnbt", GO),
    ("28bnbt", GO),
    ("fdx", GO),
    ("40b", GO),
    ("60b", GO),
];

/// The scope of weight `name`, `None` for a weight this program does not know.
pub fn weight_scope(name: &str) -> Option<WeightScope> {
    let name = name.trim();
    WEIGHT_SCOPES.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, scope)| *scope)
}

/// The Gomoku weights the 智子 service starts (`--engine-type gomoku`) though its list of models
/// (`query-server`) does not name them, as measured against the real service (serverVersion
/// 8.0.1, December 2026): `renju`, `freestyle` and `standard` start and analyse with a draw rate;
/// `bigboard` and `caro` answer `err:no_weight_file`. 智子模型 offers these besides the service's
/// list and a launch keeps them; any other weight counts only when the service lists it.
pub const UNLISTED_SERVICE_WEIGHTS: &[&str] = &["renju", "freestyle", "standard"];

/// The weight of [`UNLISTED_SERVICE_WEIGHTS`] that `name` names, in its spelling there; `None`
/// for any other weight.
pub fn unlisted_service_weight(name: &str) -> Option<&'static str> {
    let name = name.trim();
    UNLISTED_SERVICE_WEIGHTS.iter().copied().find(|known| known.eq_ignore_ascii_case(name))
}

impl WeightScope {
    /// Whether it analyses `record`: the record needs its category, has its rule and is a board
    /// of its sizes.
    pub fn fits(&self, record: &GameRecord) -> bool {
        self.category == EngineCategory::of_record(record)
            && self.rule.is_none_or(|rule| rule == record.gomoku_rule())
            && self.lines.is_none_or(|lines| self.admits(lines, record.size))
    }

    fn admits(&self, (low, high): (u16, u16), size: BoardSize) -> bool {
        size.width == size.height && (low..=high).contains(&size.width)
    }

    /// The board size of an entry with this weight chosen while a `size` record is open: that
    /// size when the weight plays it, else its smallest size.
    pub fn board(&self, size: BoardSize) -> BoardSize {
        match self.lines {
            Some(lines) if !self.admits(lines, size) => BoardSize { width: lines.0, height: lines.0 },
            _ => size,
        }
    }
}
