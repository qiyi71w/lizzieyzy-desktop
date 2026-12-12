//! 抓取死活题 (Java helper `CaptureTsumeGo1.2.jar`, `captureTsumeGo.CaptureTsumego`): three clicks on
//! a screen picture of a board mark its grid, and every intersection of the marked area is read as
//! empty, black or white from the picture's pixels.
//!
//! Coordinates are screen pixels of the picture. The steps:
//!
//! 1. the origin intersection `(0,0)`;
//! 2. the diagonal intersection of the first square: the grid spacing (a zero spacing cancels) and
//!    the corner of the board the problem sits in ([`direction`]);
//! 3. any point: the marked area runs from the origin to it, its spacing fitted to a whole number
//!    of squares ([`Selection::new`]); every move redraws it with the stones read so far.
//!
//! The stones are read by [`super::recognize`], against the board's own colour. Java's
//! arithmetic for the marked area is kept: `Math.round` rounds half up.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::recognize::{self, CalibrationGrid};
use crate::settings::CaptureSettings;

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

/// A captured problem as the helper reports it (`dx <direction> bw <w> bh <h>`, then one `#` row
/// per line): `stones` is row-major, 0 empty, 1 black, 2 white.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CapturedProblem {
    /// The board corner the problem is placed in: 1 upper left, 2 upper right, 3 lower left,
    /// 4 lower right.
    pub direction: u8,
    pub width: u16,
    pub height: u16,
    pub stones: Vec<u8>,
}

/// The marked area of step 3 and the stones read in it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CapturePreview {
    pub x_min: i32,
    pub y_min: i32,
    pub width: i32,
    pub height: i32,
    /// The fitted spacing of the squares.
    pub cell_width: f64,
    pub cell_height: f64,
    /// Squares across and down (`cols`, `rows`); the board has one more line each way.
    pub columns: i32,
    pub rows: i32,
    /// Row-major over `(columns + 1) * (rows + 1)` intersections: 0 empty, 1 black, 2 white.
    pub stones: Vec<u8>,
}

/// Java `Math.round(double)` (half up; NaN is 0).
fn round(x: f64) -> i64 {
    if x.is_nan() {
        0
    } else {
        (x + 0.5).floor() as i64
    }
}

/// Step 2's grid spacing from the origin and the clicked point; `None` (a zero spacing) cancels.
pub fn spacing(origin: (i32, i32), at: (i32, i32)) -> Option<(i32, i32)> {
    let gap = ((origin.0 - at.0).abs(), (origin.1 - at.1).abs());
    (gap.0 != 0 && gap.1 != 0).then_some(gap)
}

/// Step 2's corner: where the first square lies from the origin. Only called with a non-zero
/// [`spacing`], so the point is in one of the four quadrants.
pub fn direction(origin: (i32, i32), at: (i32, i32)) -> u8 {
    match (at.0 > origin.0, at.1 > origin.1) {
        (true, true) => 1,
        (false, true) => 2,
        (true, false) => 3,
        (false, false) => 4,
    }
}

/// Step 3's area from the origin to `cursor` with squares of about `gap`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    x_min: i32,
    y_min: i32,
    width: i32,
    height: i32,
    cell_width: f64,
    cell_height: f64,
    columns: i32,
    rows: i32,
}

impl Selection {
    /// `None` while the area is narrower than half a square either way (Java divides by zero
    /// there and reads nothing).
    pub fn new(origin: (i32, i32), gap: (i32, i32), cursor: (i32, i32)) -> Option<Selection> {
        let dx = (cursor.0 - origin.0).abs();
        let dy = (cursor.1 - origin.1).abs();
        let cell_width = f64::from(dx) / round(f64::from(dx) / f64::from(gap.0)) as f64;
        let cell_height = f64::from(dy) / round(f64::from(dy) / f64::from(gap.1)) as f64;
        if !(cell_width.is_finite() && cell_height.is_finite() && cell_width > 0.0 && cell_height > 0.0) {
            return None;
        }
        let (width, height) = (dx, dy);
        Some(Selection {
            x_min: origin.0.min(cursor.0),
            y_min: origin.1.min(cursor.1),
            width,
            height,
            cell_width,
            cell_height,
            columns: round(f64::from(width) / cell_width) as i32,
            rows: round(f64::from(height) / cell_height) as i32,
        })
    }

    pub fn board_width(&self) -> i32 {
        self.columns + 1
    }

    pub fn board_height(&self) -> i32 {
        self.rows + 1
    }

    /// The marked area as a grid: its intersections, from the origin's corner.
    pub fn grid(&self) -> CalibrationGrid {
        let lines = |n: i32| (n + 1).clamp(0, i32::from(u16::MAX)) as u16;
        CalibrationGrid {
            left: f64::from(self.x_min),
            top: f64::from(self.y_min),
            cell_width: self.cell_width,
            cell_height: self.cell_height,
            columns: lines(self.columns),
            rows: lines(self.rows),
        }
    }

    /// The stones of the area in `picture`, row-major.
    pub fn recognize(&self, picture: &Picture, settings: &CaptureSettings) -> Vec<u8> {
        recognize::recognize(picture, &self.grid(), settings)
    }

    pub fn preview(&self, picture: &Picture, settings: &CaptureSettings) -> CapturePreview {
        CapturePreview {
            x_min: self.x_min,
            y_min: self.y_min,
            width: self.width,
            height: self.height,
            cell_width: self.cell_width,
            cell_height: self.cell_height,
            columns: self.columns,
            rows: self.rows,
            stones: self.recognize(picture, settings),
        }
    }

    /// The finished capture (`close`): its size, the corner from step 2 and the stones.
    pub fn problem(&self, direction: u8, picture: &Picture, settings: &CaptureSettings) -> CapturedProblem {
        self.grid().problem(direction, picture, settings)
    }
}
