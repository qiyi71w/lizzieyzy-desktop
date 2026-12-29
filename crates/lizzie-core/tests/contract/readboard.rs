//! Contract types of board synchronization (see `../contract.rs`).

use lizzie_core::api::*;
use lizzie_core::readboard::logging::{LoggingStatus, Persistence, Presentation};
use lizzie_core::readboard::HelperKind;
use ts_rs::Config;

pub fn decls(cfg: &Config) -> Vec<String> {
    crate::decls![cfg; ReadBoardCommand, CaptureAction, lizzie_core::settings::CaptureConsent,
        lizzie_core::settings::BoardCaptureSettings, CaptureState, CaptureRange, CaptureStats, CaptureView,
        PonderingNoticeDecision, HelperKind, ReadBoardView, FloatBoardView, FloatSceneView,
        ReadBoardNotice, HelperLoggingView, LoggingStatus, Persistence, Presentation]
}
