//! What one person can see and hear from where they stand.

use super::places::{Point, Senses, distance};
use super::society::Seen;

/// How far a person takes in what happens in front of them (m), and how wide
/// that is: the cosine of half the cone (about 120 degrees across).
pub(crate) const SIGHT: f32 = 14.0;
const CONE: f32 = 0.5;
/// Close enough to notice whatever way they face (m).
const AWARE: f32 = 1.5;
/// Eye height above where they stand (m).
const EYES: f32 = 1.6;

fn eyes(at: Point) -> Point {
    [at[0], at[1] + EYES, at[2]]
}

/// Whether `who` could see something at `point` (at floor height).
pub(crate) fn sees(who: &Seen, point: Point, senses: &dyn Senses) -> bool {
    let far = distance(who.at, point);
    if far > SIGHT {
        return false;
    }
    if far > AWARE {
        let to = [point[0] - who.at[0], point[2] - who.at[2]];
        let face = [who.facing[0], who.facing[2]];
        let lengths = (to[0].hypot(to[1])) * (face[0].hypot(face[1]));
        if lengths <= f32::EPSILON || (to[0] * face[0] + to[1] * face[1]) / lengths < CONE {
            return false;
        }
    }
    senses.clear(eyes(who.at), eyes(point))
}

/// Whether `who` could hear something at `point` that carries `range` metres.
pub(crate) fn hears(who: &Seen, point: Point, range: f32, senses: &dyn Senses) -> bool {
    range > 0.0 && distance(who.at, point) <= range && senses.clear(eyes(who.at), eyes(point))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::society::Doing;

    struct Walls;
    impl Senses for Walls {
        /// A wall along x = 5.
        fn clear(&self, from: Point, to: Point) -> bool {
            (from[0] < 5.0) == (to[0] < 5.0)
        }
    }

    fn at(x: f32, facing: Point) -> Seen {
        Seen {
            id: "ana".into(),
            at: [x, 0.0, 0.0],
            facing,
            doing: Doing::Idle,
        }
    }

    #[test]
    fn a_person_sees_ahead_not_behind_nor_through_walls() {
        let ana = at(0.0, [1.0, 0.0, 0.0]);
        assert!(sees(&ana, [4.0, 0.0, 1.0], &Walls));
        assert!(!sees(&ana, [-4.0, 0.0, 0.0], &Walls));
        assert!(sees(&ana, [-1.0, 0.0, 0.0], &Walls), "right behind them");
        assert!(!sees(&ana, [6.0, 0.0, 0.0], &Walls));
        assert!(hears(&ana, [-4.0, 0.0, 0.0], 12.0, &Walls));
        assert!(!hears(&ana, [6.0, 0.0, 0.0], 12.0, &Walls));
    }
}
