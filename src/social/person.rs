//! Who a person is, as far as the evening goes, and what they need now.

use super::rules::{KindRule, Rules, Term};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One person's character. Traits and liking run from 0 to 1; a trait the
/// person lacks counts as 0.5.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub id: String,
    /// The kind of person, for HUNCH bindings, such as `guest`.
    pub archetype: String,
    /// Who they came with, if anybody: another person's id, or the player's.
    pub partner: Option<String>,
    /// Named traits the rules refer to, plus `jealous` and `gossip`.
    pub traits: BTreeMap<String, f32>,
    /// How much they like each person they know, by id.
    pub friends: BTreeMap<String, f32>,
}

impl Person {
    pub fn new(id: &str, archetype: &str) -> Self {
        Self {
            id: id.into(),
            archetype: archetype.into(),
            ..Self::default()
        }
    }

    pub fn r#trait(&self, name: &str) -> f32 {
        self.traits.get(name).copied().unwrap_or(0.5)
    }

    pub fn with(mut self, name: &str, value: f32) -> Self {
        self.traits.insert(name.into(), value);
        self
    }

    pub fn liking(&self, id: &str) -> f32 {
        self.friends.get(id).copied().unwrap_or(0.2)
    }
}

/// How much a person wants each thing now, from 0 to 1, by need.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Needs(pub BTreeMap<String, f32>);

impl Needs {
    pub fn get(&self, need: &str) -> f32 {
        self.0.get(need).copied().unwrap_or(0.0)
    }

    fn set(&mut self, need: &str, level: f32) {
        self.0.insert(need.into(), level.clamp(0.0, 1.0));
    }

    /// The evening goes on for `seconds`.
    pub(crate) fn pass(
        &mut self,
        rules: &Rules,
        person: &Person,
        seconds: f32,
        company: bool,
        seated: bool,
    ) {
        for need in &rules.needs {
            let level = self.get(&need.id);
            let eased = match (need.eased_by_company, need.eased_by_sitting) {
                (Some(over), _) if company => Some(over),
                (_, Some(over)) if seated => Some(over),
                _ => None,
            };
            let level = match eased {
                Some(over) => level - seconds / over,
                None => {
                    let weight = need
                        .r#trait
                        .as_deref()
                        .map_or(0.5, |name| person.r#trait(name));
                    level + seconds * (0.25 + 1.5 * weight) / need.fills
                }
            };
            self.set(&need.id, level);
        }
    }

    /// A visit to a place of this kind is over.
    pub(crate) fn met(&mut self, kind: &KindRule) {
        for (need, level) in &kind.meets {
            self.set(need, *level);
        }
        for (need, more) in &kind.adds {
            self.set(need, self.get(need) + more);
        }
    }

    fn term(&self, person: &Person, term: &Term) -> f32 {
        let product = term
            .needs
            .iter()
            .map(|need| self.get(need))
            .product::<f32>()
            * term
                .rested
                .iter()
                .map(|need| 1.0 - self.get(need))
                .product::<f32>()
            * term
                .traits
                .iter()
                .map(|name| person.r#trait(name))
                .product::<f32>();
        (term.factor * product.powf(term.power)).clamp(0.0, 1.0)
    }

    /// How much a kind of place pulls, and the reason that carries it.
    pub(crate) fn pull<'a>(&self, person: &Person, kind: &'a KindRule) -> (f32, &'a str) {
        kind.pulls
            .iter()
            .map(|term| (self.term(person, term), term.why.as_str()))
            .fold(
                (0.0, ""),
                |best, next| if next.0 > best.0 { next } else { best },
            )
    }

    /// Whether a need this kind meets is past its urgent level.
    pub(crate) fn urgent(&self, kind: &KindRule) -> bool {
        kind.urgent_at
            .is_some_and(|urgent| kind.meets.iter().any(|(need, _)| self.get(need) >= urgent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::rules::tests::party;

    #[test]
    fn a_thirsty_person_wants_a_drink_sooner_and_a_drink_fills_the_bladder() {
        let rules = party();
        let (mut thirsty, mut not) = (Needs::default(), Needs::default());
        let person = |thirst| Person::new("x", "guest").with("thirst", thirst);
        thirsty.pass(&rules, &person(0.9), 300.0, false, false);
        not.pass(&rules, &person(0.1), 300.0, false, false);
        assert!(thirsty.get("thirst") > 2.0 * not.get("thirst"));
        let before = thirsty.get("bladder");
        thirsty.met(rules.kind("bar").unwrap());
        assert_eq!(thirsty.get("thirst"), 0.0);
        assert!(thirsty.get("bladder") > before);
        let mut talking = Needs::default();
        talking.set("company", 1.0);
        talking.pass(&rules, &person(0.5), 30.0, true, false);
        assert!((talking.get("company") - 0.5).abs() < 1e-5);
    }
}
