//! Reading a problem from a picture of a board, for 抓取死活题 and imported pictures alike.
//!
//! A [`CalibrationGrid`] says where the board's lines run in the picture. [`recognize`] reads each
//! intersection as empty, black or white against the board's own colour: the colour is taken from
//! the middle of the grid's squares (never covered by a stone nor crossed by a line), so light
//! wood, dark wood, dark interface themes and white or grey book scans all read the same way. A
//! stone is told by the ring around its centre, leaving out the centre (move numbers, triangles,
//! letters) and the line directions; on a board as light as the white stones (a book scan) a white
//! stone is a round outline with no lines inside it.
//!
//! [`detect_grid`] looks for a grid in a whole picture: the rows and columns where thin lines run,
//! their period and extent, and which sides end at a board edge. It finds nothing in a picture
//! without a regular grid, and the grid is then marked by hand.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::capture::{CapturedProblem, Picture};
use crate::settings::CaptureSettings;

/// Where a board's lines run in a picture: the first (upper-left) intersection, the spacing and
/// the number of lines each way. Intersection `(column, row)` is at
/// `(left + column * cell_width, top + row * cell_height)` in picture pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct CalibrationGrid {
    pub left: f64,
    pub top: f64,
    pub cell_width: f64,
    pub cell_height: f64,
    /// Lines across (intersections in a row).
    pub columns: u16,
    /// Lines down.
    pub rows: u16,
}

/// The most lines a calibrated grid may have each way (the largest board).
pub const MAX_GRID_LINES: u16 = 52;

impl CalibrationGrid {
    /// At least two lines each way, no more than a board has, and a finite positive spacing.
    pub fn is_valid(&self) -> bool {
        (2..=MAX_GRID_LINES).contains(&self.columns)
            && (2..=MAX_GRID_LINES).contains(&self.rows)
            && [self.left, self.top, self.cell_width, self.cell_height].iter().all(|v| v.is_finite())
            && self.cell_width > 0.0
            && self.cell_height > 0.0
    }

    fn at(&self, column: f64, row: f64) -> (f64, f64) {
        (self.left + column * self.cell_width, self.top + row * self.cell_height)
    }

    /// The finished calibration: the grid's size, the board corner the problem goes in (1 upper
    /// left, 2 upper right, 3 lower left, 4 lower right) and the stones read, every row of them.
    pub fn problem(&self, direction: u8, picture: &Picture, settings: &CaptureSettings) -> CapturedProblem {
        CapturedProblem {
            direction,
            width: self.columns,
            height: self.rows,
            stones: recognize(picture, self, settings),
        }
    }
}

/// A grid found in a picture, and the board corner its closed sides (board edges) point to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct DetectedGrid {
    pub grid: CalibrationGrid,
    pub direction: u8,
}

fn luma(r: i32, g: i32, b: i32) -> f64 {
    f64::from(299 * r + 587 * g + 114 * b) / 1000.0
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// The board's colour at the middle of the grid's squares.
#[derive(Clone, Copy, Debug)]
struct Background {
    rgb: [f64; 3],
    luma: f64,
    /// How much the board's colour varies inside a square (wood grain, scan and JPEG noise).
    noise: f64,
}

fn background(picture: &Picture, grid: &CalibrationGrid) -> Option<Background> {
    let cell = grid.cell_width.min(grid.cell_height);
    let radius = (cell * 0.12).max(1.0);
    let steps = (radius * 2.0).min(8.0).max(1.0) as i32;
    let mut patches: Vec<([f64; 3], f64, f64)> = Vec::new();
    for row in 0..grid.rows - 1 {
        for column in 0..grid.columns - 1 {
            let (cx, cy) = grid.at(f64::from(column) + 0.5, f64::from(row) + 0.5);
            let mut pixels: Vec<(f64, [f64; 3])> = Vec::new();
            for iy in -steps..=steps {
                for ix in -steps..=steps {
                    let (dx, dy) = (radius * f64::from(ix) / f64::from(steps), radius * f64::from(iy) / f64::from(steps));
                    if let Some((r, g, b)) = picture.sample((cx + dx).round() as i64, (cy + dy).round() as i64) {
                        pixels.push((luma(r, g, b), [f64::from(r), f64::from(g), f64::from(b)]));
                    }
                }
            }
            if pixels.is_empty() {
                continue;
            }
            pixels.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (l, rgb) = pixels[pixels.len() / 2];
            let mut deviations: Vec<f64> = pixels.iter().map(|p| (p.0 - l).abs()).collect();
            patches.push((rgb, l, median(&mut deviations)));
        }
    }
    if patches.is_empty() {
        return None;
    }
    patches.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (rgb, l, _) = patches[patches.len() / 2];
    let mut noise: Vec<f64> = patches.iter().map(|p| p.2).collect();
    Some(Background {
        rgb,
        luma: l,
        noise: median(&mut noise),
    })
}

/// The colour difference from the board that counts as a stone at the setting's sensitivity
/// (0–100): 50 at the default 50, 20 at the most sensitive, 80 at the least.
fn contrast(settings: &CaptureSettings) -> f64 {
    20.0 + f64::from(100 - settings.sensitivity.clamp(0, 100)) * 0.6
}

/// The stones at the grid's intersections, row-major: 0 empty, 1 black, 2 white. Points the
/// picture does not cover, and grids too fine to read (squares under 4 pixels), are empty.
/// Settings outside their ranges read as the nearest value in range.
pub fn recognize(picture: &Picture, grid: &CalibrationGrid, settings: &CaptureSettings) -> Vec<u8> {
    let settings = &settings.clamped();
    let count = usize::from(grid.columns) * usize::from(grid.rows);
    let cell = grid.cell_width.min(grid.cell_height);
    let readable = grid.columns >= 2 && grid.rows >= 2 && cell.is_finite() && cell >= 4.0;
    let Some(bg) = readable.then(|| background(picture, grid)).flatten() else {
        return vec![0; count];
    };
    let t = contrast(settings).max(bg.noise * 4.0);
    let mut stones = Vec::with_capacity(count);
    for row in 0..grid.rows {
        for column in 0..grid.columns {
            let (cx, cy) = grid.at(f64::from(column), f64::from(row));
            stones.push(classify(picture, cx, cy, cell, &bg, settings, t));
        }
    }
    stones
}

/// Angular bins around an intersection, for a stone's outline.
const BINS: usize = 24;

/// One intersection at picture `(cx, cy)` with squares of `cell` pixels; `t` is the colour
/// difference from the board that counts.
fn classify(picture: &Picture, cx: f64, cy: f64, cell: f64, bg: &Background, s: &CaptureSettings, t: f64) -> u8 {
    // Small squares are sampled every half pixel and their lines kept out by a narrower band, so
    // the ring around the point still holds enough samples to judge (at 8 pixels a square a
    // whole-pixel grid outside a 1.5-pixel band leaves four).
    let band = (cell * 0.09).max(1.0);
    let steps = (cell / 2.0).max(8.0).min(14.0) as i32;
    let reach = cell * 0.5;
    let white_min = 255 - s.white_offset;
    let distance = |r: i32, g: i32, b: i32| {
        let d = [f64::from(r) - bg.rgb[0], f64::from(g) - bg.rgb[1], f64::from(b) - bg.rgb[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    let (mut ring, mut dark, mut light) = (0u32, 0u32, 0u32);
    let mut ring_luma: Vec<f64> = Vec::new();
    let mut outline_seen = [false; BINS];
    let mut outline_hit = [false; BINS];
    // Right, down, left, up: samples on each arm and how many show a line.
    let mut arm_samples = [0u32; 4];
    let mut arm_lines = [0u32; 4];
    for iy in -steps..=steps {
        for ix in -steps..=steps {
            let (dx, dy) = (reach * f64::from(ix) / f64::from(steps), reach * f64::from(iy) / f64::from(steps));
            let Some((r, g, b)) = picture.sample((cx + dx).round() as i64, (cy + dy).round() as i64) else {
                continue;
            };
            let d = (dx * dx + dy * dy).sqrt() / cell;
            let y = luma(r, g, b);
            let differs = distance(r, g, b);
            if dx.abs() <= band || dy.abs() <= band {
                if (0.22..=0.42).contains(&d) {
                    let arm = match (dy.abs() <= band, dx > 0.0, dy > 0.0) {
                        (true, true, _) => 0,
                        (true, false, _) => 2,
                        (false, _, true) => 1,
                        (false, _, false) => 3,
                    };
                    arm_samples[arm] += 1;
                    if differs >= t * 0.6 {
                        arm_lines[arm] += 1;
                    }
                }
                continue;
            }
            if (0.16..=0.40).contains(&d) {
                ring += 1;
                ring_luma.push(y);
                let neutral = (r - g).abs().max((g - b).abs()).max((b - r).abs()) < s.gray_offset;
                if neutral && r.max(g).max(b) <= s.black_offset && y < bg.luma && differs >= t {
                    dark += 1;
                }
                if neutral && r.min(g).min(b) >= white_min && y >= bg.luma - t / 2.0 && differs >= t {
                    light += 1;
                }
            }
            if (0.34..=0.50).contains(&d) {
                // At least 25 degrees off the lines: a neighbouring stone's outline is further away.
                let angle = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                if (25.0..=65.0).contains(&angle.rem_euclid(90.0)) {
                    let bin = (angle / 360.0 * BINS as f64) as usize % BINS;
                    outline_seen[bin] = true;
                    if y <= bg.luma - t * 0.6 {
                        outline_hit[bin] = true;
                    }
                }
            }
        }
    }
    if ring < 8 {
        return 0;
    }
    let whole = i64::from(ring);
    if 100 * i64::from(dark) >= i64::from(s.black_percent) * whole {
        return 1;
    }
    if light > 0 && 100 * i64::from(light) >= i64::from(s.white_percent) * whole {
        return 2;
    }
    // A white stone as light as the board (a book scan): a round outline, no lines inside.
    let seen = outline_seen.iter().filter(|b| **b).count();
    let hits = outline_seen.iter().zip(&outline_hit).filter(|(s, h)| **s && **h).count();
    let lines = (0..4)
        .filter(|&a| arm_samples[a] >= 2 && f64::from(arm_lines[a]) >= f64::from(arm_samples[a]) * 0.6)
        .count();
    if seen >= 8 && hits * 10 >= seen * 7 && lines <= 1 && median(&mut ring_luma) >= bg.luma - t {
        return 2;
    }
    0
}

// ------------------------------------------------------------------------------ grid detection

/// The picture's brightness.
struct Luma {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Luma {
    fn new(picture: &Picture) -> Luma {
        let (width, height) = (picture.width as usize, picture.height as usize);
        let values = picture
            .rgba
            .chunks_exact(4)
            .take(width * height)
            .map(|p| luma(i32::from(p[0]), i32::from(p[1]), i32::from(p[2])) as f32)
            .collect();
        Luma { width, height, values }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        self.values[y * self.width + x]
    }
}

/// Horizontal lines are found down the rows, vertical ones along the columns.
#[derive(Clone, Copy, PartialEq)]
enum Axis {
    Rows,
    Columns,
}

/// Offset to either side of a line for its contrast: lines up to three pixels thick.
const SIDE: usize = 2;

/// The wider offset the grid's lines are also looked for at: lines up to seven pixels thick (a
/// board's thick edge on a screen at twice the scale).
const WIDE: usize = 4;

/// The longest period looked for, in pixels.
const MAX_PERIOD: usize = 800;

/// How strongly a thin line runs through each position along `axis`, averaged over `span`
/// across: dark lines (`dark`) or light ones. A line differs from both its sides; a step (the
/// picture's own border against the screen, a stone's edge) differs from one side only and
/// carries no line.
fn profile(l: &Luma, axis: Axis, span: (usize, usize), dark: bool) -> Vec<f64> {
    let (length, across) = match axis {
        Axis::Rows => (l.height, l.width),
        Axis::Columns => (l.width, l.height),
    };
    let (from, to) = (span.0.min(across), span.1.min(across));
    let mut out = vec![0.0; length];
    if to <= from || length <= 2 * SIDE {
        return out;
    }
    let stride = ((to - from) / 700).max(1);
    let at = |p: usize, q: usize| match axis {
        Axis::Rows => l.at(q, p),
        Axis::Columns => l.at(p, q),
    };
    for (p, slot) in out.iter_mut().enumerate().take(length - SIDE).skip(SIDE) {
        // Each offset where its samples lie in the picture: a line close to its border is still one.
        let offsets: &[usize] = if p >= WIDE && p + WIDE < length {
            &[SIDE, WIDE]
        } else {
            &[SIDE]
        };
        let (mut sum, mut n) = (0.0f64, 0u32);
        for q in (from..to).step_by(stride) {
            let here = at(p, q);
            let response = offsets
                .iter()
                .map(|&s| {
                    let (a, b) = (at(p - s, q), at(p + s, q));
                    if dark {
                        a.min(b) - here
                    } else {
                        here - a.max(b)
                    }
                })
                .fold(0.0, f32::max);
            sum += f64::from(response);
            n += 1;
        }
        *slot = sum / f64::from(n.max(1));
    }
    out
}

/// The profile's value at a fractional position.
fn value(profile: &[f64], p: f64) -> f64 {
    if p < 0.0 || p > (profile.len() - 1) as f64 {
        return 0.0;
    }
    let i = p.floor() as usize;
    let f = p - i as f64;
    let next = profile.get(i + 1).copied().unwrap_or(profile[i]);
    profile[i] * (1.0 - f) + next * f
}

/// The peak of a sampled curve around index `i`, to a fraction: `(position, height)`.
fn refine(curve: &[f64], i: usize) -> (f64, f64) {
    let b = curve[i];
    let a = if i > 0 { curve[i - 1] } else { b };
    let c = curve.get(i + 1).copied().unwrap_or(b);
    let bend = a - 2.0 * b + c;
    let shift = if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
    (i as f64 + shift, b)
}

/// The period of the lines in `profile` and how clearly they repeat (normalised autocorrelation).
/// The profile is smoothed first: thin lines on a fractional spacing fall on whole pixels a pixel
/// apart in turn, and their sharp peaks would only line up at twice the period.
fn period(profile: &[f64], min: usize) -> Option<(f64, f64)> {
    let n = profile.len();
    let max = (n / 2).min(MAX_PERIOD);
    if max <= min + 1 {
        return None;
    }
    const KERNEL: [f64; 5] = [1.0, 2.0, 3.0, 2.0, 1.0];
    let smooth: Vec<f64> = (0..n)
        .map(|i| (0..5).filter_map(|k| (i + k).checked_sub(2).and_then(|j| profile.get(j)).map(|v| v * KERNEL[k])).sum())
        .collect();
    let mean = smooth.iter().sum::<f64>() / n as f64;
    let centred: Vec<f64> = smooth.iter().map(|v| v - mean).collect();
    let energy: f64 = centred.iter().map(|v| v * v).sum();
    if energy <= 0.0 {
        return None;
    }
    let scores: Vec<f64> = (0..=max + 1)
        .map(|lag| {
            if lag + 1 < min {
                0.0
            } else {
                (0..n - lag).map(|i| centred[i] * centred[i + lag]).sum::<f64>() / energy
            }
        })
        .collect();
    let peak = |lag: usize| (min..=max).contains(&lag) && scores[lag] >= scores[lag - 1] && scores[lag] >= scores[lag + 1];
    let strongest = |lags: std::ops::RangeInclusive<usize>| lags.filter(|&lag| peak(lag)).max_by(|&a, &b| scores[a].total_cmp(&scores[b]));
    let mut best = strongest(min..=max)?;
    // A line pattern also repeats at twice and three times its period: take the shortest.
    for divisor in [3usize, 2] {
        let near = best / divisor;
        if let Some(lag) = strongest(near.saturating_sub(1)..=near + 1) {
            if scores[lag] >= scores[best] * 0.6 {
                best = lag;
                break;
            }
        }
    }
    Some(refine(&scores, best))
}

/// Lines along one axis: the first line of their longest run, the spacing and the count.
#[derive(Clone, Copy, Debug)]
struct Run {
    first: f64,
    spacing: f64,
    count: usize,
}

impl Run {
    fn last(&self) -> f64 {
        self.first + self.spacing * (self.count - 1) as f64
    }
}

/// The positions of period `spacing` in `profile` that carry a line, and the longest run of them
/// (through single missing lines, which stones may hide), fitted by least squares.
fn run(profile: &[f64], spacing: f64) -> Option<Run> {
    let n = profile.len() as f64;
    let positions = |phase: f64| (0..).map(move |k| phase + f64::from(k) * spacing).take_while(move |p| *p < n);
    let mut phase = 0.0;
    let mut best = f64::MIN;
    for i in 0..(spacing * 4.0) as usize {
        let f = i as f64 / 4.0;
        let total: f64 = positions(f).map(|p| value(profile, p)).sum();
        if total > best {
            best = total;
            phase = f;
        }
    }
    let window = (spacing / 4.0).max(1.0);
    let last = profile.len() - 1;
    let peaks: Vec<(f64, f64)> = positions(phase)
        .map(|at| {
            let lo = ((at - window).max(0.0) as usize).min(last);
            let hi = ((at + window) as usize).min(last).max(lo);
            let top = (lo..=hi).max_by(|&a, &b| profile[a].total_cmp(&profile[b])).unwrap_or(lo);
            refine(profile, top)
        })
        .collect();
    if peaks.len() < 3 {
        return None;
    }
    // The lines are measured against the strongest third of the positions that carry anything
    // like a line (a tenth of the strongest), not of all positions: a problem covering little of a
    // screen would otherwise be measured against the texture of the screen around it.
    let top = peaks.iter().map(|p| p.1).fold(0.0, f64::max);
    let mut strengths: Vec<f64> = peaks.iter().map(|p| p.1).filter(|s| *s >= top * 0.1).collect();
    strengths.sort_by(|a, b| b.total_cmp(a));
    let strong = &strengths[..strengths.len().div_ceil(3)];
    let reference = strong[strong.len() / 2];
    if reference <= 0.0 {
        return None;
    }
    let on: Vec<bool> = peaks.iter().map(|p| p.1 >= reference * 0.3).collect();
    let lit = |i: usize| on[i] || (i > 0 && i + 1 < on.len() && on[i - 1] && on[i + 1]);
    let mut longest: Option<(usize, usize)> = None;
    let mut start: Option<usize> = None;
    for i in 0..=on.len() {
        match (i < on.len() && lit(i), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if longest.is_none_or(|(a, b)| i - 1 - s > b - a) {
                    longest = Some((s, i - 1));
                }
                start = None;
            }
            _ => {}
        }
    }
    let (s, e) = longest?;
    let points: Vec<(f64, f64)> = (s..=e).filter(|&i| on[i]).map(|i| ((i - s) as f64, peaks[i].0)).collect();
    let count = points.len() as f64;
    let mk = points.iter().map(|p| p.0).sum::<f64>() / count;
    let mp = points.iter().map(|p| p.1).sum::<f64>() / count;
    let var: f64 = points.iter().map(|p| (p.0 - mk).powi(2)).sum();
    if var <= 0.0 {
        return None;
    }
    let slope = points.iter().map(|p| (p.0 - mk) * (p.1 - mp)).sum::<f64>() / var;
    let residual = (points.iter().map(|p| (p.1 - (mp + (p.0 - mk) * slope)).powi(2)).sum::<f64>() / count).sqrt();
    (slope > 0.0 && residual <= slope * 0.15).then_some(Run {
        first: mp - mk * slope,
        spacing: slope,
        count: e - s + 1,
    })
}

/// Lines along `axis` within `span` across: the polarity (dark or light lines) that repeats most
/// clearly, with its run. `known` keeps a polarity and spacing found before.
fn lines(l: &Luma, axis: Axis, span: (usize, usize), known: Option<(bool, f64)>) -> Option<(bool, Run)> {
    let mut found: Option<(f64, bool, Run)> = None;
    for dark in [true, false] {
        if known.is_some_and(|(d, _)| d != dark) {
            continue;
        }
        let p = profile(l, axis, span, dark);
        if p.iter().copied().fold(0.0, f64::max) < 4.0 {
            continue;
        }
        let (spacing, score) = match known {
            Some((_, spacing)) => (spacing, 1.0),
            None => match period(&p, 6) {
                Some(found) if found.1 >= 0.3 => found,
                _ => continue,
            },
        };
        if let Some(r) = run(&p, spacing) {
            if found.as_ref().is_none_or(|(s, _, _)| score > *s) {
                found = Some((score, dark, r));
            }
        }
    }
    found.map(|(_, dark, r)| (dark, r))
}

/// Finds a regular grid of thin lines in `picture`: where its lines start, their spacing and
/// count, and the corner its board edges point to. `None` without a clear grid of at least three
/// lines each way and near-square squares; the grid is then marked by hand.
pub fn detect_grid(picture: &Picture) -> Option<DetectedGrid> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    if w < 24 || h < 24 || picture.rgba.len() < w * h * 4 {
        return None;
    }
    let l = Luma::new(picture);
    // First across the whole picture, then each axis again within the other's extent.
    let (dark_rows, rows) = lines(&l, Axis::Rows, (0, w), None)?;
    let (dark_columns, columns) = lines(&l, Axis::Columns, (0, h), None)?;
    let extent = |r: &Run, limit: usize| {
        let margin = r.spacing * 0.3;
        ((r.first - margin).max(0.0) as usize, ((r.last() + margin).ceil() as usize).min(limit))
    };
    let (_, rows) = lines(&l, Axis::Rows, extent(&columns, w), Some((dark_rows, rows.spacing)))?;
    let (_, columns) = lines(&l, Axis::Columns, extent(&rows, h), Some((dark_columns, columns.spacing)))?;
    let usable = |r: &Run| (3..=usize::from(MAX_GRID_LINES)).contains(&r.count) && r.spacing >= 6.0;
    if !(0.75..=1.34).contains(&(columns.spacing / rows.spacing)) || !usable(&rows) || !usable(&columns) {
        return None;
    }
    let grid = CalibrationGrid {
        left: columns.first,
        top: rows.first,
        cell_width: columns.spacing,
        cell_height: rows.spacing,
        columns: columns.count as u16,
        rows: rows.count as u16,
    };
    Some(DetectedGrid {
        grid,
        direction: direction(board_edges(&l, &grid, dark_rows, dark_columns)),
    })
}

/// Which sides of `grid` are board edges (top, right, bottom, left): the lines crossing that side
/// stop at it while the picture goes on. A side whose lines run on past it, or that the picture
/// cuts off, is open.
fn board_edges(l: &Luma, grid: &CalibrationGrid, dark_rows: bool, dark_columns: bool) -> [bool; 4] {
    // A line's contrast at (x, y): a horizontal line's against the pixels above and below it, a
    // vertical line's against those beside it.
    let response = |x: f64, y: f64, horizontal: bool, dark: bool| -> Option<f64> {
        let (x, y, s) = (x.round() as i64, y.round() as i64, SIDE as i64);
        let (a, b) = if horizontal { ((x, y - s), (x, y + s)) } else { ((x - s, y), (x + s, y)) };
        let inside = |(x, y): (i64, i64)| x >= 0 && y >= 0 && (x as usize) < l.width && (y as usize) < l.height;
        if !inside(a) || !inside(b) {
            return None;
        }
        let at = |(x, y): (i64, i64)| l.at(x as usize, y as usize);
        let r = if dark { at(a) + at(b) - 2.0 * at((x, y)) } else { 2.0 * at((x, y)) - at(a) - at(b) };
        Some(f64::from(r.max(0.0)))
    };
    // Whether the lines crossing a side carry on past it: each crossing line's contrast (the
    // strongest within two pixels) just outside the side against just inside.
    let carries_on = |crossing: &[f64], outside: f64, inside: f64, vertical: bool, dark: bool| -> bool {
        let (mut lit, mut considered) = (0, 0);
        for &c in crossing {
            let strongest = |fixed: f64| {
                (-2..=2)
                    .filter_map(|o| {
                        let c = c + f64::from(o);
                        if vertical { response(c, fixed, false, dark) } else { response(fixed, c, true, dark) }
                    })
                    .reduce(f64::max)
            };
            let (Some(out), Some(within)) = (strongest(outside), strongest(inside)) else {
                return true;
            };
            if within < 6.0 {
                continue;
            }
            considered += 1;
            if out >= within * 0.35 {
                lit += 1;
            }
        }
        considered == 0 || lit * 2 >= considered
    };
    let xs: Vec<f64> = (0..grid.columns).map(|c| grid.left + f64::from(c) * grid.cell_width).collect();
    let ys: Vec<f64> = (0..grid.rows).map(|r| grid.top + f64::from(r) * grid.cell_height).collect();
    let right = grid.left + f64::from(grid.columns - 1) * grid.cell_width;
    let bottom = grid.top + f64::from(grid.rows - 1) * grid.cell_height;
    let (dy, dx) = (grid.cell_height * 0.45, grid.cell_width * 0.45);
    [
        !carries_on(&xs, grid.top - dy, grid.top + dy, true, dark_columns),
        !carries_on(&ys, right + dx, right - dx, false, dark_rows),
        !carries_on(&xs, bottom + dy, bottom - dy, true, dark_columns),
        !carries_on(&ys, grid.left - dx, grid.left + dx, false, dark_rows),
    ]
}

/// The board corner a problem with these board edges (top, right, bottom, left) sits in: two
/// edges meeting make a corner; one edge alone puts the problem at that side's first corner.
fn direction(edges: [bool; 4]) -> u8 {
    match edges {
        [true, _, _, true] => 1,
        [true, true, _, _] => 2,
        [_, _, true, true] => 3,
        [_, true, true, _] => 4,
        [false, true, false, false] => 2,
        [false, false, true, false] => 3,
        _ => 1,
    }
}
