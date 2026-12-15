//! Places with room for only so many: who holds a spot where.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Each character holds at most one spot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bookings {
    held: BTreeMap<String, String>,
}

impl Bookings {
    /// `who` takes a spot at `place`, giving up any other.
    pub fn book(&mut self, who: &str, place: &str) {
        self.held.insert(who.into(), place.into());
    }

    pub fn release(&mut self, who: &str) {
        self.held.remove(who);
    }

    pub fn holds(&self, who: &str) -> Option<&str> {
        self.held.get(who).map(String::as_str)
    }

    /// How many others hold a spot at `place`.
    pub fn others_at(&self, place: &str, who: &str) -> usize {
        self.held
            .iter()
            .filter(|(holder, at)| holder.as_str() != who && at.as_str() == place)
            .count()
    }

    /// Whether `who` could take a spot at a place with `room` spots.
    pub fn free(&self, place: &str, room: usize, who: &str) -> bool {
        self.others_at(place, who) < room
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_fills_up_and_a_holder_keeps_their_own_spot() {
        let mut bookings = Bookings::default();
        bookings.book("ana", "chair");
        assert!(!bookings.free("chair", 1, "bo"));
        assert!(bookings.free("chair", 1, "ana"));
        bookings.book("ana", "bench");
        assert!(bookings.free("chair", 1, "bo"));
        assert_eq!(bookings.holds("ana"), Some("bench"));
    }
}
