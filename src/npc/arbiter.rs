//! Choosing among a character's candidates. The game lists them, each with
//! the rule's score (the strongest reason to do it, cut down by what speaks
//! against it) and a HUNCH feature row. The arbiter picks by the rule, or by
//! a bound model among the same candidates, and holds a choice until
//! something is clearly better. That is the pattern of Washoi's goal arbiter
//! (`games/washoi/agents/player/strategy/`), for any goal type.

use crate::hunch::{Episode, Label, Loaded, Mode, Source, Spec};
use serde::Serialize;
use std::time::Duration;

/// One thing a character could do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate<G> {
    pub goal: G,
    /// Stable within a decision, for HUNCH labels and traces.
    pub id: String,
    /// The rule's score, from 0 to 1.
    pub rule: f32,
    /// The reason that carried it, for traces.
    pub why: String,
    /// One value per column of the decision's [`Schema`].
    pub row: Vec<f32>,
}

/// A decision's HUNCH identity and columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schema {
    pub decision: String,
    pub schema: String,
    pub features: Vec<String>,
}

impl Schema {
    /// The HUNCH spec, for loading and training models.
    pub fn with_spec<R>(&self, use_it: impl FnOnce(&Spec) -> R) -> R {
        let names: Vec<&str> = self.features.iter().map(String::as_str).collect();
        use_it(&Spec {
            decision: &self.decision,
            schema: &self.schema,
            features: &names,
        })
    }
}

/// How much better something new must be to drop the current goal: on the
/// rule's 0 to 1 scale, and on a model's scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Commitment {
    pub stick: f32,
    pub model_stick: f32,
}

impl Default for Commitment {
    fn default() -> Self {
        Self {
            stick: 0.1,
            model_stick: 0.5,
        }
    }
}

/// Where the character stands with their current goal.
pub struct Situation<'a, G> {
    pub current: &'a G,
    /// In the middle of it, such as halfway through a visit: only something
    /// urgent interrupts.
    pub busy: bool,
}

/// What the arbiter decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    /// The goal to pursue now, by index.
    pub chose: usize,
    /// Whether that is a new goal.
    pub switch: bool,
    /// A bound model's pick, when one watched or decided.
    pub model_choice: Option<usize>,
    pub mode: Mode,
}

/// Picks among candidates; keeps its scratch buffers between calls.
#[derive(Default)]
pub struct Arbiter {
    pub commitment: Commitment,
    rows: Vec<f32>,
    scores: Vec<f32>,
}

impl Arbiter {
    pub fn new(commitment: Commitment) -> Self {
        Self {
            commitment,
            ..Self::default()
        }
    }

    /// Sorts `candidates` best first by the rule, then chooses. `urgent`
    /// says whether a candidate cannot wait: when the rule's best can't, it
    /// wins over any model and over being busy.
    ///
    /// # Panics
    /// When `candidates` is empty: a game always offers at least "carry on".
    pub fn choose<G: PartialEq>(
        &mut self,
        candidates: &mut [Candidate<G>],
        situation: Situation<G>,
        urgent: impl Fn(&Candidate<G>) -> bool,
        binding: Option<(Mode, &Loaded)>,
    ) -> Choice {
        assert!(!candidates.is_empty(), "nothing to choose from");
        candidates.sort_by(|a, b| b.rule.total_cmp(&a.rule));
        let mut model_choice = None;
        if let Some((mode, loaded)) = binding
            && mode != Mode::Off
        {
            self.rows.clear();
            self.rows
                .extend(candidates.iter().flat_map(|c| c.row.iter().copied()));
            self.scores.clear();
            self.scores.resize(candidates.len(), 0.0);
            model_choice = loaded.model.choose(&self.rows, &mut self.scores);
        }
        let mode = binding.map_or(Mode::Off, |(mode, _)| mode);
        let urgent = urgent(&candidates[0]);
        let by_model = mode == Mode::On && model_choice.is_some() && !urgent;
        let best = if by_model {
            model_choice.unwrap_or(0)
        } else {
            0
        };
        let current = candidates
            .iter()
            .position(|candidate| candidate.goal == *situation.current);
        let switch = candidates[best].goal != *situation.current
            && match current {
                None => true,
                Some(_) if urgent => true,
                Some(_) if situation.busy => false,
                Some(current) if by_model => {
                    self.scores[best] > self.scores[current] + self.commitment.model_stick
                }
                Some(current) => {
                    candidates[best].rule > candidates[current].rule + self.commitment.stick
                }
            };
        Choice {
            chose: if switch {
                best
            } else {
                current.unwrap_or(best)
            },
            switch,
            model_choice,
            mode,
        }
    }
}

/// One decision with everything it weighed: for traces, a debug view, and
/// HUNCH labels.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Thought<G> {
    pub who: String,
    pub archetype: String,
    pub at: Duration,
    pub decision: String,
    pub schema: String,
    /// Every candidate, best first by the rule.
    pub candidates: Vec<Candidate<G>>,
    pub choice: Choice,
}

impl<G> Thought<G> {
    /// A HUNCH training episode, once someone has said what it should have
    /// been: the rule's or a person's choice, or a preference between two.
    pub fn episode(&self, group: &str, source: Source, label: Label) -> Episode {
        Episode {
            decision: self.decision.clone(),
            schema: self.schema.clone(),
            group: group.into(),
            source,
            ids: self.candidates.iter().map(|c| c.id.clone()).collect(),
            rows: self
                .candidates
                .iter()
                .flat_map(|candidate| candidate.row.iter().copied())
                .collect(),
            label,
        }
    }

    /// The rule's own choice as a label, for a baseline.
    pub fn rule_episode(&self, group: &str) -> Episode {
        let id = self.candidates[self.choice.chose].id.clone();
        self.episode(group, Source::Rule, Label::Chose { id })
    }
}
