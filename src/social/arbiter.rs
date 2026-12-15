//! Choosing what to do next. Every candidate gets the rule's score from 0
//! to 1, the strongest reason to do it cut down by what speaks against it, so
//! a near but pointless thing never wins on being near. That is the pattern
//! of Washoi's goal arbiter (`games/washoi/agents/player/strategy/`). Each
//! candidate also gets a HUNCH feature row, so a model can watch or decide
//! among the same candidates.

use super::person::{Needs, Person};
use super::places::{Place, Places, Point, Senses};
use super::rules::Rules;
use crate::hunch::Spec;
use serde::{Deserialize, Serialize};

/// What a person sets out to do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    /// Go to a place and spend a while there.
    Visit { place: String },
    /// Go over to someone and talk.
    Join { with: String },
    /// Have words with someone about what they did.
    Confront { with: String },
    /// Stay where they are.
    Stay,
}

impl Goal {
    /// Stable within a decision, for HUNCH labels and traces.
    pub fn id(&self) -> String {
        match self {
            Self::Visit { place } => format!("visit:{place}"),
            Self::Join { with } => format!("join:{with}"),
            Self::Confront { with } => format!("confront:{with}"),
            Self::Stay => "stay".into(),
        }
    }
}

/// The HUNCH decision every person makes: what to do next.
pub const GOAL: &str = "social.goal";

/// The first columns of a goal row, in order: kind indicators, then the
/// rule's own reasons, unweighted, so a model learns its own weights. One
/// indicator per kind of place in the rules follows, as `kind:<id>`.
pub const GOAL_FEATURES: [&str; 14] = [
    "visit",
    "join",
    "confront",
    "stay",
    // How much the place's kind pulls, 0 to 1.
    "pull",
    // The walk, as 1 / (1 + m / 25), and as ln(1 + m).
    "near",
    "walk_log",
    // How full the place is, booked / room.
    "crowding",
    // How much they like the one they would join or confront.
    "liking",
    // Their need for company.
    "lonely",
    // How angry they are with the one they would confront.
    "anger",
    // Minutes since they saw their partner, for joining the partner.
    "partner_missing",
    // Whether they are talking with someone now.
    "in_company",
    // Whether this is what they are doing already.
    "current",
];

/// A game's goal schema: the columns above plus its kinds of place. Its
/// name changes with the kinds, so a model trained for other rules is
/// refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalSchema {
    pub schema: String,
    pub features: Vec<String>,
}

impl GoalSchema {
    pub fn of(rules: &Rules) -> Self {
        let kinds: Vec<&str> = rules.kinds.iter().map(|kind| kind.id.as_str()).collect();
        Self {
            schema: format!("social.goal.v0[{}]", kinds.join(",")),
            features: GOAL_FEATURES
                .iter()
                .map(|name| (*name).to_owned())
                .chain(kinds.iter().map(|kind| format!("kind:{kind}")))
                .collect(),
        }
    }

    /// The HUNCH spec, for loading and training models.
    pub fn with_spec<R>(&self, use_it: impl FnOnce(&Spec) -> R) -> R {
        let names: Vec<&str> = self.features.iter().map(String::as_str).collect();
        use_it(&Spec {
            decision: GOAL,
            schema: &self.schema,
            features: &names,
        })
    }
}

/// A candidate with the rule's score, its reason, and its HUNCH row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub goal: Goal,
    pub rule: f32,
    pub why: String,
    /// One value per column of the game's [`GoalSchema`].
    pub row: Vec<f32>,
}

/// What a person knows when they choose.
pub(crate) struct Context<'a> {
    pub rules: &'a Rules,
    pub person: &'a Person,
    pub needs: &'a Needs,
    pub at: Point,
    pub places: &'a Places,
    pub senses: &'a dyn Senses,
    /// How many hold a spot at a place, this person excluded.
    pub booked: &'a dyn Fn(&Place) -> usize,
    /// Others they know the whereabouts of, and where.
    pub others: &'a [(String, Point)],
    /// Someone they are angry with, and how much (0 to 1).
    pub grudge: Option<(String, f32)>,
    /// How long they haven't seen the partner they came with (s).
    pub missing_partner: Option<f32>,
    pub in_company: bool,
    pub current: &'a Goal,
}

/// How much a long walk takes off (m for half).
const FAR: f32 = 25.0;
/// What staying put is worth when nothing pulls, and with company.
const STAY: f32 = 0.15;
const TALKING: f32 = 0.25;
/// Below this a candidate is not worth listing.
const LEAST: f32 = 0.05;

fn kind_row(goal: &Goal) -> [f32; 4] {
    match goal {
        Goal::Visit { .. } => [1.0, 0.0, 0.0, 0.0],
        Goal::Join { .. } => [0.0, 1.0, 0.0, 0.0],
        Goal::Confront { .. } => [0.0, 0.0, 1.0, 0.0],
        Goal::Stay => [0.0, 0.0, 0.0, 1.0],
    }
}

/// Every candidate the rule allows, best first by the rule.
pub(crate) fn weigh(context: &Context) -> Vec<Candidate> {
    let Context {
        rules,
        person,
        needs,
        at,
        senses,
        ..
    } = *context;
    let lonely = rules
        .needs
        .iter()
        .find(|need| need.eased_by_company.is_some())
        .map_or(0.0, |need| needs.get(&need.id));
    let missing = context.missing_partner.unwrap_or(0.0);
    let build = |goal: Goal, rule: f32, why: &str, walk: f32, extra: [f32; 4]| {
        let [pull, crowding, liking, anger] = extra;
        let kind = kind_row(&goal);
        let current = f32::from(u8::from(goal == *context.current));
        let place_kind = match &goal {
            Goal::Visit { place } => context.places.get(place).map(|place| place.kind.as_str()),
            _ => None,
        };
        let mut row = vec![
            kind[0],
            kind[1],
            kind[2],
            kind[3],
            pull,
            1.0 / (1.0 + walk / FAR),
            walk.ln_1p(),
            crowding,
            liking,
            lonely,
            anger,
            missing / 60.0,
            f32::from(u8::from(context.in_company)),
            current,
        ];
        row.extend(
            rules
                .kinds
                .iter()
                .map(|kind| f32::from(u8::from(Some(kind.id.as_str()) == place_kind))),
        );
        Candidate {
            row,
            goal,
            rule,
            why: why.into(),
        }
    };
    let near = |walk: f32| 0.6 + 0.4 / (1.0 + walk / FAR);

    let mut candidates = Vec::new();
    for place in &context.places.places {
        let Some(kind) = rules.kind(&place.kind) else {
            continue;
        };
        let booked = (context.booked)(place);
        if !context.places.is_open(&place.kind) || booked >= usize::from(place.room_for) {
            continue;
        }
        let (pull, why) = needs.pull(person, kind);
        if pull < LEAST {
            continue;
        }
        let walk = senses.walk(at, place.at);
        let crowding = booked as f32 / f32::from(place.room_for.max(1));
        candidates.push(build(
            Goal::Visit {
                place: place.id.clone(),
            },
            pull * near(walk),
            why,
            walk,
            [pull, crowding, 0.0, 0.0],
        ));
    }
    for (id, there) in context.others {
        let liking = person.liking(id);
        let walk = senses.walk(at, *there);
        let mut rule = lonely * liking * near(walk);
        let mut why = "wants company";
        if person.partner.as_deref() == Some(id.as_str()) && context.missing_partner.is_some() {
            let looking = (0.25 + missing / 300.0).min(0.85);
            if looking > rule {
                (rule, why) = (looking, "looking for their partner");
            }
        }
        if rule >= LEAST {
            candidates.push(build(
                Goal::Join { with: id.clone() },
                rule,
                why,
                walk,
                [0.0, 0.0, liking, 0.0],
            ));
        }
    }
    if let Some((id, anger)) = &context.grudge {
        let walk = context
            .others
            .iter()
            .find(|(other, _)| other == id)
            .map_or(FAR, |(_, there)| senses.walk(at, *there));
        candidates.push(build(
            Goal::Confront { with: id.clone() },
            (0.3 + 0.7 * anger).min(1.0),
            "upset",
            walk,
            [0.0, 0.0, person.liking(id), *anger],
        ));
    }
    let (stay, why) = if context.in_company {
        (STAY + TALKING, "enjoying the talk")
    } else {
        (STAY, "nothing pulls")
    };
    candidates.push(build(Goal::Stay, stay, why, 0.0, [0.0; 4]));
    // Stable: ties keep the order above.
    candidates.sort_by(|a, b| b.rule.total_cmp(&a.rule));
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::rules::tests::party;

    struct Open;
    impl Senses for Open {
        fn clear(&self, _: Point, _: Point) -> bool {
            true
        }
    }

    fn place(id: &str, kind: &str, x: f32) -> Place {
        Place {
            id: id.into(),
            kind: kind.into(),
            at: [x, 0.0, 0.0],
            room_for: 1,
            stay: 10.0,
        }
    }

    fn best(needs: &[(&str, f32)], places: &Places, rules: &Rules) -> Candidate {
        let person = Person::new("sam", "guest");
        let needs = Needs(
            needs
                .iter()
                .map(|(id, level)| (id.to_string(), *level))
                .collect(),
        );
        weigh(&Context {
            rules,
            person: &person,
            needs: &needs,
            at: [0.0; 3],
            places,
            senses: &Open,
            booked: &|_| 0,
            others: &[],
            grudge: None,
            missing_partner: None,
            in_company: false,
            current: &Goal::Stay,
        })
        .remove(0)
    }

    #[test]
    fn a_full_bladder_beats_a_near_drink_and_the_spa_waits_until_it_opens() {
        let rules = party();
        let mut places = Places::new(
            vec![
                place("bar", "bar", 1.0),
                place("loo", "toilet", 30.0),
                place("sauna", "sauna", 2.0),
            ],
            &rules,
        );
        assert_eq!(
            best(&[("thirst", 0.6), ("bladder", 0.95)], &places, &rules).why,
            "has to go"
        );
        let rested = [("thirst", 0.1), ("rest", 0.9)];
        assert_ne!(best(&rested, &places, &rules).why, "spa");
        places.open_group("spa", &rules);
        let chosen = best(&rested, &places, &rules);
        assert_eq!(chosen.why, "spa");
        assert_eq!(chosen.goal.id(), "visit:sauna");
        assert_eq!(chosen.row.len(), GoalSchema::of(&rules).features.len());
    }
}
