//! Reading problems from pictures (死活分析's 抓取死活题, 打开图片 and 粘贴图片识图): stones read
//! against each board style's own colour, grids found in whole pictures, and imported pictures
//! refused before their pixels are allocated. Boards are drawn here the way board programs,
//! websites and book scans draw them, so each expectation is the board that was drawn.

use std::io::Cursor;

use image::{ImageEncoder, RgbaImage};
use lizzie_core::record::BoardSize;
use lizzie_core::settings::CaptureSettings;
use lizzie_core::tsumego::capture::Picture;
use lizzie_core::tsumego::image::{check_size, decode_image, DecodedImage, ImageRejection, MAX_IMAGE_BYTES};
use lizzie_core::tsumego::recognize::{detect_grid, recognize, CalibrationGrid};

const B: u8 = 1;
const W: u8 = 2;

/// How a board is drawn.
#[derive(Clone, Copy)]
struct Style {
    ground: [u8; 3],
    line: [u8; 3],
    line_width: i32,
    black: [u8; 3],
    white: [u8; 3],
    /// A dark outline round white stones (book diagrams), else a soft shaded rim.
    white_outline: Option<[u8; 3]>,
}

const WOOD: Style = Style {
    ground: [220, 179, 92],
    line: [40, 30, 20],
    line_width: 1,
    black: [25, 25, 25],
    white: [242, 242, 240],
    white_outline: None,
};

const DARK_THEME: Style = Style {
    ground: [52, 48, 44],
    line: [130, 120, 108],
    line_width: 1,
    black: [10, 10, 12],
    white: [226, 226, 226],
    white_outline: None,
};

const WHITE_PAPER: Style = Style {
    ground: [250, 250, 250],
    line: [30, 30, 30],
    line_width: 1,
    black: [20, 20, 20],
    white: [250, 250, 250],
    white_outline: Some([30, 30, 30]),
};

const GREY_PAPER: Style = Style {
    ground: [205, 205, 200],
    line: [60, 60, 60],
    line_width: 2,
    black: [28, 28, 28],
    white: [205, 205, 200],
    white_outline: Some([40, 40, 40]),
};

/// Which sides of the drawn grid are board edges; the lines of an open side run to the picture's
/// border, as in a cropped picture.
#[derive(Clone, Copy)]
struct Edges {
    top: bool,
    right: bool,
    bottom: bool,
    left: bool,
}

const CLOSED: Edges = Edges { top: true, right: true, bottom: true, left: true };

struct Canvas {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

impl Canvas {
    fn new(w: u32, h: u32, ground: [u8; 3]) -> Canvas {
        Canvas {
            w,
            h,
            rgba: (0..w * h).flat_map(|_| [ground[0], ground[1], ground[2], 255]).collect(),
        }
    }

    fn set(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
            let i = ((y as u32 * self.w + x as u32) * 4) as usize;
            self.rgba[i..i + 3].copy_from_slice(&c);
        }
    }

    fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.set(x, y, c);
            }
        }
    }

    /// Copies `picture` in with its upper-left corner at `(x, y)`, as a screen shows a window.
    fn blit(&mut self, picture: &Canvas, x: u32, y: u32) {
        let row_bytes = (picture.w * 4) as usize;
        for row in 0..picture.h {
            let from = (row * picture.w * 4) as usize;
            let to = (((y + row) * self.w + x) * 4) as usize;
            self.rgba[to..to + row_bytes].copy_from_slice(&picture.rgba[from..from + row_bytes]);
        }
    }

    fn picture(&self) -> Picture<'_> {
        Picture {
            width: self.w,
            height: self.h,
            rgba: &self.rgba,
        }
    }

    /// Adds deterministic noise of up to `amount` to every channel.
    fn noise(&mut self, amount: i32) {
        let mut seed: u32 = 0x2545_f491;
        for (i, v) in self.rgba.iter_mut().enumerate() {
            if i % 4 == 3 {
                continue;
            }
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (seed >> 16) as i32 % (2 * amount + 1) - amount;
            *v = (i32::from(*v) + n).clamp(0, 255) as u8;
        }
    }

    fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(&self.rgba, self.w, self.h, image::ExtendedColorType::Rgba8)
            .unwrap();
        out
    }

    /// Through JPEG at `quality` and back, as a compressed screenshot would be.
    fn jpeg(&self, quality: u8) -> Canvas {
        let rgb: Vec<u8> = self.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
            .write_image(&rgb, self.w, self.h, image::ExtendedColorType::Rgb8)
            .unwrap();
        let decoded = decode_image(&out).expect("a JPEG of the board");
        Canvas {
            w: decoded.width,
            h: decoded.height,
            rgba: decoded.rgba,
        }
    }
}

/// A mark drawn on a point: what board programs and books print on stones and empty points.
#[derive(Clone, Copy)]
enum Mark {
    /// A two-digit move number.
    Number,
    Triangle,
    /// A letter on an empty point, the lines under it cleared (book diagrams).
    Letter,
}

struct Drawing {
    style: Style,
    grid: CalibrationGrid,
    edges: Edges,
    /// `(column, row, colour)`.
    stones: Vec<(u16, u16, u8)>,
    marks: Vec<(u16, u16, Mark)>,
}

impl Drawing {
    fn new(style: Style, grid: CalibrationGrid) -> Drawing {
        Drawing {
            style,
            grid,
            edges: CLOSED,
            stones: Vec::new(),
            marks: Vec::new(),
        }
    }

    fn at(&self, c: u16, r: u16) -> (f64, f64) {
        (
            self.grid.left + f64::from(c) * self.grid.cell_width,
            self.grid.top + f64::from(r) * self.grid.cell_height,
        )
    }

    fn expected(&self) -> Vec<u8> {
        let mut out = vec![0; usize::from(self.grid.columns) * usize::from(self.grid.rows)];
        for &(c, r, colour) in &self.stones {
            out[usize::from(r) * usize::from(self.grid.columns) + usize::from(c)] = colour;
        }
        out
    }

    fn draw(&self, w: u32, h: u32) -> Canvas {
        let s = self.style;
        let g = self.grid;
        let mut canvas = Canvas::new(w, h, s.ground);
        let half = s.line_width / 2;
        let (x0, y0) = self.at(0, 0);
        let (x1, y1) = self.at(g.columns - 1, g.rows - 1);
        let top = if self.edges.top { y0.round() as i32 } else { 0 };
        let bottom = if self.edges.bottom { y1.round() as i32 } else { h as i32 - 1 };
        let left = if self.edges.left { x0.round() as i32 } else { 0 };
        let right = if self.edges.right { x1.round() as i32 } else { w as i32 - 1 };
        for c in 0..g.columns {
            let x = self.at(c, 0).0.round() as i32;
            canvas.rect(x - half, top, x - half + s.line_width - 1, bottom, s.line);
        }
        for r in 0..g.rows {
            let y = self.at(0, r).1.round() as i32;
            canvas.rect(left, y - half, right, y - half + s.line_width - 1, s.line);
        }
        let cell = g.cell_width.min(g.cell_height);
        let radius = cell * 0.47;
        for &(c, r, colour) in &self.stones {
            let (cx, cy) = self.at(c, r);
            let reach = radius.ceil() as i32 + 1;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (px, py) = (cx.round() as i32 + dx, cy.round() as i32 + dy);
                    let d = (f64::from(px) - cx).hypot(f64::from(py) - cy);
                    if d > radius {
                        continue;
                    }
                    let fill = if colour == B {
                        s.black
                    } else if let Some(outline) = s.white_outline {
                        if d > radius - 1.6 { outline } else { s.white }
                    } else {
                        // A shaded stone: darker towards its rim.
                        let k = (d / radius).powi(2) * 34.0;
                        s.white.map(|v| (f64::from(v) - k).max(0.0) as u8)
                    };
                    canvas.set(px, py, fill);
                }
            }
        }
        for &(c, r, mark) in &self.marks {
            let (cx, cy) = self.at(c, r);
            let on = self.stones.iter().find(|s| s.0 == c && s.1 == r).map(|s| s.2);
            let ink = match on {
                Some(B) => [235, 235, 235],
                _ => [20, 20, 20],
            };
            let u = cell * 0.08;
            let (x, y) = (cx.round() as i32, cy.round() as i32);
            let k = |f: f64| (f * u).round() as i32;
            match mark {
                Mark::Number => {
                    // "1" and "7" side by side, each about a third of the stone tall.
                    canvas.rect(x - k(2.4), y - k(2.4), x - k(1.6), y + k(2.4), ink);
                    canvas.rect(x + k(0.6), y - k(2.4), x + k(2.6), y - k(1.7), ink);
                    canvas.rect(x + k(1.9), y - k(2.4), x + k(2.6), y + k(2.4), ink);
                }
                Mark::Triangle => {
                    let size = cell * 0.26;
                    let steps = (size * 4.0) as i32;
                    for i in 0..=steps {
                        let t = f64::from(i) / f64::from(steps);
                        let corners = [(0.0, -size), (size * 0.87, size * 0.5), (-size * 0.87, size * 0.5), (0.0, -size)];
                        for pair in corners.windows(2) {
                            let px = cx + pair[0].0 + (pair[1].0 - pair[0].0) * t;
                            let py = cy + pair[0].1 + (pair[1].1 - pair[0].1) * t;
                            canvas.rect(px.round() as i32, py.round() as i32, px.round() as i32 + 1, py.round() as i32 + 1, ink);
                        }
                    }
                }
                Mark::Letter => {
                    // On an empty point the letter sits in a gap of the lines; on a stone, on it.
                    if on.is_none() {
                        canvas.rect(x - k(3.2), y - k(3.2), x + k(3.2), y + k(3.2), s.ground);
                    }
                    // "A": two slanted legs as steps and a bar.
                    for i in 0..=k(5.0) {
                        let lift = y + k(2.5) - i;
                        canvas.rect(x - k(2.0) + i / 2, lift, x - k(2.0) + i / 2 + 1, lift, ink);
                        canvas.rect(x + k(2.0) - i / 2 - 1, lift, x + k(2.0) - i / 2, lift, ink);
                    }
                    canvas.rect(x - k(1.0), y + k(0.4), x + k(1.0), y + k(0.9), ink);
                }
            }
        }
        canvas
    }
}

fn grid(left: f64, top: f64, cell: f64, columns: u16, rows: u16) -> CalibrationGrid {
    CalibrationGrid {
        left,
        top,
        cell_width: cell,
        cell_height: cell,
        columns,
        rows,
    }
}

/// A corner problem: stones of both colours in the corner and along the edges, on 9 x 7 lines.
fn corner_problem(style: Style, cell: f64) -> Drawing {
    let mut d = Drawing::new(style, grid(cell * 1.3, cell * 1.1, cell, 9, 7));
    d.stones = vec![
        (0, 2, B), (1, 2, B), (2, 1, B), (3, 1, B), (3, 0, B), (2, 3, B), (4, 2, B),
        (0, 1, W), (1, 1, W), (2, 0, W), (1, 0, W), (0, 3, W), (1, 3, W), (6, 4, W), (8, 6, B),
    ];
    d
}

fn read(d: &Drawing, canvas: &Canvas, settings: &CaptureSettings) -> Vec<u8> {
    recognize(&canvas.picture(), &d.grid, settings)
}

fn size_for(d: &Drawing) -> (u32, u32) {
    let g = d.grid;
    (
        (g.left * 2.0 + g.cell_width * f64::from(g.columns - 1)).ceil() as u32,
        (g.top * 2.0 + g.cell_height * f64::from(g.rows - 1)).ceil() as u32,
    )
}

#[test]
fn stones_read_against_light_wood_a_dark_theme_and_white_or_grey_book_scans() {
    let settings = CaptureSettings::default();
    for (name, style) in [("wood", WOOD), ("dark theme", DARK_THEME), ("white paper", WHITE_PAPER), ("grey paper", GREY_PAPER)] {
        for cell in [18.0, 26.5, 41.0] {
            let d = corner_problem(style, cell);
            let (w, h) = size_for(&d);
            let canvas = d.draw(w, h);
            assert_eq!(read(&d, &canvas, &settings), d.expected(), "{name} at {cell} px a square");
        }
    }
}

#[test]
fn move_numbers_triangles_and_letters_do_not_change_what_a_point_holds() {
    let settings = CaptureSettings::default();
    for style in [WOOD, WHITE_PAPER, DARK_THEME] {
        let mut d = corner_problem(style, 30.0);
        d.marks = vec![
            (2, 1, Mark::Number),   // black
            (1, 1, Mark::Number),   // white
            (3, 0, Mark::Triangle), // black
            (0, 1, Mark::Triangle), // white
            (6, 4, Mark::Triangle), // white
            (5, 5, Mark::Letter),   // empty
            (7, 2, Mark::Letter),   // empty
            (4, 2, Mark::Letter),   // black
            (1, 3, Mark::Letter),   // white
        ];
        let (w, h) = size_for(&d);
        let canvas = d.draw(w, h);
        assert_eq!(read(&d, &canvas, &settings), d.expected());
    }
}

#[test]
fn noisy_and_jpeg_compressed_pictures_read_the_same() {
    let settings = CaptureSettings::default();
    for style in [WOOD, DARK_THEME, WHITE_PAPER] {
        let mut d = corner_problem(style, 24.0);
        d.marks = vec![(2, 1, Mark::Number), (0, 1, Mark::Triangle)];
        let (w, h) = size_for(&d);
        let mut canvas = d.draw(w, h);
        canvas.noise(10);
        assert_eq!(read(&d, &canvas, &settings), d.expected(), "noise");
        assert_eq!(read(&d, &canvas.jpeg(55), &settings), d.expected(), "JPEG");
    }
}

#[test]
fn small_boards_read_their_stones_down_to_eight_pixels_a_square() {
    let settings = CaptureSettings::default();
    for (name, style) in [("wood", WOOD), ("dark theme", DARK_THEME)] {
        for cell in [8.0, 9.0, 10.0, 12.0] {
            let d = corner_problem(style, cell);
            let (w, h) = size_for(&d);
            let canvas = d.draw(w, h);
            let problem = d.grid.problem(BoardSize::STANDARD, &canvas.picture(), &settings);
            assert_eq!(problem.stones, d.expected(), "{name} at {cell} px a square");
        }
    }
}

#[test]
fn settings_kept_from_before_the_ranges_read_as_the_nearest_value_in_range() {
    // A settings file or LizzieYzy Next (Java) configuration may hold shares of 0 and offsets past
    // a channel: they read like the nearest allowed value, not every point as a stone.
    let d = corner_problem(WOOD, 20.0);
    let (w, h) = size_for(&d);
    let canvas = d.draw(w, h);
    let old = CaptureSettings { black_percent: 0, white_percent: 0, black_offset: 400, gray_offset: 300, ..Default::default() };
    let clamped = CaptureSettings { black_percent: 1, white_percent: 1, black_offset: 255, gray_offset: 255, ..Default::default() };
    assert!(read(&d, &canvas, &clamped).contains(&1), "the clamped settings still read stones");
    assert_eq!(read(&d, &canvas, &old), read(&d, &canvas, &clamped));
    assert_eq!(d.grid.problem(BoardSize::STANDARD, &canvas.picture(), &old).stones, read(&d, &canvas, &clamped));
    let empty = Drawing::new(WOOD, d.grid);
    assert!(read(&empty, &empty.draw(w, h), &old).iter().all(|&s| s == 0), "an empty board stays empty");
}

#[test]
fn a_tall_grid_reads_every_row_down_to_the_last() {
    // Four lines across and fifteen down (bh > bw): the bottom rows are read, not dropped.
    let mut d = Drawing::new(WOOD, grid(20.0, 18.0, 22.0, 4, 15));
    d.stones = vec![(0, 0, B), (3, 0, W), (1, 7, W), (0, 13, B), (2, 14, W), (3, 14, B)];
    let (w, h) = size_for(&d);
    let canvas = d.draw(w, h);
    let problem = d.grid.problem(BoardSize::STANDARD, &canvas.picture(), &CaptureSettings::default());
    assert_eq!((problem.width, problem.height), (4, 15));
    assert_eq!(problem.stones, d.expected());
    assert_eq!(&problem.stones[14 * 4..], &[0, 0, W, B], "the last row");
}

#[test]
fn sensitivity_and_the_black_share_decide_faint_and_small_stones() {
    // Dark grey stones on a grey board: 60 apart.
    let faint = Style {
        ground: [100, 100, 100],
        line: [40, 40, 40],
        black: [65, 65, 65],
        ..WOOD
    };
    let mut d = Drawing::new(faint, grid(30.0, 30.0, 30.0, 5, 5));
    d.stones = vec![(2, 2, B)];
    let (w, h) = size_for(&d);
    let canvas = d.draw(w, h);
    let at = |s: &CaptureSettings| read(&d, &canvas, s)[12];
    let sensitive = CaptureSettings { sensitivity: 100, ..CaptureSettings::default() };
    let dull = CaptureSettings { sensitivity: 0, ..CaptureSettings::default() };
    assert_eq!(at(&sensitive), B, "60 apart is a stone at the most sensitive");
    assert_eq!(at(&dull), 0, "and board colour at the least");
    // A stone as wide as half the square covers about a third of the ring read: black at the
    // default share (25%), empty when nearly all of it must be dark.
    let mut small = Canvas::new(200, 200, WOOD.ground);
    for dy in -8..=8i32 {
        for dx in -8..=8i32 {
            if dx * dx + dy * dy <= 64 {
                small.set(100 + dx, 100 + dy, [20, 20, 20]);
            }
        }
    }
    let g = grid(40.0, 40.0, 30.0, 5, 5);
    assert_eq!(recognize(&small.picture(), &g, &CaptureSettings::default())[12], B);
    let strict = CaptureSettings { black_percent: 90, ..CaptureSettings::default() };
    assert_eq!(recognize(&small.picture(), &g, &strict)[12], 0);
}

#[test]
fn points_off_the_picture_and_grids_too_fine_to_read_are_empty() {
    let d = corner_problem(WOOD, 24.0);
    let (w, h) = size_for(&d);
    let canvas = d.draw(w, h);
    // The grid moved half off the picture: the points outside read as empty, not black.
    let shifted = CalibrationGrid { left: -200.0, top: -150.0, ..d.grid };
    let stones = recognize(&canvas.picture(), &shifted, &CaptureSettings::default());
    assert_eq!(stones.len(), 63);
    assert_eq!(stones[0], 0);
    let fine = CalibrationGrid { cell_width: 3.0, cell_height: 3.0, ..d.grid };
    assert!(recognize(&canvas.picture(), &fine, &CaptureSettings::default()).iter().all(|s| *s == 0));
}

// ---------------------------------------------------------------------------- grid detection

fn assert_found(d: &Drawing, canvas: &Canvas, origin: (Option<u16>, Option<u16>)) {
    let got = detect_grid(&canvas.picture()).expect("a grid");
    let want = d.grid;
    assert_eq!((got.columns, got.rows), (want.columns, want.rows), "{got:?}");
    // Lines are drawn on whole pixels: within one pixel of the drawn grid.
    for (a, b, what) in [(got.left, want.left, "left"), (got.top, want.top, "top")] {
        assert!((a - b).abs() <= 1.0, "{what}: {a} for {b}");
    }
    for (a, b, what) in [(got.cell_width, want.cell_width, "cell width"), (got.cell_height, want.cell_height, "cell height")] {
        assert!((a - b).abs() <= b * 0.01 + 0.05, "{what}: {a} for {b}");
    }
    let problem = got.problem(BoardSize::STANDARD, &canvas.picture(), &CaptureSettings::default());
    assert_eq!((problem.x, problem.y), origin, "{got:?}");
    assert_eq!(problem.stones, d.expected());
}

#[test]
fn a_whole_board_is_found_with_its_lines_spacing_and_stones() {
    for (style, cell) in [(WOOD, 23.5), (DARK_THEME, 31.0), (WHITE_PAPER, 19.25), (GREY_PAPER, 28.0)] {
        let mut d = Drawing::new(style, grid(37.0, 29.0, cell, 13, 11));
        d.stones = vec![(2, 2, B), (3, 2, W), (10, 8, B), (6, 5, W), (12, 10, B), (0, 0, W)];
        let (w, h) = size_for(&d);
        let canvas = d.draw(w + 21, h + 9);
        assert_found(&d, &canvas, (Some(0), Some(0)));
        let size = BoardSize { width: 13, height: 11 };
        let problem = d.grid.problem(BoardSize::STANDARD, &canvas.picture(), &CaptureSettings::default());
        assert_eq!((problem.size, problem.x, problem.y), (size, Some(0), Some(0)));
    }
}

#[test]
fn a_small_board_keeps_its_size_when_stones_cover_two_adjacent_sides() {
    for (x, y) in [(0, 0), (0, 4), (4, 0), (4, 4)] {
        let mut d = Drawing::new(WOOD, grid(20.0, 20.0, 25.0, 5, 5));
        for i in 1..4 {
            d.stones.extend([(x, i, B), (i, y, B)]);
        }
        let (w, h) = size_for(&d);
        let p = d.grid.problem(BoardSize::STANDARD, &d.draw(w, h).picture(), &CaptureSettings::default());
        assert!(p.whole_board);
        assert_eq!(p.size, BoardSize { width: 5, height: 5 });
        assert_eq!(p.stones, d.expected());
    }
}

#[test]
fn a_faint_full_board_keeps_its_edge_stone_on_the_last_line() {
    let style = Style { ground: [180; 3], line: [145; 3], ..WOOD };
    let mut d = Drawing::new(style, grid(20.0, 20.0, 25.0, 13, 13));
    d.stones.push((12, 5, B));
    let (w, h) = size_for(&d);
    let p = d.grid.problem(BoardSize::STANDARD, &d.draw(w, h).picture(), &CaptureSettings::default());
    assert_eq!(p.size, BoardSize { width: 13, height: 13 });
    assert_eq!((p.x, p.y), (Some(0), Some(0)));
    assert_eq!(p.stones, d.expected());
}

#[test]
fn a_narrow_or_partly_occupied_right_edge_still_fixes_the_column() {
    for rows in [2, 4] {
        let mut d = Drawing::new(WOOD, grid(20.0, 20.0, 25.0, 8, rows));
        d.edges = Edges { left: false, right: true, top: false, bottom: false };
        if rows == 4 {
            d.stones = vec![(7, 1, B), (7, 2, B)];
        }
        let (w, h) = size_for(&d);
        let p = d.grid.problem(BoardSize::STANDARD, &d.draw(w, h).picture(), &CaptureSettings::default());
        assert_eq!((p.x, p.y), (Some(11), None));
    }
}

#[test]
fn a_single_pixel_of_line_beyond_each_side_rules_out_a_whole_board() {
    let mut d = Drawing::new(WOOD, grid(20.0, 20.0, 25.0, 8, 8));
    d.edges = Edges { left: false, right: false, top: false, bottom: false };
    let mut canvas = d.draw(216, 216);
    // Crossings span 20..=195. Leave the cropped diagram on matching paper.
    for (x, y, right, bottom) in [(0, 0, 18, 215), (0, 0, 215, 18), (197, 0, 215, 215), (0, 197, 215, 215)] {
        canvas.rect(x, y, right, bottom, WOOD.ground);
    }
    let p = d.grid.problem(BoardSize::STANDARD, &canvas.picture(), &CaptureSettings::default());
    assert!(!p.whole_board);
    assert_eq!((p.size, p.x, p.y), (BoardSize::STANDARD, None, None));
}

#[test]
fn a_cropped_corner_points_to_its_board_corner() {
    // Two board edges meet in the corner; the lines of the other two sides run off the picture.
    let corners = [
        (Edges { top: true, left: true, right: false, bottom: false }, (Some(0), Some(0))),
        (Edges { top: true, right: true, left: false, bottom: false }, (Some(11), Some(0))),
        (Edges { bottom: true, left: true, top: false, right: false }, (Some(0), Some(12))),
        (Edges { bottom: true, right: true, top: false, left: false }, (Some(11), Some(12))),
    ];
    for (edges, origin) in corners {
        let cell = 26.0;
        // Board edges keep a margin; open sides end within a third of a square of the border.
        let open = cell * 0.3;
        let left = if edges.left { 40.0 } else { open };
        let top = if edges.top { 35.0 } else { open };
        let mut d = Drawing::new(WOOD, grid(left, top, cell, 8, 7));
        d.edges = edges;
        d.stones = vec![(1, 1, B), (2, 1, W), (5, 4, B), (6, 5, W)];
        let w = (left + cell * 7.0 + if edges.right { 40.0 } else { open }) as u32;
        let h = (top + cell * 6.0 + if edges.bottom { 35.0 } else { open }) as u32;
        let canvas = d.draw(w, h);
        assert_found(&d, &canvas, origin);
    }
}

#[test]
fn a_single_edge_fixes_only_its_own_axis_even_in_a_tight_crop() {
    let open = Edges { top: false, right: false, bottom: false, left: false };
    let size = BoardSize { width: 13, height: 19 };
    for style in [WOOD, DARK_THEME] {
        for (edges, origin) in [
            (open, (None, None)),
            (Edges { left: true, ..open }, (Some(0), None)),
            (Edges { right: true, ..open }, (Some(5), None)),
            (Edges { top: true, ..open }, (None, Some(0))),
            (Edges { bottom: true, ..open }, (None, Some(12))),
        ] {
            let mut d = Drawing::new(style, grid(7.0, 7.0, 25.0, 8, 7));
            d.edges = edges;
            d.stones = vec![(1, 1, W), (6, 5, B)];
            let canvas = d.draw(190, 165);
            let picture = canvas.picture();
            for grid in [d.grid, detect_grid(&picture).expect("a grid")] {
                let problem = grid.problem(size, &picture, &CaptureSettings::default());
                assert_eq!((problem.x, problem.y), origin, "{grid:?}");
                assert_eq!(problem.stones, d.expected());
            }
        }
    }
}

#[test]
fn only_the_final_grid_and_visible_line_ends_locate_a_problem() {
    let mut d = Drawing::new(WOOD, grid(20.0, 20.0, 25.0, 8, 7));
    d.edges = Edges { left: false, bottom: false, ..CLOSED };
    let mut canvas = d.draw(216, 191);
    let origin = |grid: CalibrationGrid, canvas: &Canvas| {
        let p = grid.problem(BoardSize::STANDARD, &canvas.picture(), &CaptureSettings::default());
        (p.x, p.y)
    };
    assert_eq!(origin(d.grid, &canvas), (Some(11), Some(0)));
    let inset = CalibrationGrid { top: 45.0, rows: 6, ..d.grid };
    assert_eq!(origin(inset, &canvas), (Some(11), Some(1)));
    let inset = CalibrationGrid { columns: 6, ..inset };
    assert_eq!(origin(inset, &canvas), (Some(11), Some(1)));
    // Mask all but two crossings at the right; a blank margin alone proves nothing.
    canvas.rect(180, 60, 215, 190, WOOD.ground);
    assert_eq!(origin(d.grid, &canvas), (None, Some(0)));
    // The left lines continue briefly before reaching a blank surround.
    canvas.rect(0, 0, 16, 190, WOOD.ground);
    assert_eq!(origin(d.grid, &canvas), (None, Some(0)));
}

#[test]
fn extending_a_few_pixels_into_a_plain_margin_is_not_a_board_edge() {
    for (left, top, mask, origin) in [
        (0.0, 20.0, (180, 0, 195, 190), (None, Some(0))),
        (20.0, 0.0, (0, 155, 195, 190), (Some(0), None)),
    ] {
        let mut d = Drawing::new(WHITE_PAPER, grid(left, top, 25.0, 8, 7));
        d.edges = Edges { right: false, bottom: false, ..CLOSED };
        let mut canvas = d.draw(196, 191);
        canvas.rect(mask.0, mask.1, mask.2, mask.3, WHITE_PAPER.ground);
        let p = d.grid.problem(BoardSize::STANDARD, &canvas.picture(), &CaptureSettings::default());
        assert_eq!((p.x, p.y), origin);
    }
}

#[test]
fn an_inset_grid_counts_visible_lines_without_importing_unselected_stones() {
    let mut d = Drawing::new(WOOD, grid(20.0, 20.0, 25.0, 8, 7));
    d.edges = Edges { right: false, bottom: false, ..CLOSED };
    d.stones = vec![(0, 0, W), (3, 2, B)];
    let inset = CalibrationGrid { left: 45.0, top: 70.0, columns: 7, rows: 5, ..d.grid };
    let p = inset.problem(BoardSize::STANDARD, &d.draw(216, 191).picture(), &CaptureSettings::default());
    assert_eq!((p.x, p.y), (Some(1), Some(2)));
    let mut selected = vec![0; 35];
    selected[2] = B;
    assert_eq!(p.stones, selected);
}

#[test]
fn a_picture_on_a_darker_or_lighter_screen_is_found_within_its_own_border() {
    // The border between the picture and the screen around it is a step, not a line: a board
    // edge less than a square from that border keeps the grid inside the picture. The open sides
    // run on for over half a square, as a cropped problem does. The problem covers little of a
    // screen with a texture of its own (a wallpaper), which carries no lines either. On a screen
    // at twice the scale the lines are twice as thick.
    let doubled = Style { line_width: 6, ..WHITE_PAPER };
    let screens = [
        (WHITE_PAPER, [12, 24, 70], 20.0),
        (GREY_PAPER, [20, 20, 20], 20.0),
        (WOOD, [30, 30, 30], 20.0),
        (DARK_THEME, [245, 245, 245], 20.0),
        (doubled, [43, 43, 45], 40.0),
    ];
    for (style, screen, cell) in screens {
        let margin = cell * 0.8;
        let mut d = Drawing::new(style, grid(margin, margin, cell, 10, 8));
        d.edges = Edges { top: true, left: true, right: false, bottom: false };
        d.stones = vec![(2, 0, W), (3, 0, B), (0, 1, W), (1, 1, W), (2, 1, W), (3, 1, B), (0, 2, B), (1, 2, B), (2, 2, B), (4, 2, B)];
        let (w, h) = ((margin + cell * 9.6) as u32, (margin + cell * 7.6) as u32);
        let picture = d.draw(w, h);
        let (x, y) = (700, 300);
        let mut screen = Canvas::new(w + 2 * x, h + 2 * y, screen);
        screen.noise(3);
        screen.blit(&picture, x, y);
        let shown = Drawing {
            grid: grid(margin + f64::from(x), margin + f64::from(y), cell, 10, 8),
            ..d
        };
        assert_found(&shown, &screen, (Some(0), Some(0)));
    }
}

#[test]
fn a_board_cropped_to_its_edges_keeps_its_outer_lines() {
    // A tall board cut out right at its edges: the outer lines two or three pixels from the
    // picture's border are lines like the others, and the problem keeps every row and column.
    for (style, margin) in [(WOOD, 2.0), (WOOD, 3.0), (WHITE_PAPER, 2.0), (WHITE_PAPER, 3.0)] {
        let cell = 22.0;
        let mut d = Drawing::new(style, grid(margin, margin, cell, 9, 13));
        d.stones = vec![(1, 1, B), (2, 1, W), (4, 6, B), (7, 11, W), (3, 11, B)];
        let size = |lines: u16| (margin * 2.0 + cell * f64::from(lines - 1)) as u32 + 1;
        let canvas = d.draw(size(9), size(13));
        assert_found(&d, &canvas, (None, None));
        let size = BoardSize { width: 9, height: 19 };
        let problem = d.grid.problem(size, &canvas.picture(), &CaptureSettings::default());
        assert_eq!((problem.x, problem.y), (Some(0), None));
    }
}

/// A desktop's icons in `columns` x `rows` places 76 x 98 pixels apart: a bright picture of bars,
/// each with two lines of a label under it.
fn icons(screen: &mut Canvas, columns: i32, rows: i32) {
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = (38 + column * 76, 8 + row * 98);
            let shade = (60 + (column * 53 + row * 31) % 180) as u8;
            screen.rect(x - 24, y, x + 23, y + 47, [shade, 220 - shade / 2, 235]);
            for bar in 0..3 {
                screen.rect(x - 14, y + 11 + bar * 12, x + 13, y + 13 + bar * 12, [250, 250, 250]);
            }
            for line in 0..2 {
                for letter in 0..9 - line * 3 {
                    let (lx, ly) = (x - 32 + line * 10 + letter * 7, y + 54 + line * 15);
                    screen.rect(lx, ly, lx, ly + 8, [245, 245, 245]);
                    screen.rect(lx, ly + (letter + column) % 3 * 4, lx + 4, ly + (letter + column) % 3 * 4, [245, 245, 245]);
                }
            }
        }
    }
}

/// A window at `(x, y)` showing `picture` under a light title bar 30 pixels high, with a thin border.
fn window(screen: &mut Canvas, picture: &Canvas, x: u32, y: u32) {
    let (left, top) = (x as i32, y as i32);
    let (right, bottom) = (left + picture.w as i32 + 1, top + 31 + picture.h as i32);
    screen.rect(left, top, right, bottom, [120, 120, 120]);
    screen.rect(left + 1, top + 1, right - 1, top + 30, [243, 243, 243]);
    for letter in 0..14 {
        screen.rect(left + 30 + letter * 7, top + 11, left + 31 + letter * 7, top + 20, [30, 30, 30]);
    }
    screen.rect(right - 90, top + 15, right - 80, top + 15, [30, 30, 30]);
    screen.blit(picture, x + 1, y + 31);
}

#[test]
fn a_problem_in_a_window_is_found_among_desktop_icons_and_without_its_title_bar() {
    // The problem's window on one screen with a desktop full of icons, or on a plain ground: the
    // icons, the window's border and its title bar are no part of the board.
    for (style, cell) in [(WOOD, 32.0), (WHITE_PAPER, 36.0), (DARK_THEME, 27.5)] {
        for (ground, with_icons) in [([8, 20, 50], true), ([214, 215, 217], false), ([32, 32, 32], false)] {
            let mut d = Drawing::new(style, grid(28.0, 28.0, cell, 9, 9));
            d.stones = vec![(5, 0, B), (6, 0, B), (7, 0, W), (6, 1, B), (7, 1, W), (8, 1, W), (7, 2, B), (8, 2, B)];
            let (w, h) = size_for(&d);
            let picture = d.draw(w, h);
            let mut screen = Canvas::new(1600, 1000, ground);
            if with_icons {
                icons(&mut screen, 8, 10);
                assert_eq!(detect_grid(&screen.picture()), None, "icons alone");
            }
            window(&mut screen, &picture, 1000, 420);
            let shown = Drawing { grid: grid(1029.0, 479.0, cell, 9, 9), ..d };
            assert_found(&shown, &screen, (Some(0), Some(0)));
        }
    }
}

#[test]
fn a_board_crowded_with_stones_keeps_every_line() {
    // Two points in three hold a stone, whole stretches of a line among them, alone and on a
    // desktop with icons.
    for style in [WOOD, WHITE_PAPER, DARK_THEME] {
        let mut d = Drawing::new(style, grid(30.0, 30.0, 26.0, 19, 19));
        let mut seed: u32 = 7;
        for r in 0..19 {
            for c in 0..19 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                match (seed >> 16) % 3 {
                    0 => d.stones.push((c, r, B)),
                    1 => d.stones.push((c, r, W)),
                    _ => {}
                }
            }
        }
        let (w, h) = size_for(&d);
        let picture = d.draw(w, h);
        assert_found(&d, &picture, (Some(0), Some(0)));
        let mut screen = Canvas::new(1600, 1000, [8, 20, 50]);
        icons(&mut screen, 8, 10);
        window(&mut screen, &picture, 900, 300);
        let shown = Drawing { grid: grid(931.0, 361.0, 26.0, 19, 19), ..d };
        assert_found(&shown, &screen, (Some(0), Some(0)));
    }
}

#[test]
fn the_larger_board_is_found_beside_a_small_preview_and_partly_covered() {
    // A board program's window: the board, half its stones placed and a menu open over it, and a
    // small preview of the same position beside it.
    let mut d = Drawing::new(WOOD, grid(30.0, 30.0, 28.0, 19, 19));
    d.stones = (0..19).flat_map(|r| (0..19).filter(move |c| (r + c) % 2 == 0).map(move |c| (c, r, B))).collect();
    let (w, h) = size_for(&d);
    let mut screen = Canvas::new(1100, 760, [43, 43, 45]);
    screen.blit(&d.draw(w, h), 100, 100);
    let small = Drawing { grid: grid(8.0, 8.0, 11.0, 19, 19), ..Drawing::new(WOOD, d.grid) };
    let (w, h) = size_for(&small);
    screen.blit(&small.draw(w, h), 800, 450);
    screen.rect(130, 100, 330, 300, [250, 250, 250]);
    let found = detect_grid(&screen.picture()).expect("a grid");
    assert!((found.cell_width - 28.0).abs() < 0.3, "{found:?}");
}

#[test]
fn a_small_board_on_a_shaded_frame_gains_no_line_from_its_stones() {
    // Ten pixels a square, stones on every other point of the last line, and the board's border
    // shaded just below it: a stone's lower half is no line down to that border.
    for shade in [[30, 28, 24], [190, 180, 160]] {
        let mut d = Drawing::new(WOOD, grid(8.0, 8.0, 10.0, 19, 19));
        d.stones = (0..19).flat_map(|r| (0..19).filter(move |c| (r + c) % 2 == 0).map(move |c| (c, r, B))).collect();
        let (w, h) = size_for(&d);
        let mut screen = Canvas::new(500, 400, shade);
        screen.rect(100, 100 + h as i32, 100 + w as i32, 101 + h as i32, [10, 10, 10]);
        screen.blit(&d.draw(w, h), 100, 100);
        let found = detect_grid(&screen.picture()).expect("a grid");
        assert_eq!((found.columns, found.rows), (19, 19), "{found:?}");
    }
}

#[test]
fn faint_lines_in_a_noisy_or_compressed_picture_are_found() {
    let faint = Style { line: [170, 135, 65], ..WOOD };
    for style in [WOOD, faint, DARK_THEME, WHITE_PAPER] {
        let mut d = Drawing::new(style, grid(33.0, 31.0, 25.0, 11, 9));
        d.stones = vec![(2, 2, B), (3, 2, W), (8, 6, B), (6, 5, W)];
        let (w, h) = size_for(&d);
        let mut canvas = d.draw(w, h);
        canvas.noise(6);
        assert_found(&d, &canvas, (Some(0), Some(0)));
        assert_found(&d, &canvas.jpeg(70), (Some(0), Some(0)));
    }
}

#[test]
fn pictures_without_a_regular_grid_find_none() {
    let (w, h) = (360u32, 300u32);
    // Plain colour, a smooth gradient, noise, and stones with no lines.
    let plain = Canvas::new(w, h, WOOD.ground);
    let mut gradient = Canvas::new(w, h, [0, 0, 0]);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let v = ((x + y) * 255 / (w + h) as i32) as u8;
            gradient.set(x, y, [v, v / 2 + 40, 255 - v]);
        }
    }
    let mut noise = Canvas::new(w, h, [128, 128, 128]);
    noise.noise(90);
    let mut discs = Canvas::new(w, h, WOOD.ground);
    for (i, (cx, cy)) in [(60, 70), (170, 40), (250, 200), (90, 230), (300, 110)].into_iter().enumerate() {
        let colour = if i % 2 == 0 { [20, 20, 20] } else { [240, 240, 240] };
        for dy in -18..=18i32 {
            for dx in -18..=18i32 {
                if dx * dx + dy * dy <= 324 {
                    discs.set(cx + dx, cy + dy, colour);
                }
            }
        }
    }
    for (name, canvas) in [("plain", &plain), ("gradient", &gradient), ("noise", &noise), ("discs", &discs)] {
        assert_eq!(detect_grid(&canvas.picture()), None, "{name}");
    }
    assert_eq!(detect_grid(&Canvas::new(20, 20, WOOD.ground).picture()), None, "too small");
}

// ---------------------------------------------------------------------------- import

fn png_of(w: u32, h: u32) -> Vec<u8> {
    Canvas::new(w, h, [200, 150, 90]).png()
}

#[test]
fn png_jpeg_webp_and_bmp_pictures_decode_to_opaque_rgba() {
    let canvas = Canvas::new(40, 30, [200, 150, 90]);
    let mut webp = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
        .write_image(&canvas.rgba, 40, 30, image::ExtendedColorType::Rgba8)
        .unwrap();
    let mut bmp = Vec::new();
    image::codecs::bmp::BmpEncoder::new(&mut bmp)
        .write_image(&canvas.rgba, 40, 30, image::ExtendedColorType::Rgba8)
        .unwrap();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
        .write_image(&canvas.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>(), 40, 30, image::ExtendedColorType::Rgb8)
        .unwrap();
    for (name, bytes) in [("png", canvas.png()), ("webp", webp), ("bmp", bmp), ("jpeg", jpeg)] {
        let decoded = decode_image(&bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!((decoded.width, decoded.height, decoded.rgba.len()), (40, 30, 40 * 30 * 4), "{name}");
        assert!(decoded.rgba.chunks_exact(4).all(|p| p[3] == 255), "{name}");
    }
    // A transparent pixel shows as the white it is laid on; a half-transparent black as grey.
    let mut clear = RgbaImage::new(2, 1);
    clear.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
    clear.put_pixel(1, 0, image::Rgba([0, 0, 0, 128]));
    let mut bytes = Vec::new();
    clear.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    assert_eq!(decode_image(&bytes).unwrap().rgba, vec![255, 255, 255, 255, 127, 127, 127, 255]);
}

#[test]
fn pixels_from_the_clipboard_meet_the_limits_of_a_file_and_become_opaque() {
    let clear = vec![0, 0, 0, 0, 0, 0, 0, 128];
    assert_eq!(DecodedImage::from_rgba(2, 1, clear).unwrap().rgba, vec![255, 255, 255, 255, 127, 127, 127, 255]);
    assert!(matches!(DecodedImage::from_rgba(12_001, 1, vec![0; 12_001 * 4]), Err(ImageRejection::TooManyPixels { width: 12_001, .. })));
    assert!(matches!(DecodedImage::from_rgba(6_000, 5_000, Vec::new()), Err(ImageRejection::TooManyPixels { .. })), "30 megapixels");
    assert_eq!(DecodedImage::from_rgba(2, 2, vec![0; 12]), Err(ImageRejection::Corrupt), "fewer pixels than it says");
}

/// `png` with the size in its header changed to `w` x `h` (and the header's checksum fixed): a
/// small file that declares a huge picture.
fn declaring(png: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = png.to_vec();
    // Signature (8), IHDR length (4), "IHDR" (4), then width and height.
    out[16..20].copy_from_slice(&w.to_be_bytes());
    out[20..24].copy_from_slice(&h.to_be_bytes());
    let mut crc = flate2::Crc::new();
    crc.update(&out[12..29]);
    out[29..33].copy_from_slice(&crc.sum().to_be_bytes());
    out
}

#[test]
fn oversized_damaged_and_foreign_pictures_are_refused_before_decoding() {
    // Declared sizes whose pixels would take gigabytes: refused from the header alone (a decode
    // would abort the test on allocation).
    let small = png_of(4, 4);
    assert_eq!(
        decode_image(&declaring(&small, 60_000, 60_000)),
        Err(ImageRejection::TooManyPixels { width: 60_000, height: 60_000, max_side: 12_000, max_megapixels: 25 })
    );
    assert!(matches!(decode_image(&declaring(&small, 12_001, 10)), Err(ImageRejection::TooManyPixels { width: 12_001, .. })));
    assert!(matches!(decode_image(&declaring(&small, 6_000, 5_000)), Err(ImageRejection::TooManyPixels { .. })), "30 megapixels");
    // A BMP header declaring 50000 x 50000 in 24 bits.
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(54u32 + 16).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&50_000i32.to_le_bytes());
    bmp.extend_from_slice(&50_000i32.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    bmp.extend_from_slice(&[0; 16]);
    assert!(matches!(decode_image(&bmp), Err(ImageRejection::TooManyPixels { width: 50_000, height: 50_000, .. })));
    // Too many bytes: refused by its length, whatever it holds.
    assert_eq!(decode_image(&vec![0; MAX_IMAGE_BYTES + 1]), Err(ImageRejection::TooLarge { max_mib: 32 }));
    assert_eq!(check_size(MAX_IMAGE_BYTES as u64 + 1), Err(ImageRejection::TooLarge { max_mib: 32 }));
    assert_eq!(check_size(MAX_IMAGE_BYTES as u64), Ok(()));
    assert_eq!(check_size(0), Err(ImageRejection::Empty));
    assert_eq!(decode_image(&[]), Err(ImageRejection::Empty));
    // Cut short: damaged.
    let whole = png_of(64, 64);
    assert_eq!(decode_image(&whole[..whole.len() / 2]), Err(ImageRejection::Corrupt));
    // Other formats and no picture at all.
    let mut gif = Vec::new();
    RgbaImage::new(4, 4).write_to(&mut Cursor::new(&mut gif), image::ImageFormat::Gif).unwrap();
    assert_eq!(decode_image(&gif), Err(ImageRejection::Unsupported));
    assert_eq!(decode_image(b"(;GM[1]SZ[19];B[pd])"), Err(ImageRejection::Unsupported));
}

#[test]
fn capture_settings_keep_their_ranges_and_old_files_gain_the_default_sensitivity() {
    assert_eq!(CaptureSettings::default().out_of_range(), None);
    let old: CaptureSettings = serde_json::from_str(r#"{"blackOffset":100,"blackPercent":30,"whiteOffset":90,"whitePercent":12,"grayOffset":33}"#).unwrap();
    assert_eq!(old.sensitivity, 50);
    for (bad, setting, min, max) in [
        (CaptureSettings { black_offset: 256, ..Default::default() }, "blackOffset", 0, 255),
        (CaptureSettings { black_percent: 0, ..Default::default() }, "blackPercent", 1, 100),
        (CaptureSettings { white_offset: -1, ..Default::default() }, "whiteOffset", 0, 255),
        (CaptureSettings { white_percent: 101, ..Default::default() }, "whitePercent", 1, 100),
        (CaptureSettings { gray_offset: 256, ..Default::default() }, "grayOffset", 0, 255),
        (CaptureSettings { sensitivity: 101, ..Default::default() }, "sensitivity", 0, 100),
    ] {
        let out = bad.out_of_range().expect(setting);
        assert_eq!((out.setting, out.min, out.max), (setting, min, max));
    }
}
