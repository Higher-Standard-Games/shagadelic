//! What a game's people need, what its places are for, and which deeds get
//! noticed: data, read once per session.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// A need that rises over the evening, from 0 to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeedRule {
    pub id: String,
    /// Seconds from nothing to full for someone whose `trait` is 0.5. A
    /// trait of 0 takes four times as long, a trait of 1 about two thirds.
    pub fills: f32,
    /// The person's trait that sets how quickly, if any.
    #[serde(default)]
    pub r#trait: Option<String>,
    /// Seconds from full to nothing while talking with someone, if company
    /// meets it.
    #[serde(default)]
    pub eased_by_company: Option<f32>,
    /// Seconds from full to nothing while seated, if sitting meets it.
    #[serde(default)]
    pub eased_by_sitting: Option<f32>,
}

/// One reason to go somewhere: `factor` times the product of the listed
/// needs, of one minus the `rested` needs, and of the traits, raised to
/// `power`. A kind of place pulls by its strongest term.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    #[serde(default = "one")]
    pub factor: f32,
    #[serde(default = "one")]
    pub power: f32,
    #[serde(default)]
    pub needs: Vec<String>,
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

/// A kind of place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindRule {
    pub id: String,
    pub pulls: Vec<Term>,
    /// Needs a visit sets to this level, such as thirst to 0 at a bar.
    #[serde(default)]
    pub meets: Vec<(String, f32)>,
    /// Needs a visit raises by this much, such as the bladder after a drink.
    #[serde(default)]
    pub adds: Vec<(String, f32)>,
    /// Whether a visit counts as sitting.
    #[serde(default)]
    pub seated: bool,
    /// Kinds in a group open and shut together, such as a spa.
    #[serde(default)]
    pub group: Option<String>,
    /// Shut when the session starts.
    #[serde(default)]
    pub starts_shut: bool,
    /// Above this level of one of the needs it meets, it interrupts anything.
    #[serde(default)]
    pub urgent_at: Option<f32>,
}

/// A kind of deed people notice and talk about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeedRule {
    pub id: String,
    /// How far off it can be heard as well as seen (m); 0 if only seen.
    #[serde(default)]
    pub heard_from: f32,
    /// How much it hurts the partner of someone who does it, from 0 to 1.
    #[serde(default)]
    pub sting: f32,
}

/// Everything a game's people can need, go to, and notice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub needs: Vec<NeedRule>,
    pub kinds: Vec<KindRule>,
    #[serde(default)]
    pub deeds: Vec<DeedRule>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RulesError(pub String);

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "social rules: {}", self.0)
    }
}

impl std::error::Error for RulesError {}

impl Rules {
    pub fn from_json(bytes: &[u8]) -> Result<Self, RulesError> {
        let rules: Self =
            serde_json::from_slice(bytes).map_err(|error| RulesError(error.to_string()))?;
        rules.validate()?;
        Ok(rules)
    }

    /// Unique ids, needs that exist, and finite, sensible numbers.
    pub fn validate(&self) -> Result<(), RulesError> {
        let mut needs = BTreeSet::new();
        for need in &self.needs {
            if !needs.insert(need.id.as_str()) {
                return Err(RulesError(format!("need {} twice", need.id)));
            }
            let positive = |value: f32| value.is_finite() && value > 0.0;
            if !positive(need.fills)
                || !need.eased_by_company.is_none_or(positive)
                || !need.eased_by_sitting.is_none_or(positive)
            {
                return Err(RulesError(format!("need {} has a bad rate", need.id)));
            }
        }
        let known = |id: &str, what: &str| {
            needs
                .contains(id)
                .then_some(())
                .ok_or_else(|| RulesError(format!("{what} names unknown need {id}")))
        };
        let mut kinds = BTreeSet::new();
        for kind in &self.kinds {
            if !kinds.insert(kind.id.as_str()) {
                return Err(RulesError(format!("kind {} twice", kind.id)));
            }
            for term in &kind.pulls {
                if !(term.factor.is_finite() && term.power.is_finite() && term.power > 0.0) {
                    return Err(RulesError(format!("kind {} has a bad pull", kind.id)));
                }
                for need in term.needs.iter().chain(&term.rested) {
                    known(need, &kind.id)?;
                }
            }
            for (need, level) in kind.meets.iter().chain(&kind.adds) {
                known(need, &kind.id)?;
                if !level.is_finite() {
                    return Err(RulesError(format!("kind {} has a bad level", kind.id)));
                }
            }
        }
        let mut deeds = BTreeSet::new();
        for deed in &self.deeds {
            if !deeds.insert(deed.id.as_str())
                || !(deed.heard_from.is_finite() && deed.sting.is_finite())
            {
                return Err(RulesError(format!("deed {} is bad or twice", deed.id)));
            }
        }
        Ok(())
    }

    pub fn kind(&self, id: &str) -> Option<&KindRule> {
        self.kinds.iter().find(|kind| kind.id == id)
    }

    pub fn deed(&self, id: &str) -> Option<&DeedRule> {
        self.deeds.iter().find(|deed| deed.id == id)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small party: thirst, a bladder, company and rest; a bar, a toilet,
    /// seats, a dance floor and a spa that starts shut; flirts and rows.
    pub(crate) const PARTY: &str = r#"{
      "needs": [
        {"id": "thirst", "fills": 900, "trait": "thirst"},
        {"id": "bladder", "fills": 2400, "trait": "bladder"},
        {"id": "company", "fills": 300, "trait": "sociable", "eased_by_company": 60},
        {"id": "rest", "fills": 1500, "trait": "tires", "eased_by_sitting": 120}
      ],
      "kinds": [
        {"id": "bar", "pulls": [{"needs": ["thirst"], "why": "thirsty"}],
         "meets": [["thirst", 0]], "adds": [["bladder", 0.18]]},
        {"id": "toilet", "pulls": [{"needs": ["bladder"], "power": 1.5, "factor": 1.25, "why": "has to go"}],
         "meets": [["bladder", 0]], "urgent_at": 0.9},
        {"id": "seat", "pulls": [{"needs": ["rest"], "why": "tired"}], "meets": [["rest", 0]], "seated": true},
        {"id": "dance", "pulls": [{"traits": ["dancer"], "rested": ["rest"], "factor": 0.7, "why": "wants to dance"}]},
        {"id": "sauna", "pulls": [{"traits": ["spa"], "factor": 0.6, "why": "spa"}],
         "meets": [["rest", 0]], "seated": true, "group": "spa", "starts_shut": true}
      ],
      "deeds": [
        {"id": "flirt", "heard_from": 2.5, "sting": 0.5},
        {"id": "row", "heard_from": 12}
      ]
    }"#;

    pub(crate) fn party() -> Rules {
        Rules::from_json(PARTY.as_bytes()).unwrap()
    }

    #[test]
    fn rules_name_only_needs_they_have() {
        assert_eq!(party().kinds.len(), 5);
        let broken = PARTY.replace(r#"["thirst", 0]"#, r#"["hunger", 0]"#);
        assert!(Rules::from_json(broken.as_bytes()).is_err());
    }
}
