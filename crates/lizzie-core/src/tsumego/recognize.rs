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
//! [`detect_grid`] looks for a grid in a whole picture, which may be a screen full of other things:
//! it takes the places where long thin lines cross one another, finds the lines' period and extent
//! in each, and keeps the rows and columns that lines really join, so neither things standing in
//! rows (desktop icons) nor a window's own border count as a board. It finds nothing in a picture
//! without a regular grid, and the grid is then marked by hand.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::capture::{CapturedProblem, Picture};
use crate::record::BoardSize;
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

    /// Read the final grid and locate its first crossing independently along each board axis.
    pub fn problem(&self, size: BoardSize, picture: &Picture, settings: &CaptureSettings) -> CapturedProblem {
        let stones = recognize(picture, self, settings);
        let horizontal = self.margins(picture, Axis::Rows, &stones);
        let vertical = self.margins(picture, Axis::Columns, &stones);
        // Only a grid bounded by all four board edges supplies its own dimensions.
        let whole_board = horizontal.is_full() && vertical.is_full();
        let size = if whole_board {
            BoardSize { width: self.columns, height: self.rows }
        } else {
            size
        };
        CapturedProblem {
            size,
            whole_board,
            x: horizontal.offset(size.width, self.columns),
            y: vertical.offset(size.height, self.rows),
            width: self.columns,
            height: self.rows,
            stones,
        }
    }

    /// Along a row look for the left and right edges; along a column, the top and bottom.
    fn margins(&self, picture: &Picture, axis: Axis, stones: &[u8]) -> Margins {
        // A pale grid must still stand out more than the permitted change in its background.
        const MIN_LINE: f64 = 32.0;
        let (along, across, count, crossings, step, spacing) = match axis {
            Axis::Rows => (self.left, self.top, self.columns, self.rows, self.cell_width, self.cell_height),
            Axis::Columns => (self.top, self.left, self.rows, self.columns, self.cell_height, self.cell_width),
        };
        if !self.is_valid() || step.min(spacing) < 4.0 {
            return Margins::default();
        }
        let transverse = if axis == Axis::Rows { Axis::Columns } else { Axis::Rows };
        let edge = |start: f64, outward: f64| {
            for distance in 0..=MAX_GRID_LINES - count {
                let end = start + outward * f64::from(distance);
                let position = |distance: f64| (along + (end + outward * distance) * step).round();
                let probes = [0.19, 0.23, 0.32, 0.41].map(|d| (position(-d), position(d)));
                let (mut stopped, mut connected, mut votes) = (0, 0, 0);
                let mut covered = 0;
                for i in 0..crossings {
                    let crossing = (across + f64::from(i) * spacing).round();
                    let probe = |at| line_sample(picture, axis, at, crossing, spacing);
                    let (mut ends, mut continues) = (0, 0);
                    let mut previous = None;
                    for (inner, outer) in probes {
                        // At small spacings two distances may land on the same outside pixel.
                        if previous == Some(outer) {
                            continue;
                        }
                        let (Some((inside, ground)), Some((outside, margin))) = (probe(inner), probe(outer)) else {
                            continue;
                        };
                        if inside < MIN_LINE || (ground - margin).abs() > 32.0 {
                            continue;
                        }
                        previous = Some(outer);
                        if outside < inside * 0.4 {
                            ends += 1;
                        } else {
                            continues += 1;
                        }
                    }
                    // A line that runs into a crop or obstruction can disagree with itself.
                    // A short stub on a same-colour surround can end before the first
                    // margin sample. It contradicts an edge but cannot prove another line.
                    let stub = |pixels: f64| {
                        let d = pixels / step;
                        let (Some((inside, a)), Some((outside, b))) = (probe(position(-d)), probe(position(d))) else {
                            return false;
                        };
                        inside >= MIN_LINE && (a - b).abs() <= 32.0 && outside >= inside * 0.4
                    };
                    if ends >= 2 && continues == 0 && !stub(1.0) && !stub(2.0) && !stub(3.0) {
                        stopped += 1;
                        votes += 1;
                    } else if continues >= 2 && ends == 0 {
                        if probe(position(0.7)).is_some_and(|(contrast, _)| contrast >= MIN_LINE) {
                            connected += 1;
                        }
                        votes += 1;
                    } else if distance == 0 {
                        let (x, y) = match axis {
                            Axis::Rows => (start as u16, i),
                            Axis::Columns => (i, start as u16),
                        };
                        if stones[usize::from(y * self.columns + x)] != 0 {
                            covered += 1;
                        }
                    }
                }
                // Two stops suffice only if every other crossing is obscured by a stone.
                // Missing samples or blanked-out lines are not evidence of a board edge.
                let all_visible_stop = stopped == 2 && stopped + covered == crossings;
                if all_visible_stop || (votes >= 3 && stopped * 5 > votes * 4) {
                    return Some(distance);
                }
                // Step beyond the selection only across a connected grid. Look for the
                // next perpendicular line between crossings, away from the junctions.
                if votes < 3 || connected * 5 <= votes * 4 {
                    break;
                }
                let next = position(1.0);
                let joined = (0..crossings - 1).filter(|&i| {
                    let middle = (across + (f64::from(i) + 0.5) * spacing).round();
                    line_sample(picture, transverse, middle, next, step).is_some_and(|(contrast, _)| contrast >= MIN_LINE)
                }).take(2).count();
                if joined < 2 {
                    break;
                }
            }
            None
        };
        Margins { near: edge(0.0, -1.0), far: edge(f64::from(count - 1), 1.0) }
    }
}

/// Numbers of unselected lines between the final grid and each visible board edge.
#[derive(Default)]
struct Margins {
    near: Option<u16>,
    far: Option<u16>,
}

impl Margins {
    fn is_full(&self) -> bool {
        self.near == Some(0) && self.far == Some(0)
    }

    fn offset(&self, extent: u16, count: u16) -> Option<u16> {
        let room = extent.checked_sub(count)?;
        match (self.near, self.far) {
            _ if room == 0 => Some(0),
            (Some(n), None) if n <= room => Some(n),
            (None, Some(f)) => room.checked_sub(f),
            (Some(n), Some(f)) if n + f == room => Some(n),
            _ => None,
        }
    }
}

/// Local contrast and ground brightness across a dark or light line. Missing pixels and
/// mismatched flanks (e.g. the edge of a stone) cannot establish that a line has stopped.
fn line_sample(picture: &Picture, axis: Axis, at: f64, crossing: f64, spacing: f64) -> Option<(f64, f64)> {
    let sample = |offset: f64| {
        let across = crossing + offset;
        let (x, y) = match axis {
            Axis::Rows => (at, across),
            Axis::Columns => (across, at),
        };
        let (r, g, b) = picture.sample(x as i64, y as i64)?;
        Some(luma(r, g, b))
    };
    let flank = (spacing * 0.17).round();
    let (a, b) = (sample(-flank)?, sample(flank)?);
    if (a - b).abs() > 32.0 {
        return None;
    }
    let ground = (a + b) * 0.5;
    let mut strength = (sample(0.0)? - ground).abs();
    let drift = (spacing * 0.03).round().clamp(1.0, 2.0);
    for offset in [-drift, drift] {
        strength = strength.max((sample(offset)? - ground).abs());
    }
    Some((strength, ground))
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

/// The dark (or light) lines along `axis` within `span` across, at `spacing` when it is known.
fn lines(l: &Luma, axis: Axis, span: (usize, usize), dark: bool, spacing: Option<f64>) -> Option<Run> {
    let p = profile(l, axis, span, dark);
    if p.iter().copied().fold(0.0, f64::max) < 4.0 {
        return None;
    }
    let spacing = match spacing {
        Some(spacing) => spacing,
        None => period(&p, 6).filter(|(_, clarity)| *clarity >= 0.3)?.0,
    };
    run(&p, spacing)
}

/// How far a line at `here` differs from both its sides at the closer of the two.
fn contrast_between(here: f32, a: f32, b: f32, dark: bool) -> f32 {
    if dark { a.min(b) - here } else { here - a.max(b) }
}

/// How strongly a thin line along `axis` runs through the pixel `(x, y)`; 0 where its sides are
/// off the picture.
fn line_at(l: &Luma, axis: Axis, x: usize, y: usize, dark: bool) -> f32 {
    let (p, length, step) = match axis {
        Axis::Rows => (y, l.height, l.width),
        Axis::Columns => (x, l.width, 1),
    };
    let i = y * l.width + x;
    let here = l.values[i];
    let side = |s: usize| {
        if p >= s && p + s < length {
            contrast_between(here, l.values[i - s * step], l.values[i + s * step], dark)
        } else {
            0.0
        }
    };
    side(SIDE).max(side(WIDE)).max(0.0)
}

/// The contrast a pixel needs to be part of a traced line.
const TRACE_CONTRAST: f32 = 6.0;

/// The shortest line traced, in pixels: longer than the strokes of ordinary text.
const TRACE_LENGTH: i32 = 16;

/// The gap a traced line runs on through: where another line, up to seven pixels thick, crosses it.
const TRACE_GAP: i32 = 8;

/// Follows the pixels of one row or column and gives the stretches that are mostly line.
#[derive(Clone, Copy, Default)]
struct Tracer {
    start: usize,
    end: usize,
    score: i32,
    best: i32,
}

impl Tracer {
    fn step(&mut self, position: usize, on: bool) -> Option<(usize, usize)> {
        if on {
            if self.score == 0 {
                self.start = position;
            }
            self.score += 1;
            if self.score > self.best {
                self.best = self.score;
                self.end = position;
            }
        } else if self.score > 0 {
            self.score -= 1;
            if self.score == 0 || self.best - self.score > TRACE_GAP {
                return self.finish();
            }
        }
        None
    }

    fn finish(&mut self) -> Option<(usize, usize)> {
        let done = std::mem::take(self);
        (done.best >= TRACE_LENGTH).then_some((done.start, done.end))
    }
}

/// A part of the picture, its last column and row included.
#[derive(Clone, Copy, Debug)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

/// The most places looked at closely for each polarity.
const MAX_GROUPS: usize = 6;

/// The places where long dark (or light) lines cross one another, those with the most line first.
/// A board's lines are all joined through their crossings; what stands beside the board is not.
fn crossing_lines(l: &Luma, dark: bool) -> Vec<Area> {
    let mut across: Vec<Area> = Vec::new();
    let mut down: Vec<Area> = Vec::new();
    let mut columns = vec![Tracer::default(); l.width];
    for y in 0..l.height {
        let mut row = Tracer::default();
        for (x, column) in columns.iter_mut().enumerate() {
            if let Some((left, right)) = row.step(x, line_at(l, Axis::Rows, x, y, dark) >= TRACE_CONTRAST) {
                across.push(Area { left, right, top: y, bottom: y });
            }
            if let Some((top, bottom)) = column.step(y, line_at(l, Axis::Columns, x, y, dark) >= TRACE_CONTRAST) {
                down.push(Area { left: x, right: x, top, bottom });
            }
        }
        if let Some((left, right)) = row.finish() {
            across.push(Area { left, right, top: y, bottom: y });
        }
    }
    for (x, column) in columns.iter_mut().enumerate() {
        if let Some((top, bottom)) = column.finish() {
            down.push(Area { left: x, right: x, top, bottom });
        }
    }
    // Which line across covers each pixel (0: none), to join the lines down that meet it.
    let mut covered = vec![0u32; l.values.len()];
    for (i, s) in across.iter().enumerate() {
        covered[s.top * l.width + s.left..=s.top * l.width + s.right].fill(i as u32 + 1);
    }
    let mut parent: Vec<usize> = (0..across.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut met: Vec<Option<usize>> = Vec::with_capacity(down.len());
    for s in &down {
        let mut first = None;
        for y in s.top..=s.bottom {
            if let Some(i) = (covered[y * l.width + s.left] as usize).checked_sub(1) {
                let i = root(&mut parent, i);
                let f = *first.get_or_insert(i);
                parent[i] = f;
            }
        }
        met.push(first);
    }
    // Each group's area, how many lines it has each way and their length.
    let mut groups: Vec<Option<(Area, [usize; 2], usize)>> = vec![None; across.len()];
    let owners: Vec<Option<usize>> = (0..across.len()).map(Some).chain(met).collect();
    for (i, (s, owner)) in across.iter().chain(&down).zip(owners).enumerate() {
        let Some(owner) = owner else { continue };
        let (area, counts, length) = groups[root(&mut parent, owner)].get_or_insert((*s, [0, 0], 0));
        area.left = area.left.min(s.left);
        area.top = area.top.min(s.top);
        area.right = area.right.max(s.right);
        area.bottom = area.bottom.max(s.bottom);
        counts[usize::from(i >= across.len())] += 1;
        *length += s.right - s.left + s.bottom - s.top;
    }
    let mut groups: Vec<(Area, usize)> = groups
        .into_iter()
        .flatten()
        .filter(|(_, counts, _)| counts[0] >= 3 && counts[1] >= 3)
        .map(|(area, _, length)| (area, length))
        .collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.1));
    groups.truncate(MAX_GROUPS);
    groups.into_iter().map(|g| g.0).collect()
}

/// A grid of dark or of light lines.
#[derive(Clone, Copy)]
struct Lattice {
    grid: CalibrationGrid,
    dark: bool,
}

fn near_square_and_large_enough(grid: &CalibrationGrid) -> bool {
    (3..=MAX_GRID_LINES).contains(&grid.columns)
        && (3..=MAX_GRID_LINES).contains(&grid.rows)
        && grid.cell_width >= 6.0
        && grid.cell_height >= 6.0
        && (0.75..=1.34).contains(&(grid.cell_width / grid.cell_height))
}

/// The rows and columns where dark (or light) lines repeat, taking `l` as a whole.
fn repeating_lines(l: &Luma, dark: bool) -> Option<Lattice> {
    let (w, h) = (l.width, l.height);
    // First across the whole picture, then each axis again within the other's extent.
    let rows = lines(l, Axis::Rows, (0, w), dark, None)?;
    let columns = lines(l, Axis::Columns, (0, h), dark, None)?;
    let extent = |r: &Run, limit: usize| {
        let margin = r.spacing * 0.3;
        ((r.first - margin).max(0.0) as usize, ((r.last() + margin).ceil() as usize).min(limit))
    };
    let rows = lines(l, Axis::Rows, extent(&columns, w), dark, Some(rows.spacing))?;
    let columns = lines(l, Axis::Columns, extent(&rows, h), dark, Some(columns.spacing))?;
    let grid = CalibrationGrid {
        left: columns.first,
        top: rows.first,
        cell_width: columns.spacing,
        cell_height: rows.spacing,
        columns: u16::try_from(columns.count).ok()?,
        rows: u16::try_from(rows.count).ok()?,
    };
    near_square_and_large_enough(&grid).then_some(Lattice { grid, dark })
}

/// The dark (or light) lines repeating within `area` of the picture.
fn repeating_lines_in(l: &Luma, area: &Area, dark: bool) -> Option<Lattice> {
    // The outermost lines keep the pixels beside them, which they are told by.
    let margin = WIDE + 1;
    let (left, top) = (area.left.saturating_sub(margin), area.top.saturating_sub(margin));
    let (right, bottom) = ((area.right + margin).min(l.width - 1), (area.bottom + margin).min(l.height - 1));
    let part = Luma {
        width: right - left + 1,
        height: bottom - top + 1,
        values: (top..=bottom).flat_map(|y| &l.values[y * l.width + left..=y * l.width + right]).copied().collect(),
    };
    let mut found = repeating_lines(&part, dark)?;
    found.grid.left += left as f64;
    found.grid.top += top as f64;
    Some(found)
}

/// One side of a grid's square, between two neighbouring intersections.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// A line runs along it.
    Line,
    /// Stones at both ends cover it.
    Covered,
    Missing,
}

#[derive(Clone, Copy, Default)]
struct Tally {
    lines: usize,
    missing: usize,
}

impl Tally {
    fn of(sides: impl Iterator<Item = Side>) -> Tally {
        sides.fold(Tally::default(), |t, s| Tally {
            lines: t.lines + usize::from(s == Side::Line),
            missing: t.missing + usize::from(s == Side::Missing),
        })
    }
}

/// Checks a lattice against the picture side by side: a board's neighbouring intersections are
/// joined by a line unless stones cover it.
struct Joints<'a> {
    picture: &'a Picture<'a>,
    luma: &'a Luma,
    lattice: Lattice,
    ground: Background,
    settings: CaptureSettings,
    /// The contrast that counts as this grid's line.
    least: f32,
}

impl<'a> Joints<'a> {
    fn new(picture: &'a Picture<'a>, luma: &'a Luma, lattice: Lattice) -> Option<Joints<'a>> {
        let mut joints = Joints {
            picture,
            luma,
            lattice,
            ground: background(picture, &lattice.grid)?,
            settings: CaptureSettings::default(),
            least: TRACE_CONTRAST,
        };
        // Halfway along a side only stones at both its ends hide the line: the clearer quarter of
        // the sides shows how strong this grid's lines are, and wood grain is far fainter.
        let (columns, rows) = (i32::from(lattice.grid.columns), i32::from(lattice.grid.rows));
        let halfway = |axis, c, r| (-1..=1).map(|off| joints.contrast_at(axis, c, r, 0.5, off)).fold(0.0, f32::max);
        let across = (0..rows).flat_map(|r| (0..columns - 1).map(move |c| (Axis::Rows, c, r)));
        let down = (0..columns).flat_map(|c| (0..rows - 1).map(move |r| (Axis::Columns, c, r)));
        let mut strengths: Vec<f32> = across.chain(down).map(|(axis, c, r)| halfway(axis, c, r)).collect();
        strengths.sort_by(|a, b| b.total_cmp(a));
        joints.least = (strengths[strengths.len() / 4] * 0.3).max(TRACE_CONTRAST);
        Some(joints)
    }

    /// The line's contrast at the share `along` of the way from intersection `(c, r)` to the next
    /// one along `axis` (rows: to the right, columns: down), `off` pixels beside the lattice.
    fn contrast_at(&self, axis: Axis, c: i32, r: i32, along: f64, off: i64) -> f32 {
        let grid = &self.lattice.grid;
        let (x, y) = match axis {
            Axis::Rows => grid.at(f64::from(c) + along, f64::from(r)),
            Axis::Columns => grid.at(f64::from(c), f64::from(r) + along),
        };
        let (x, y) = (x.round() as i64, y.round() as i64);
        let (x, y) = if axis == Axis::Rows { (x, y + off) } else { (x + off, y) };
        if x < 0 || y < 0 || x as usize >= self.luma.width || y as usize >= self.luma.height {
            return 0.0;
        }
        line_at(self.luma, axis, x as usize, y as usize, self.lattice.dark)
    }

    /// Whether a line runs mostly unbroken over the part `from..=to` of the way from `(c, r)` to
    /// the next intersection along `axis`, up to two pixels off the lattice.
    fn runs(&self, axis: Axis, c: i32, r: i32, from: f64, to: f64) -> bool {
        let grid = &self.lattice.grid;
        let cell = if axis == Axis::Rows { grid.cell_width } else { grid.cell_height };
        let samples = (cell * (to - from)).clamp(3.0, 80.0) as i32;
        (-2..=2).any(|off| {
            let (mut score, mut best) = (0, 0);
            for i in 0..=samples {
                let along = from + (to - from) * f64::from(i) / f64::from(samples);
                // A pixel lost to noise does not break a line.
                if self.contrast_at(axis, c, r, along, off) >= self.least {
                    score += 1;
                    best = best.max(score);
                } else {
                    score = (score - 2).max(0);
                }
            }
            best * 5 >= (samples + 1) * 3
        })
    }

    fn stone(&self, c: i32, r: i32) -> bool {
        let (x, y) = self.lattice.grid.at(f64::from(c), f64::from(r));
        let cell = self.lattice.grid.cell_width.min(self.lattice.grid.cell_height);
        let t = contrast(&self.settings).max(self.ground.noise * 4.0);
        classify(self.picture, x, y, cell, &self.ground, &self.settings, t) != 0
    }

    fn side(&self, axis: Axis, c: i32, r: i32) -> Side {
        let next = match axis {
            Axis::Rows => (c + 1, r),
            Axis::Columns => (c, r + 1),
        };
        if self.runs(axis, c, r, 0.1, 0.9) {
            return Side::Line;
        }
        // A stone at one end leaves the other half to see; a line broken without one is none.
        let shown = match (self.stone(c, r), self.stone(next.0, next.1)) {
            (true, true) => return Side::Covered,
            (true, false) => self.runs(axis, c, r, 0.5, 0.9),
            (false, true) => self.runs(axis, c, r, 0.1, 0.5),
            (false, false) => false,
        };
        if shown { Side::Line } else { Side::Missing }
    }

    /// The sides along line `at` of `axis`, between the crossing lines `span`.
    fn along(&self, axis: Axis, at: i32, span: (i32, i32)) -> Tally {
        Tally::of((span.0..span.1).map(|k| match axis {
            Axis::Rows => self.side(axis, k, at),
            Axis::Columns => self.side(axis, at, k),
        }))
    }

    /// The sides joining line `at` of `axis` to line `at + 1`, on the crossing lines `span`.
    fn between(&self, axis: Axis, at: i32, span: (i32, i32)) -> Tally {
        Tally::of((span.0..=span.1).map(|k| match axis {
            Axis::Rows => self.side(Axis::Columns, k, at),
            Axis::Columns => self.side(Axis::Rows, at, k),
        }))
    }

    /// The first and last line of `axis` that are joined to one another, walking outwards from the
    /// best joined of the lines `from`, on the crossing lines `span`.
    fn joined(&self, axis: Axis, from: (i32, i32), span: (i32, i32)) -> (i32, i32) {
        let support = |at: i32| self.along(axis, at, span).lines + self.between(axis, at - 1, span).lines + self.between(axis, at, span).lines;
        let core = (from.0..=from.1).max_by_key(|&at| support(at)).unwrap_or(from.0);
        let walk = |step: i32| {
            let (mut last, mut at, mut unsure) = (core, core, 0);
            while (at - core).abs() < i32::from(MAX_GRID_LINES) {
                at += step;
                let joints = self.between(axis, at.min(at - step), span);
                let line = self.along(axis, at, span);
                if joints.lines >= 2 && joints.lines >= joints.missing && line.lines >= line.missing.max(1) {
                    last = at;
                    unsure = 0;
                } else if joints.lines >= joints.missing && line.missing == 0 && unsure < 2 {
                    // Stones cover what would show it, or dark or white surroundings look like
                    // stones: only a line further out can tell.
                    unsure += 1;
                } else {
                    break;
                }
            }
            last
        };
        (walk(-1), walk(1))
    }

    /// The lattice with the rows and columns that lines join, and the length of line it shows, less
    /// what is missing, in pixels. `None` when too little shows.
    fn settle(&self) -> Option<(Lattice, f64)> {
        let grid = self.lattice.grid;
        let mut columns = (0, i32::from(grid.columns) - 1);
        let mut rows = (0, i32::from(grid.rows) - 1);
        for _ in 0..2 {
            rows = self.joined(Axis::Rows, rows, columns);
            columns = self.joined(Axis::Columns, columns, rows);
        }
        let (left, top) = grid.at(f64::from(columns.0), f64::from(rows.0));
        let grid = CalibrationGrid {
            left,
            top,
            columns: (columns.1 - columns.0 + 1) as u16,
            rows: (rows.1 - rows.0 + 1) as u16,
            ..grid
        };
        if !near_square_and_large_enough(&grid) {
            return None;
        }
        let mut length = 0.0;
        for (axis, at, span, cell) in [(Axis::Rows, rows, columns, grid.cell_width), (Axis::Columns, columns, rows, grid.cell_height)] {
            let (mut lines, mut missing) = (0, 0);
            for k in at.0..=at.1 {
                let t = self.along(axis, k, span);
                lines += t.lines;
                missing += t.missing;
            }
            // Three sides in five at least.
            if lines == 0 || missing * 3 > lines * 2 {
                return None;
            }
            length += (lines - missing) as f64 * cell;
        }
        Some((Lattice { grid, ..self.lattice }, length))
    }
}

/// Finds a regular grid of thin lines in `picture`: where its lines start, their spacing and
/// count. Of several, the one showing the most line. `None` without a clear grid of at least
/// three lines each way and near-square squares; the grid is then marked by hand.
pub fn detect_grid(picture: &Picture) -> Option<CalibrationGrid> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    if w < 24 || h < 24 || picture.rgba.len() < w * h * 4 {
        return None;
    }
    let l = Luma::new(picture);
    // Of light lines too: a dark theme's board. And in the picture as a whole: stones may leave
    // no long lines crossing one another.
    let candidates = [true, false].into_iter().flat_map(|dark| {
        let mut found: Vec<Lattice> = crossing_lines(&l, dark).iter().filter_map(|area| repeating_lines_in(&l, area, dark)).collect();
        found.extend(repeating_lines(&l, dark));
        found
    });
    // A grid the size of an icon is a drawing on it, not a board to read.
    let least = w.min(h) as f64 / 20.0;
    let (found, _) = candidates
        .filter_map(|lattice| Joints::new(picture, &l, lattice)?.settle())
        .filter(|(Lattice { grid, .. }, _)| {
            f64::from(grid.columns - 1) * grid.cell_width >= least && f64::from(grid.rows - 1) * grid.cell_height >= least
        })
        .reduce(|best, next| if next.1 > best.1 { next } else { best })?;
    Some(found.grid)
}
