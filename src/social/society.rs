//! Everybody's minds as one runtime session: what the game last reported,
//! and the orders going back.

use super::arbiter::{self, Candidate, Context, GOAL, GOAL_FEATURES, Goal, GoalSchema};
use super::memory::{Deed, Memory, Rumour};
use super::person::{Needs, Person};
use super::places::{Place, Places, Point, Senses, distance};
use super::rules::{KindRule, Rules};
use super::senses::{hears, sees};
use crate::hunch::{Bindings, Episode, Label, Mode, Source};
use crate::runtime::{Deadlines, EntityKey, GameSession, SessionEvent, Update};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// What the game reports about one person, the player included.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub id: String,
    /// Where they stand, at floor height.
    pub at: Point,
    /// The way they face; only x and z count.
    pub facing: Point,
    pub doing: Doing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doing {
    Idle,
    Walking,
    Seated,
    /// Using a place, by its id.
    At {
        place: String,
    },
    Talking {
        with: String,
    },
}

/// What a person sets out to do, for the game to carry out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Order {
    /// Walk to a place and use it.
    Go {
        who: String,
        place: String,
        at: Point,
    },
    /// Walk over to someone and start talking.
    Join { who: String, with: String },
    /// Walk over to someone and have words about a deed.
    Confront {
        who: String,
        with: String,
        about: Deed,
    },
    /// Stop, and step away from any place they were using.
    Stay { who: String },
}

/// One decision with everything it weighed: for traces, a debug view, and
/// HUNCH labels.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Thought {
    pub who: String,
    pub archetype: String,
    pub at: Duration,
    /// The goal schema the rows follow.
    pub schema: String,
    /// Every candidate, best first by the rule.
    pub candidates: Vec<Candidate>,
    /// The model's pick, by index, when a binding watched or decided.
    pub model_choice: Option<usize>,
    pub mode: Mode,
    /// What they set out to do, by index.
    pub chose: usize,
}

impl Thought {
    /// A HUNCH training episode from this decision, once someone has said
    /// what it should have been.
    pub fn episode(&self, group: &str, source: Source, label: Label) -> Episode {
        Episode {
            decision: GOAL.into(),
            schema: self.schema.clone(),
            group: group.into(),
            source,
            ids: self.candidates.iter().map(|c| c.goal.id()).collect(),
            rows: self
                .candidates
                .iter()
                .flat_map(|candidate| candidate.row.iter().copied())
                .collect(),
            label,
        }
    }
}

/// How often a person thinks.
const PERIOD: Duration = Duration::from_millis(500);
/// How much better something new must be to drop what they are doing: on
/// the rule's 0 to 1 scale, and on a model's scale.
const STICK: f32 = 0.1;
const MODEL_STICK: f32 = 0.5;
/// Close enough to count as there, and to talk (m).
const THERE: f32 = 1.2;
const TALKING: f32 = 1.8;
/// How long someone waits beside a person who won't talk (s).
const SNUBBED: Duration = Duration::from_secs(10);
/// How long before a missing partner is looked for (s).
const MISSED: f32 = 60.0;
/// How many thoughts are kept.
const THOUGHTS: usize = 512;

struct Mind {
    key: EntityKey,
    person: Person,
    needs: Needs,
    memory: Memory,
    goal: Goal,
    last: Option<Duration>,
    /// When they got to the place they are visiting.
    arrived: Option<Duration>,
    /// The place they hold a spot at.
    booked: Option<String>,
    /// Who they are angry with, how much, and why.
    grudge: Option<(String, f32, Deed)>,
    partner_seen: Option<Duration>,
    /// Where they last saw everyone they have seen.
    known: BTreeMap<String, Point>,
    beats: u64,
}

/// Everybody's minds. Runs inside [`super::Director`].
pub struct Society<S: Senses> {
    pub rules: Rules,
    pub places: Places,
    pub senses: S,
    goal: GoalSchema,
    bindings: Option<Bindings>,
    minds: BTreeMap<String, Mind>,
    seen: BTreeMap<String, Seen>,
    admitting: VecDeque<EntityKey>,
    waking: VecDeque<EntityKey>,
    orders: Vec<Order>,
    thoughts: VecDeque<Thought>,
    rows: Vec<f32>,
    scores: Vec<f32>,
}

fn kind_of<'a>(rules: &'a Rules, places: &Places, place: &str) -> Option<&'a KindRule> {
    places.get(place).and_then(|place| rules.kind(&place.kind))
}

/// A stable spread of first thoughts over one period, by id.
fn phase(id: &str) -> Duration {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    PERIOD.mul_f64((hash % 1000) as f64 / 1000.0)
}

impl<S: Senses> Society<S> {
    pub fn new(rules: Rules, places: Places, senses: S) -> Self {
        Self {
            goal: GoalSchema::of(&rules),
            rules,
            places,
            senses,
            bindings: None,
            minds: BTreeMap::new(),
            seen: BTreeMap::new(),
            admitting: VecDeque::new(),
            waking: VecDeque::new(),
            orders: Vec::new(),
            thoughts: VecDeque::new(),
            rows: Vec::new(),
            scores: Vec::new(),
        }
    }

    /// This game's goal schema, for loading and training HUNCH models.
    pub fn goal_schema(&self) -> &GoalSchema {
        &self.goal
    }

    /// HUNCH models for [`GOAL`], by archetype, loaded against
    /// [`Self::goal_schema`].
    pub fn bind(&mut self, bindings: Bindings) {
        self.bindings = Some(bindings);
    }

    /// Where everybody is now. People left out keep their last report.
    pub fn observe(&mut self, seen: impl IntoIterator<Item = Seen>) {
        for seen in seen {
            self.seen.insert(seen.id.clone(), seen);
        }
    }

    /// Opens every kind of place in a group, such as a spa.
    pub fn open_group(&mut self, group: &str) {
        self.places.open_group(group, &self.rules);
    }

    /// Something happened. Everybody who could see or hear it remembers, and
    /// a partner who did takes it to heart. Unknown deeds are ignored.
    pub fn deed(&mut self, deed: Deed, now: Duration) {
        let Some(rule) = self.rules.deed(&deed.kind) else {
            return;
        };
        let (heard_from, sting) = (rule.heard_from, rule.sting);
        let mut wake = Vec::new();
        for (id, mind) in &mut self.minds {
            if deed.involves(id) {
                continue;
            }
            let Some(me) = self.seen.get(id) else {
                continue;
            };
            if !(sees(me, deed.at, &self.senses) || hears(me, deed.at, heard_from, &self.senses)) {
                continue;
            }
            let rumour = Rumour {
                deed: deed.clone(),
                learned: now,
                first_hand: true,
                sure: 1.0,
            };
            if take_to_heart(mind, &rumour, sting, now) {
                wake.push(mind.key.clone());
            }
            mind.memory.learn(rumour, now);
        }
        self.waking.extend(wake);
    }

    /// Whether anyone who came with `who` can see them now.
    pub fn watched_by_partner(&self, who: &str) -> bool {
        let Some(them) = self.seen.get(who) else {
            return false;
        };
        self.minds.iter().any(|(id, mind)| {
            mind.person.partner.as_deref() == Some(who)
                && self
                    .seen
                    .get(id)
                    .is_some_and(|me| sees(me, them.at, &self.senses))
        })
    }

    /// What `who` knows about a deed, if anything.
    pub fn knows(&self, who: &str, deed: &Deed, now: Duration) -> Option<&Rumour> {
        self.minds.get(who)?.memory.knows(deed, now)
    }

    pub fn needs(&self, who: &str) -> Option<&Needs> {
        self.minds.get(who).map(|mind| &mind.needs)
    }

    pub fn goal(&self, who: &str) -> Option<&Goal> {
        self.minds.get(who).map(|mind| &mind.goal)
    }

    /// Orders since the last call, oldest first.
    pub fn take_orders(&mut self) -> Vec<Order> {
        std::mem::take(&mut self.orders)
    }

    /// The latest decisions, oldest first.
    pub fn thoughts(&self) -> impl Iterator<Item = &Thought> {
        self.thoughts.iter()
    }

    fn decide(&mut self, id: &str, now: Duration) {
        let Some(me) = self.seen.get(id).cloned() else {
            return;
        };
        let in_company = matches!(me.doing, Doing::Talking { .. });
        let seated = match &me.doing {
            Doing::Seated => true,
            Doing::At { place } => {
                kind_of(&self.rules, &self.places, place).is_some_and(|kind| kind.seated)
            }
            _ => false,
        };
        let visible: Vec<(String, Point)> = self
            .seen
            .values()
            .filter(|other| other.id != id && sees(&me, other.at, &self.senses))
            .map(|other| (other.id.clone(), other.at))
            .collect();
        self.gossip(id, &me, now);

        // The evening goes on.
        let mind = self.minds.get_mut(id).expect("deciding a known person");
        mind.beats += 1;
        let seconds = mind
            .last
            .map_or(0.0, |last| now.saturating_sub(last).as_secs_f32());
        mind.last = Some(now);
        mind.needs
            .pass(&self.rules, &mind.person, seconds, in_company, seated);
        for (other, at) in &visible {
            mind.known.insert(other.clone(), *at);
        }
        let talking_with = match &me.doing {
            Doing::Talking { with } => Some(with.clone()),
            _ => None,
        };
        if let Some(partner) = &mind.person.partner
            && (visible.iter().any(|(other, _)| other == partner)
                || talking_with.as_ref() == Some(partner))
        {
            mind.partner_seen = Some(now);
        }
        if let Some((_, anger, _)) = &mut mind.grudge {
            *anger -= seconds / 600.0;
        }
        if mind
            .grudge
            .as_ref()
            .is_some_and(|(_, anger, _)| *anger <= 0.1)
        {
            mind.grudge = None;
        }

        // Done with what they set out to do?
        let done = match &mind.goal {
            Goal::Visit { place } => match self.places.get(place) {
                Some(target) if distance(me.at, target.at) <= THERE => {
                    let arrived = *mind.arrived.get_or_insert(now);
                    let over = now.saturating_sub(arrived).as_secs_f32() >= target.stay;
                    if over && let Some(kind) = self.rules.kind(&target.kind) {
                        mind.needs.met(kind);
                    }
                    over
                }
                Some(target) => !self.places.is_open(&target.kind),
                None => true,
            },
            // Done once they talk; given up if the other won't, after a while
            // beside them.
            Goal::Join { with } => {
                let near = self
                    .seen
                    .get(with)
                    .is_some_and(|them| distance(me.at, them.at) <= TALKING);
                let waited = if near {
                    now.saturating_sub(*mind.arrived.get_or_insert(now)) >= SNUBBED
                } else {
                    mind.arrived = None;
                    false
                };
                in_company || waited
            }
            Goal::Confront { with } => {
                let reached = self
                    .seen
                    .get(with)
                    .is_some_and(|them| distance(me.at, them.at) <= TALKING);
                if reached {
                    mind.grudge = None;
                }
                reached || mind.grudge.is_none()
            }
            Goal::Stay => false,
        };
        if done {
            if matches!(mind.goal, Goal::Visit { .. }) {
                self.orders.push(Order::Stay { who: id.into() });
            }
            mind.goal = Goal::Stay;
            mind.arrived = None;
            mind.booked = None;
        }

        // What now?
        let mind = &self.minds[id];
        // Anyone but whoever they are talking with already.
        let others: Vec<(String, Point)> = mind
            .known
            .iter()
            .filter(|(other, _)| talking_with.as_ref() != Some(*other))
            .map(|(other, at)| (other.clone(), *at))
            .collect();
        let missing_partner = mind
            .person
            .partner
            .as_ref()
            .map(|_| {
                now.saturating_sub(mind.partner_seen.unwrap_or(Duration::ZERO))
                    .as_secs_f32()
            })
            .filter(|missing| *missing > MISSED);
        let minds = &self.minds;
        let booked = |place: &Place| {
            minds
                .iter()
                .filter(|(other, mind)| {
                    other.as_str() != id && mind.booked.as_deref() == Some(place.id.as_str())
                })
                .count()
        };
        let candidates = arbiter::weigh(&Context {
            rules: &self.rules,
            person: &mind.person,
            needs: &mind.needs,
            at: me.at,
            places: &self.places,
            senses: &self.senses,
            booked: &booked,
            others: &others,
            grudge: mind
                .grudge
                .as_ref()
                .map(|(who, anger, _)| (who.clone(), *anger)),
            missing_partner,
            in_company,
            current: &mind.goal,
        });

        // The rule's pick, and a model's if one is bound.
        let binding = self
            .bindings
            .as_ref()
            .and_then(|bindings| bindings.resolve(&mind.person.archetype, GOAL));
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
        let by_model = mode == Mode::On && model_choice.is_some();
        let urgent = |candidate: &Candidate| match &candidate.goal {
            Goal::Visit { place } => kind_of(&self.rules, &self.places, place)
                .is_some_and(|kind| mind.needs.urgent(kind)),
            _ => false,
        };
        // A need that cannot wait overrides any model.
        let urgent = urgent(&candidates[0]);
        let by_model = by_model && !urgent;
        let best = if by_model {
            model_choice.unwrap_or(0)
        } else {
            0
        };
        let current = candidates
            .iter()
            .position(|candidate| candidate.goal == mind.goal);
        let better = |current: usize| {
            if by_model {
                self.scores[best] > self.scores[current] + MODEL_STICK
            } else {
                candidates[best].rule > candidates[current].rule + STICK
            }
        };
        let switch = candidates[best].goal != mind.goal
            && match current {
                None => true,
                Some(_) if urgent => true,
                Some(_) if mind.arrived.is_some() => false,
                Some(current) => better(current),
            };
        let chose = if switch {
            best
        } else {
            current.unwrap_or(best)
        };
        let archetype = mind.person.archetype.clone();

        if switch {
            let goal = candidates[best].goal.clone();
            let mind = self.minds.get_mut(id).expect("deciding a known person");
            mind.goal = goal.clone();
            mind.arrived = None;
            mind.booked = None;
            let order = match goal {
                Goal::Visit { place } => {
                    mind.booked = Some(place.clone());
                    let at = self.places.get(&place).expect("weighed place").at;
                    Order::Go {
                        who: id.into(),
                        place,
                        at,
                    }
                }
                Goal::Join { with } => Order::Join {
                    who: id.into(),
                    with,
                },
                Goal::Confront { with } => Order::Confront {
                    who: id.into(),
                    with,
                    about: mind
                        .grudge
                        .as_ref()
                        .map(|(_, _, deed)| deed.clone())
                        .expect("a confrontation has a reason"),
                },
                Goal::Stay => Order::Stay { who: id.into() },
            };
            self.orders.push(order);
        }
        if switch || (mode == Mode::Shadow && model_choice.is_some_and(|model| model != 0)) {
            self.thoughts.push_back(Thought {
                who: id.into(),
                archetype,
                at: now,
                schema: self.goal.schema.clone(),
                candidates,
                model_choice,
                mode,
                chose,
            });
            if self.thoughts.len() > THOUGHTS {
                self.thoughts.pop_front();
            }
        }
    }

    /// Whoever talks passes on the best thing they know that the other
    /// doesn't, if they are the type: about every 10 s for the chattiest,
    /// never for the quietest.
    fn gossip(&mut self, id: &str, me: &Seen, now: Duration) {
        let Doing::Talking { with } = &me.doing else {
            return;
        };
        let (Some(teller), Some(listener)) = (self.minds.get(id), self.minds.get(with)) else {
            return;
        };
        let beat = (teller.beats + phase(id).as_millis() as u64) % 40;
        if beat as f32 >= teller.person.r#trait("gossip") * 2.0 {
            return;
        }
        let Some(news) = teller.memory.news_for(with, &listener.memory, now) else {
            return;
        };
        let told = news.retold(now);
        let sting = self
            .rules
            .deed(&told.deed.kind)
            .map_or(0.0, |rule| rule.sting);
        let listener = self.minds.get_mut(with).expect("checked");
        if take_to_heart(listener, &told, sting, now) {
            self.waking.push_back(listener.key.clone());
        }
        listener.memory.learn(told, now);
    }
}

/// Someone who learns their partner did something with someone else gets
/// upset with the partner; returns whether it is enough to act on now.
fn take_to_heart(mind: &mut Mind, rumour: &Rumour, sting: f32, now: Duration) -> bool {
    let Some(partner) = mind.person.partner.as_deref() else {
        return false;
    };
    let deed = &rumour.deed;
    if !deed.involves(partner) || mind.memory.knows(deed, now).is_some() {
        return false;
    }
    let anger = sting * rumour.sure * (0.3 + mind.person.r#trait("jealous"));
    if anger < 0.2 {
        return false;
    }
    let held = mind.grudge.as_ref().map_or(0.0, |(_, held, _)| *held);
    if anger > held {
        mind.grudge = Some((partner.into(), anger.min(1.0), deed.clone()));
    }
    true
}

const _: () = assert!(GOAL_FEATURES.len() == 14);

impl<S: Senses> GameSession for Society<S> {
    type Spawn = Person;
    type SpawnError = std::convert::Infallible;

    fn begin_spawn(&mut self, key: &EntityKey, person: Person) -> Result<(), Self::SpawnError> {
        self.minds.insert(
            key.id.clone(),
            Mind {
                key: key.clone(),
                person,
                needs: Needs::default(),
                memory: Memory::default(),
                goal: Goal::Stay,
                last: None,
                arrived: None,
                booked: None,
                grudge: None,
                partner_seen: None,
                known: BTreeMap::new(),
                beats: 0,
            },
        );
        self.admitting.push_back(key.clone());
        Ok(())
    }

    fn remove(&mut self, key: &EntityKey) {
        if self.minds.get(&key.id).is_some_and(|mind| mind.key == *key) {
            self.minds.remove(&key.id);
        }
    }

    fn poll_event(&mut self) -> Option<SessionEvent> {
        self.poll_event_at(Duration::ZERO)
    }

    fn poll_event_at(&mut self, now: Duration) -> Option<SessionEvent> {
        if let Some(key) = self.admitting.pop_front() {
            let first = now + phase(&key.id);
            return Some(SessionEvent::Admitted(
                key,
                Deadlines {
                    input: None,
                    decision: Some(first),
                },
            ));
        }
        self.waking.pop_front().map(SessionEvent::WakeDecision)
    }

    fn update(&mut self, key: &EntityKey, kind: Update, now: Duration) -> Option<Duration> {
        if kind != Update::Decision || !self.minds.contains_key(&key.id) {
            return None;
        }
        self.decide(&key.id, now);
        Some(now + PERIOD)
    }

    fn begin_shutdown(&mut self) {
        self.minds.clear();
        self.admitting.clear();
        self.waking.clear();
    }
}
