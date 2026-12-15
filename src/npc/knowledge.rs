//! What characters know: facts they witnessed, and facts they were told.
//! First-hand knowledge is sure; every retelling is less so, and it all
//! fades. The game decides what a fact is.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Something a character can know.
pub trait Fact: Clone {
    /// Whether two facts are the same piece of news.
    fn same(&self, other: &Self) -> bool;
    /// Whether it is about `who`: nobody is told news about themselves.
    fn about(&self, who: &str) -> bool;
}

/// One character's knowledge of a fact.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rumour<F> {
    pub fact: F,
    /// When they learned it.
    pub learned: Duration,
    /// Whether they witnessed it themselves.
    pub first_hand: bool,
    /// How sure they were, from 0 to 1, before fading.
    pub sure: f32,
}

/// How quickly knowledge fades and how much survives retelling.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fading {
    /// Seconds until half forgotten.
    pub half_life: f32,
    /// Below this a rumour is gone.
    pub forgotten: f32,
    /// How much survives each retelling.
    pub retold: f32,
    /// The most a character keeps in mind.
    pub keeps: usize,
}

impl Default for Fading {
    fn default() -> Self {
        Self {
            half_life: 1800.0,
            forgotten: 0.1,
            retold: 0.6,
            keeps: 12,
        }
    }
}

impl<F: Fact> Rumour<F> {
    /// A fact seen or heard first-hand, now.
    pub fn witnessed(fact: F, now: Duration) -> Self {
        Self {
            fact,
            learned: now,
            first_hand: true,
            sure: 1.0,
        }
    }

    pub fn now(&self, now: Duration, fading: &Fading) -> f32 {
        let age = now.saturating_sub(self.learned).as_secs_f32();
        self.sure * 0.5f32.powf(age / fading.half_life)
    }

    pub fn retold(&self, now: Duration, fading: &Fading) -> Self {
        Self {
            fact: self.fact.clone(),
            learned: now,
            first_hand: false,
            sure: self.now(now, fading) * fading.retold,
        }
    }
}

/// Everything one character knows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Knowledge<F> {
    pub rumours: Vec<Rumour<F>>,
}

impl<F> Default for Knowledge<F> {
    fn default() -> Self {
        Self {
            rumours: Vec::new(),
        }
    }
}

impl<F: Fact> Knowledge<F> {
    /// Keeps the surer of the old and the new; returns whether it was news.
    pub fn learn(&mut self, rumour: Rumour<F>, now: Duration, fading: &Fading) -> bool {
        self.rumours
            .retain(|old| old.now(now, fading) >= fading.forgotten);
        if rumour.sure < fading.forgotten {
            return false;
        }
        if let Some(old) = self
            .rumours
            .iter_mut()
            .find(|old| old.fact.same(&rumour.fact))
        {
            if rumour.now(now, fading) > old.now(now, fading) {
                *old = rumour;
            }
            return false;
        }
        self.rumours.push(rumour);
        if self.rumours.len() > fading.keeps {
            let weakest = (0..self.rumours.len())
                .min_by(|a, b| {
                    self.rumours[*a]
                        .now(now, fading)
                        .total_cmp(&self.rumours[*b].now(now, fading))
                })
                .expect("not empty");
            self.rumours.remove(weakest);
        }
        true
    }

    pub fn knows(&self, fact: &F, now: Duration, fading: &Fading) -> Option<&Rumour<F>> {
        self.rumours
            .iter()
            .find(|rumour| rumour.fact.same(fact) && rumour.now(now, fading) >= fading.forgotten)
    }

    /// The best thing to pass on to `listener` that they don't know yet,
    /// never news about the listener themselves.
    pub fn news_for<'a>(
        &'a self,
        listener: &str,
        theirs: &Knowledge<F>,
        now: Duration,
        fading: &Fading,
    ) -> Option<&'a Rumour<F>> {
        self.rumours
            .iter()
            .filter(|rumour| {
                !rumour.fact.about(listener)
                    && rumour.now(now, fading) * fading.retold >= fading.forgotten
                    && theirs.knows(&rumour.fact, now, fading).is_none()
            })
            .max_by(|a, b| a.now(now, fading).total_cmp(&b.now(now, fading)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Saw(&'static str, &'static str);
    impl Fact for Saw {
        fn same(&self, other: &Self) -> bool {
            self == other
        }
        fn about(&self, who: &str) -> bool {
            self.0 == who || self.1 == who
        }
    }

    #[test]
    fn rumours_fade_retelling_weakens_them_and_nobody_hears_about_themselves() {
        let fading = Fading::default();
        let seen = Rumour::witnessed(Saw("lee", "kim"), Duration::ZERO);
        let later = Duration::from_secs(1800);
        assert!((seen.now(later, &fading) - 0.5).abs() < 1e-4);
        let told = seen.retold(later, &fading);
        assert!(!told.first_hand);
        assert!((told.sure - 0.3).abs() < 1e-4);

        let mut teller = Knowledge::default();
        teller.learn(seen, Duration::ZERO, &fading);
        let nothing = Knowledge::default();
        assert!(
            teller
                .news_for("lee", &nothing, Duration::ZERO, &fading)
                .is_none()
        );
        assert!(
            teller
                .news_for("ola", &nothing, Duration::ZERO, &fading)
                .is_some()
        );
    }
}
