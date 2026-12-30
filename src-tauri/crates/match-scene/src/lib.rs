//! Prototype of a spatial attack scene: a few attackers, a few defenders and a goalkeeper, played
//! out in tenths of a second.
//!
//! Every player repeats one loop: he notices what he can, chooses among what he noticed, moves,
//! executes and contests the ball. Each attribute acts at its own step of the loop, and nothing
//! rolls the result of an attack: it is where the loop ends up.
//!
//! The game plays the matches of the player's own league with it when the experimental engine is on
//! (`ofm_core::scene_match`, which makes a match out of many scenes). It depends on nothing in the
//! workspace, so it can be compared with `engine` (`sim-bench --scene-ab`) without either knowing
//! the other.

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
pub use sim::{play, play_and_tell, play_recorded, Outcome, SceneResult, SceneStats};
