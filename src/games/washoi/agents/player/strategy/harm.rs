//! Where the bot got hurt this match: its own losses of health and armor,
//! at its own position, fading with time. A goal in ground that keeps
//! hurting it is worth less while it is weak (`considerations::harmed_ground`).
//!
//! This departs from TypeScript, whose `Danger` reads only recent hits and
//! known enemies, nowhere on the map. In the user's live Duel (2026-11-29),
//! 15 of the bot's 35 deaths were in the Mega Health room and the voltaic pit
//! below it, shot from the high ground, and it kept walking back in.

use crate::games::washoi::Vec3;

/// Harm this close to a goal counts against it.
const RADIUS: f64 = 450.0;
/// Harm counts half after this long: 60 s.
const HALF_LIFE_TICKS: f64 = 60.0 * 125.0;
/// This much fresh harm in reach makes ground as bad as it gets: two
/// lives' worth.
const FULL_HARM: f64 = 200.0;
/// Marks older than four half-lives are forgotten.
const FORGET_TICKS: u32 = 4 * 60 * 125;

#[derive(Debug, Clone, Copy)]
struct Mark {
    at: Vec3,
    damage: f64,
    tick: u32,
}

#[derive(Debug, Default)]
pub(in crate::games::washoi) struct HarmMap {
    marks: Vec<Mark>,
}

impl HarmMap {
    /// A new match: the old ground is forgotten.
    pub(in crate::games::washoi) fn reset(&mut self) {
        self.marks.clear();
    }

    /// The bot lost this much health and armor here.
    pub(in crate::games::washoi) fn hurt(&mut self, at: Vec3, damage: f64, tick: u32) {
        if damage <= 0.0 {
            return;
        }
        self.marks
            .retain(|mark| tick.saturating_sub(mark.tick) <= FORGET_TICKS);
        self.marks.push(Mark { at, damage, tick });
    }

    /// How badly the ground round `at` has hurt the bot lately, 0 to 1.
    pub(in crate::games::washoi) fn heat(&self, at: Vec3, tick: u32) -> f64 {
        let harm: f64 = self
            .marks
            .iter()
            .filter(|mark| distance(mark.at, at) <= RADIUS)
            .map(|mark| {
                let age = f64::from(tick.saturating_sub(mark.tick));
                mark.damage * 0.5_f64.powf(age / HALF_LIFE_TICKS)
            })
            .sum();
        (harm / FULL_HARM).clamp(0.0, 1.0)
    }
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harm_heats_the_ground_round_it_and_fades() {
        let pit = Vec3::new(0.0, 0.0, 0.0);
        let far = Vec3::new(1000.0, 0.0, 0.0);
        let mut map = HarmMap::default();
        map.hurt(pit, 100.0, 0);
        map.hurt(Vec3::new(100.0, 0.0, 0.0), 100.0, 0);
        assert_eq!(map.heat(pit, 0), 1.0);
        assert_eq!(map.heat(far, 0), 0.0);
        assert!((map.heat(pit, 60 * 125) - 0.5).abs() < 1e-9);
        map.reset();
        assert_eq!(map.heat(pit, 0), 0.0);
    }
}
