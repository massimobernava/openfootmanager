//! Running: how fast, how quickly he gets there, and how quickly he turns.

use rand::Rng;

use crate::math::Vec2;
use crate::sim::{Agent, Scene, TICK};
use crate::value::kept_on_the_pitch;

/// The cosine of the angle, about a radian, past which a change of speed is a change of direction.
const COS_OF_A_TURN: f64 = 0.54;

/// Top speed in metres a second: about 29 km/h for a 70 and 30 for an 88.
pub(crate) fn top_speed(agent: &Agent) -> f64 {
    (8.0 + 1.3 * agent.skills.pace) * (0.85 + 0.15 * agent.energy) * (0.88 + 0.12 * agent.breath)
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

/// The share of his top speed a player keeps with the ball when nobody is in front of him and he can
/// knock it on and run.
pub(crate) const OPEN_ROAD: f64 = 0.87;

impl<R: Rng> Scene<'_, R> {
    /// The share of his top speed he keeps with the ball at his feet, more for a better dribbler.
    pub(crate) fn pace_on_the_ball(&self, index: usize) -> f64 {
        const ROOM: f64 = 14.0;
        let agent = &self.agents[index];
        let in_his_way = self.opponents().any(|a| {
            let away = a.at - agent.at;
            away.length() < ROOM && away.unit().dot(agent.facing) > 0.3
        });
        let close_control = 0.78 + 0.05 * agent.skills.dribbling;
        if in_his_way {
            close_control
        } else {
            close_control + OPEN_ROAD - 0.78
        }
    }

    pub(crate) fn move_everyone(&mut self) {
        let carrier = self.ball.carrier();
        let now = self.now;
        let ball = self.ball.at;
        let on_the_ball = carrier.map_or(1.0, |index| self.pace_on_the_ball(index));
        for (index, agent) in self.agents.iter_mut().enumerate() {
            let mut pace = agent.urgency;
            if carrier == Some(index) {
                pace *= on_the_ball;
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
    // Ten seconds or so flat out empty an ordinary player's lungs, and it takes longer to fill them.
    let effort = speed / fastest;
    let change = if effort > 0.75 {
        -(0.1 - 0.1 * agent.skills.stamina)
    } else if effort < 0.45 {
        0.04 + 0.04 * agent.skills.stamina
    } else {
        0.0
    };
    agent.breath = (agent.breath + change * TICK).clamp(0.0, 1.0);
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
