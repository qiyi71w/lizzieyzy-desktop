use std::collections::HashMap;

use std::time::Instant;

use lizzie_core::record::{BoardSize, GameRules, PlayRules, Point, Position, Stone};
use lizzie_core::tsumego::solver::{solve, solve_exhaustive, Ko, Problem, Proof, ProofTable, Reason, Resume};

use Stone::{Black, White};

fn p(x: u16, y: u16) -> Point {
    Point { x, y }
}

fn problem(rows: &[&str], color: Stone, targets: Vec<Point>, to_play: Stone, from: Point, to: Point) -> Problem {
    let size = BoardSize {
        width: rows[0].len() as u16,
        height: rows.len() as u16,
    };
    let mut position = Position::new(size);
    for (y, row) in rows.iter().enumerate() {
        assert_eq!(row.len(), usize::from(size.width));
        for (x, cell) in row.bytes().enumerate() {
            let stone = match cell {
                b'X' => Black,
                b'O' => White,
                b'.' => continue,
                _ => panic!("invalid fixture"),
            };
            position.put(stone, p(x as u16, y as u16));
        }
    }
    Problem {
        position,
        color,
        targets,
        to_play,
        from,
        to,
        history: Some(vec![]),
        passes: 0,
        ko: Ko::Simple,
        threats: [0, 0],
    }
}

fn corridor(length: u16, color: Stone, to_play: Stone) -> Problem {
    let size = BoardSize {
        width: length + 6,
        height: 7,
    };
    let mut position = Position::new(size);
    for y in 1..=5 {
        for x in 1..=length + 4 {
            if y == 1 || y == 5 || x == 1 || x == length + 4 {
                position.put(color.opposite(), p(x, y));
            } else if y != 3 || x == 2 || x == length + 3 {
                position.put(color, p(x, y));
            }
        }
    }
    Problem {
        position,
        color,
        targets: vec![p(2, 2)],
        to_play,
        from: p(2, 2),
        to: p(length + 3, 4),
        history: Some(vec![]),
        passes: 0,
        ko: Ko::Simple,
        threats: [0, 0],
    }
}

fn proved(problem: &Problem, alive: bool) -> Proof {
    let proof =
        solve(problem, 10_000, 16, |_| true).unwrap_or_else(|err| panic!("expected {alive}, got {err:?}: {problem:?}"));
    assert_eq!(proof.alive(), alive);
    assert!(proof.replay(problem));
    proof
}

#[test]
fn straight_three_and_four_keep_exterior_liberties_and_reverse_colors() {
    for color in [Black, White] {
        let attacker = color.opposite();
        let three = corridor(3, color, color);
        assert_eq!(proved(&three, true).first(), Some(p(4, 3)));
        assert_eq!(
            proved(
                &Problem {
                    to_play: attacker,
                    ..three
                },
                false
            )
            .first(),
            Some(p(4, 3))
        );

        let four = corridor(4, color, color);
        assert!(proved(&four, true).first().is_some());
        assert_eq!(
            proved(
                &Problem {
                    to_play: attacker,
                    ..four
                },
                true
            )
            .first(),
            None
        );
    }
    let mut open = corridor(3, Black, Black);
    let liberty = open.position.size.index(p(1, 3));
    open.position.stones[liberty] = None;
    assert_eq!(solve(&open, 10_000, 16, |_| true).unwrap_err(), Reason::Boundary);
}

#[test]
fn captures_a_corner_target_but_only_the_winner_gets_a_first_point() {
    let atari = problem(&["X.O", "OO."], Black, vec![p(0, 0)], White, p(1, 0), p(0, 0));
    assert_eq!(proved(&atari, false).first(), Some(p(1, 0)));
    assert_eq!(
        proved(
            &Problem {
                to_play: Black,
                ..atari
            },
            false
        )
        .first(),
        None
    );
}

#[test]
fn multiple_targets_need_one_survivor_or_every_capture() {
    let survivor = problem(
        &[
            "OOOOOOOOOOO",
            "OXXXXXOX.OO",
            "OX.X.XOOOOO",
            "OXXXXXOOOOO",
            "OOOOOOOOOOO",
            "...........",
        ],
        Black,
        vec![p(7, 1), p(1, 1)],
        White,
        p(1, 1),
        p(8, 3),
    );
    assert_eq!(proved(&survivor, true).first(), None);
    let two_captures = problem(
        &["OOOOOOO", "X.OOO.X", "OOOOOOO", "......."],
        Black,
        vec![p(0, 1), p(6, 1)],
        White,
        p(0, 1),
        p(6, 1),
    );
    assert!(matches!(
        proved(&two_captures, false).first(),
        Some(Point { x: 1 | 5, y: 1 })
    ));
}

#[test]
fn inspect_every_attack_on_straight_four() {
    use lizzie_core::api::{ProofNodeKind as Kind, ProofStep};
    let proof = proved(&corridor(4, Black, White), true);
    let root = proof.branch(vec![]).unwrap();
    assert_eq!(root.kind, Kind::Replies);
    // The four empty points all have an adjacent liberty. No other point is empty inside.
    let mut replies: Vec<_> = (3..=6)
        .map(|x| ProofStep::Play {
            color: White,
            point: p(x, 3),
        })
        .collect();
    replies.push(ProofStep::Pass { color: White });
    assert_eq!(root.choices, replies);
    for (i, reply) in replies.into_iter().enumerate() {
        let node = proof.branch(vec![i as u16]).unwrap();
        assert_eq!(node.trail, [reply]);
        assert_eq!(node.kind, Kind::Witness);
        let mut pending = vec![vec![i as u16, 0]];
        while let Some(path) = pending.pop() {
            let child = proof.branch(path.clone()).unwrap();
            if child.choices.is_empty() {
                assert_eq!(child.kind, Kind::TwoEyes);
            }
            for j in 0..child.choices.len() {
                let mut next = path.clone();
                next.push(j as u16);
                pending.push(next);
            }
        }
    }
    assert!(proof.branch(vec![5]).is_none());
}

#[test]
fn replay_refuses_a_changed_liberty_turn_range_or_history() {
    let root = corridor(4, Black, White);
    let proof = proved(&root, true);
    let mut altered = root.clone();
    let liberty = altered.position.size.index(p(1, 3));
    altered.position.stones[liberty] = None;
    assert!(!proof.replay(&altered));
    assert!(!proof.replay(&Problem {
        to_play: Black,
        ..root.clone()
    }));
    assert!(!proof.replay(&Problem {
        from: p(3, 2),
        ..root.clone()
    }));
    assert!(!proof.replay(&Problem {
        history: None,
        ..root.clone()
    }));
    let mut previous = root.position.stones.clone();
    previous[root.position.size.index(p(2, 2))] = None;
    assert!(!proof.replay(&Problem {
        history: Some(vec![previous]),
        ..root.clone()
    }));
    assert!(proof.clone().replay(&root));
}

#[test]
fn unresolved_positions_and_exhausted_or_cancelled_searches_do_not_certify() {
    let root = corridor(3, Black, White);
    assert_eq!(
        solve(
            &Problem {
                history: None,
                ..root.clone()
            },
            200,
            10,
            |_| true
        )
        .unwrap_err(),
        Reason::History
    );
    let boards = vec![root.position.stones.clone(); 2];
    assert_eq!(
        solve(
            &Problem {
                history: Some(boards.clone()),
                ..root.clone()
            },
            200,
            10,
            |_| true
        )
        .unwrap_err(),
        Reason::History
    );
    assert_eq!(
        solve(
            &Problem {
                passes: 2,
                history: Some(boards),
                ..root.clone()
            },
            200,
            10,
            |_| true
        )
        .unwrap_err(),
        Reason::Unsettled
    );

    let shared = problem(&["X.", ".O"], Black, vec![p(0, 0)], White, p(0, 0), p(1, 1));
    assert_eq!(solve(&shared, 10_000, 16, |_| true).unwrap_err(), Reason::Unsettled);

    let mut used = Vec::new();
    assert_eq!(
        solve(&root, 5, 16, |count| {
            used.push(count);
            true
        })
        .unwrap_err(),
        Reason::Nodes
    );
    assert_eq!(used.last(), Some(&5));
    assert_eq!(solve(&root, 10_000, 0, |_| true).unwrap_err(), Reason::Depth);
    assert_eq!(solve(&root, 10_000, 1, |_| true).unwrap_err(), Reason::Depth);
    used.clear();
    assert_eq!(
        solve(&root, 10_000, 16, |count| {
            used.push(count);
            count < 3
        })
        .unwrap_err(),
        Reason::Stopped
    );
    assert_eq!(used.last(), Some(&3));
    assert!(used.windows(2).all(|pair| pair[0] <= pair[1]));
    used.clear();
    let proof = solve(&root, 10_000, 16, |count| {
        used.push(count);
        true
    })
    .unwrap();
    assert!(proof.replay(&root));
    let spent = *used.last().unwrap();
    assert!(spent > 5);
    assert!(solve(&root, spent, 16, |_| true).unwrap().replay(&root));
    assert_eq!(solve(&root, spent - 1, 16, |_| true).unwrap_err(), Reason::Nodes);
}

#[test]
fn only_certified_mutual_life_is_seki() {
    for turn in [Black, White] {
        let q = problem(
            &[".XX", "XX.", "OOO", ".OO"],
            Black,
            vec![p(1, 0)],
            turn,
            p(0, 0),
            p(2, 3),
        );
        // Both sides also have two liberties here, but the countercapture
        // alone is insufficient to certify survival against a later attack.
        let disputed = problem(&[".XXOO", "XX.O."], Black, vec![p(1, 0)], turn, p(0, 0), p(4, 1));
        assert!(solve(&disputed, 10_000, 16, |_| true).is_err());
        let proof = proved(&q, true);
        assert!(proof.seki());
        let table = ProofTable::default();
        table.solve(&q, 10000, 16, |_| true).unwrap();
        assert!(table.solve(&q, 1, 16, |_| true).unwrap().replay(&q));
        use lizzie_core::api::ProofStep;
        let root = proof.branch(vec![]).unwrap();
        let shared = p(2, 1);
        let fights = [
            (Black, p(0, 0), shared),
            (Black, shared, p(0, 0)),
            (White, shared, p(0, 3)),
            (White, p(0, 3), shared),
        ];
        assert_eq!(
            root.choices,
            fights.map(|(color, point, _)| ProofStep::Play { color, point })
        );
        for (i, (color, point, last)) in fights.into_iter().enumerate() {
            let fill = proof.branch(vec![i as u16]).unwrap();
            assert_eq!(fill.kind, lizzie_core::api::ProofNodeKind::Punishment);
            let reply = ProofStep::Play {
                color: color.opposite(),
                point: last,
            };
            assert_eq!(fill.choices, [reply.clone()]);
            let capture = proof.branch(vec![i as u16, 0]).unwrap();
            assert_eq!(capture.trail, [ProofStep::Play { color, point }, reply]);
        }
        assert_eq!(proof.first(), None);
        let mut open = q.clone();
        open.position.stones[2] = None;
        assert!(!proof.replay(&open));
        assert!(!solve(&open, 10000, 16, |_| true).is_ok_and(|p| p.seki()));
    }
}
#[test]
fn replay_follows_snapback_before_certifying_capture() {
    let q = problem(&["XO.X", ".XXO", "OOOO"], Black, vec![p(0, 0)], White, p(0, 0), p(3, 2));
    let proof = proved(&q, false);
    assert_eq!(proof.first(), Some(p(0, 1)));
    assert!(proof.snapback());
}

#[test]
fn superko_uses_prior_boards_and_turns_but_allows_pass() {
    let mut q = problem(&["X.O", "OOO", "..."], Black, vec![p(0, 0)], White, p(0, 0), p(1, 0));
    let mut after = q.position.stones.clone();
    after[0] = None;
    after[1] = Some(White);
    let mut middle = after.clone();
    middle[2] = None;
    q.history = Some(vec![after, middle]);
    q.ko = Ko::Positional;
    assert!(solve(&q, 1000, 8, |_| true).is_err());
    q.ko = Ko::Situational;
    assert_eq!(proved(&q, false).first(), Some(p(1, 0)));
    q.history.as_mut().unwrap().push(q.position.stones.clone());
    q.passes = 1;
    q.to_play = Black;
    assert!(solve(&q, 1000, 8, |_| true).is_err());
}

#[test]
fn outside_exchanges_reverse_the_same_ko() {
    // The enclosing black chain has a real liberty beyond the rectangle.
    let mut q = problem(
        &[
            "XXXXX.XO", "XXXXOXOO", "XXOOO.OO", "XXO.OOOO", "XXOOOOOO", "XXXXXXXX", "........",
        ],
        White,
        vec![p(7, 2)],
        White,
        p(0, 0),
        p(7, 5),
    );
    let table = ProofTable::default();
    for (quota, alive) in [([0, 0], true), ([1, 0], false), ([1, 1], true), ([2, 1], false)] {
        q.threats = quota;
        let proof = proved(&q, alive);
        // Reuse one table across reversals: opposite conclusions coexist for this board.
        let cached = table.solve(&q, 10_000, 16, |_| true).unwrap();
        assert_eq!(cached.alive(), alive);
        assert!(cached.replay(&q));
        let hit = table.solve(&q, 1, 16, |_| true).unwrap();
        assert_eq!(hit.alive(), alive);
        assert!(hit.replay(&q));
        let mut other = q.clone();
        other.threats[0] += 1;
        assert!(!proof.replay(&other));
    }
    let before = q.position.stones.clone();
    q.position.stones[6] = None;
    q.position.put(White, p(5, 0));
    q.history = Some(vec![before]);
    q.to_play = Black;
    q.threats = [1, 0];
    let threat = proved(&q, false);
    assert!(threat.threat_first());
    assert!(matches!(
        threat.branch(vec![0]).unwrap().trail.as_slice(),
        [lizzie_core::api::ProofStep::Threat {
            color: Black,
            remaining: 0,
            ..
        }]
    ));
    assert_eq!(threat.first(), None);
    q.threats = [0, 0];
    q.ko = Ko::Positional;
    let banned = proved(&q, true);
    q.history = Some(vec![]);
    assert!(!banned.replay(&q));
    assert_eq!(proved(&q, false).first(), Some(p(6, 0)));
}

#[test]
fn illegal_recapture_does_not_preserve_identity() {
    let ko = problem(
        &[".....", "..XO.", ".XO.O", "..XO.", "....."],
        White,
        vec![p(2, 2)],
        Black,
        p(2, 2),
        p(3, 2),
    );
    assert_eq!(proved(&ko, false).first(), Some(p(3, 2)));
    // After Black takes the ko, immediate White recapture would return to `ko.position`.
    let mut taken = ko.clone();
    taken.position.stones[ko.position.size.index(p(2, 2))] = None;
    taken.position.put(Black, p(3, 2));
    taken.color = Black;
    taken.targets = vec![p(3, 2)];
    taken.to_play = White;
    taken.history = Some(vec![ko.position.stones]);
    assert!(matches!(
        solve(&taken, 1_000, 12, |_| true),
        Err(Reason::Unsettled | Reason::Boundary)
    ));

    let snapback = problem(&[".OXO", ".X.O", "..XO"], Black, vec![p(2, 0)], White, p(2, 0), p(2, 1));
    assert!(matches!(
        solve(&snapback, 1_000, 12, |_| true),
        Err(Reason::Unsettled | Reason::Boundary)
    ));
}

#[test]
fn simple_ko_history_changes_which_replies_a_proof_must_cover() {
    // White has just lost a ko at (2,2). Farther right a white stone has
    // one liberty. Extending there is suicide; passing lets Black take it.
    let size = BoardSize { width: 10, height: 5 };
    let mut position = Position::new(size);
    for point in [p(5, 2), p(6, 2), p(7, 1), p(8, 1), p(9, 2), p(7, 3), p(8, 3)] {
        position.put(Black, point);
    }
    position.put(White, p(7, 2));
    for point in [p(2, 1), p(1, 2), p(2, 3)] {
        position.put(Black, point);
    }
    for point in [p(3, 1), p(2, 2), p(4, 2), p(3, 3)] {
        position.put(White, point);
    }
    let before_ko = position.stones.clone();
    position.stones[size.index(p(2, 2))] = None;
    position.put(Black, p(3, 2));
    let known = Problem {
        position,
        targets: vec![p(7, 2)],
        color: White,
        to_play: White,
        from: p(2, 2),
        to: p(8, 2),
        history: Some(vec![before_ko]),
        passes: 0,
        ko: Ko::Simple,
        threats: [0, 0],
    };
    let proof = proved(&known, false);
    let table = ProofTable::default();
    table.solve(&known, 10000, 16, |_| true).unwrap();
    assert!(table.solve(&known, 1, 16, |_| true).unwrap().replay(&known));
    let fresh_setup = Problem {
        history: Some(vec![]),
        ..known
    };
    // A fresh setup must cover the extra recapture, even for this unrelated target.
    assert!(!proof.replay(&fresh_setup));
    assert!(proved(&fresh_setup, false).replay(&fresh_setup));
}

// An independent small game model for the corridor: the ring cannot change except
// by capture, its stones all belong to one chain, and invaders are runs in a row.
// Exhaustive minimax tries every point and pass; it only accepts two singleton eyes
// (no Benson, proof numbers, or production move rules).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
struct Row {
    black: u8,
    white: u8,
    passed: bool,
}

type Memo = HashMap<(Row, bool, u8), Option<bool>>;

fn adjacent(points: u8, mask: u8) -> u8 {
    ((points << 1) | (points >> 1)) & mask
}

fn row_play(mut row: Row, black: bool, bit: u8, mask: u8) -> Option<Row> {
    let empty = mask & !(row.black | row.white);
    if empty & bit == 0 {
        return None;
    }
    if black {
        row.black |= bit;
    } else {
        row.white |= bit;
    }
    let empty = empty ^ bit;
    if !black && empty == 0 {
        // White takes the outer ring; the caller recognizes a filled row as capture.
        return Some(Row { passed: false, ..row });
    }
    let mut white = row.white;
    while white != 0 {
        let mut run = white & white.wrapping_neg();
        loop {
            let grown = run | (adjacent(run, mask) & white);
            if grown == run {
                break;
            }
            run = grown;
        }
        white &= !run;
        if adjacent(run, mask) & empty == 0 {
            if black {
                row.white &= !run;
            } else {
                return None;
            }
        }
    }
    if row.black | row.white == mask {
        return None;
    }
    Some(Row { passed: false, ..row })
}

fn minimax(row: Row, black: bool, mask: u8, depth: u8, memo: &mut Memo) -> Option<bool> {
    if row.black | row.white == mask {
        return Some(false);
    }
    let empty = mask & !(row.black | row.white);
    let singleton_eyes = empty & !adjacent(mask & !row.black, mask);
    if singleton_eyes.count_ones() >= 2 {
        return Some(true);
    }
    if depth == 0 {
        return None;
    }
    if let Some(&outcome) = memo.get(&(row, black, depth)) {
        return outcome;
    }
    // Rows with a different Black placement cannot repeat without capturing the ring,
    // and a White placement between Black turns only adds White. Simple ko cannot arise.
    let pass = if row.passed {
        None
    } else {
        minimax(Row { passed: true, ..row }, !black, mask, depth - 1, memo)
    };
    let outcome = (0..mask.count_ones())
        .filter_map(|i| row_play(row, black, 1 << i, mask))
        .map(|next| minimax(next, !black, mask, depth - 1, memo))
        .chain(std::iter::once(pass))
        .fold(Some(!black), |result, next| {
            if result == Some(black) || next == Some(black) {
                Some(black)
            } else if result.is_none() || next.is_none() {
                None
            } else {
                result
            }
        });
    memo.insert((row, black, depth), outcome);
    outcome
}

#[test]
fn independently_enumerated_corridors_match_solver_from_both_turns_and_opening_moves() {
    for length in 1..=4 {
        let mask = (1 << length) - 1;
        for first in [Black, White] {
            let root = corridor(length, Black, first);
            let reference = solve_exhaustive(&root, 10_000, 16, |_| true).unwrap();
            assert!(reference.replay(&root));
            let bare = Row::default();
            let expected = length == 4 || (length == 3 && first == Black);
            let mut memo = Memo::new();
            assert_eq!(minimax(bare, first == Black, mask, 16, &mut memo), Some(expected));
            assert_eq!(reference.alive(), expected);
            proved(&root, expected);

            let resume = Resume::default();
            let table = ProofTable::default();
            let _ = table.resume(&resume, &root, 5, 16, |_| true);
            let warm = table.resume(&resume, &root, 10_000, 24, |_| true).unwrap();
            assert_eq!(warm.alive(), expected);
            assert!(warm.replay(&root));
            for opening in (0..length).map(Some).chain(std::iter::once(None)) {
                let row = match opening {
                    Some(i) => {
                        let Some(row) = row_play(bare, first == Black, 1 << i, mask) else {
                            continue;
                        };
                        if row.black | row.white == mask {
                            continue;
                        }
                        row
                    }
                    None => Row { passed: true, ..bare },
                };
                let mut next = root.clone();
                next.to_play = first.opposite();
                next.history = Some(vec![root.position.stones.clone()]);
                if let Some(i) = opening {
                    next.position.put(first, p(i + 3, 3));
                } else {
                    next.passes = 1;
                }
                let expected = minimax(row, next.to_play == Black, mask, 16, &mut memo);
                let reference = solve_exhaustive(&next, 10_000, 16, |_| true);
                assert_eq!(reference.as_ref().ok().map(Proof::alive), expected);
                let warm = table.resume(&resume, &next, 10_000, 32, |_| true);
                assert_eq!(warm.as_ref().ok().map(Proof::alive), expected);
                if let Ok(proof) = warm {
                    assert!(proof.replay(&next));
                }
                match expected {
                    Some(alive) => {
                        proved(&next, alive);
                    }
                    None => assert!(matches!(solve(&next, 10_000, 16, |_| true), Err(Reason::Unsettled))),
                }
            }
        }
    }
}

#[test]
fn remote_replies_share_search_but_replay_every_capture() {
    use std::time::Instant;
    // Black cannot fill its last liberty. Every legal remote play and pass loses to B3.
    let input = problem(
        &["X.O.....", "OO......", "........"],
        Black,
        vec![p(0, 0)],
        Black,
        p(0, 0),
        p(7, 2),
    );
    let measure = |optimized| {
        let mut used = 0;
        let start = Instant::now();
        let mut progress = |n| {
            used = n;
            true
        };
        let proof = if optimized {
            solve(&input, 10000, 2, &mut progress)
        } else {
            solve_exhaustive(&input, 10000, 2, &mut progress)
        }
        .unwrap();
        let search = start.elapsed();
        let start = Instant::now();
        assert!(proof.replay(&input));
        eprintln!(
            "optimized={optimized} nodes={used} search={search:?} replay={:?}",
            start.elapsed()
        );
        assert!(!proof.alive());
        let replies = proof.branch(vec![]).unwrap();
        assert_eq!(replies.choices.len(), 20);
        for i in 0..20 {
            assert!(matches!(proof.branch(vec![i]).unwrap().choices.as_slice(),
                [lizzie_core::api::ProofStep::Play { color: White, point }] if *point == p(1, 0)));
        }
        used
    };
    assert!(measure(true) < measure(false));
}

#[test]
fn a_remote_capture_across_the_boundary_is_not_a_free_reply() {
    // G2 captures H2 beyond the fixed range, so the B3 strategy cannot certify death.
    let input = problem(
        &["X.O....X", "OO.....O", ".......X"],
        Black,
        vec![p(0, 0)],
        Black,
        p(0, 0),
        p(6, 2),
    );
    assert!(matches!(solve(&input, 10000, 3, |_| true), Err(Reason::Boundary)));
    assert!(matches!(
        solve_exhaustive(&input, 10000, 3, |_| true),
        Err(Reason::Boundary)
    ));
}

#[test]
fn table_rebinds_a_replayed_witness_only_under_matching_conditions() {
    let input = problem(
        &["X.O.....", "OO......", "........"],
        Black,
        vec![p(0, 0)],
        White,
        p(0, 0),
        p(3, 2),
    );
    let table = ProofTable::default();
    let original = table.solve(&input, 100, 1, |_| true).unwrap();
    let probe = |q: &Problem| table.solve(q, 1, 1, |_| true);
    assert!(probe(&input).unwrap().replay(&input));
    let mut remote = input.clone();
    remote.position.put(Black, p(7, 2));
    let rebound = probe(&remote).unwrap();
    assert!(!original.replay(&remote) && rebound.replay(&remote));
    assert_eq!(rebound.first(), Some(p(1, 0)));
    let miss = |q: Problem| {
        assert!(matches!(
            probe(&q),
            Err(Reason::Nodes | Reason::Boundary | Reason::Unsettled)
        ))
    };
    miss(Problem {
        threats: [1, 0],
        ..remote.clone()
    });
    miss(Problem {
        ko: Ko::Positional,
        ..remote.clone()
    });
    miss(Problem {
        to_play: Black,
        ..remote.clone()
    });
    miss(Problem {
        to: p(4, 2),
        ..remote.clone()
    });
    miss(Problem {
        history: Some(vec![input.position.stones.clone()]),
        ..remote.clone()
    });
    miss(Problem {
        passes: 1,
        history: Some(vec![remote.position.stones.clone()]),
        ..remote.clone()
    });
    let mut open = remote.clone();
    open.position.stones[8] = None;
    miss(open);
    remote.position.put(Black, p(1, 0));
    miss(remote);
    assert!(matches!(table.solve(&input, 1, 0, |_| true), Err(Reason::Depth)));
    assert!(matches!(table.solve(&input, 1, 1, |n| n == 0), Err(Reason::Stopped)));
}

#[test]
fn joining_two_eyes_invalidates_the_terminal_pattern() {
    let mut q = problem(&["X.X", ".XX", "XXX"], Black, vec![p(0, 0)], White, p(0, 0), p(2, 2));
    let table = ProofTable::default();
    assert!(table.solve(&q, 100, 2, |_| true).unwrap().alive());
    q.position.stones[4] = None;
    let mut counts = Vec::new();
    assert!(matches!(
        table.solve(&q, 1, 2, |n| {
            counts.push(n);
            true
        }),
        Err(Reason::Nodes)
    ));
    assert_eq!(counts, [0, 1]);
}

#[test]
fn remote_friendly_stone_is_not_an_eye_border() {
    let q = corridor(3, Black, Black);
    let mut outside = q.clone();
    outside.position.put(Black, p(0, 0));
    let table = ProofTable::default();
    assert!(table.solve(&outside, 100, 1, |_| true).unwrap().alive());
    let hit = table.solve(&q, 1, 1, |_| true).unwrap();
    assert!(hit.alive() && hit.replay(&q));
}

fn measured(resume: &Resume, q: &Problem, limit: u32, depth: u8, label: &str) -> (Result<Proof, Reason>, u32) {
    let start = Instant::now();
    let mut used = 0;
    let result = ProofTable::default().resume(resume, q, limit, depth, |n| {
        assert!((used..=limit).contains(&n));
        used = n;
        true
    });
    eprintln!("{label}: {used}/{limit} nodes, {:?}", start.elapsed());
    (result, used)
}

#[test]
fn interrupted_and_deepened_jobs_pay_only_for_new_work() {
    let q = corridor(4, Black, White);
    let resume = Resume::default();
    let table = ProofTable::default();
    let mut stopped_at = 0;
    let stopped = table.resume(&resume, &q, 10_000, 16, |n| {
        assert!((stopped_at..=7).contains(&n));
        stopped_at = n;
        n < 7
    });
    assert_eq!(stopped.unwrap_err(), Reason::Stopped);
    assert_eq!(stopped_at, 7);

    let (small, used) = measured(&resume, &q, 2, 24, "continued within a shared two-node budget");
    assert_eq!(small.unwrap_err(), Reason::Nodes);
    assert_eq!(used, 2);
    let (warm, warm_nodes) = measured(&resume, &q, 100_000, 32, "interrupted then deepened");
    let (cold, cold_nodes) = measured(&Resume::default(), &q, 100_000, 32, "cold at deeper horizon");
    for proof in [warm.unwrap(), cold.unwrap()] {
        assert!(proof.alive() && proof.replay(&q));
    }
    assert!(warm_nodes < cold_nodes);
}

#[test]
fn trial_and_return_keep_the_corresponding_exact_work() {
    let q = corridor(4, Black, White);
    let resume = Resume::default();
    let (shallow, _) = measured(&resume, &q, 10_000, 1, "probe original first plays");
    assert_eq!(shallow.unwrap_err(), Reason::Depth);

    let played = GameRules::Go.try_play(&q.position, None, q.to_play, p(3, 3), PlayRules::default()).unwrap();
    let trial = Problem { position: played, to_play: Black, history: Some(vec![q.position.stones.clone()]), ..q.clone() };
    let (warm, trial_nodes) = measured(&resume, &trial, 10_000, 16, "trial subtree");
    let (cold, cold_trial_nodes) = measured(&Resume::default(), &trial, 10_000, 16, "cold trial");
    for proof in [warm.unwrap(), cold.unwrap()] {
        assert!(proof.alive() && proof.replay(&trial));
    }
    assert!(trial_nodes < cold_trial_nodes);

    let (undone, undo_nodes) = measured(&resume, &q, 10_000, 24, "return to original");
    let (original, cold_root_nodes) = measured(&Resume::default(), &q, 10_000, 24, "cold original");
    for proof in [undone.unwrap(), original.unwrap()] {
        assert!(proof.alive() && proof.replay(&q) && !proof.replay(&trial));
    }
    assert!(undo_nodes < cold_root_nodes);
}

#[test]
fn resume_refuses_changed_context_even_with_the_same_stones() {
    let q = corridor(4, Black, White);
    let variants = [
        Problem { targets: vec![p(2, 3)], ..q.clone() },
        Problem { to: p(8, 4), ..q.clone() },
        Problem { ko: Ko::Situational, ..q.clone() },
        Problem { to_play: Black, ..q.clone() },
        Problem { threats: [0, 1], ..q.clone() },
        Problem { passes: 1, history: Some(vec![q.position.stones.clone()]), ..q.clone() },
        Problem { history: Some(vec![vec![None; q.position.stones.len()]]), ..q.clone() },
    ];
    for changed in variants {
        let resume = Resume::default();
        assert_eq!(measured(&resume, &q, 10_000, 1, "prime exact root").0.unwrap_err(), Reason::Depth);
        let (same, used) = measured(&resume, &q, 1, 1, "same exact root");
        assert_eq!(same.unwrap_err(), Reason::Depth);
        assert_eq!(used, 0);

        let (warm, warm_nodes) = measured(&resume, &changed, 1, 1, "mismatched input");
        let (cold, cold_nodes) = measured(&Resume::default(), &changed, 1, 1, "fresh mismatched input");
        assert_eq!(warm.unwrap_err(), cold.unwrap_err());
        assert_eq!(warm_nodes, cold_nodes);
    }
}
