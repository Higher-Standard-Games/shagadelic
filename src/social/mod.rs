//! People who spend an evening among others: party guests, villagers, shop
//! customers. Game-independent, like [`crate::hunch`].
//!
//! Each person is an agent on [`crate::runtime`]. They have needs that rise
//! over time, places to meet them, eyes and ears that walls stop, friends and
//! a partner, and a memory of what they saw and were told, which they pass
//! on. A [`Rules`] file says which needs, kinds of place and deeds a game
//! has. The brain is the same for every game.
//!
//! The game keeps authority over bodies and the world. It reports where
//! everybody is ([`Society::observe`]) and what just happened in front of
//! whom ([`Society::deed`]), and carries out the [`Order`]s that come back.
//! [`Director`] runs it all on the game's clock.
//!
//! Every decision scores its candidates with the game's rule and also builds
//! one HUNCH feature row per candidate ([`GOAL`], [`GoalSchema`]). A HUNCH binding for the
//! person's archetype can watch in shadow mode or decide among the same
//! candidates, and every decision's rows are kept in its [`Thought`] for
//! labelling, for example by a designer choosing the better of two.

mod arbiter;
mod director;
mod memory;
mod person;
mod places;
mod rules;
mod senses;
mod society;

pub use arbiter::{Candidate, GOAL, GOAL_FEATURES, Goal, GoalSchema};
pub use director::Director;
pub use memory::{Deed, Rumour};
pub use person::{Needs, Person};
pub use places::{Place, Places, Point, Senses};
pub use rules::{DeedRule, KindRule, NeedRule, Rules, RulesError, Term};
pub use society::{Doing, Order, Seen, Society, Thought};
