use crate::record::BoardSize;

use super::*;

#[test]
fn replay_rejects_missing_legal_reply_and_illegal_witness() {
    let target = Point { x: 0, y: 0 };
    let capture = Point { x: 1, y: 0 };
    let mut position = Position::new(BoardSize { width: 3, height: 2 });
    position.put(Stone::Black, target);
    for point in [Point { x: 2, y: 0 }, Point { x: 0, y: 1 }, Point { x: 1, y: 1 }] {
        position.put(Stone::White, point);
    }
    let mut problem = Problem {
        position,
        color: Stone::Black,
        targets: vec![target],
        to_play: Stone::Black,
        from: target,
        to: capture,
        history: Some(vec![]),
        ko: Ko::Simple,
        threats: [0, 0],
        passes: 0,
    };
    let mut proof = solve(&problem, 100, 4, |_| true).unwrap();
    assert!(proof.replay(&problem));
    if let Tree::Moves(edges) = &mut Arc::get_mut(&mut proof.0).unwrap().tree {
        edges.retain(|(action, _)| *action != Action::Pass);
    }
    assert!(!proof.replay(&problem));

    problem.to_play = Stone::White;
    let mut proof = solve(&problem, 100, 4, |_| true).unwrap();
    assert!(proof.replay(&problem));
    if let Tree::Moves(edges) = &mut Arc::get_mut(&mut proof.0).unwrap().tree {
        edges[0].0 = Action::Play(target);
    }
    assert!(!proof.replay(&problem));
}
