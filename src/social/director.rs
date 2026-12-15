//! A [`Society`] on the runtime, for a game to drive from its own loop.

use super::memory::Deed;
use super::person::Person;
use super::places::{Places, Senses};
use super::rules::Rules;
use super::society::{Order, Seen, Society};
use crate::runtime::{Budget, Runtime};
use std::time::Duration;

/// How many people may think in one call. Sixteen people at two thoughts a
/// second need about one a frame at 60 FPS; the cap keeps a burst of wakes
/// from landing in a single frame.
const THINKERS: usize = 4;

pub struct Director<S: Senses> {
    runtime: Runtime<Society<S>>,
    now: Duration,
}

impl<S: Senses> Director<S> {
    pub fn new(rules: Rules, places: Places, senses: S) -> Self {
        Self {
            runtime: Runtime::new(Society::new(rules, places, senses)),
            now: Duration::ZERO,
        }
    }

    /// Someone arrives.
    pub fn arrive(&mut self, person: Person) {
        let id = person.id.clone();
        // A society's spawn cannot fail, and nothing here shuts the runtime.
        let _ = self.runtime.spawn(id, person);
    }

    /// Someone leaves.
    pub fn leave(&mut self, id: &str) {
        if let Some(status) = self.runtime.status(id) {
            let key = status.key().clone();
            self.runtime.remove(&key);
        }
    }

    pub fn society(&mut self) -> &mut Society<S> {
        self.runtime.session_mut()
    }

    pub fn observe(&mut self, seen: impl IntoIterator<Item = Seen>) {
        self.society().observe(seen);
    }

    pub fn deed(&mut self, deed: Deed) {
        let now = self.now;
        self.society().deed(deed, now);
    }

    /// Lets whoever's turn it is think, and returns what they decided. `now`
    /// is the game's own clock: it stops when the game pauses.
    pub fn tick(&mut self, now: Duration) -> Vec<Order> {
        self.now = self.now.max(now);
        let budget = Budget {
            events: 64,
            inputs: 0,
            decisions: THINKERS,
        };
        // The clock only moves forward, so this cannot fail.
        let _ = self.runtime.advance(self.now, budget);
        self.society().take_orders()
    }
}
