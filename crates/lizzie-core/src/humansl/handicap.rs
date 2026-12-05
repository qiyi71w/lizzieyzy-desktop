//! Where an AI 陪练 handicap game's stones go: GTP's fixed handicap placement (GTP 2 §4.1.1),
//! which also bounds how many stones a board takes. A handicap of one is 让先: Black moves first
//! and no stone is placed.

use crate::record::{BoardSize, Point};

/// The most stones any board takes: GTP places up to nine.
pub const MAX_HANDICAP: u8 = 9;

/// The largest handicap `size` offers: nine stones on an odd square board of 9 or more, four on
/// 7×7 and on even square boards of 8 or more (no middle line to place more on); on smaller or
/// non-square boards no stone has a fixed place, so 让先 (1) is the most.
pub fn max_handicap(size: BoardSize) -> u8 {
    let n = size.width;
    if n != size.height || n < 7 {
        1
    } else if n % 2 == 1 && n >= 9 {
        MAX_HANDICAP
    } else {
        4
    }
}

/// The points of `handicap` stones on `size`, `x` from the left and `y` from the top: on the
/// third line of boards below 13, else the fourth; first the lower left and upper right corners,
/// then the upper left, the lower right, the centre for an odd count, the left and right sides
/// from six stones and the lower and upper sides from eight. None below two stones or above
/// [`max_handicap`].
pub fn handicap_points(size: BoardSize, handicap: u8) -> Vec<Point> {
    if handicap < 2 || handicap > max_handicap(size) {
        return Vec::new();
    }
    let n = size.width;
    let low = if n < 13 { 2 } else { 3 };
    let high = n - 1 - low;
    let mid = n / 2;
    let mut points = vec![(low, high), (high, low)];
    if handicap >= 3 {
        points.push((low, low));
    }
    if handicap >= 4 {
        points.push((high, high));
    }
    if handicap >= 6 {
        points.extend([(low, mid), (high, mid)]);
    }
    if handicap >= 8 {
        points.extend([(mid, high), (mid, low)]);
    }
    if handicap % 2 == 1 && handicap >= 5 {
        points.push((mid, mid));
    }
    points.into_iter().map(|(x, y)| Point { x, y }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u16, height: u16) -> BoardSize {
        BoardSize { width, height }
    }

    fn points(n: u16, handicap: u8) -> Vec<(u16, u16)> {
        let mut p: Vec<_> = handicap_points(size(n, n), handicap).into_iter().map(|p| (p.x, p.y)).collect();
        p.sort();
        p
    }

    #[test]
    fn the_largest_handicap_follows_gtp_fixed_placement() {
        for (n, max) in [(19, 9), (13, 9), (9, 9), (25, 9), (18, 4), (8, 4), (7, 4), (6, 1), (5, 1)] {
            assert_eq!(max_handicap(size(n, n)), max, "{n}x{n}");
        }
        assert_eq!(max_handicap(size(19, 13)), 1);
    }

    #[test]
    fn stones_go_on_the_star_points_of_gtp() {
        // 19×19: D4 Q16 D16 Q4 K10 D10 Q10 K4 K16.
        assert_eq!(points(19, 2), vec![(3, 15), (15, 3)]);
        assert_eq!(points(19, 3), vec![(3, 3), (3, 15), (15, 3)]);
        assert_eq!(points(19, 5), vec![(3, 3), (3, 15), (9, 9), (15, 3), (15, 15)]);
        assert_eq!(points(19, 6), vec![(3, 3), (3, 9), (3, 15), (15, 3), (15, 9), (15, 15)]);
        assert_eq!(points(19, 9).len(), 9);
        // 13×13 on the fourth line, 9×9 and 7×7 on the third.
        assert_eq!(points(13, 4), vec![(3, 3), (3, 9), (9, 3), (9, 9)]);
        assert_eq!(points(9, 9), vec![(2, 2), (2, 4), (2, 6), (4, 2), (4, 4), (4, 6), (6, 2), (6, 4), (6, 6)]);
        assert_eq!(points(7, 2), vec![(2, 4), (4, 2)]);
        // Above the board's largest handicap, and for 让先, no stone.
        assert!(points(9, 1).is_empty());
        assert!(points(8, 5).is_empty());
        assert!(points(5, 2).is_empty());
    }
}
