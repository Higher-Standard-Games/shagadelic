//! Whole evenings of `social` in a toy house, with no game: people walk
//! straight to where they are sent, and talk for a minute when they meet.

use shagadelic::hunch::{Binding, Bindings, Label, Mode, Model, Source, Training, train};
use shagadelic::social::{
    Deed, Director, Doing, GOAL, GoalSchema, Order, Person, Place, Places, Point, Rules, Seen,
    Senses,
};
use std::collections::BTreeMap;
use std::time::Duration;

const RULES: &str = r#"{
  "needs": [
    {"id": "thirst", "fills": 900, "trait": "thirst"},
    {"id": "bladder", "fills": 2400, "trait": "bladder"},
    {"id": "company", "fills": 300, "trait": "sociable", "eased_by_company": 60},
    {"id": "rest", "fills": 1500, "trait": "tires", "eased_by_sitting": 120}
  ],
  "kinds": [
    {"id": "bar", "pulls": [{"needs": ["thirst"], "why": "thirsty"}],
     "meets": [["thirst", 0]], "adds": [["bladder", 0.18]]},
    {"id": "snacks", "pulls": [{"needs": ["thirst"], "factor": 0.5, "why": "peckish"}],
     "meets": [["thirst", 0.3]]},
    {"id": "toilet", "pulls": [{"needs": ["bladder"], "power": 1.5, "factor": 1.25, "why": "has to go"}],
     "meets": [["bladder", 0]], "urgent_at": 0.9},
    {"id": "seat", "pulls": [{"needs": ["rest"], "why": "tired"}], "meets": [["rest", 0]], "seated": true},
    {"id": "fire", "pulls": [{"needs": ["rest"], "traits": ["cosy"], "factor": 1.2, "power": 0.5, "why": "cosy"}],
     "meets": [["rest", 0]], "seated": true},
    {"id": "dance", "pulls": [{"traits": ["dancer"], "rested": ["rest"], "factor": 0.7, "why": "wants to dance"}]},
    {"id": "sauna", "pulls": [{"traits": ["spa"], "factor": 0.6, "why": "spa"}],
     "meets": [["rest", 0]], "seated": true, "group": "spa", "starts_shut": true},
    {"id": "hot_tub", "pulls": [{"traits": ["spa"], "factor": 0.55, "why": "spa"}],
     "meets": [["rest", 0]], "seated": true, "group": "spa", "starts_shut": true},
    {"id": "pool", "pulls": [{"traits": ["spa"], "factor": 0.4, "why": "swim"}],
     "group": "spa", "starts_shut": true}
  ],
  "deeds": [
    {"id": "flirt", "heard_from": 2.5, "sting": 0.5},
    {"id": "slip_away", "sting": 0.8},
    {"id": "row", "heard_from": 12}
  ]
}"#;

fn rules() -> Rules {
    Rules::from_json(RULES.as_bytes()).unwrap()
}

/// Rooms along x: the kitchen, the lounge and the hall are open plan; the
/// bathroom and the spa are behind doors.
fn room(x: f32) -> &'static str {
    match x {
        x if x < 10.0 => "kitchen",
        x if x < 20.0 => "lounge",
        x if x < 24.0 => "hall",
        x if x < 28.0 => "bathroom",
        _ => "spa",
    }
}

struct Toy;
impl Senses for Toy {
    fn clear(&self, from: Point, to: Point) -> bool {
        let open = |room| matches!(room, "kitchen" | "lounge" | "hall");
        let (a, b) = (room(from[0]), room(to[0]));
        a == b || (open(a) && open(b))
    }
}

fn place(id: &str, kind: &str, x: f32, z: f32, room_for: u8, stay: f32) -> Place {
    Place {
        id: id.into(),
        kind: kind.into(),
        at: [x, 0.0, z],
        room_for,
        stay,
    }
}

fn places() -> Places {
    let mut places = vec![
        place("bar", "bar", 2.0, 0.0, 3, 20.0),
        place("bar_2", "bar", 8.0, 4.0, 2, 20.0),
        place("snacks", "snacks", 5.0, 4.0, 3, 15.0),
        place("loo_down", "toilet", 25.0, 0.0, 1, 40.0),
        place("loo_up", "toilet", 27.0, 3.0, 1, 40.0),
        place("fire", "fire", 18.0, 4.0, 3, 90.0),
        place("dance", "dance", 14.0, -4.0, 6, 120.0),
        place("sauna", "sauna", 32.0, 0.0, 4, 300.0),
        place("hot_tub", "hot_tub", 36.0, 3.0, 4, 300.0),
        place("pool", "pool", 38.0, -3.0, 6, 200.0),
    ];
    for seat in 0..6 {
        places.push(place(
            &format!("sofa_{seat}"),
            "seat",
            11.0 + seat as f32,
            3.0,
            1,
            120.0,
        ));
    }
    Places::new(places, &rules())
}

const PEOPLE: [&str; 16] = [
    "ada", "ben", "cleo", "dan", "eve", "finn", "gus", "hana", "ivo", "jo", "kai", "liv", "max",
    "nia", "oto", "pia",
];
const COUPLES: [(&str, &str); 4] = [
    ("dan", "jo"),
    ("eve", "gus"),
    ("kai", "liv"),
    ("nia", "oto"),
];

fn person(id: &str, index: usize) -> Person {
    let spread = |salt: usize| ((index * 7 + salt * 5) % 11) as f32 / 10.0;
    let partner = COUPLES.iter().find_map(|(a, b)| {
        (*a == id)
            .then_some(*b)
            .or_else(|| (*b == id).then_some(*a))
    });
    let mut person = Person::new(id, "guest");
    for (salt, name) in [
        "thirst", "bladder", "sociable", "tires", "dancer", "cosy", "spa", "jealous", "gossip",
    ]
    .into_iter()
    .enumerate()
    {
        person = person.with(name, spread(salt + 1));
    }
    if let Some(partner) = partner {
        person.partner = Some(partner.into());
        person.friends.insert(partner.into(), 0.9);
    }
    person
}

/// A body the toy game moves.
struct Body {
    at: Point,
    facing: Point,
    doing: Doing,
    heading: Option<Point>,
    to_place: Option<String>,
    to_person: Option<String>,
    talk_ends: f32,
}

impl Body {
    fn at(at: Point) -> Self {
        Self {
            at,
            facing: [1.0, 0.0, 0.0],
            doing: Doing::Idle,
            heading: None,
            to_place: None,
            to_person: None,
            talk_ends: 0.0,
        }
    }
}

struct Night {
    director: Director<Toy>,
    places: Places,
    bodies: BTreeMap<String, Body>,
    time: f32,
    log: Vec<(f32, Order)>,
    visits: BTreeMap<(String, String), usize>,
    most_at: BTreeMap<String, usize>,
    first_spa: Option<f32>,
}

const STEP: f32 = 0.1;
const WALK: f32 = 1.3;

impl Night {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(setup: impl FnOnce(&mut Director<Toy>)) -> Self {
        let mut director = Director::new(rules(), places(), Toy);
        setup(&mut director);
        let mut bodies = BTreeMap::new();
        for (index, id) in PEOPLE.iter().enumerate() {
            director.arrive(person(id, index));
            let at = [
                1.0 + (index % 8) as f32,
                0.0,
                (index / 8) as f32 * 2.0 - 1.0,
            ];
            bodies.insert(id.to_string(), Body::at(at));
        }
        let mut you = Body::at([3.0, 0.0, 3.0]);
        you.facing = [0.0, 0.0, -1.0];
        bodies.insert("you".into(), you);
        Self {
            director,
            places: places(),
            bodies,
            time: 0.0,
            log: Vec::new(),
            visits: BTreeMap::new(),
            most_at: BTreeMap::new(),
            first_spa: None,
        }
    }

    fn now(&self) -> Duration {
        Duration::from_secs_f32(self.time)
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / STEP) as usize {
            self.time += STEP;
            let seen: Vec<Seen> = self
                .bodies
                .iter()
                .map(|(id, body)| Seen {
                    id: id.clone(),
                    at: body.at,
                    facing: body.facing,
                    doing: body.doing.clone(),
                })
                .collect();
            self.director.observe(seen);
            let now = self.now();
            for order in self.director.tick(now) {
                self.obey(&order);
                self.log.push((self.time, order));
            }
            self.walk();
        }
    }

    fn obey(&mut self, order: &Order) {
        let (who, place, person) = match order {
            Order::Go { who, place, .. } => (who, Some(place.clone()), None),
            Order::Join { who, with } | Order::Confront { who, with, .. } => {
                (who, None, Some(with.clone()))
            }
            Order::Stay { who } => (who, None, None),
        };
        let heading = place
            .as_ref()
            .map(|place| self.places.get(place).unwrap().at);
        let body = self.bodies.get_mut(who).unwrap();
        if place.is_none() && person.is_none() {
            if !matches!(body.doing, Doing::Talking { .. }) {
                body.doing = Doing::Idle;
                body.at[2] += 1.0;
            }
        } else if heading.is_some() || matches!(body.doing, Doing::At { .. }) {
            body.doing = Doing::Walking;
        }
        body.heading = heading;
        body.to_place = place;
        body.to_person = person;
    }

    fn walk(&mut self) {
        let time = self.time;
        let ids: Vec<String> = self.bodies.keys().cloned().collect();
        for id in &ids {
            if let Some(other) = self.bodies[id].to_person.clone() {
                let there = self.bodies[&other].at;
                // Someone on their way somewhere doesn't stop to talk.
                let busy = self.bodies[&other].to_place.is_some();
                let body = self.bodies.get_mut(id).unwrap();
                if dist(body.at, there) <= 1.5 && busy {
                    body.heading = None;
                } else if dist(body.at, there) <= 1.5 {
                    body.to_person = None;
                    body.heading = None;
                    body.doing = Doing::Talking {
                        with: other.clone(),
                    };
                    body.talk_ends = time + 60.0;
                    let them = self.bodies.get_mut(&other).unwrap();
                    them.doing = Doing::Talking { with: id.clone() };
                    them.talk_ends = time + 60.0;
                    them.heading = None;
                    them.to_place = None;
                } else {
                    body.heading = Some(there);
                    body.doing = Doing::Walking;
                }
            }
            let body = self.bodies.get_mut(id).unwrap();
            if matches!(body.doing, Doing::Talking { .. }) && time >= body.talk_ends {
                body.doing = Doing::Idle;
            }
            let Some(heading) = body.heading else {
                continue;
            };
            let far = dist(body.at, heading);
            if far <= 0.3 {
                body.heading = None;
                if let Some(place) = &body.to_place {
                    body.doing = Doing::At {
                        place: place.clone(),
                    };
                    let kind = self.places.get(place).unwrap().kind.clone();
                    if matches!(kind.as_str(), "sauna" | "hot_tub" | "pool") {
                        self.first_spa.get_or_insert(time);
                    }
                    *self.visits.entry((id.clone(), kind)).or_default() += 1;
                }
            } else {
                let gap = [heading[0] - body.at[0], 0.0, heading[2] - body.at[2]];
                let step = (WALK * STEP).min(far);
                body.at = [
                    body.at[0] + gap[0] / far * step,
                    0.0,
                    body.at[2] + gap[2] / far * step,
                ];
                body.facing = gap;
            }
        }
        let mut using: BTreeMap<String, usize> = BTreeMap::new();
        for body in self.bodies.values() {
            if let Doing::At { place } = &body.doing {
                *using.entry(place.clone()).or_default() += 1;
            }
        }
        for (place, count) in using {
            let most = self.most_at.entry(place).or_default();
            *most = (*most).max(count);
        }
    }

    fn visits(&self, id: &str, kind: &str) -> usize {
        self.visits
            .get(&(id.to_string(), kind.to_string()))
            .copied()
            .unwrap_or(0)
    }

    fn put(&mut self, id: &str, at: Point) {
        let body = self.bodies.get_mut(id).unwrap();
        *body = Body::at(at);
    }
}

fn dist(a: Point, b: Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn a_whole_evening_everyone_drinks_goes_to_the_toilet_and_the_spa_waits_until_it_opens() {
    let mut night = Night::new();
    night.run(3600.0);
    assert_eq!(
        night.first_spa, None,
        "nobody uses the spa while it is shut"
    );
    night.director.society().open_group("spa");
    night.run(5400.0);
    for id in PEOPLE {
        assert!(night.visits(id, "bar") >= 2, "{id} hardly drank");
        assert!(night.visits(id, "toilet") >= 1, "{id} never went");
    }
    for (place, most) in &night.most_at {
        let room_for = night.places.get(place).unwrap().room_for;
        assert!(
            *most <= usize::from(room_for),
            "{most} at {place}, which has room for {room_for}"
        );
    }
    let spa_goers = PEOPLE
        .iter()
        .filter(|id| {
            ["sauna", "hot_tub", "pool"]
                .into_iter()
                .any(|kind| night.visits(id, kind) > 0)
        })
        .count();
    assert!(spa_goers >= 4, "only {spa_goers} went to the spa");
    let talks = night
        .log
        .iter()
        .filter(|(_, order)| matches!(order, Order::Join { .. }))
        .count();
    assert!(talks >= 16, "only {talks} times did anyone go over to talk");
}

#[test]
fn the_same_evening_plays_out_the_same_way() {
    let mut first = Night::new();
    first.run(900.0);
    let mut second = Night::new();
    second.run(900.0);
    assert_eq!(first.log, second.log);
}

#[test]
fn people_think_a_few_at_a_time() {
    let mut director = Director::new(rules(), places(), Toy);
    let mut seen = Vec::new();
    for index in 0..40 {
        let id = format!("p{index}");
        director.arrive(Person::new(&id, "guest").with("thirst", 1.0));
        seen.push(Seen {
            id,
            at: [40.0, 0.0, 0.0],
            facing: [1.0, 0.0, 0.0],
            doing: Doing::Idle,
        });
    }
    director.observe(seen);
    let orders = director.tick(Duration::from_secs(5));
    assert!(orders.len() <= 4, "{} thought in one call", orders.len());
}

fn flirt(at: Point) -> Deed {
    Deed {
        kind: "flirt".into(),
        by: "dan".into(),
        with: "you".into(),
        at,
    }
}

#[test]
fn a_partner_who_sees_the_flirt_goes_to_have_words() {
    let mut night = Night::new();
    night.run(5.0);
    night.put("jo", [1.0, 0.0, 0.0]);
    night.run(1.0);
    night.director.deed(flirt([4.0, 0.0, 0.0]));
    night.run(2.0);
    assert!(
        night.log.iter().any(|(_, order)| matches!(
            order,
            Order::Confront { who, with, .. } if who == "jo" && with == "dan"
        )),
        "Jo let it go"
    );
}

#[test]
fn behind_a_shut_door_nobody_sees_it_but_word_gets_round() {
    let mut night = Night::new();
    night.run(5.0);
    night.put("jo", [1.0, 0.0, 0.0]);
    // The chattiest person here.
    let witness = "max";
    night.put(witness, [26.0, 0.0, 0.0]);
    night.run(1.0);
    let deed = flirt([26.5, 0.0, 0.0]);
    night.director.deed(deed.clone());
    let now = night.now();
    assert!(night.director.society().knows("jo", &deed, now).is_none());
    assert!(
        night
            .director
            .society()
            .knows(witness, &deed, now)
            .unwrap()
            .first_hand
    );
    for (id, with, x) in [(witness, "jo", 2.0), ("jo", witness, 1.0)] {
        night.put(id, [x, 0.0, 0.0]);
        let body = night.bodies.get_mut(id).unwrap();
        body.doing = Doing::Talking { with: with.into() };
        body.talk_ends = night.time + 120.0;
    }
    night.run(90.0);
    let now = night.now();
    assert!(
        night
            .director
            .society()
            .knows("jo", &deed, now)
            .is_some_and(|rumour| !rumour.first_hand),
        "{witness} kept it to themselves"
    );
}

#[test]
fn a_partner_sees_only_what_is_in_front_of_them() {
    let mut director = Director::new(rules(), places(), Toy);
    let mut ada = Person::new("ada", "guest");
    ada.partner = Some("you".into());
    director.arrive(ada);
    let at = |id: &str, x: f32, facing: f32| Seen {
        id: id.into(),
        at: [x, 0.0, 0.0],
        facing: [facing, 0.0, 0.0],
        doing: Doing::Idle,
    };
    director.observe([at("ada", 2.0, 1.0), at("you", 6.0, -1.0)]);
    assert!(director.society().watched_by_partner("you"));
    director.observe([at("ada", 2.0, -1.0)]);
    assert!(
        !director.society().watched_by_partner("you"),
        "she looks away"
    );
    director.observe([at("ada", 2.0, 1.0), at("you", 25.0, -1.0)]);
    assert!(
        !director.society().watched_by_partner("you"),
        "behind a door"
    );
}

/// A designer prefers dancing to drinking whenever both are on offer. A
/// model trained on those choices, beside the rule's own choices as a
/// baseline, dances more than the rule does; shadow mode changes nothing;
/// and the rule's gates still hold.
#[test]
fn a_designer_taught_model_decides_among_the_rules_candidates() {
    let mut night = Night::new();
    night.run(1800.0);
    let mut episodes = Vec::new();
    let mut preferences = 0;
    for thought in night.director.society().thoughts() {
        let ids: Vec<String> = thought.candidates.iter().map(|c| c.goal.id()).collect();
        episodes.push(thought.episode(
            "toy",
            Source::Rule,
            Label::Chose {
                id: ids[thought.chose].clone(),
            },
        ));
        let dance = ids.iter().find(|id| *id == "visit:dance");
        let bar = ids.iter().find(|id| id.starts_with("visit:bar"));
        if let (Some(dance), Some(bar)) = (dance, bar) {
            preferences += 1;
            episodes.push(thought.episode(
                "toy",
                Source::Designer,
                Label::Preferred {
                    better: dance.clone(),
                    worse: bar.clone(),
                },
            ));
        }
    }
    assert!(preferences >= 20, "only {preferences} preferences");
    let schema = GoalSchema::of(&rules());
    let loaded = schema.with_spec(|spec| {
        let model = train(spec, &episodes, Training::default()).unwrap();
        Model::parse(&model.to_bytes(), spec).unwrap()
    });
    let bound = |mode| {
        Bindings::new(vec![Binding {
            archetype: None,
            decision: GOAL.into(),
            mode,
            model: Some(loaded.clone()),
        }])
        .unwrap()
    };

    let mut rule = Night::new();
    rule.run(1800.0);
    let mut shadow = Night::with(|director| director.society().bind(bound(Mode::Shadow)));
    shadow.run(1800.0);
    assert_eq!(rule.log, shadow.log, "shadow mode changed what people did");
    assert!(
        shadow
            .director
            .society()
            .thoughts()
            .any(|thought| thought.model_choice.is_some())
    );

    let mut taught = Night::with(|director| director.society().bind(bound(Mode::On)));
    taught.run(1800.0);
    let dances = |night: &Night| {
        night
            .log
            .iter()
            .filter(|(_, order)| matches!(order, Order::Go { place, .. } if place == "dance"))
            .count()
    };
    assert!(
        dances(&taught) > dances(&rule),
        "taught {} dances, rule {}",
        dances(&taught),
        dances(&rule)
    );
    for (place, most) in &taught.most_at {
        let room_for = taught.places.get(place).unwrap().room_for;
        assert!(*most <= usize::from(room_for), "{most} at {place}");
    }
    assert!(
        taught
            .log
            .iter()
            .all(|(_, order)| !matches!(order, Order::Go { place, .. } if place == "sauna")),
        "the model opened the spa"
    );
}
