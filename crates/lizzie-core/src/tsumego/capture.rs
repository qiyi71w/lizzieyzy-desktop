//! 抓取死活题 and the problem pictures (Java helper `CaptureTsumeGo1.2.jar`,
//! `captureTsumeGo.CaptureTsumego`): a picture of a board, and the problem read from the grid
//! calibrated on it ([`super::recognize::CalibrationGrid::problem`]), which enters 死活分析.

use crate::record::BoardSize;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A picture of a board (a screen capture or an imported image): `width * height` pixels, 4
/// bytes each (R, G, B, unused), row-major.
pub struct Picture<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

impl Picture<'_> {
    /// The pixel at `(x, y)`, `None` outside the picture.
    pub fn sample(&self, x: i64, y: i64) -> Option<(i32, i32, i32)> {
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let px = self.rgba.get(i..i + 3)?;
        Some((i32::from(px[0]), i32::from(px[1]), i32::from(px[2])))
    }
}

/// A calibrated grid, in row-major order (0 empty, 1 black, 2 white).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CapturedProblem {
    /// The board on which the grid was located.
    pub size: BoardSize,
    /// All four edges were observed on this grid, independently of the current board size.
    pub whole_board: bool,
    /// Zero-based column of the first visible intersection, if known.
    pub x: Option<u16>,
    /// Zero-based row of the first visible intersection, if known.
    pub y: Option<u16>,
    pub width: u16,
    pub height: u16,
    pub stones: Vec<u8>,
}
