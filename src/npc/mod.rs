//! Tools for a game's non-player characters, game-independent like
//! [`crate::hunch`]: what they can see and hear through the game's walls
//! ([`Senses`]), how drives rise and what pulls them somewhere
//! ([`Drives`]), who holds a spot where ([`Bookings`]), what they know and
//! pass on, fading ([`Knowledge`]), the ways they walk over the game's floor
//! ([`Routes`]), and how they choose among candidates with
//! commitment and an optional HUNCH model ([`Arbiter`]).
//!
//! What the characters are, their goals and what they do with all this
//! stays in the game. Alex's Afterparty builds its party guests on these.

mod arbiter;
mod bookings;
mod drives;
mod knowledge;
mod routes;
mod senses;

pub use arbiter::{Arbiter, Candidate, Choice, Commitment, Schema, Situation, Thought};
pub use bookings::Bookings;
pub use drives::{Drive, Drives, Term};
pub use knowledge::{Fact, Fading, Knowledge, Rumour};
pub use routes::{Grid, Route, Routes, Search, without_loops};
pub use senses::{Point, Senses, Viewer, World, distance};
