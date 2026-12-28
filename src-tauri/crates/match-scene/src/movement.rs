//! Running: how fast, how quickly he gets there, and how quickly he turns.

use rand::Rng;

use crate::math::Vec2;
use crate::sim::{Agent, Scene, TICK};
use crate::value::kept_on_the_pitch;

/// The cosine of the angle, about a radian, past which a change of speed is a change of direction.
const COS_OF_A_TURN: f64 = 0.54;

/// Top speed in metres a second: about 29 km/h for a 70 and 29.5 for an 88.
pub(crate) fn top_speed(agent: &Agent) -> f64 {
    (8.0 + 0.7 * agent.skills.pace) * (0.85 + 0.15 * agent.energy)
}

/// How hard he can push off, in metres a second squared. Straight ahead it is pace and agility
/// together; to brake or to change direction it is agility.
fn push(agent: &Agent, change: Vec2) -> f64 {
    let turning = agent.velocity.length() > 1.5
        && change.dot(agent.velocity) < COS_OF_A_TURN * change.length() * agent.velocity.length();
    let push = if turning {
        6.0 + 0.6 * agent.skills.agility
    } else {
        5.0 + 0.5 * agent.skills.pace + 0.3 * agent.skills.agility
    };
    push * (0.85 + 0.15 * agent.energy)
}

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn move_everyone(&mut self) {
        let carrier = self.ball.carrier();
        let now = self.now;
        let ball = self.ball.at;
        for (index, agent) in self.agents.iter_mut().enumerate() {
            let mut pace = agent.urgency;
            if carrier == Some(index) {
                // Running with the ball costs speed, less for a better dribbler.
                pace *= 0.78 + 0.05 * agent.skills.dribbling;
            }
            if agent.recovers_at > now {
                pace *= 0.4;
            }
            move_one(agent, pace, ball);
        }
    }
}

fn move_one(agent: &mut Agent, pace: f64, ball: Vec2) {
    let to_target = agent.target - agent.at;
    let fastest = top_speed(agent);
    let wanted = to_target.unit() * (fastest * pace).min(to_target.length() * 3.0);
    let change = wanted - agent.velocity;
    agent.velocity = agent.velocity + change.capped(push(agent, change) * TICK);
    agent.at = kept_on_the_pitch(agent.at + agent.velocity * TICK);

    let speed = agent.velocity.length();
    if speed > 0.75 * fastest {
        agent.energy = (agent.energy - (0.03 - 0.018 * agent.skills.stamina) * TICK).max(0.0);
    }
    // He faces where he runs, or the ball when he is nearly still.
    let wanted_facing = if speed > 1.5 {
        agent.velocity
    } else {
        ball - agent.at
    };
    agent.facing = turned(
        agent.facing,
        wanted_facing,
        (6.0 + 2.0 * agent.skills.agility) * TICK,
    );
}

/// `facing` turned towards `wanted` by no more than `most` radians.
fn turned(facing: Vec2, wanted: Vec2, most: f64) -> Vec2 {
    let wanted = wanted.unit();
    if wanted == Vec2::default() {
        return facing;
    }
    if facing.dot(wanted) >= most.cos() {
        return wanted;
    }
    let left = facing.x * wanted.y - facing.y * wanted.x >= 0.0;
    facing.rotated(if left { most } else { -most }).unit()
}
