//! What a position is worth and how likely a pass is to arrive, in one unit: the chance of a goal.
//! Shooting, passing and dribbling are weighed against each other in it.

use crate::math::{closest_on_segment, logistic, Vec2};
use crate::model::{GOAL, PITCH_LENGTH, PITCH_WIDTH};

pub const GOAL_HALF_WIDTH: f64 = 3.66;

/// The chance of scoring from here for an ordinary finisher nobody is pressing.
pub fn shot_quality(from: Vec2) -> f64 {
    let distance = from.distance(GOAL).max(1.0);
    let to_left = Vec2::new(PITCH_LENGTH, GOAL.y - GOAL_HALF_WIDTH) - from;
    let to_right = Vec2::new(PITCH_LENGTH, GOAL.y + GOAL_HALF_WIDTH) - from;
    let mouth = to_left.angle_to(to_right);
    // How much of the goal he sees, against a player the same distance out in front of it.
    let openness = (mouth / (2.0 * (GOAL_HALF_WIDTH / distance).atan())).clamp(0.0, 1.0);
    logistic(1.0 - 0.2 * distance) * openness
}

/// The share of the shots from here that go in between two ordinary sides, nobody in the way: fewer
/// than `shot_quality` has it, since there is always somebody near. Measured over 160,000 scenes; feet
/// and heads come out much the same, because a head only gets to it close in.
pub fn scored_from(from: Vec2) -> f64 {
    shot_quality(from).powf(1.5)
}

/// What having the ball here is worth to the attack, before asking who is near.
pub fn threat(at: Vec2) -> f64 {
    // Nearer the goal, not the goal line: the corner flag is a poor place to have the ball.
    let progress = (1.0 - at.distance(GOAL) / 52.0).clamp(0.0, 1.0);
    0.01 + 0.06 * progress + 0.62 * shot_quality(at)
}

/// The share of a position's threat left with the nearest opponent this many metres away.
pub fn freedom(nearest_opponent: f64) -> f64 {
    0.45 + 0.55 * (nearest_opponent / 6.0).clamp(0.0, 1.0)
}

/// How hard a player is pressed, 0 to 1, with the nearest opponent this many metres away.
pub fn pressure(nearest_opponent: f64) -> f64 {
    (1.0 - (nearest_opponent - 0.8) / 4.0).clamp(0.0, 1.0)
}

/// The chance a ground pass gets past these opponents: each needs to reach the ball's path before
/// the ball does.
pub fn lane_open(
    from: Vec2,
    to: Vec2,
    ball_speed: f64,
    opponents: impl Iterator<Item = Vec2>,
) -> f64 {
    let mut open = 1.0;
    // Nobody further off than this can be in time, and most of them are.
    let near_enough = from.distance(to) + 12.0;
    for opponent in opponents {
        let away = opponent - from;
        if away.dot(away) > near_enough * near_enough {
            continue;
        }
        let meeting = closest_on_segment(from, to, opponent);
        let ball_time = from.distance(meeting) / ball_speed;
        let opponent_time = 0.25 + (opponent.distance(meeting) - 1.0).max(0.0) / 7.2;
        let margin = opponent_time - ball_time;
        // Past this he is too late to matter, and most opponents are.
        if margin < 1.2 {
            open *= logistic(margin * 5.0);
        }
    }
    open
}

pub fn on_the_pitch(point: Vec2) -> bool {
    (0.0..=PITCH_LENGTH).contains(&point.x) && (0.0..=PITCH_WIDTH).contains(&point.y)
}

/// The nearest place to stand inside the touchlines.
pub fn kept_on_the_pitch(point: Vec2) -> Vec2 {
    Vec2::new(
        point.x.clamp(1.0, PITCH_LENGTH - 0.8),
        point.y.clamp(1.0, PITCH_WIDTH - 1.0),
    )
}
