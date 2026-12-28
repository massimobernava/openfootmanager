//! Who comes away with the ball: tackles, interceptions, first touches and headers.

use rand::Rng;

use crate::ball::Travel;
use crate::math::{chance, logistic, normal, Vec2};
use crate::model::GOAL;
use crate::record::MomentKind;
use crate::sim::{Outcome, Scene, Side};

/// How near the ball a player has to be to play it.
const REACH: f64 = 1.1;
const TACKLING_REACH: f64 = 1.5;
const HEADING_REACH: f64 = 2.2;

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn contest_ball(&mut self) -> Option<Outcome> {
        match self.ball.travel {
            Travel::Held(carrier) => self.contest_the_dribble(carrier),
            Travel::Rolling { .. } => self.contest_the_loose_ball(),
            Travel::InTheAir { .. } => None,
        }
    }

    fn contest_the_dribble(&mut self, carrier: usize) -> Option<Outcome> {
        for index in 0..self.agents.len() {
            let defender = &self.agents[index];
            let in_reach = defender.at.distance(self.ball.at) < TACKLING_REACH;
            if defender.side != Side::Defence || defender.recovers_at > self.now || !in_reach {
                continue;
            }
            // How far the ball is from the carrier's feet: the moment to go in. A good defender
            // waits for it, one with judgement knows it, an aggressive one goes anyway.
            let exposed = (self.ball.at.distance(self.agents[carrier].at) - 0.5).clamp(0.0, 1.0);
            let patience =
                (0.5 + 0.4 * defender.skills.defending + 0.6 * defender.skills.decisions)
                    .clamp(0.0, 1.0);
            let goes_in = (0.19 + 0.1 * defender.skills.aggression)
                * (1.0 - patience + patience * 2.0 * exposed)
                * self.reach_from_behind(index, carrier);
            if chance(self.rng, goes_in) {
                if let Some(outcome) = self.tackle(index, carrier, exposed) {
                    return Some(outcome);
                }
            }
        }
        None
    }

    /// Chasing a man who runs away from him, a defender is seldom near enough to the ball to go in.
    fn reach_from_behind(&self, defender: usize, carrier: usize) -> f64 {
        let man = &self.agents[carrier];
        let to_defender = self.agents[defender].at - man.at;
        let running_away = man.velocity.length() > 4.0 && to_defender.dot(man.velocity) < 0.0;
        if running_away {
            0.35
        } else {
            1.0
        }
    }

    fn tackle(&mut self, defender: usize, carrier: usize, exposed: f64) -> Option<Outcome> {
        self.stats.tackles_tried += 1;
        let (d, c) = (&self.agents[defender].skills, &self.agents[carrier]);
        let shielding = c.shielding;
        // On the move it is feet against feet; shielding it is body against body.
        let holds_it = if shielding {
            1.1 * c.skills.strength + 0.4 * c.skills.dribbling
        } else {
            0.9 * c.skills.dribbling + 0.5 * c.skills.agility + 0.7 * c.skills.strength
        };
        let takes_it = 1.6 * d.tackling + 0.9 * d.defending + 0.6 * d.strength;
        let wins = logistic(-0.35 + takes_it - holds_it + 0.9 * exposed);
        if chance(self.rng, wins) {
            self.mark_moment(MomentKind::Tackled, defender);
            return Some(Outcome::Tackled);
        }
        let late = 0.14
            * (1.0 + 0.7 * self.agents[defender].skills.aggression)
            * (1.0 - 0.4 * self.agents[defender].skills.tackling);
        if chance(self.rng, late) {
            self.mark_moment(MomentKind::Foul, defender);
            return Some(Outcome::Foul);
        }
        self.stats.men_beaten += 1;
        self.mark_moment(MomentKind::BeatHisMan, carrier);
        let agent = &mut self.agents[defender];
        agent.recovers_at = self.now + 0.8 - 0.18 * agent.skills.agility;
        None
    }

    fn contest_the_loose_ball(&mut self) -> Option<Outcome> {
        let Travel::Rolling {
            velocity,
            passer,
            meant_for,
            ..
        } = self.ball.travel
        else {
            return None;
        };
        let let_go = self.now - self.ball.since > 0.5;
        let mut near: Vec<(usize, f64)> = Vec::new();
        for (index, agent) in self.agents.iter().enumerate() {
            let reads = match agent.side {
                Side::Defence => 0.25 * agent.skills.positioning,
                Side::Attack => 0.0,
            };
            let distance = agent.at.distance(self.ball.at) - reads;
            let may = agent.recovers_at <= self.now && (passer != Some(index) || let_go);
            if may && distance < REACH {
                near.push((index, distance));
            }
        }
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        let speed = velocity.length();
        for (index, _) in near {
            match self.agents[index].side {
                Side::Defence => {
                    // A fast ball goes past a leg; a player who reads the game is set for it.
                    let skills = &self.agents[index].skills;
                    let reads =
                        0.54 - speed * 0.022 + 0.16 * skills.positioning + 0.12 * skills.defending;
                    if chance(self.rng, reads.clamp(0.1, 0.95)) {
                        let (moment, outcome) = if meant_for.is_some() {
                            (MomentKind::Intercepted, Outcome::Intercepted)
                        } else {
                            (MomentKind::Cleared, Outcome::Cleared)
                        };
                        self.mark_moment(moment, index);
                        return Some(outcome);
                    }
                }
                Side::Attack => {
                    self.take_a_touch(index, speed);
                    return None;
                }
            }
        }
        None
    }

    /// The first touch: a hard ball or an opponent close by makes it run away from him.
    fn take_a_touch(&mut self, index: usize, ball_speed: f64) {
        let pressure = self.felt_pressure(index);
        let agent = &self.agents[index];
        let heavy = (0.004 * ball_speed + 0.09 * pressure * (1.0 - 0.9 * agent.skills.composure))
            * (1.0 - 1.0 * agent.skills.dribbling);
        if chance(self.rng, heavy) {
            self.stats.miscontrols += 1;
            self.mark_moment(MomentKind::Miscontrolled, index);
            let away = agent_heading(self.agents[index].facing, normal(self.rng));
            self.let_loose(away, 5.0);
            return;
        }
        if let Travel::Rolling {
            meant_for: Some(_),
            through,
            ..
        } = self.ball.travel
        {
            self.stats.passes_received += 1;
            self.stats.through_balls_received += u32::from(through);
        }
        self.mark_moment(MomentKind::Received, index);
        self.set_travel(Travel::Held(index));
        let agent = &mut self.agents[index];
        agent.running_behind = false;
        // Getting it out of his feet takes a moment, less for an agile player.
        agent.thinks_at = self.now + (0.2 - 0.07 * agent.skills.agility);
    }

    /// The header after a cross, among everyone who got near it.
    pub(crate) fn contest_the_cross(&mut self) -> Option<Outcome> {
        let at = self.ball.at;
        let mut claims: Vec<(usize, f64)> = Vec::new();
        for (index, agent) in self.agents.iter().enumerate() {
            let distance = agent.at.distance(at);
            // The goalkeeper has his hands, near his goal.
            let (reach, edge) = match (agent.goalkeeper, agent.side) {
                (true, _) => (3.2, 1.0 + 0.4 * agent.skills.handling),
                (false, Side::Defence) => (HEADING_REACH, 0.35),
                (false, Side::Attack) => (HEADING_REACH, 0.0),
            };
            if distance < reach {
                let rises = edge
                    + 2.2 * agent.skills.aerial
                    + 0.9 * agent.skills.strength
                    + 0.3 * agent.skills.positioning
                    - 0.7 * distance;
                claims.push((index, rises.exp()));
            }
        }
        if claims.is_empty() {
            let away = Vec2::new(0.2, normal(self.rng));
            self.let_loose(away, 4.0);
            return None;
        }
        self.stats.aerial_duels += 1;
        let total: f64 = claims.iter().map(|(_, claim)| claim).sum();
        let mut draw = rand::RngExt::random_range(self.rng, 0.0..total);
        let mut winner = claims[0].0;
        for (index, claim) in claims {
            winner = index;
            draw -= claim;
            if draw <= 0.0 {
                break;
            }
        }
        if self.agents[winner].side == Side::Defence {
            self.mark_moment(MomentKind::Cleared, winner);
            let behind = !self.agents[winner].goalkeeper && chance(self.rng, 0.25);
            return Some(if behind {
                Outcome::Corner
            } else {
                Outcome::Cleared
            });
        }
        self.stats.headers_won += 1;
        self.mark_moment(MomentKind::HeaderWon, winner);
        if at.distance(GOAL) < 16.0 {
            return self.head_at_goal(winner);
        }
        self.set_travel(Travel::Held(winner));
        self.agents[winner].thinks_at = self.now + 0.4;
        None
    }
}

fn agent_heading(facing: Vec2, turn: f64) -> Vec2 {
    facing.rotated(turn * 0.8)
}
