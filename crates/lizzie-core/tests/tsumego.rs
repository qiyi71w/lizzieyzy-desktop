//! 死活围墙 and 抓取死活题: modern pure-function frame invariants (contour-based automatic
//! attacker detection, structured empty/all-edges/invalid-wall outcomes, 4-direction & non-square
//! symmetry, flexible 4-corner/edge ko-threat placement, frame komi & allow-box coordinates),
//! settings backward compatibility, 抓取前隐藏主窗口, and workbench 死活分析 session commands
//! through the public `Workbench::tsumego` operation.

use lizzie_core::api::{CommandResult, TsumegoCommand, TsumegoEnterOutcome, TsumegoPhase};
use lizzie_core::engine::gtp::LaunchSpec;
use lizzie_core::engine::runtime::{EngineIo, InstanceId, Launcher};
use lizzie_core::formats;
use lizzie_core::record::{BoardSize, GameRecord, Point, RecordFormat, Stone, ROOT};
use lizzie_core::settings::{Storage, TsumegoFrameSettings, TsumegoSettings};
use lizzie_core::tsumego::capture::CapturedProblem;
use lizzie_core::tsumego::{
    build_frame, max_wall_distance, Frame, FrameOptions, FrameOutcome, TsumegoAttacker, TsumegoKoThreat,
    MAX_FRAME_KOMI, MIN_WALL_DISTANCE,
};
use lizzie_core::workbench::{OpenOrigin, Workbench};

const SIZE: BoardSize = BoardSize::STANDARD;
const B: Stone = Stone::Black;
const W: Stone = Stone::White;

// ---------------------------------------------------------------------------- frame helpers

fn board_of(size: BoardSize, stones: &[(Stone, &[(u16, u16)])]) -> Vec<Option<Stone>> {
    let mut b = vec![None; size.area()];
    for (color, points) in stones {
        for &(x, y) in *points {
            b[size.index(Point { x, y })] = Some(*color);
        }
    }
    b
}

fn board(stones: &[(Stone, &[(u16, u16)])]) -> Vec<Option<Stone>> {
    board_of(SIZE, stones)
}

fn black_surrounds_white() -> Vec<Option<Stone>> {
    board(&[
        (W, &[(9, 9), (10, 9)]),
        (
            B,
            &[
                (8, 8),
                (9, 8),
                (10, 8),
                (11, 8),
                (8, 9),
                (11, 9),
                (8, 10),
                (9, 10),
                (10, 10),
                (11, 10),
            ],
        ),
    ])
}

fn options(wall: i32, attacker: TsumegoAttacker, ko: TsumegoKoThreat) -> FrameOptions {
    FrameOptions {
        attacker,
        ko_threat: ko,
        wall_distance: wall,
    }
}

fn plain(wall: i32) -> FrameOptions {
    options(wall, TsumegoAttacker::Auto, TsumegoKoThreat::None)
}

fn at_of(size: BoardSize, stones: &[Option<Stone>], x: u16, y: u16) -> Option<Stone> {
    stones[size.index(Point { x, y })]
}

fn at(stones: &[Option<Stone>], x: u16, y: u16) -> Option<Stone> {
    at_of(SIZE, stones, x, y)
}

fn flip_x(size: BoardSize, stones: &[Option<Stone>]) -> Vec<Option<Stone>> {
    let mut out = vec![None; size.area()];
    for y in 0..size.height {
        for x in 0..size.width {
            let p = Point { x, y };
            let q = Point {
                x: size.width - 1 - x,
                y,
            };
            out[size.index(q)] = stones[size.index(p)];
        }
    }
    out
}

fn flip_y(size: BoardSize, stones: &[Option<Stone>]) -> Vec<Option<Stone>> {
    let mut out = vec![None; size.area()];
    for y in 0..size.height {
        for x in 0..size.width {
            let p = Point { x, y };
            let q = Point {
                x,
                y: size.height - 1 - y,
            };
            out[size.index(q)] = stones[size.index(p)];
        }
    }
    out
}

fn transpose(size: BoardSize, stones: &[Option<Stone>]) -> (BoardSize, Vec<Option<Stone>>) {
    let tsize = BoardSize {
        width: size.height,
        height: size.width,
    };
    let mut out = vec![None; tsize.area()];
    for y in 0..size.height {
        for x in 0..size.width {
            out[tsize.index(Point { x: y, y: x })] = stones[size.index(Point { x, y })];
        }
    }
    (tsize, out)
}

fn swap_colors(stones: &[Option<Stone>]) -> Vec<Option<Stone>> {
    stones.iter().map(|s| s.map(Stone::opposite)).collect()
}

/// Checks universal modern tsumego frame invariants on any built frame.
fn assert_frame_invariants(size: BoardSize, original: &[Option<Stone>], wall_distance: i32, frame: &Frame) {
    assert_eq!(frame.stones.len(), size.area());
    assert!(frame.komi.is_finite(), "frame komi must be finite");
    assert!(
        (-MAX_FRAME_KOMI..=MAX_FRAME_KOMI).contains(&frame.komi),
        "frame komi {} outside legal bounds",
        frame.komi
    );

    // 1. Every original stone is preserved untouched and sits inside `problem_points`.
    let mut problem_set = vec![false; size.area()];
    for &p in &frame.problem_points {
        assert!(p.x < size.width && p.y < size.height, "problem point out of bounds: {p:?}");
        problem_set[size.index(p)] = true;
    }
    let mut min_x = size.width;
    let mut max_x = 0u16;
    let mut min_y = size.height;
    let mut max_y = 0u16;
    for y in 0..size.height {
        for x in 0..size.width {
            let p = Point { x, y };
            let idx = size.index(p);
            if let Some(c) = original[idx] {
                assert_eq!(frame.stones[idx], Some(c), "original stone at {p:?} modified");
                assert!(problem_set[idx], "original stone at {p:?} missing from problem_points");
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            } else if problem_set[idx] {
                assert_eq!(frame.stones[idx], None, "empty problem interior point {p:?} polluted");
            }
        }
    }

    // 2. Every cover-wall point around the problem box holds an attacker stone.
    let gap = i64::from(wall_distance) + 1;
    let (w, h) = (i64::from(size.width), i64::from(size.height));
    let left = if i64::from(min_x) - gap > 0 { i64::from(min_x) - gap } else { -1 };
    let right = if i64::from(max_x) + gap < w - 1 { i64::from(max_x) + gap } else { w };
    let top = if i64::from(min_y) - gap > 0 { i64::from(min_y) - gap } else { -1 };
    let bottom = if i64::from(max_y) + gap < h - 1 { i64::from(max_y) + gap } else { h };

    let mut wall_set = vec![false; size.area()];
    for y in 0..h {
        for x in 0..w {
            let on_v = (x == left || x == right) && y >= top && y <= bottom;
            let on_h = (y == top || y == bottom) && x >= left && x <= right;
            if on_v || on_h {
                let p = Point { x: x as u16, y: y as u16 };
                wall_set[size.index(p)] = true;
                assert_eq!(
                    frame.stones[size.index(p)],
                    Some(frame.attacker),
                    "cover wall at {p:?} must be attacker {:?}",
                    frame.attacker
                );
            }
        }
    }

    // 3. Placed ko-threat points are disjoint from problem interior & cover wall, and never
    //    touch the problem interior or cover wall orthogonally.
    for &p in &frame.ko_threat_points {
        assert!(p.x < size.width && p.y < size.height, "ko threat point out of bounds: {p:?}");
        let idx = size.index(p);
        assert!(original[idx].is_none(), "ko threat overwrote original stone at {p:?}");
        assert!(!problem_set[idx], "ko threat entered problem interior at {p:?}");
        assert!(!wall_set[idx], "ko threat overwrote cover wall at {p:?}");
        for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = i32::from(p.x) + dx;
            let ny = i32::from(p.y) + dy;
            if nx >= 0 && ny >= 0 && nx < i32::from(size.width) && ny < i32::from(size.height) {
                let nidx = size.index(Point { x: nx as u16, y: ny as u16 });
                assert!(!problem_set[nidx], "ko threat at {p:?} touches problem interior");
                assert!(!wall_set[nidx], "ko threat at {p:?} touches outer cover wall");
            }
        }
    }

    // 4. `allow_points()` is sorted, unique, and equals problem_points U ko_threat_points.
    let allow = frame.allow_points();
    for pair in allow.windows(2) {
        assert!((pair[0].y, pair[0].x) < (pair[1].y, pair[1].x), "allow_points not strictly sorted");
    }
    for &p in &frame.problem_points {
        assert!(allow.contains(&p), "allow_points missing problem point {p:?}");
    }
    for &p in &frame.ko_threat_points {
        assert!(allow.contains(&p), "allow_points missing ko-threat point {p:?}");
    }
    assert_eq!(allow.len(), frame.problem_points.len() + frame.ko_threat_points.len());

    // 5. Every connected group containing any frame-placed stone must have at least 1 liberty so
    //    KataGo (`set_position`) and GTP engines (`play`) never reject the framed board as illegal.
    let mut visited = vec![false; size.area()];
    for y in 0..size.height {
        for x in 0..size.width {
            let start = size.index(Point { x, y });
            let Some(color) = frame.stones[start] else {
                continue;
            };
            if visited[start] {
                continue;
            }
            let mut stack = vec![Point { x, y }];
            visited[start] = true;
            let mut has_frame_stone = false;
            let mut has_liberty = false;
            while let Some(cur) = stack.pop() {
                let ci = size.index(cur);
                if original[ci].is_none() {
                    has_frame_stone = true;
                }
                for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = i32::from(cur.x) + dx;
                    let ny = i32::from(cur.y) + dy;
                    if nx < 0 || ny < 0 || nx >= i32::from(size.width) || ny >= i32::from(size.height) {
                        continue;
                    }
                    let np = Point {
                        x: nx as u16,
                        y: ny as u16,
                    };
                    let ni = size.index(np);
                    match frame.stones[ni] {
                        None => has_liberty = true,
                        Some(c) if c == color && !visited[ni] => {
                            visited[ni] = true;
                            stack.push(np);
                        }
                        _ => {}
                    }
                }
            }
            if has_frame_stone {
                assert!(
                    has_liberty,
                    "zero-liberty frame stone group of {color:?} starting at ({x}, {y}) on {size:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------- 1. Auto attacker

#[test]
fn automatic_attacker_detects_outer_enclosure_on_corner_edge_and_center_problems() {
    // Corner big-dragon problem: 12 White defender stones inside top-left corner, surrounded by
    // only 7 Black attacker stones outside (defender has MORE stones than attacker).
    let corner_big_white_dragon = board(&[
        (
            W,
            &[
                (0, 0), (1, 0), (2, 0), (3, 0),
                (0, 1), (1, 1), (3, 1),
                (0, 2), (2, 2), (3, 2),
                (0, 3), (1, 3),
            ],
        ),
        (
            B,
            &[
                (4, 0), (4, 1), (4, 2), (4, 3), (3, 3), (2, 4), (0, 4),
            ],
        ),
    ]);
    // Same corner big dragon with sparse 2-space-jump Black shell (only 4 Black stones vs 12 White).
    let corner_sparse_shell = board(&[
        (
            W,
            &[
                (0, 0), (1, 0), (2, 0), (3, 0),
                (0, 1), (1, 1), (2, 1), (3, 1),
                (0, 2), (1, 2), (2, 2), (3, 2),
            ],
        ),
        (B, &[(4, 0), (4, 3), (2, 3), (0, 3)]),
    ]);
    // Corner problem where inner defender pokes out on the 1st line while attacker wraps outside.
    let corner_defender_first_line_poke = board(&[
        (
            W,
            &[
                (0, 0), (1, 0), (2, 0), (3, 0), (5, 0),
                (0, 1), (1, 1), (0, 2), (0, 3),
            ],
        ),
        (B, &[(4, 1), (4, 2), (3, 3), (2, 3), (1, 3)]),
    ]);
    // Top-edge problem: 11 White stones inside, surrounded by 8 Black stones outside.
    let top_edge_big_dragon = board(&[
        (
            W,
            &[
                (7, 0), (8, 0), (9, 0), (10, 0), (11, 0),
                (7, 1), (9, 1), (11, 1),
                (7, 2), (8, 2), (10, 2),
            ],
        ),
        (
            B,
            &[
                (6, 0), (6, 1), (6, 2),
                (7, 3), (9, 3), (11, 3),
                (12, 2), (12, 0),
            ],
        ),
    ]);
    // Center problem: 9 White stones in a 3×3 dragon inside, 8 Black stones in a surrounding net.
    let center_big_dragon = board(&[
        (
            W,
            &[
                (8, 8), (9, 8), (10, 8),
                (8, 9), (9, 9), (10, 9),
                (8, 10), (9, 10), (10, 10),
            ],
        ),
        (
            B,
            &[
                (7, 8), (7, 10), (11, 8), (11, 10),
                (8, 7), (10, 7), (8, 11), (10, 11),
            ],
        ),
    ]);

    let cases: &[(&str, Vec<Option<Stone>>, Stone)] = &[
        ("top-left big dragon (B attacks W)", corner_big_white_dragon.clone(), B),
        ("top-left big dragon swapped (W attacks B)", swap_colors(&corner_big_white_dragon), W),
        ("top-right big dragon (B attacks W)", flip_x(SIZE, &corner_big_white_dragon), B),
        ("bottom-left big dragon (B attacks W)", flip_y(SIZE, &corner_big_white_dragon), B),
        ("bottom-right big dragon (W attacks B)", swap_colors(&flip_x(SIZE, &flip_y(SIZE, &corner_big_white_dragon))), W),
        ("corner sparse outer shell (4 B vs 12 W)", corner_sparse_shell.clone(), B),
        ("corner sparse outer shell swapped (4 W vs 12 B)", swap_colors(&corner_sparse_shell), W),
        ("corner with defender 1st-line poke", corner_defender_first_line_poke, B),
        ("top-edge big dragon (8 B vs 11 W)", top_edge_big_dragon.clone(), B),
        ("bottom-edge big dragon (8 W vs 11 B)", swap_colors(&flip_y(SIZE, &top_edge_big_dragon)), W),
        ("left-edge big dragon", transpose(SIZE, &top_edge_big_dragon).1, B),
        ("right-edge big dragon", flip_x(SIZE, &transpose(SIZE, &top_edge_big_dragon).1), B),
        ("center big dragon (8 B vs 9 W)", center_big_dragon.clone(), B),
        ("center big dragon swapped (8 W vs 9 B)", swap_colors(&center_big_dragon), W),
    ];

    for (name, stones, expected_attacker) in cases {
        // Test with both `black_to_play = true` and `false` to ensure detection does not depend
        // on turn when enclosure is unambiguous.
        for black_to_play in [true, false] {
            let outcome = build_frame(SIZE, stones, black_to_play, &plain(1));
            let FrameOutcome::Built(frame) = outcome else {
                panic!("{name}: expected Built, got {outcome:?}");
            };
            assert_eq!(
                frame.attacker, *expected_attacker,
                "{name} (black_to_play={black_to_play})"
            );
            assert_frame_invariants(SIZE, stones, 1, &frame);
        }
    }

    // Complete geometric symmetry falls back to effective side to play (Black on Keep+Black,
    // White on Keep+White or forced White).
    let center_tie = board(&[(B, &[(8, 8), (9, 8)]), (W, &[(8, 9), (9, 9)])]);
    let corner_diag_tie = board(&[(B, &[(0, 1), (1, 2)]), (W, &[(1, 0), (2, 1)])]);
    for (name, stones) in [("center tie", &center_tie), ("corner diagonal tie", &corner_diag_tie)] {
        let b_turn = build_frame(SIZE, stones, true, &plain(1)).into_frame().unwrap();
        let w_turn = build_frame(SIZE, stones, false, &plain(1)).into_frame().unwrap();
        assert_eq!(b_turn.attacker, B, "{name} should fall back to Black when Black plays");
        assert_eq!(w_turn.attacker, W, "{name} should fall back to White when White plays");
    }

    // Explicit attacker selection always overrides Auto and reports the chosen side.
    let forced_w = build_frame(
        SIZE,
        &corner_big_white_dragon,
        true,
        &options(1, TsumegoAttacker::White, TsumegoKoThreat::None),
    )
    .into_frame()
    .unwrap();
    assert_eq!(forced_w.attacker, W);
    let forced_b = build_frame(
        SIZE,
        &swap_colors(&corner_big_white_dragon),
        false,
        &options(1, TsumegoAttacker::Black, TsumegoKoThreat::None),
    )
    .into_frame()
    .unwrap();
    assert_eq!(forced_b.attacker, B);
}

// ---------------------------------------------------------------------------- 2. Structured non-framing

#[test]
fn empty_board_all_edges_touched_and_invalid_wall_distance_return_structured_outcomes() {
    // Empty boards never generate any frame stones.
    for size in [
        BoardSize { width: 9, height: 9 },
        BoardSize { width: 13, height: 19 },
        BoardSize::STANDARD,
    ] {
        let empty = vec![None; size.area()];
        assert_eq!(build_frame(size, &empty, true, &plain(1)), FrameOutcome::EmptyBoard);
    }

    // Stones reaching all four edges return `AllEdgesTouched`.
    let edges = board(&[(B, &[(0, 9), (18, 9), (9, 0)]), (W, &[(9, 18)])]);
    assert!(matches!(
        build_frame(SIZE, &edges, true, &plain(1)),
        FrameOutcome::AllEdgesTouched { .. }
    ));

    // Nearly full board also returns `AllEdgesTouched`.
    let mut full = vec![None; SIZE.area()];
    for x in 0..19u16 {
        for y in 0..19u16 {
            if (x, y) != (9, 9) {
                full[SIZE.index(Point { x, y })] = Some(if (x + y) % 2 == 0 { B } else { W });
            }
        }
    }
    assert!(matches!(
        build_frame(
            SIZE,
            &full,
            true,
            &options(1, TsumegoAttacker::Auto, TsumegoKoThreat::Both),
        ),
        FrameOutcome::AllEdgesTouched { .. }
    ));

    // Invalid wall distances (<= 0 or > max_wall_distance(size)) are explicitly rejected.
    for (size, expected_max) in [
        (BoardSize { width: 9, height: 9 }, 6),
        (BoardSize { width: 13, height: 13 }, 10),
        (BoardSize { width: 19, height: 19 }, 16),
        (BoardSize { width: 13, height: 19 }, 16),
        (BoardSize { width: 19, height: 13 }, 16),
        (BoardSize { width: 3, height: 3 }, 0),
    ] {
        assert_eq!(max_wall_distance(size), expected_max);
        let stone = board_of(size, &[(B, &[(0, 0)])]);
        for bad in [-5, -1, 0, expected_max + 1, expected_max + 10] {
            assert_eq!(
                build_frame(size, &stone, true, &plain(bad)),
                FrameOutcome::InvalidWallDistance {
                    min: MIN_WALL_DISTANCE,
                    max: expected_max,
                },
                "size {size:?} wall_distance {bad}"
            );
        }
    }
}

// ---------------------------------------------------------------------------- 3. 4-direction & non-square symmetry

#[test]
fn square_and_nonsquare_boards_preserve_invariants_across_all_four_directions() {
    let sizes = [
        BoardSize { width: 9, height: 9 },
        BoardSize { width: 13, height: 13 },
        BoardSize { width: 19, height: 19 },
        BoardSize { width: 13, height: 19 },
        BoardSize { width: 19, height: 13 },
    ];

    for size in sizes {
        let (w, h) = (size.width, size.height);
        // Build problems anchored at all four corners/edges plus center.
        let top_left = board_of(
            size,
            &[(W, &[(0, 0), (1, 0), (0, 1)]), (B, &[(2, 0), (2, 1), (1, 2), (0, 2)])],
        );
        let top_right = flip_x(size, &top_left);
        let bottom_left = flip_y(size, &top_left);
        let bottom_right = flip_x(size, &bottom_left);
        let left_mid_y = h / 2;
        let left_edge = board_of(
            size,
            &[
                (W, &[(0, left_mid_y), (1, left_mid_y)]),
                (
                    B,
                    &[
                        (0, left_mid_y - 1),
                        (1, left_mid_y - 1),
                        (2, left_mid_y - 1),
                        (2, left_mid_y),
                        (2, left_mid_y + 1),
                        (1, left_mid_y + 1),
                        (0, left_mid_y + 1),
                    ],
                ),
            ],
        );
        let right_edge = flip_x(size, &left_edge);
        let top_mid_x = w / 2;
        let top_edge = board_of(
            size,
            &[
                (W, &[(top_mid_x, 0), (top_mid_x, 1)]),
                (
                    B,
                    &[
                        (top_mid_x - 1, 0),
                        (top_mid_x - 1, 1),
                        (top_mid_x - 1, 2),
                        (top_mid_x, 2),
                        (top_mid_x + 1, 2),
                        (top_mid_x + 1, 1),
                        (top_mid_x + 1, 0),
                    ],
                ),
            ],
        );
        let bottom_edge = flip_y(size, &top_edge);
        let cx = w / 2;
        let cy = h / 2;
        let center = board_of(
            size,
            &[
                (W, &[(cx, cy)]),
                (
                    B,
                    &[
                        (cx - 1, cy - 1),
                        (cx, cy - 1),
                        (cx + 1, cy - 1),
                        (cx - 1, cy),
                        (cx + 1, cy),
                        (cx - 1, cy + 1),
                        (cx, cy + 1),
                        (cx + 1, cy + 1),
                    ],
                ),
            ],
        );

        let positions: &[(&str, &Vec<Option<Stone>>)] = &[
            ("top-left", &top_left),
            ("top-right", &top_right),
            ("bottom-left", &bottom_left),
            ("bottom-right", &bottom_right),
            ("left-edge", &left_edge),
            ("right-edge", &right_edge),
            ("top-edge", &top_edge),
            ("bottom-edge", &bottom_edge),
            ("center", &center),
        ];

        for (label, stones) in positions {
            for ko in [
                TsumegoKoThreat::None,
                TsumegoKoThreat::Attacker,
                TsumegoKoThreat::Defender,
                TsumegoKoThreat::Both,
            ] {
                let opts = options(1, TsumegoAttacker::Auto, ko);
                let FrameOutcome::Built(frame) = build_frame(size, stones, true, &opts) else {
                    panic!("{size:?} {label} {ko:?}: expected Built");
                };
                assert_eq!(frame.attacker, B, "{size:?} {label}");
                assert_frame_invariants(size, stones, 1, &frame);
                if ko == TsumegoKoThreat::None {
                    assert!(frame.ko_threat_points.is_empty());
                    assert!(frame.no_room.is_empty());
                } else {
                    // Every requested side not in `no_room` contributed ko-threat points.
                    let requested = match ko {
                        TsumegoKoThreat::Both => 2,
                        TsumegoKoThreat::Attacker | TsumegoKoThreat::Defender => 1,
                        TsumegoKoThreat::None => 0,
                    };
                    if frame.no_room.len() < requested {
                        assert!(
                            !frame.ko_threat_points.is_empty(),
                            "{size:?} {label} {ko:?}: placed ko threat must export ko_threat_points"
                        );
                    } else {
                        assert!(
                            frame.ko_threat_points.is_empty(),
                            "{size:?} {label} {ko:?}: no_room for all requested sides yet points placed"
                        );
                    }
                }
            }
        }

        // Exact mirror symmetry between left-edge and right-edge (no reverse fill on right!).
        let left_frame = build_frame(size, &left_edge, true, &plain(1)).into_frame().unwrap();
        let right_frame = build_frame(size, &right_edge, true, &plain(1)).into_frame().unwrap();
        assert_eq!(
            flip_x(size, &left_frame.stones),
            right_frame.stones,
            "{size:?}: right-anchored frame must be the exact mirror of left-anchored frame"
        );
        assert_eq!(left_frame.komi, right_frame.komi);

        // Exact mirror symmetry between top-edge and bottom-edge.
        let top_frame = build_frame(size, &top_edge, true, &plain(1)).into_frame().unwrap();
        let bottom_frame = build_frame(size, &bottom_edge, true, &plain(1)).into_frame().unwrap();
        assert_eq!(
            flip_y(size, &top_frame.stones),
            bottom_frame.stones,
            "{size:?}: bottom-anchored frame must be the exact mirror of top-anchored frame"
        );
        assert_eq!(top_frame.komi, bottom_frame.komi);
    }

    // Exact transpose symmetry between 13×19 and 19×13 (eliminates non-square `h`/`w` bug).
    let tall = BoardSize { width: 13, height: 19 };
    let tall_left = board_of(
        tall,
        &[
            (W, &[(0, 9), (1, 9)]),
            (B, &[(0, 8), (1, 8), (2, 8), (2, 9), (2, 10), (1, 10), (0, 10)]),
        ],
    );
    let (wide, wide_top) = transpose(tall, &tall_left);
    let tall_frame = build_frame(tall, &tall_left, true, &plain(1)).into_frame().unwrap();
    let wide_frame = build_frame(wide, &wide_top, true, &plain(1)).into_frame().unwrap();
    assert_eq!(
        transpose(tall, &tall_frame.stones).1,
        wide_frame.stones,
        "19×13 top frame must be exact transpose of 13×19 left frame"
    );
    assert_eq!(tall_frame.komi, wide_frame.komi);

    // Right-side `remain == 0` regression on 19×8 (`board_area = 152`, `half_with_komi = 80`,
    // `80 % 8 == 0`), where legacy Java filled defender stones into the attacker's territory:
    // verify exact left/right mirror symmetry and that no defender stone leaks into the right half.
    let rem_zero = BoardSize { width: 19, height: 8 };
    let right_rem_zero = board_of(
        rem_zero,
        &[(W, &[(18, 3), (17, 3)]), (B, &[(18, 2), (17, 2), (16, 2), (16, 3), (16, 4), (17, 4), (18, 4)])],
    );
    let left_rem_zero = flip_x(rem_zero, &right_rem_zero);
    let r_frame = build_frame(rem_zero, &right_rem_zero, true, &plain(1)).into_frame().unwrap();
    let l_frame = build_frame(rem_zero, &left_rem_zero, true, &plain(1)).into_frame().unwrap();
    assert_eq!(flip_x(rem_zero, &l_frame.stones), r_frame.stones);
    assert_frame_invariants(rem_zero, &right_rem_zero, 1, &r_frame);
    // On the attacker's right half (x >= 9, outside the problem interior), no White stone may appear.
    for y in 0..rem_zero.height {
        for x in 9..rem_zero.width {
            let p = Point { x, y };
            if !r_frame.problem_points.contains(&p) {
                assert_ne!(
                    at_of(rem_zero, &r_frame.stones, x, y),
                    Some(W),
                    "defender stone leaked into attacker half at {p:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------- 4. Flexible ko threats & komi

#[test]
fn ko_threats_scan_all_corners_and_safe_edges_and_only_report_no_room_when_genuinely_full() {
    // Classic Java regression: large bottom problem (Subcase 2, `top = 8`, `bottom = 19`) where
    // Java checked `bottom < 4` or fixed corner and falsely reported `no_room` even though
    // vertical 2×4 corner space exists at BottomLeft (x = 0..=1, y = 15..=18).
    let large_bottom = board(&[
        (W, &[(7, 12), (8, 12), (9, 12), (10, 12), (7, 13), (10, 13)]),
        (
            B,
            &[
                (5, 10), (7, 10), (9, 10), (11, 10), (13, 10),
                (5, 14), (13, 14), (5, 18), (13, 18),
            ],
        ),
    ]);
    let both = options(1, TsumegoAttacker::Auto, TsumegoKoThreat::Both);
    let bottom_frame = build_frame(SIZE, &large_bottom, true, &both).into_frame().unwrap();
    assert_eq!(bottom_frame.attacker, B);
    assert!(
        bottom_frame.no_room.is_empty(),
        "large bottom problem has room for both ko threats, got no_room={:?}",
        bottom_frame.no_room
    );
    assert_eq!(bottom_frame.ko_threat_points.len(), 16, "two 4×2/2×4 corner ko threats");
    assert_frame_invariants(SIZE, &large_bottom, 1, &bottom_frame);

    // Corner problem in each of the 4 corners places both ko threats cleanly with empty `no_room`.
    let corner_tl = board(&[
        (W, &[(1, 1), (2, 1)]),
        (B, &[(0, 0), (0, 1), (0, 2), (1, 2), (2, 2), (3, 1)]),
    ]);
    for (name, stones) in [
        ("top-left", corner_tl.clone()),
        ("top-right", flip_x(SIZE, &corner_tl)),
        ("bottom-left", flip_y(SIZE, &corner_tl)),
        ("bottom-right", flip_x(SIZE, &flip_y(SIZE, &corner_tl))),
    ] {
        let f = build_frame(SIZE, &stones, true, &both).into_frame().unwrap();
        assert!(f.no_room.is_empty(), "{name}: expected both ko threats placed, got {:?}", f.no_room);
        assert_eq!(f.ko_threat_points.len(), 16, "{name}: expected two corner ko threats");
        assert_frame_invariants(SIZE, &stones, 1, &f);
    }

    // 9×9 board corner problem: defender only has 3 checkerboard columns (x = 6..=8) — vertical
    // 2×4 ko threat fits cleanly where horizontal 4×2 would not!
    let s9 = BoardSize { width: 9, height: 9 };
    let corner_9 = board_of(s9, &[(W, &[(0, 0), (1, 0)]), (B, &[(2, 0), (2, 1), (1, 1), (0, 1)])]);
    let f9 = build_frame(s9, &corner_9, true, &both).into_frame().unwrap();
    assert!(
        !f9.no_room.contains(&B),
        "9×9 vertical 2×4 ko threat should fit in defender territory: {:?}",
        f9.no_room
    );
    assert_frame_invariants(s9, &corner_9, 1, &f9);

    // When all four corners of the attacker's territory are blocked (top corners occupied by the
    // problem, bottom corners in defender territory) but a 5-point safe edge strip remains inside
    // attacker territory, the fallback edge ko-threat placement succeeds with empty `no_room`.
    let s21 = BoardSize { width: 21, height: 21 };
    let top_strip = board_of(s21, &[(W, &[(1, 0), (19, 0)]), (B, &[(0, 0), (20, 0)])]);
    let f_edge = build_frame(
        s21,
        &top_strip,
        true,
        &options(1, TsumegoAttacker::Black, TsumegoKoThreat::Both),
    )
    .into_frame()
    .unwrap();
    assert!(
        f_edge.no_room.is_empty(),
        "safe edge ko-threat fallback should place Defender's threat: {:?}",
        f_edge.no_room
    );
    assert_eq!(f_edge.ko_threat_points.len(), 18, "one 4×2 corner threat (8) + one 5×2 edge threat (10)");
    assert_frame_invariants(s21, &top_strip, 1, &f_edge);

    // Genuinely cramped large center problem (`x = 3..=15, y = 3..=15`, walls at `1` and `17`)
    // leaves only a 1-line rim around the board: genuinely no room for either side.
    let cramped = board(&[
        (W, &[(8, 8), (9, 8), (10, 8)]),
        (B, &[(3, 3), (15, 3), (3, 15), (15, 15)]),
    ]);
    let f_cramped = build_frame(SIZE, &cramped, true, &both).into_frame().unwrap();
    assert_eq!(f_cramped.no_room, vec![B, W]);
    assert!(f_cramped.ko_threat_points.is_empty());
    assert_frame_invariants(SIZE, &cramped, 1, &f_cramped);

    // Tight-rim & maximum-wall-distance boards (`4×4`, `5×5`, and `wall_distance = max_wall_distance`
    // on `9×9`, `13×13`, `19×19`, `13×19`) must never emit a zero-liberty defender group.
    for (size, wall) in [
        (BoardSize { width: 4, height: 4 }, 1),
        (BoardSize { width: 5, height: 5 }, 1),
        (BoardSize { width: 9, height: 9 }, max_wall_distance(BoardSize { width: 9, height: 9 })),
        (BoardSize { width: 13, height: 13 }, max_wall_distance(BoardSize { width: 13, height: 13 })),
        (BoardSize { width: 19, height: 19 }, max_wall_distance(BoardSize { width: 19, height: 19 })),
        (BoardSize { width: 13, height: 19 }, max_wall_distance(BoardSize { width: 13, height: 19 })),
    ] {
        let corner_stone = board_of(size, &[(B, &[(0, 0)])]);
        let f = build_frame(
            size,
            &corner_stone,
            true,
            &options(wall, TsumegoAttacker::Black, TsumegoKoThreat::Both),
        )
        .into_frame()
        .unwrap();
        assert_frame_invariants(size, &corner_stone, wall, &f);
    }
}

#[test]
fn wall_distance_moves_wall_side_to_play_and_komi_stay_symmetric() {
    let close = build_frame(SIZE, &black_surrounds_white(), true, &plain(1))
        .into_frame()
        .unwrap();
    let far = build_frame(SIZE, &black_surrounds_white(), true, &plain(3))
        .into_frame()
        .unwrap();
    assert_ne!(close.stones, far.stones);
    assert_eq!(at(&close.stones, 6, 9), Some(B));
    assert_eq!(at(&far.stones, 6, 9), None);
    assert_eq!(at(&far.stones, 4, 9), Some(B));
    assert_frame_invariants(SIZE, &black_surrounds_white(), 1, &close);
    assert_frame_invariants(SIZE, &black_surrounds_white(), 3, &far);

    // The side to play is the problem's.
    for black in [true, false] {
        let frame = build_frame(SIZE, &black_surrounds_white(), black, &plain(1)).into_frame().unwrap();
        assert_eq!(frame.black_to_play, black);
    }

    // Komi negates symmetrically when attacker swaps colour.
    let corner = board(&[
        (W, &[(1, 1), (2, 1)]),
        (B, &[(0, 0), (0, 1), (0, 2), (1, 2), (2, 2), (3, 1)]),
    ]);
    let b_corner = build_frame(SIZE, &corner, true, &plain(1)).into_frame().unwrap();
    let w_corner = build_frame(
        SIZE,
        &corner,
        true,
        &options(1, TsumegoAttacker::White, TsumegoKoThreat::None),
    )
    .into_frame()
    .unwrap();
    assert_eq!(b_corner.komi, 7.5);
    assert_eq!(w_corner.komi, -7.5);

    let b_center = build_frame(SIZE, &black_surrounds_white(), true, &plain(1))
        .into_frame()
        .unwrap();
    let w_center = build_frame(
        SIZE,
        &black_surrounds_white(),
        true,
        &options(1, TsumegoAttacker::White, TsumegoKoThreat::None),
    )
    .into_frame()
    .unwrap();
    assert_eq!(b_center.komi, -w_center.komi);
    assert!(b_center.komi < 0.0, "center attacker owns less than half the board: {}", b_center.komi);
}

// ---------------------------------------------------------------------------- 5. Settings compatibility

#[test]
fn tsumego_frame_settings_load_older_files_and_round_trip() {
    // Saved while a wall could force the side to play and before `allowBoxOnly` existed: the
    // first is ignored and the second is off.
    let legacy_json = r#"{
        "toPlay": "White",
        "attacker": "Black",
        "koThreat": "Defender",
        "wallDistance": 3
    }"#;
    let loaded: TsumegoFrameSettings = serde_json::from_str(legacy_json).expect("legacy JSON loads");
    assert_eq!(
        loaded,
        TsumegoFrameSettings {
            attacker: TsumegoAttacker::Black,
            ko_threat: TsumegoKoThreat::Defender,
            wall_distance: 3,
            allow_box_only: false,
        }
    );

    // So is the switch for reading imported pictures.
    let legacy_tsumego = r#"{
        "frame": { "toPlay": "Black", "attacker": "Auto", "koThreat": "Both", "wallDistance": 2 },
        "localImportReading": false,
        "showButton": false
    }"#;
    let loaded_group: TsumegoSettings = serde_json::from_str(legacy_tsumego).expect("legacy group loads");
    assert!(!loaded_group.frame.allow_box_only);
    assert_eq!(loaded_group.frame.wall_distance, 2);
    assert!(!loaded_group.show_button);

    // New settings with `allow_box_only = true` round-trip cleanly through JSON and `Storage`.
    let modern = TsumegoFrameSettings {
        attacker: TsumegoAttacker::White,
        ko_threat: TsumegoKoThreat::Attacker,
        wall_distance: 4,
        allow_box_only: true,
    };
    let encoded = serde_json::to_string(&modern).unwrap();
    assert!(encoded.contains("\"allowBoxOnly\":true"), "camelCase wire name: {encoded}");
    let decoded: TsumegoFrameSettings = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, modern);
}

// ---------------------------------------------------------------------------- 抓取前隐藏主窗口

#[test]
fn the_main_window_hides_until_chosen_otherwise_and_the_choice_is_kept() {
    // Settings saved before the option existed load with no choice made.
    let legacy: TsumegoSettings =
        serde_json::from_str(r#"{"showButton": false, "capture": {"blackOffset": 100}}"#).expect("legacy group loads");
    assert_eq!(legacy.hide_main_window, None);
    assert!(legacy.hides_main_window());

    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), "(;SZ[19])");
    assert!(wb.set_capture_hide_main_window(Some(false)).unwrap());
    assert!(
        !wb.set_capture_hide_main_window(Some(false)).unwrap(),
        "the same choice changes nothing"
    );
    // A choice holds after a restart.
    let mut wb = opened(tmp.path(), "(;SZ[19])");
    assert_eq!(wb.config().tsumego.hide_main_window, Some(false));
    assert!(!wb.config().tsumego.hides_main_window());
    assert!(wb.set_capture_hide_main_window(Some(true)).unwrap());
    let mut wb = opened(tmp.path(), "(;SZ[19])");
    assert!(wb.config().tsumego.hides_main_window());
    // 恢复默认: no choice again.
    assert!(wb.set_capture_hide_main_window(None).unwrap());
    let wb = opened(tmp.path(), "(;SZ[19])");
    assert_eq!(wb.config().tsumego.hide_main_window, None);
    assert!(wb.config().tsumego.hides_main_window());
}

#[test]
fn sensitivity_tuned_in_the_calibration_is_kept_beside_values_from_before_the_ranges() {
    // A settings file kept from before the ranges: a black share of 0 the 参数设置 would refuse.
    let tmp = tempfile::tempdir().unwrap();
    let config = Storage::in_dirs(&tmp.path().join("config"), &tmp.path().join("data")).config_file;
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, r#"{"tsumego": {"capture": {"blackPercent": 0}}}"#).unwrap();
    let mut wb = opened(tmp.path(), "(;SZ[19])");
    assert_eq!(wb.config().tsumego.capture.black_percent, 0);

    assert!(wb.set_capture_sensitivity(70).unwrap());
    assert!(!wb.set_capture_sensitivity(70).unwrap(), "the same sensitivity changes nothing");
    assert!(wb.set_capture_sensitivity(101).is_err(), "sensitivity keeps its own range");
    // Kept for the next picture, after a restart, with the old value left as it was.
    let wb = opened(tmp.path(), "(;SZ[19])");
    let capture = wb.config().tsumego.capture;
    assert_eq!((capture.sensitivity, capture.black_percent), (70, 0));
}

// ---------------------------------------------------------------------------- workbench

struct NoEngines;

impl Launcher for NoEngines {
    fn launch(&self, _: InstanceId, _: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        Err(std::io::Error::other("no engines in tsumego tests"))
    }
}

fn opened(dir: &std::path::Path, text: &str) -> Workbench {
    let storage = Storage::in_dirs(&dir.join("config"), &dir.join("data"));
    let mut wb = Workbench::new(storage, None, Box::new(NoEngines), Vec::new());
    let read = formats::parse(RecordFormat::Sgf, text);
    let t = wb.begin_open(OpenOrigin::File {
        path: "/x.sgf".into(),
        source: lizzie_core::api::OpenSource::Drop,
    });
    assert!(wb.complete_open(t, read.map(|r| (RecordFormat::Sgf, r))));
    wb
}

/// The black-surrounds-white problem played as moves after setup, with a variation, names and a
/// root comment.
const PROBLEM: &str = "(;GM[1]SZ[19]KM[6.5]PB[Black]PW[White]C[root comment]\
    AB[ii][ji][ki][li][ij][lj][ik][jk][kk]AW[jj]\
    ;B[lk];W[kj](;B[aa])(;B[ss]))";

fn rec(wb: &Workbench) -> &GameRecord {
    &wb.document().record
}

fn frame_settings(wall: i32) -> TsumegoFrameSettings {
    TsumegoFrameSettings {
        attacker: TsumegoAttacker::Auto,
        ko_threat: TsumegoKoThreat::None,
        wall_distance: wall,
        allow_box_only: false,
    }
}

fn to_end(wb: &mut Workbench) {
    assert!(wb.navigate(lizzie_core::browse::Navigation::Last));
}

#[test]
fn analysis_frames_the_entered_position_and_saves_the_chosen_frame_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), PROBLEM);
    to_end(&mut wb);
    let cursor = wb.cursor();
    let before = rec(&wb).position(cursor);
    let to_play = rec(&wb).node(cursor).to_play;
    let expected = build_frame(SIZE, &before.stones, to_play == B, &plain(1))
        .into_frame()
        .unwrap();

    assert_eq!(
        wb.tsumego(TsumegoCommand::Enter).unwrap(),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::Trial,
        }
    );
    let mut chosen = frame_settings(1);
    chosen.allow_box_only = true;
    assert_eq!(
        wb.tsumego(TsumegoCommand::SetFrameSettings { settings: chosen }).unwrap(),
        CommandResult::Done
    );
    assert_eq!(
        wb.tsumego(TsumegoCommand::SetWall { on: true }).unwrap(),
        CommandResult::TsumegoFrameApplied {
            attacker: expected.attacker,
            komi: expected.komi,
            no_room: vec![],
            variations_reset: false,
        }
    );
    let r = rec(&wb);
    assert_eq!(wb.cursor(), ROOT);
    assert_eq!(r.position(ROOT).stones, expected.stones);
    assert_eq!(r.node(ROOT).to_play == B, expected.black_to_play);
    assert_eq!(r.info.komi, expected.komi);
    assert_eq!(wb.view(false).komi, expected.komi);
    assert_eq!(wb.config().tsumego.frame, chosen);

    // A wider wall chosen while analysing is saved too, and reloading from disk keeps every
    // chosen frame setting (`allow_box_only = true` and the non-default wall distance included).
    let wider = TsumegoFrameSettings { wall_distance: 2, ..chosen };
    wb.tsumego(TsumegoCommand::SetFrameSettings { settings: wider }).unwrap();
    assert_eq!(wb.config().tsumego.frame, wider);
    let reopened = opened(tmp.path(), PROBLEM);
    assert_eq!(reopened.config().tsumego.frame, wider);
}

#[test]
fn an_empty_problem_cannot_be_completed_and_stays_in_editing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), "(;SZ[19])");
    assert_eq!(
        wb.tsumego(TsumegoCommand::Enter).unwrap(),
        CommandResult::TsumegoEntered {
            outcome: TsumegoEnterOutcome::EditingEmpty,
        }
    );
    let saved = wb.config().tsumego.frame;
    assert_eq!(
        wb.tsumego(TsumegoCommand::FinishProblem).unwrap(),
        CommandResult::Refused { message_key: "product.tsumegoEmptyProblem".into() }
    );
    assert_eq!(wb.view(false).tsumego.unwrap().phase, TsumegoPhase::Editing);
    assert!(rec(&wb).position(ROOT).stones.iter().all(|s| s.is_none()));
    assert_eq!(wb.config().tsumego.frame, saved);
}

fn captured(size: BoardSize, x: u16, y: u16, width: u16, height: u16, stones: Vec<u8>) -> TsumegoCommand {
    TsumegoCommand::EnterCaptured {
        problem: CapturedProblem {
            size,
            whole_board: false,
            x: Some(x),
            y: Some(y),
            width,
            height,
            stones,
        },
    }
}

#[test]
fn unresolved_picture_does_not_start_analysis_or_replace_the_record() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), PROBLEM);
    let original = wb.document().id;
    for (x, y) in [(None, Some(0)), (Some(7), None), (None, None), (Some(u16::MAX), Some(0))] {
        let problem = CapturedProblem { whole_board: false, size: SIZE, x, y, width: 2, height: 2, stones: vec![1, 0, 0, 2] };
        assert!(wb.tsumego(TsumegoCommand::EnterCaptured { problem }).is_err());
        assert!(!wb.tsumego_active());
        assert_eq!(wb.document().id, original);
    }
}

#[test]
fn a_captured_problem_keeps_its_offset_with_black_to_play() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), PROBLEM);
    let stones = vec![1, 0, 2, 0, 1, 0];
    for points in [
        [(0, 0), (2, 0), (1, 1)],
        [(16, 0), (18, 0), (17, 1)],
        [(0, 17), (2, 17), (1, 18)],
        [(16, 17), (18, 17), (17, 18)],
        [(7, 0), (9, 0), (8, 1)],
        [(4, 8), (6, 8), (5, 9)],
    ] {
        let (x, y) = points[0];
        assert_eq!(wb.tsumego(captured(SIZE, x, y, 3, 2, stones.clone())).unwrap(), CommandResult::Done);
        let r = rec(&wb);
        assert_eq!(r.size, SIZE);
        assert_eq!(r.node(ROOT).to_play, B);
        let pos = r.position(ROOT);
        let placed: Vec<_> = points.iter().map(|&(x, y)| pos.at(Point { x, y })).collect();
        assert_eq!(placed, [Some(B), Some(W), Some(B)], "at {x}, {y}");
        assert_eq!(pos.stones.iter().filter(|s| s.is_some()).count(), 3);
    }
}

#[test]
fn a_whole_board_supplies_its_own_dimensions() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), PROBLEM);
    let size = BoardSize { width: 13, height: 11 };
    let mut stones = vec![0; size.area()];
    stones[0] = 1;
    stones[size.area() - 1] = 2;
    // Matching the dimensions of a previous board does not prove that all four
    // edges were visible. A stale crop must not replace the current record.
    let original = wb.document().id;
    assert!(wb.tsumego(captured(size, 0, 0, 13, 11, stones.clone())).is_err());
    assert_eq!(wb.document().id, original);
    assert!(!wb.tsumego_active());
    let problem = CapturedProblem { size, whole_board: true, x: Some(0), y: Some(0), width: 13, height: 11, stones };
    assert_eq!(wb.tsumego(TsumegoCommand::EnterCaptured { problem }).unwrap(), CommandResult::Done);
    let r = rec(&wb);
    assert_eq!(r.size, size);
    assert_eq!(r.position(ROOT).at(Point { x: 0, y: 0 }), Some(B));
    assert_eq!(r.position(ROOT).at(Point { x: 12, y: 10 }), Some(W));
}

#[test]
fn a_capture_wider_than_the_board_opens_a_square_board_of_its_width() {
    let tmp = tempfile::tempdir().unwrap();
    let mut wb = opened(tmp.path(), "(;SZ[9])");
    let mut stones = vec![0; 11 * 4];
    stones[10] = 2;
    let size = BoardSize { width: 11, height: 11 };
    assert_eq!(wb.tsumego(captured(size, 0, 0, 11, 4, stones)).unwrap(), CommandResult::Done);
    let r = rec(&wb);
    assert_eq!(r.size, BoardSize { width: 11, height: 11 });
    assert_eq!(r.position(ROOT).at(Point { x: 10, y: 0 }), Some(W));
    assert!(
        wb.tsumego(captured(size, 0, 0, 3, 2, vec![0; 5])).is_err(),
        "rows that do not match the size"
    );
    assert!(wb.tsumego(captured(size, 9, 0, 3, 2, vec![0; 6])).is_err(), "grid exceeds board");
    assert!(wb.tsumego(captured(SIZE, 0, 0, 3, 2, vec![0; 6])).is_err(), "stale board size");
}
