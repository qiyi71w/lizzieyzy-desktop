use crate::record::GomokuRule;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::openings::{OpeningFault, OpeningPlace, OpeningProblem};

/// 综合设置 > 对局与操作 > 开局库.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, TS)]
#[serde(tag = "type")]
pub enum OpeningLibraryCommand {
    /// 导入…: the file `file_name` holds (`.sgf`: SGF, anything else: KataGomo's text format).
    /// `rule` is the 五子棋规则 the user chose, used when the file names none. Answers `Done`
    /// once imported, `OpeningLibraryNeedsRule` when the file names no rule and `rule` is
    /// `None`, `OpeningLibraryRejected` with the first problem otherwise; a rejected file
    /// changes nothing.
    Import { file_name: String, bytes: Vec<u8>, rule: Option<GomokuRule> },
    /// 删除 an imported library; the built-in one is refused.
    Delete { id: String },
}

/// One library of 综合设置's 开局库 table: the built-in one first, then the imported ones in the
/// order they were imported. `file` is the imported file's name.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct OpeningLibraryView {
    pub id: String,
    pub name: String,
    pub rule: GomokuRule,
    pub count: u32,
    pub builtin: bool,
    pub file: Option<String>,
}
