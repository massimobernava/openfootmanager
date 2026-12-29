//! Prototype of a spatial attack scene: a few attackers, a few defenders and a goalkeeper, played
//! out in tenths of a second.
//!
//! Every player repeats one loop: he notices what he can, chooses among what he noticed, moves,
//! executes and contests the ball. Each attribute acts at its own step of the loop, and nothing
//! rolls the result of an attack: it is where the loop ends up.
//!
//! The game does not use this crate. It exists to judge whether the behaviour is believable and
//! what it costs, before any of it goes near `engine`. It depends on nothing in the workspace, so
//! it can be compared with the engine (`sim-bench --scene-ab`) without either knowing the other.

mod ball;
mod contest;
mod decision;
mod defending;
mod discipline;
pub mod duel;
pub mod flow;
pub mod highlight;
pub mod lab;
mod leading;
mod math;
pub mod model;
mod movement;
mod off_ball;
mod offside;
pub mod page;
pub mod record;
pub mod set_piece;
mod shape;
mod shot;
mod sim;
pub mod squads;
mod value;

pub use discipline::{Card, Foul};
pub use math::Vec2;
pub use sim::{play, play_recorded, Outcome, SceneResult, SceneStats};
