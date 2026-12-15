//! Drives that rise over time, from 0 to 1, such as hunger or boredom, and
//! the reasons they give a character to go somewhere. The game names the
//! drives and the traits in data.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One drive and how quickly it rises.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drive {
    pub id: String,
    /// Seconds from nothing to full for a character whose `trait` is 0.5. A
    /// trait of 0 takes four times as long, a trait of 1 about two thirds.
    pub fills: f32,
    /// The trait that sets how quickly, if any.
    #[serde(default)]
    pub r#trait: Option<String>,
    /// Conditions the game reports, such as `seated`, that ease the drive
    /// instead: seconds from full to nothing under each.
    #[serde(default)]
    pub eased: BTreeMap<String, f32>,
}

impl Drive {
    pub fn valid(&self) -> bool {
        let positive = |value: f32| value.is_finite() && value > 0.0;
        positive(self.fills) && self.eased.values().all(|over| positive(*over))
    }
}

/// One reason to act: `factor` times the product of the listed drives, of
/// one minus the `rested` drives, and of the traits, raised to `power`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    #[serde(default = "one")]
    pub factor: f32,
    #[serde(default = "one")]
    pub power: f32,
    #[serde(default)]
    pub drives: Vec<String>,
    #[serde(default)]
    pub rested: Vec<String>,
    #[serde(default)]
    pub traits: Vec<String>,
    /// What the reason is called in traces.
    #[serde(default)]
    pub why: String,
}

fn one() -> f32 {
    1.0
}

impl Term {
    pub fn valid(&self) -> bool {
        self.factor.is_finite() && self.power.is_finite() && self.power > 0.0
    }
}

/// One character's drives now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drives(pub BTreeMap<String, f32>);

impl Drives {
    pub fn get(&self, drive: &str) -> f32 {
        self.0.get(drive).copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, drive: &str, level: f32) {
        self.0.insert(drive.into(), level.clamp(0.0, 1.0));
    }

    pub fn add(&mut self, drive: &str, more: f32) {
        self.set(drive, self.get(drive) + more);
    }

    /// `seconds` go by under the reported `conditions`. `traits` gives a
    /// trait's weight.
    pub fn pass(
        &mut self,
        drives: &[Drive],
        traits: impl Fn(&str) -> f32,
        seconds: f32,
        conditions: &[&str],
    ) {
        for drive in drives {
            let level = self.get(&drive.id);
            let eased = conditions
                .iter()
                .find_map(|condition| drive.eased.get(*condition));
            let level = match eased {
                Some(over) => level - seconds / over,
                None => {
                    let weight = drive.r#trait.as_deref().map_or(0.5, &traits);
                    level + seconds * (0.25 + 1.5 * weight) / drive.fills
                }
            };
            self.set(&drive.id, level);
        }
    }

    pub fn term(&self, term: &Term, traits: impl Fn(&str) -> f32) -> f32 {
        let product = term.drives.iter().map(|d| self.get(d)).product::<f32>()
            * term
                .rested
                .iter()
                .map(|d| 1.0 - self.get(d))
                .product::<f32>()
            * term.traits.iter().map(|name| traits(name)).product::<f32>();
        (term.factor * product.powf(term.power)).clamp(0.0, 1.0)
    }

    /// The strongest of several reasons, and its name.
    pub fn strongest<'a>(&self, terms: &'a [Term], traits: impl Fn(&str) -> f32) -> (f32, &'a str) {
        terms
            .iter()
            .map(|term| (self.term(term, &traits), term.why.as_str()))
            .fold(
                (0.0, ""),
                |best, next| if next.0 > best.0 { next } else { best },
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_rises_with_its_trait_and_eases_under_its_condition() {
        let hunger = Drive {
            id: "hunger".into(),
            fills: 600.0,
            r#trait: Some("greedy".into()),
            eased: [("eating".to_owned(), 30.0)].into(),
        };
        let (mut greedy, mut not) = (Drives::default(), Drives::default());
        greedy.pass(std::slice::from_ref(&hunger), |_| 0.9, 120.0, &[]);
        not.pass(std::slice::from_ref(&hunger), |_| 0.1, 120.0, &[]);
        assert!(greedy.get("hunger") > 2.0 * not.get("hunger"));
        greedy.set("hunger", 1.0);
        greedy.pass(&[hunger], |_| 0.9, 15.0, &["eating"]);
        assert!((greedy.get("hunger") - 0.5).abs() < 1e-5);
        let term = Term {
            factor: 1.25,
            power: 1.5,
            drives: vec!["hunger".into()],
            rested: vec![],
            traits: vec![],
            why: "hungry".into(),
        };
        assert_eq!(greedy.strongest(&[term], |_| 0.5).1, "hungry");
    }
}
