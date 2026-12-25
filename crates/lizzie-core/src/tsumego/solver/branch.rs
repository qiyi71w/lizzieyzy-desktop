//! Read one level of a verified strategy. The caller never supplies moves.
use super::*;
use crate::api::{ProofBranch, ProofNodeKind as Kind, ProofStep as Step};

fn step(color: Stone, action: Action) -> Step {
    match action {
        Action::Play(point) => Step::Play { color, point },
        Action::Pass => Step::Pass { color },
        Action::Threat { remaining, unlocks, .. } => Step::Threat {
            color,
            remaining,
            unlocks,
        },
    }
}

impl Proof {
    pub fn branch(&self, path: Vec<u16>) -> Option<ProofBranch> {
        let cert = &self.0;
        let mut tree = &cert.tree;
        let mut turn = cert.problem.to_play;
        let mut winner = cert.goal.winner(cert.problem.color);
        let mut branch = ProofBranch {
            path,
            trail: Vec::new(),
            choices: Vec::new(),
            kind: Kind::Witness,
            trial: None,
        };
        let mut indices = branch.path.iter().map(|&i| usize::from(i));
        if let Tree::Mutual(lines) = tree {
            // The verifier orders the four obligations by color and fill point.
            let fights = Local::new(&cert.problem).ok()?.fights()?;
            let fills = fights.iter().map(|fight| Step::Play {
                color: fight.problem.to_play,
                point: fight.fill,
            });
            let Some(i) = indices.next() else {
                branch.kind = Kind::SekiFills;
                branch.choices = fills.collect();
                return Some(branch);
            };
            let fight = fights.get(i)?;
            turn = fight.problem.to_play;
            winner = turn.opposite();
            branch.trail.push(Step::Play {
                color: turn,
                point: fight.fill,
            });
            let capture = Step::Play {
                color: winner,
                point: fight.capture,
            };
            match indices.next() {
                None => {
                    branch.kind = Kind::Punishment;
                    branch.choices.push(capture);
                    return Some(branch);
                }
                Some(0) => branch.trail.push(capture),
                _ => return None,
            }
            tree = lines.get(i)?;
        }
        for i in indices {
            let Tree::Moves(edges) = tree else { return None };
            let (action, child) = edges.get(i)?;
            branch.trail.push(step(turn, *action));
            if !matches!(action, Action::Threat { .. }) {
                turn = turn.opposite();
            }
            tree = child;
        }
        branch.kind = match tree {
            Tree::Moves(edges) => {
                branch.choices = edges.iter().map(|(action, _)| step(turn, *action)).collect();
                if turn == winner {
                    Kind::Witness
                } else {
                    Kind::Replies
                }
            }
            Tree::Terminal if cert.goal == Goal::Dead => Kind::Captured,
            Tree::Terminal => Kind::TwoEyes,
            Tree::Mutual(_) => return None,
        };
        Some(branch)
    }
}
