//! What one non-player character can see and hear from where they stand,
//! through the game's own walls.

use serde::{Deserialize, Serialize};

/// A point in the game's frame, in metres, y up.
pub type Point = [f32; 3];

pub fn distance(a: Point, b: Point) -> f32 {
    let [x, y, z] = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (x * x + y * y + z * z).sqrt()
}

/// What only the game knows about its world.
pub trait World {
    /// Whether an eye at `from` could see `to`: no wall or shut door between.
    fn clear(&self, from: Point, to: Point) -> bool;

    /// Roughly how far the walk is (m): straight-line distance unless the
    /// game knows better.
    fn walk(&self, from: Point, to: Point) -> f32 {
        distance(from, to)
    }
}

/// Someone looking: where they stand and which way they face (only x and z
/// count).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewer {
    pub at: Point,
    pub facing: Point,
}

/// How far and how wide a character takes things in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Senses {
    /// How far they see (m).
    pub sight: f32,
    /// The cosine of half the view cone.
    pub cone: f32,
    /// Close enough to notice whatever way they face (m).
    pub aware: f32,
    /// Eye height above where they stand (m).
    pub eyes: f32,
}

impl Default for Senses {
    /// A person: 14 m, about 120 degrees across, 1.5 m all round, eyes at
    /// 1.6 m.
    fn default() -> Self {
        Self {
            sight: 14.0,
            cone: 0.5,
            aware: 1.5,
            eyes: 1.6,
        }
    }
}

impl Senses {
    fn eye(&self, at: Point) -> Point {
        [at[0], at[1] + self.eyes, at[2]]
    }

    /// Whether `who` could see something at `point` (at floor height).
    pub fn sees(&self, who: &Viewer, point: Point, world: &dyn World) -> bool {
        let far = distance(who.at, point);
        if far > self.sight {
            return false;
        }
        if far > self.aware {
            let to = [point[0] - who.at[0], point[2] - who.at[2]];
            let face = [who.facing[0], who.facing[2]];
            let lengths = to[0].hypot(to[1]) * face[0].hypot(face[1]);
            if lengths <= f32::EPSILON || (to[0] * face[0] + to[1] * face[1]) / lengths < self.cone
            {
                return false;
            }
        }
        world.clear(self.eye(who.at), self.eye(point))
    }

    /// Whether `who` could hear something at `point` that carries `range`.
    pub fn hears(&self, who: &Viewer, point: Point, range: f32, world: &dyn World) -> bool {
        range > 0.0
            && distance(who.at, point) <= range
            && world.clear(self.eye(who.at), self.eye(point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Walls;
    impl World for Walls {
        /// A wall along x = 5.
        fn clear(&self, from: Point, to: Point) -> bool {
            (from[0] < 5.0) == (to[0] < 5.0)
        }
    }

    #[test]
    fn a_character_sees_ahead_not_behind_nor_through_walls() {
        let senses = Senses::default();
        let ana = Viewer {
            at: [0.0; 3],
            facing: [1.0, 0.0, 0.0],
        };
        assert!(senses.sees(&ana, [4.0, 0.0, 1.0], &Walls));
        assert!(!senses.sees(&ana, [-4.0, 0.0, 0.0], &Walls));
        assert!(senses.sees(&ana, [-1.0, 0.0, 0.0], &Walls), "right behind");
        assert!(!senses.sees(&ana, [6.0, 0.0, 0.0], &Walls));
        assert!(senses.hears(&ana, [-4.0, 0.0, 0.0], 12.0, &Walls));
        assert!(!senses.hears(&ana, [6.0, 0.0, 0.0], 12.0, &Walls));
    }
}
