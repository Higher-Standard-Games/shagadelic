//! What the bot learns of its opponents' item habits: the major items it
//! heard or saw them take, from TypeScript `bot/BotPerception.ts`
//! (`enemyMajorItems`), the takes of `strategy/MatchRead.ts`, and
//! `strategy/OpponentModel.ts`.
//!
//! No event names who takes armor or health, for a person's client either.
//! A major pickup is heard across 2,500 units and the event names the
//! picker. An item seen vanishing is credited to the enemy standing at it,
//! or in a Duel to the one opponent, and in a Duel one found gone to the
//! opponent too (`creditTake` in `BotPerception.ts`). What was seen comes
//! from `perception::items`.

use std::collections::HashMap;

use crate::games::washoi::{
    Observation, Vec3,
    agents::player::strategy::goals::{PickupGoal, PickupKind},
    hosting::net::protocol::SnapshotEvent,
    perception::items::ItemNews,
};

const TICK_RATE: u32 = 125;
/// `HEARING_RANGE.majorPickup`.
const MAJOR_PICKUP_RANGE: f64 = 2500.0;
/// `TAKER_RADIUS`: an enemy this close to an item seen vanishing took it.
const TAKER_RADIUS: f64 = 200.0;
/// `HABIT_WINDOW_SECONDS`.
const HABIT_WINDOW_TICKS: u32 = 180 * TICK_RATE;
/// `MAJOR_ITEM_MEMORY_TICKS` in `BotMood.ts`: an enemy carries a major item
/// for 30 seconds after taking it, unless it dies.
const ARMED_TICKS: u32 = 30 * TICK_RATE;

#[derive(Debug, Clone, PartialEq)]
struct Take {
    by: String,
    pickup: usize,
    tick: u32,
}

/// A timed item back with the bot this far from it was the opponent's to
/// take.
const UNWATCHED_RANGE: f64 = 600.0;
/// After an unwatched return, the opponent is believed to have the item
/// this long after it, unless the bot sees it still there first: 2 s.
const TIMED_TAKE_TICKS: u32 = 2 * TICK_RATE;

#[derive(Default)]
pub(in crate::games::washoi) struct Opponents {
    takes: Vec<Take>,
    /// The last take credited to each enemy until it dies, for the mood.
    armed: HashMap<String, u32>,
    /// Timed takes guessed for the one opponent: the pickup and when the
    /// guess stands.
    guessed: Vec<(usize, u32)>,
}

/// What the bot knows of the scene for one snapshot.
pub(in crate::games::washoi) struct Scene<'a> {
    pub(in crate::games::washoi) own: &'a str,
    pub(in crate::games::washoi) position: Option<Vec3>,
    /// Living teammates, who are never credited.
    pub(in crate::games::washoi) allies: &'a [&'a str],
    /// Opponents on the scoreboard, by entity.
    pub(in crate::games::washoi) opponents: &'a [&'a str],
    pub(in crate::games::washoi) pickups: &'a [(PickupGoal, [f64; 3])],
    /// The bot has proof its enemies take items it doesn't see, so it
    /// guesses their timed takes.
    pub(in crate::games::washoi) suspects_unseen_takes: bool,
}

impl Opponents {
    /// Read one snapshot. Returns the takes credited in it: who took which
    /// pickup.
    pub(in crate::games::washoi) fn observe(
        &mut self,
        world: &Observation,
        scene: &Scene,
        items: &ItemNews,
    ) -> Vec<(String, usize)> {
        let tick = world.tick;
        let before = self.takes.len();
        let major = |id: usize| {
            scene
                .pickups
                .iter()
                .find(|(pickup, _)| pickup.id == id && pickup.is_major())
        };
        // A picker on the scoreboard as an opponent: an empty or unknown one
        // is no one the bot can face.
        let enemy = |entity: &str| {
            entity != scene.own
                && !scene.allies.contains(&entity)
                && scene.opponents.contains(&entity)
        };
        for event in &world.events {
            match event {
                SnapshotEvent::ItemPickup {
                    pickup_id,
                    entity_id,
                    at,
                    ..
                } => {
                    let Ok(id) = usize::try_from(*pickup_id) else {
                        continue;
                    };
                    let heard = scene.position.is_some_and(|me| {
                        let at = Vec3::new(at.x, at.y, at.z);
                        distance(me, at) <= MAJOR_PICKUP_RANGE
                    });
                    if heard && enemy(entity_id) && major(id).is_some() {
                        self.credit(entity_id, id, tick);
                    }
                }
                SnapshotEvent::Death { entity_id, .. } => {
                    self.armed.remove(entity_id);
                }
                _ => {}
            }
        }
        // Items seen vanishing, credited to the enemy at the spot or the one
        // opponent, and, with one opponent, items found gone.
        let lone = match scene.opponents {
            [one] => Some(*one),
            _ => None,
        };
        for &id in &items.vanished {
            let Some((_, at)) = major(id) else {
                continue;
            };
            let at = Vec3::new(at[0], at[1], at[2]);
            let taker = world
                .bodies
                .iter()
                .filter(|(entity, _)| scene.opponents.contains(&entity.as_str()))
                .filter_map(|(entity, body)| Some((entity.as_str(), distance(body.position?, at))))
                .filter(|(_, d)| *d <= TAKER_RADIUS)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(entity, _)| entity)
                .or(lone);
            if let Some(taker) = taker {
                self.credit(taker, id, tick);
            }
        }
        if let Some(lone) = lone {
            for &(id, taken) in &items.found_gone {
                if major(id).is_some() {
                    self.credit(lone, id, taken);
                }
            }
        }
        let mut credited: Vec<(String, usize)> = self.takes[before..]
            .iter()
            .map(|take| (take.by.clone(), take.pickup))
            .collect();
        credited.extend(
            self.guess_timed_takes(world, scene, items, lone)
                .into_iter()
                .map(|id| (lone.unwrap_or_default().to_owned(), id)),
        );
        self.takes
            .retain(|take| tick.saturating_sub(take.tick) <= HABIT_WINDOW_TICKS);
        credited
    }

    /// A Duel player assumes the opponent times what the player doesn't
    /// watch: a major armor or Mega Health back by the bot's own timer, with
    /// the bot more than 600 away and not seeing it there 2 s later, is
    /// believed taken by the one opponent, once pain has shown the bot armor it
    /// never saw taken (`Estimates::suspects_unseen_takes`). The guess raises the stack
    /// estimate only; the habit model counts takes known. This departs from
    /// TypeScript, which credits only takes seen or found. In the user's live
    /// Duel (2026-11-29) the user took red armor 15 of 15 times, almost all
    /// unseen, and the bot fought on, its estimate 50 or more short.
    fn guess_timed_takes(
        &mut self,
        world: &Observation,
        scene: &Scene,
        items: &ItemNews,
        lone: Option<&str>,
    ) -> Vec<usize> {
        let tick = world.tick;
        let Some(lone) = lone.filter(|_| scene.suspects_unseen_takes) else {
            self.guessed.clear();
            return Vec::new();
        };
        let opponent_died = world.events.iter().any(
            |event| matches!(event, SnapshotEvent::Death { entity_id, .. } if entity_id == lone),
        );
        if opponent_died {
            self.guessed.clear();
        }
        self.guessed.retain(|(id, _)| !items.seen_up.contains(id));
        for &id in &items.returned {
            let Some((pickup, at)) = scene.pickups.iter().find(|(pickup, _)| pickup.id == id)
            else {
                continue;
            };
            let timed = match pickup.kind {
                PickupKind::Armor => pickup.is_major(),
                PickupKind::Health => pickup.is_major(),
                _ => false,
            };
            let unwatched = scene
                .position
                .is_none_or(|me| distance(me, Vec3::new(at[0], at[1], at[2])) > UNWATCHED_RANGE);
            if timed && unwatched && !opponent_died {
                self.guessed.push((id, tick + TIMED_TAKE_TICKS));
            }
        }
        let mut due = Vec::new();
        self.guessed.retain(|&(id, at)| {
            if at <= tick {
                due.push(id);
                false
            } else {
                true
            }
        });
        due
    }

    fn credit(&mut self, by: &str, pickup: usize, tick: u32) {
        // One pickup heard and seen in the same snapshot counts once.
        if self
            .takes
            .iter()
            .any(|take| take.by == by && take.pickup == pickup && take.tick == tick)
        {
            return;
        }
        self.takes.push(Take {
            by: by.to_owned(),
            pickup,
            tick,
        });
        self.armed.insert(by.to_owned(), tick);
    }

    /// `OpponentModel.contested`: pickups an opponent took at least twice in
    /// the last three minutes, 0.5 at two takes and 1 from three.
    pub(in crate::games::washoi) fn contested(&self) -> HashMap<usize, f64> {
        let mut counts: HashMap<(&str, usize), u32> = HashMap::new();
        for take in &self.takes {
            *counts.entry((take.by.as_str(), take.pickup)).or_default() += 1;
        }
        let mut contested: HashMap<usize, f64> = HashMap::new();
        for ((_, pickup), count) in counts {
            if count >= 2 {
                let strength = (f64::from(count - 1) / 2.0).min(1.0);
                let entry = contested.entry(pickup).or_default();
                *entry = entry.max(strength);
            }
        }
        contested
    }

    /// Major items enemies took in the last seconds, before `tick`.
    pub(in crate::games::washoi) fn takes(&self, tick: u32, seconds: f64) -> usize {
        let from = tick.saturating_sub((seconds * f64::from(TICK_RATE)).round() as u32);
        self.takes.iter().filter(|take| take.tick >= from).count()
    }

    /// An enemy took a major item in the last 30 seconds and has not died
    /// since: `BotMood`'s armed enemy.
    pub(in crate::games::washoi) fn armed_enemy(&self, tick: u32) -> bool {
        self.armed
            .values()
            .any(|&at| tick.saturating_sub(at) < ARMED_TICKS)
    }
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::washoi::hosting::net::protocol::Point;
    use crate::games::washoi::observation::Body;

    fn pickups() -> Vec<(PickupGoal, [f64; 3])> {
        vec![
            (
                serde_json::from_str(r#"{"id":0,"kind":"armor","item":"ra"}"#).unwrap(),
                [1000.0, 0.0, 0.0],
            ),
            (
                serde_json::from_str(r#"{"id":1,"kind":"ammo","item":"rockets"}"#).unwrap(),
                [0.0, 0.0, 1000.0],
            ),
        ]
    }

    fn heard(tick: u32, entity: &str, id: i16) -> Observation {
        Observation {
            tick,
            events: vec![SnapshotEvent::ItemPickup {
                pickup_id: id,
                weapon_id: String::new(),
                entity_id: entity.into(),
                dropped_weapon_id: String::new(),
                at: Point {
                    x: 1000.0,
                    y: 0.0,
                    z: 0.0,
                },
            }],
            ..Observation::default()
        }
    }

    #[test]
    fn learns_which_major_items_an_opponent_keeps_taking() {
        let pickups = pickups();
        let scene = Scene {
            own: "bot",
            position: Some(Vec3::new(0.0, 0.0, 0.0)),
            allies: &["mate"],
            opponents: &["foe"],
            pickups: &pickups,
            suspects_unseen_takes: true,
        };
        let none = ItemNews::default();
        let mut opponents = Opponents::default();
        opponents.observe(&heard(100, "foe", 0), &scene, &none);
        // Ammo is not a major item, and allies and the bot are not credited.
        opponents.observe(&heard(110, "foe", 1), &scene, &none);
        opponents.observe(&heard(120, "mate", 0), &scene, &none);
        opponents.observe(&heard(130, "bot", 0), &scene, &none);
        assert!(opponents.contested().is_empty());
        assert!(opponents.armed_enemy(200));
        opponents.observe(&heard(4000, "foe", 0), &scene, &none);
        assert_eq!(opponents.contested().get(&0), Some(&0.5));
        opponents.observe(&heard(8000, "foe", 0), &scene, &none);
        assert_eq!(opponents.contested().get(&0), Some(&1.0));
        // Death disarms; three minutes on the habit is forgotten.
        let mut death = Observation {
            tick: 8100,
            ..Observation::default()
        };
        let origin = Point {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        death.events.push(SnapshotEvent::Death {
            entity_id: "foe".into(),
            killer_id: "bot".into(),
            weapon_id: "rlauncher".into(),
            damage_type: String::new(),
            final_damage: 0,
            at: origin,
            vel: origin,
            kb_dir: origin,
            kill_weapon: None,
            hit_location: None,
        });
        opponents.observe(&death, &scene, &none);
        assert!(!opponents.armed_enemy(8101));
        let later = Observation {
            tick: 8000 + HABIT_WINDOW_TICKS + 1,
            ..Observation::default()
        };
        opponents.observe(&later, &scene, &none);
        assert!(opponents.contested().is_empty());
    }

    #[test]
    fn guesses_the_one_opponent_timed_an_unwatched_return() {
        let pickups = pickups();
        let far = Scene {
            own: "bot",
            position: Some(Vec3::new(0.0, 0.0, 0.0)),
            allies: &[],
            opponents: &["foe"],
            pickups: &pickups,
            suspects_unseen_takes: true,
        };
        let at = |tick| Observation {
            tick,
            ..Observation::default()
        };
        let back = ItemNews {
            returned: vec![0, 1],
            ..ItemNews::default()
        };
        let none = ItemNews::default();
        let mut opponents = Opponents::default();
        assert!(opponents.observe(&at(100), &far, &back).is_empty());
        assert!(opponents.observe(&at(349), &far, &none).is_empty());
        // Red armor 2 s on, credited to the foe; ammo is no timed item.
        assert_eq!(
            opponents.observe(&at(350), &far, &none),
            [("foe".to_owned(), 0)]
        );
        assert!(opponents.contested().is_empty(), "a guess is no habit");
        // Seen still there, or watched from close, there is no guess.
        opponents.observe(&at(400), &far, &back);
        let seen = ItemNews {
            seen_up: vec![0],
            ..ItemNews::default()
        };
        opponents.observe(&at(500), &far, &seen);
        assert!(opponents.observe(&at(700), &far, &none).is_empty());
        let near = Scene {
            position: Some(Vec3::new(900.0, 0.0, 0.0)),
            ..far
        };
        opponents.observe(&at(800), &near, &back);
        assert!(opponents.observe(&at(1100), &far, &none).is_empty());
    }

    #[test]
    fn credits_an_item_seen_vanishing_to_the_enemy_beside_it_or_found_gone_to_the_one_opponent() {
        let pickups = pickups();
        let scene = Scene {
            own: "bot",
            position: Some(Vec3::new(0.0, 0.0, 0.0)),
            allies: &[],
            opponents: &["foe", "other"],
            pickups: &pickups,
            suspects_unseen_takes: true,
        };
        let mut opponents = Opponents::default();
        let mut gone = Observation {
            tick: 11,
            ..Observation::default()
        };
        gone.bodies.push((
            "foe".into(),
            Body {
                position: Some(Vec3::new(1050.0, 0.0, 0.0)),
                velocity: None,
            },
        ));
        let seen = ItemNews {
            vanished: vec![0],
            found_gone: vec![(0, 5)],
            ..ItemNews::default()
        };
        opponents.observe(&gone, &scene, &seen);
        assert!(opponents.armed_enemy(12));
        assert_eq!(opponents.takes.len(), 1, "found gone needs one opponent");
        assert_eq!(opponents.takes[0].by, "foe");

        let duel = Scene {
            opponents: &["foe"],
            ..scene
        };
        let mut opponents = Opponents::default();
        let found = ItemNews {
            vanished: Vec::new(),
            found_gone: vec![(0, 5), (1, 5)],
            ..ItemNews::default()
        };
        opponents.observe(&gone, &duel, &found);
        assert_eq!(opponents.takes.len(), 1, "ammo is no major item");
        assert_eq!(
            (opponents.takes[0].by.as_str(), opponents.takes[0].tick),
            ("foe", 5)
        );
    }
}
