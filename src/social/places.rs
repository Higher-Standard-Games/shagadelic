//! Where people can go, which kinds are open, and what only the game knows:
//! walls, doors and floors.

use super::rules::Rules;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A point in the game's frame, in metres, y up.
pub type Point = [f32; 3];

pub(crate) fn distance(a: Point, b: Point) -> f32 {
    let [x, y, z] = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (x * x + y * y + z * z).sqrt()
}

/// Somewhere a person can go and spend a while.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub id: String,
    /// A kind from the rules.
    pub kind: String,
    pub at: Point,
    /// How many can use it at once.
    pub room_for: u8,
    /// How long a visit takes (s).
    pub stay: f32,
}

/// Every place, and which kinds are shut now.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Places {
    pub places: Vec<Place>,
    shut: BTreeSet<String>,
}

impl Places {
    /// Kinds the rules start shut are shut.
    pub fn new(places: Vec<Place>, rules: &Rules) -> Self {
        Self {
            places,
            shut: rules
                .kinds
                .iter()
                .filter(|kind| kind.starts_shut)
                .map(|kind| kind.id.clone())
                .collect(),
        }
    }

    pub fn open(&mut self, kind: &str) {
        self.shut.remove(kind);
    }

    pub fn shut(&mut self, kind: &str) {
        self.shut.insert(kind.into());
    }

    /// Opens every kind in a group, such as a spa once the sauna is hot.
    pub fn open_group(&mut self, group: &str, rules: &Rules) {
        for kind in &rules.kinds {
            if kind.group.as_deref() == Some(group) {
                self.shut.remove(&kind.id);
            }
        }
    }

    pub fn is_open(&self, kind: &str) -> bool {
        !self.shut.contains(kind)
    }

    pub fn get(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|place| place.id == id)
    }
}

/// What only the game knows about its world.
pub trait Senses {
    /// Whether an eye at `from` could see `to`: no wall or shut door between.
    fn clear(&self, from: Point, to: Point) -> bool;

    /// Roughly how far the walk is (m): straight-line distance unless the
    /// game knows better.
    fn walk(&self, from: Point, to: Point) -> f32 {
        distance(from, to)
    }
}
