//! The 功能可用性表 ([`crate::availability`]) applied to the open record: what its 棋类 cannot
//! use is refused, and such a feature still running when the record became one of that 棋类 ends
//! the way it ends when it is closed or cannot go on.

use super::Workbench;
use crate::api::{Command, CommandResult};
use crate::availability::{self, Feature};

impl Workbench {
    /// Whether the open record's 棋类 cannot use `feature`.
    pub(super) fn feature_off(&self, feature: Feature) -> bool {
        availability::unavailable(self.doc.record.game_type(), feature).is_some()
    }

    /// The refusal of a command whose feature the open record's 棋类 cannot use.
    pub(super) fn availability_gate(&self, command: &Command) -> Option<CommandResult> {
        availability::refusal(self.doc.record.game_type(), command)
            .map(|message_key| CommandResult::Refused { message_key })
    }

    /// After another record was adopted, the open one changed its 棋类 or imported settings took
    /// over: 超级鹰眼 closes as its own toggle closes it, 终局点目 ends as its toggle ends it
    /// (analysis resumes if it ran before), AI 解说 closes as its window's close does, and Kata形势
    /// turns off as `.` turns it off (the remembered choice stays). 棋力评估's background
    /// calculation drops the record as it drops one it cannot prepare (`strength_observe`). The
    /// others are not running then: an AI 陪练 session ends before another record opens, 野狐 AI
    /// 直连 and 跑谱贡献 refuse other and new records while they run, a 弈客 or online follow ends
    /// at its next update on another record, and 征子 and 死活题 act once.
    pub(super) fn end_unavailable_features(&mut self) {
        if self.feature_off(Feature::Hawkeye) {
            if let Err(e) = self.hawkeye_close() {
                // The window closes all the same; only remembering that it is closed failed.
                self.config.hawkeye.show_frame = false;
                self.problem_mark = None;
                self.log(
                    true,
                    format!("Hawk Eye closed on a Gomoku record but not saved: {}", e.message),
                );
            }
        }
        if self.feature_off(Feature::FinalScore) {
            self.score_end();
        }
        if self.feature_off(Feature::AiCommentary) {
            self.commentary_close();
        }
        if self.feature_off(Feature::KataEstimate) {
            self.estimate_off();
        }
    }
}
