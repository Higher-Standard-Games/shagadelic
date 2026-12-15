//! The arbiter with and without a HUNCH model, through public APIs only.

use shagadelic::hunch::{Binding, Bindings, Label, Mode, Model, Source, Training, train};
use shagadelic::npc::{Arbiter, Candidate, Choice, Schema, Situation, Thought};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    Eat,
    Nap,
    Fish,
}

fn schema() -> Schema {
    Schema {
        decision: "toy.goal".into(),
        schema: "toy.goal.v0".into(),
        features: vec!["pull".into(), "is_fish".into()],
    }
}

fn candidates(eat: f32, nap: f32, fish: f32) -> Vec<Candidate<Goal>> {
    [
        (Goal::Eat, "eat", eat),
        (Goal::Nap, "nap", nap),
        (Goal::Fish, "fish", fish),
    ]
    .into_iter()
    .map(|(goal, id, rule)| Candidate {
        goal,
        id: id.into(),
        rule,
        why: id.into(),
        row: vec![rule, f32::from(u8::from(goal == Goal::Fish))],
    })
    .collect()
}

fn choose(
    arbiter: &mut Arbiter,
    list: &mut [Candidate<Goal>],
    current: Goal,
    busy: bool,
    binding: Option<(Mode, &shagadelic::hunch::Loaded)>,
) -> Choice {
    arbiter.choose(
        list,
        Situation {
            current: &current,
            busy,
        },
        |candidate| candidate.goal == Goal::Eat && candidate.rule > 0.9,
        binding,
    )
}

#[test]
fn the_rule_holds_a_goal_until_something_is_clearly_better() {
    let mut arbiter = Arbiter::default();
    let mut list = candidates(0.5, 0.45, 0.1);
    let held = choose(&mut arbiter, &mut list, Goal::Nap, false, None);
    assert!(!held.switch);
    assert_eq!(list[held.chose].goal, Goal::Nap);
    let mut list = candidates(0.7, 0.45, 0.1);
    let moved = choose(&mut arbiter, &mut list, Goal::Nap, false, None);
    assert!(moved.switch);
    assert_eq!(list[moved.chose].goal, Goal::Eat);
    let mut list = candidates(0.7, 0.45, 0.1);
    assert!(
        !choose(&mut arbiter, &mut list, Goal::Nap, true, None).switch,
        "busy"
    );
    let mut list = candidates(0.95, 0.45, 0.1);
    assert!(
        choose(&mut arbiter, &mut list, Goal::Nap, true, None).switch,
        "urgent"
    );
}

#[test]
fn a_model_taught_by_preferences_decides_and_shadow_changes_nothing() {
    let schema = schema();
    // A designer always prefers fishing to napping.
    let episodes: Vec<_> = (0..40)
        .map(|index| {
            let pull = index as f32 / 40.0;
            let mut list = candidates(0.2, 0.3 + pull / 2.0, 0.1 + pull / 3.0);
            let choice = choose(&mut Arbiter::default(), &mut list, Goal::Eat, false, None);
            Thought {
                who: "ana".into(),
                archetype: "villager".into(),
                at: Duration::ZERO,
                decision: schema.decision.clone(),
                schema: schema.schema.clone(),
                candidates: list,
                choice,
            }
            .episode(
                "toy",
                Source::Designer,
                Label::Preferred {
                    better: "fish".into(),
                    worse: "nap".into(),
                },
            )
        })
        .collect();
    let loaded = schema.with_spec(|spec| {
        let model = train(spec, &episodes, Training::default()).unwrap();
        Model::parse(&model.to_bytes(), spec).unwrap()
    });
    let bindings = |mode| {
        Bindings::new(vec![Binding {
            archetype: None,
            decision: schema.decision.clone(),
            mode,
            model: Some(loaded.clone()),
        }])
        .unwrap()
    };

    let mut arbiter = Arbiter::default();
    let off = choose(
        &mut arbiter,
        &mut candidates(0.2, 0.6, 0.3),
        Goal::Eat,
        false,
        None,
    );
    let shadow_bindings = bindings(Mode::Shadow);
    let shadow = choose(
        &mut arbiter,
        &mut candidates(0.2, 0.6, 0.3),
        Goal::Eat,
        false,
        shadow_bindings.resolve("villager", "toy.goal"),
    );
    assert_eq!((off.chose, off.switch), (shadow.chose, shadow.switch));
    assert!(shadow.model_choice.is_some());

    let on_bindings = bindings(Mode::On);
    let mut list = candidates(0.2, 0.6, 0.3);
    let on = choose(
        &mut arbiter,
        &mut list,
        Goal::Eat,
        false,
        on_bindings.resolve("villager", "toy.goal"),
    );
    assert_eq!(list[on.chose].goal, Goal::Fish);
    let mut list = candidates(0.95, 0.6, 0.3);
    let urgent = choose(
        &mut arbiter,
        &mut list,
        Goal::Nap,
        false,
        on_bindings.resolve("villager", "toy.goal"),
    );
    assert_eq!(
        list[urgent.chose].goal,
        Goal::Eat,
        "an urgent need beats the model"
    );
}
