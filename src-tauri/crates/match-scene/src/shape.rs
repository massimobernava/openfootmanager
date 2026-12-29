//! Where a side stands: as the scene opens, and for the players the play is not near.
//!
//! All twenty-two are on the pitch. Those near the ball think for themselves (`off_ball`,
//! `defending`); the rest keep their place in the shape, which costs next to nothing, until the
//! play comes to them.

use rand::Rng;

use crate::math::Vec2;
use crate::model::{Line, Opening, Player, Tactics, PITCH_WIDTH};
use crate::sim::{Agent, Scene, Side};
use crate::value::kept_on_the_pitch;

/// Where the ball enters a settled attack, metres from the attack's own goal line.
pub(crate) const ENTRY: f64 = 72.0;
const CENTRE: f64 = PITCH_WIDTH / 2.0;
/// How often the players the play is near are picked again.
const LOOK_AGAIN: f64 = 0.4;

/// Where a player's place in the shape puts him as the ball enters the final third.
pub(crate) fn settled(player: &Player, side: Side, tactics: &Tactics) -> Vec2 {
    match side {
        Side::Attack => {
            let ahead = match player.line {
                Line::Attack => 13.0,
                Line::Midfield => 1.0,
                Line::Defence => -9.0,
                Line::Goalkeeper => ENTRY_OF_A_KEEPER - ENTRY,
            };
            let across = player.lane * 25.0 * player.role.width * tactics.width;
            Vec2::new(ENTRY + ahead + player.role.depth, CENTRE + across)
        }
        Side::Defence => {
            let depth = match player.line {
                Line::Goalkeeper => 101.5,
                Line::Defence => 88.0 - tactics.line_height,
                Line::Midfield => 79.0 - tactics.line_height,
                Line::Attack => 62.0,
            };
            Vec2::new(depth, CENTRE + player.lane * 19.0)
        }
    }
}

/// The attack's own goalkeeper, off his line while his side has the ball far away.
const ENTRY_OF_A_KEEPER: f64 = 14.0;

/// Where a player is as the scene opens.
pub(crate) fn opening(player: &Player, side: Side, tactics: &Tactics, opening: Opening) -> Vec2 {
    match opening {
        Opening::Settled => settled(player, side, tactics),
        Opening::Turnover { at } => match side {
            Side::Attack => just_won_it(player, at),
            Side::Defence => just_lost_it(player, at, tactics),
        },
    }
}

/// The side that has just won the ball was defending: narrow, behind it, its forwards left up.
fn just_won_it(player: &Player, ball: Vec2) -> Vec2 {
    let ahead = match player.line {
        Line::Goalkeeper => return Vec2::new((ball.x - 25.0).clamp(3.0, 14.0), CENTRE),
        Line::Defence => -8.0,
        Line::Midfield => 2.0,
        Line::Attack => 20.0 + player.role.depth,
    };
    let across = CENTRE + player.lane * 19.0;
    Vec2::new(ball.x + ahead, across + 0.3 * (ball.y - CENTRE))
}

/// The side that has just lost it was attacking: wide, its full-backs up, and only the centre-backs
/// and the holding midfielder behind the ball. That is the room a counter-attack has.
fn just_lost_it(player: &Player, ball: Vec2, tactics: &Tactics) -> Vec2 {
    let wide = player.lane.abs() > 0.7;
    let behind = match player.line {
        Line::Goalkeeper => return Vec2::new((ball.x + 55.0).min(99.0), CENTRE),
        Line::Defence if wide => -4.0,
        Line::Defence => 24.0 - 0.5 * tactics.line_height,
        Line::Midfield if player.lane == 0.0 => 4.0,
        Line::Midfield => -7.0,
        Line::Attack => -14.0,
    };
    let across = CENTRE + player.lane * 25.0;
    Vec2::new(ball.x + behind, across + 0.2 * (ball.y - CENTRE))
}

/// A player's place in the shape with the ball at `ball`, for one the play is not near.
fn place(agent: &Agent, ball: Vec2) -> Vec2 {
    let x = match (agent.side, agent.line) {
        (Side::Attack, Line::Goalkeeper) => (ball.x - 50.0).clamp(4.0, ENTRY_OF_A_KEEPER),
        (Side::Attack, Line::Defence) => (ball.x - 24.0).min(60.0),
        (Side::Attack, Line::Midfield) => (ball.x - 8.0).min(76.0),
        (Side::Attack, Line::Attack) => ball.x + 8.0,
        (Side::Defence, Line::Goalkeeper) => 101.5,
        (Side::Defence, Line::Defence) => (ball.x + 14.0).min(92.0),
        (Side::Defence, Line::Midfield) => (ball.x + 6.0).min(86.0),
        (Side::Defence, Line::Attack) => (ball.x - 12.0).clamp(35.0, 66.0),
    };
    let y = agent.anchor.y + 0.25 * (ball.y - CENTRE);
    kept_on_the_pitch(Vec2::new(x.max(3.0), y))
}

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn keep_shape(&mut self, index: usize) {
        let ball = self.ball_in(0.5);
        let furthest = self.offside_line() - 1.0;
        let now = self.now;
        let hurry = self.hurry();
        let agent = &mut self.agents[index];
        let mut target = place(agent, ball);
        if agent.side == Side::Attack && !agent.goalkeeper {
            target.x = target.x.min(furthest);
        }
        let breaking = agent.side == Side::Attack && agent.line != Line::Defence && hurry > 0.5;
        let caught_ahead = agent.side == Side::Defence && agent.at.x < target.x - 4.0;
        agent.urgency = match (caught_ahead, agent.line) {
            // The forwards leave the running back to the others.
            (true, Line::Attack) => 0.5,
            (true, _) => 0.7 + 0.3 * agent.skills.teamwork,
            // A break is joined at a run or not at all.
            (false, _) if breaking && agent.at.x < target.x => 0.8 + 0.2 * agent.skills.teamwork,
            (false, _) => (agent.at.distance(target) / 14.0).clamp(0.3, 0.75),
        };
        agent.target = target;
        agent.running_behind = false;
        agent.thinks_at = now + 0.5;
    }

    /// Picks, on each side, the players the play is near. They think; the others keep the shape.
    pub(crate) fn find_who_is_involved(&mut self) {
        if self.now < self.looks_again_at {
            return;
        }
        self.looks_again_at = self.now + LOOK_AGAIN;
        for side in [Side::Attack, Side::Defence] {
            let mut near: Vec<(usize, f64)> = self
                .agents
                .iter()
                .enumerate()
                .filter(|(_, agent)| agent.side == side && !agent.goalkeeper)
                .map(|(index, agent)| (index, remoteness(agent, self.ball.at)))
                .collect();
            near.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (rank, (index, _)) in near.into_iter().enumerate() {
                let close = self.agents[index].at.distance(self.ball.at) < 9.0;
                let involved = rank < self.thinking || close;
                let agent = &mut self.agents[index];
                if involved && !agent.involved {
                    agent.thinks_at = self.now;
                }
                agent.involved = involved;
            }
        }
    }
}

/// How far a player is from having a part in the play, in metres. Those between the ball and the
/// goal count as nearer, and one already in it stays unless another is clearly nearer.
fn remoteness(agent: &Agent, ball: Vec2) -> f64 {
    let behind = (ball.x - agent.at.x).max(0.0);
    let already = if agent.involved { 5.0 } else { 0.0 };
    agent.at.distance(ball) + 1.2 * behind - already
}
