//! What people know about each other: things they saw, and things they were
//! told. First-hand knowledge is sure; every retelling is less so, and it all
//! fades.

use super::places::Point;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// What happened, between whom, where.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deed {
    /// A deed from the rules, such as `flirt`.
    pub kind: String,
    /// Who did it: a person's id, or the player's.
    pub by: String,
    /// Who with.
    pub with: String,
    pub at: Point,
}

impl Deed {
    pub fn involves(&self, id: &str) -> bool {
        self.by == id || self.with == id
    }

    pub(crate) fn same(&self, other: &Deed) -> bool {
        self.kind == other.kind
            && ((self.by == other.by && self.with == other.with)
                || (self.by == other.with && self.with == other.by))
    }
}

/// One person's knowledge of a deed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rumour {
    pub deed: Deed,
    /// When they learned it.
    pub learned: Duration,
    /// Whether they saw or heard it themselves.
    pub first_hand: bool,
    /// How sure they are, from 0 to 1, before fading.
    pub sure: f32,
}

/// How long until a rumour is half forgotten (s).
const HALF_LIFE: f32 = 1800.0;
/// Below this a rumour is gone.
const FORGOTTEN: f32 = 0.1;
/// How much survives each retelling.
const RETOLD: f32 = 0.6;
/// The most a person keeps in mind.
const KEEPS: usize = 12;

impl Rumour {
    pub fn now(&self, now: Duration) -> f32 {
        let age = now.saturating_sub(self.learned).as_secs_f32();
        self.sure * 0.5f32.powf(age / HALF_LIFE)
    }

    pub(crate) fn retold(&self, now: Duration) -> Rumour {
        Rumour {
            deed: self.deed.clone(),
            learned: now,
            first_hand: false,
            sure: self.now(now) * RETOLD,
        }
    }
}

/// Everything one person knows.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Memory {
    pub rumours: Vec<Rumour>,
}

impl Memory {
    /// Keeps the surer of the old and the new; returns whether it was news.
    pub fn learn(&mut self, rumour: Rumour, now: Duration) -> bool {
        self.rumours.retain(|old| old.now(now) >= FORGOTTEN);
        if rumour.sure < FORGOTTEN {
            return false;
        }
        if let Some(old) = self
            .rumours
            .iter_mut()
            .find(|old| old.deed.same(&rumour.deed))
        {
            if rumour.now(now) > old.now(now) {
                *old = rumour;
            }
            return false;
        }
        self.rumours.push(rumour);
        if self.rumours.len() > KEEPS {
            let weakest = (0..self.rumours.len())
                .min_by(|a, b| {
                    self.rumours[*a]
                        .now(now)
                        .total_cmp(&self.rumours[*b].now(now))
                })
                .expect("not empty");
            self.rumours.remove(weakest);
        }
        true
    }

    pub fn knows(&self, deed: &Deed, now: Duration) -> Option<&Rumour> {
        self.rumours
            .iter()
            .find(|rumour| rumour.deed.same(deed) && rumour.now(now) >= FORGOTTEN)
    }

    /// The best thing to pass on to `listener` that they could not know yet:
    /// never something about the listener themselves.
    pub fn news_for<'a>(
        &'a self,
        listener: &str,
        heard: &Memory,
        now: Duration,
    ) -> Option<&'a Rumour> {
        self.rumours
            .iter()
            .filter(|rumour| {
                !rumour.deed.involves(listener)
                    && rumour.now(now) * RETOLD >= FORGOTTEN
                    && heard.knows(&rumour.deed, now).is_none()
            })
            .max_by(|a, b| a.now(now).total_cmp(&b.now(now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flirt(by: &str, with: &str) -> Deed {
        Deed {
            kind: "flirt".into(),
            by: by.into(),
            with: with.into(),
            at: [0.0; 3],
        }
    }

    #[test]
    fn rumours_fade_and_retelling_weakens_them() {
        let seen = Rumour {
            deed: flirt("lena", "you"),
            learned: Duration::ZERO,
            first_hand: true,
            sure: 1.0,
        };
        let later = Duration::from_secs(1800);
        assert!((seen.now(later) - 0.5).abs() < 1e-4);
        let told = seen.retold(later);
        assert!(!told.first_hand);
        assert!((told.sure - 0.3).abs() < 1e-4);
    }

    #[test]
    fn nobody_is_told_gossip_about_themselves() {
        let now = Duration::ZERO;
        let mut teller = Memory::default();
        teller.learn(
            Rumour {
                deed: flirt("lena", "you"),
                learned: now,
                first_hand: true,
                sure: 1.0,
            },
            now,
        );
        assert!(teller.news_for("lena", &Memory::default(), now).is_none());
        assert!(teller.news_for("jo", &Memory::default(), now).is_some());
    }
}
