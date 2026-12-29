//! Who comes away with the ball: tackles, interceptions, first touches and headers.

use rand::Rng;

use crate::ball::Travel;
use crate::math::{chance, closest_on_segment, logistic, normal, Vec2};
use crate::model::GOAL;
use crate::record::MomentKind;
use crate::shape::ENTRY;
use crate::sim::{Outcome, Scene, Side, TICK};

/// How near the ball a player has to be to play it.
const REACH: f64 = 1.1;
const TACKLING_REACH: f64 = 1.5;
/// A goalkeeper throws himself at it.
const SMOTHERING_REACH: f64 = 2.0;
const HEADING_REACH: f64 = 2.2;
/// Short of here a ball in the air is a kick out of defence, not a cross.
const UPFIELD: f64 = 80.0;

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
            let reach = if defender.goalkeeper {
                SMOTHERING_REACH
            } else {
                TACKLING_REACH
            };
            let in_reach = defender.at.distance(self.ball.at) < reach;
            if defender.side != Side::Defence || defender.recovers_at > self.now || !in_reach {
                continue;
            }
            if defender.goalkeeper {
                if let Some(outcome) = self.goes_down_at_his_feet(index, carrier) {
                    return Some(outcome);
                }
                continue;
            }
            // Far from his goal he has no need to go in: he holds the man up until the others are there.
            let bides_his_time = if self.ball.at.x < ENTRY {
                0.5 * (1.0 + 0.3 * self.defence.closes_down)
            } else {
                1.0
            };
            // How far the ball is from the carrier's feet: the moment to go in. A good defender
            // waits for it, an aggressive one goes anyway.
            let exposed = (self.ball.at.distance(self.agents[carrier].at) - 0.5).clamp(0.0, 1.0);
            let patience = (0.5 + 0.4 * defender.skills.defending).clamp(0.0, 1.0);
            // One more card and he is off.
            let careful = if defender.booked { 0.85 } else { 1.0 };
            let goes_in = careful
                * (0.33 + 0.16 * defender.skills.aggression)
                * (1.0 - patience + patience * 2.0 * exposed)
                * bides_his_time
                * self.reach_from_behind(index, carrier);
            if chance(self.rng, goes_in) {
                if let Some(outcome) = self.tackle(index, carrier, exposed) {
                    return Some(outcome);
                }
            }
        }
        None
    }

    /// A goalkeeper with a man in front of him goes down for the ball once, and has it or is past.
    fn goes_down_at_his_feet(&mut self, keeper: usize, carrier: usize) -> Option<Outcome> {
        /// How often in a tenth of a second.
        const GOES_DOWN: f64 = 0.5;
        if !chance(self.rng, GOES_DOWN) {
            return None;
        }
        let (his, theirs) = (self.agents[keeper].skills, self.agents[carrier].skills);
        let smothers = 0.9 * his.agility + 0.8 * his.reflexes + 0.7 * his.decisions;
        let goes_round = 1.0 * theirs.dribbling + 0.6 * theirs.agility + 0.6 * theirs.composure;
        if chance(self.rng, logistic(0.1 + smothers - goes_round)) {
            self.mark_moment(MomentKind::Claimed, keeper);
            return Some(Outcome::Claimed);
        }
        if chance(self.rng, self.comes_in_late(keeper)) {
            return Some(self.bring_down(keeper, carrier));
        }
        self.stats.men_beaten += 1;
        self.mark_moment(MomentKind::RoundsTheKeeper, carrier);
        self.agents[keeper].recovers_at = self.now + 1.2;
        None
    }

    /// Chasing a man who runs away from him, a defender is seldom near enough to the ball to go in.
    pub(crate) fn reach_from_behind(&self, defender: usize, carrier: usize) -> f64 {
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
            0.9 * c.skills.dribbling + 0.9 * c.skills.agility + 0.9 * c.skills.strength
        };
        let takes_it = 1.6 * d.tackling + 0.9 * d.defending + 0.8 * d.strength;
        let wins = logistic(-0.35 + takes_it - holds_it + 0.9 * exposed);
        if chance(self.rng, wins) {
            self.mark_moment(MomentKind::Tackled, defender);
            return Some(Outcome::Tackled);
        }
        if chance(self.rng, self.comes_in_late(defender)) {
            return Some(self.bring_down(defender, carrier));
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
        if self.now < self.ball.overhead_until {
            return None;
        }
        let let_go = self.now - self.ball.since > 0.5;
        let mut near: Vec<(usize, f64)> = Vec::new();
        for (index, agent) in self.agents.iter().enumerate() {
            let reads = match agent.side {
                Side::Defence => 0.25 * agent.skills.positioning,
                Side::Attack => 0.0,
            };
            // A hard pass covers more than a stride between two looks: what counts is its path.
            let path = closest_on_segment(self.ball.at - velocity * TICK, self.ball.at, agent.at);
            let distance = agent.at.distance(path) - reads;
            // The whistle goes for the man it was played to. Another beyond the line leaves it alone.
            let leaves_it = agent.offside
                && (agent.knows_he_is_offside || meant_for.is_some_and(|man| man != index));
            let may =
                agent.recovers_at <= self.now && (passer != Some(index) || let_go) && !leaves_it;
            // The man it is meant for is waiting for it, and stretches.
            let reach = if meant_for == Some(index) { 1.5 } else { REACH };
            if may && distance < reach {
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
                        0.61 - speed * 0.02 + 0.16 * skills.positioning + 0.12 * skills.defending;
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
                Side::Attack if self.agents[index].offside => return self.whistle_offside(index),
                Side::Attack => {
                    self.take_a_touch(index, speed);
                    return None;
                }
            }
        }
        None
    }

    fn whistle_offside(&mut self, index: usize) -> Option<Outcome> {
        self.mark_moment(MomentKind::Offside, index);
        Some(Outcome::Offside)
    }

    /// The first touch: a hard ball or an opponent close by makes it run away from him.
    fn take_a_touch(&mut self, index: usize, ball_speed: f64) {
        let pressure = self.felt_pressure(index);
        let agent = &self.agents[index];
        // Out of the air it is harder to kill.
        let dropping = if self.ball.overhead_until > self.ball.since {
            0.07
        } else {
            0.0
        };
        let heavy = (0.004 * ball_speed
            + dropping
            + 0.09 * pressure * (1.0 - 0.9 * agent.skills.composure))
            * (1.0 - 1.0 * agent.skills.dribbling);
        if chance(self.rng, heavy) {
            self.stats.miscontrols += 1;
            self.mark_moment(MomentKind::Miscontrolled, index);
            self.note_who_is_offside(index);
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
            let lofted = self.ball.overhead_until > self.ball.since;
            self.stats.lofted_received += u32::from(lofted);
        }
        self.mark_moment(MomentKind::Received, index);
        self.set_travel(Travel::Held(index));
        let agent = &mut self.agents[index];
        agent.running_behind = false;
        // Getting it out of his feet takes a moment, less for an agile player.
        agent.thinks_at = self.now + (0.2 - 0.07 * agent.skills.agility);
    }

    /// Whether he only fists it away: a safe pair of hands seldom has to.
    fn punches(&mut self, goalkeeper: usize) -> bool {
        let handling = self.agents[goalkeeper].skills.handling;
        chance(self.rng, 0.3 - 0.5 * handling)
    }

    /// Away from the box a header is between two men; the others wait for where it drops.
    fn one_a_side(&self, claims: &mut Vec<(usize, f64)>) {
        claims.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut taken: Vec<Side> = Vec::new();
        claims.retain(|(index, _)| {
            let side = self.agents[*index].side;
            let first = !taken.contains(&side);
            taken.push(side);
            first
        });
    }

    /// The header after a cross, among everyone who got near it.
    pub(crate) fn contest_the_cross(&mut self) -> Option<Outcome> {
        let at = self.ball.at;
        let mut claims: Vec<(usize, f64)> = Vec::new();
        let rehearsed = std::mem::take(&mut self.rehearsed);
        for (index, agent) in self.agents.iter().enumerate() {
            let distance = agent.at.distance(at);
            // The goalkeeper has his hands, near his goal.
            let (reach, edge) = match (agent.goalkeeper, agent.side) {
                (true, _) => (3.2, 1.7 + 0.4 * agent.skills.handling),
                (false, Side::Defence) => (HEADING_REACH, 0.35),
                // He is on the move before his marker knows where it will drop.
                (false, Side::Attack) if rehearsed => {
                    (HEADING_REACH, 0.7 + 0.6 * agent.skills.teamwork)
                }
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
        if at.x < UPFIELD {
            self.one_a_side(&mut claims);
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
            if self.agents[winner].goalkeeper && !self.punches(winner) {
                self.mark_moment(MomentKind::Claimed, winner);
                return Some(Outcome::Claimed);
            }
            self.mark_moment(MomentKind::Cleared, winner);
            if at.x < UPFIELD && chance(self.rng, 0.6) {
                // Upfield a header won is not yet the ball won: it drops for somebody else.
                self.all_onside();
                let down = Vec2::new(-1.0, normal(self.rng));
                self.let_loose(down, 13.0);
                self.ball.overhead_until = self.now + 0.8;
                return None;
            }
            let near_his_goal = at.x > 85.0 && !self.agents[winner].goalkeeper;
            let behind = near_his_goal && chance(self.rng, 0.16);
            return Some(if behind {
                Outcome::Corner
            } else {
                Outcome::Cleared
            });
        }
        if self.agents[winner].offside {
            return self.whistle_offside(winner);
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

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::squads::{even_side, setup};

    /// How often, face to face, the man on the ball gets past a goalkeeper, one rated `his` in what
    /// each needs for it and the other `theirs`.
    fn goes_round(his: f64, theirs: f64) -> f64 {
        const HE: usize = 1;
        let mut past = 0;
        for seed in 0..2_000 {
            let mut rng = StdRng::seed_from_u64(seed);
            let sides = setup(&even_side(70.0), &even_side(70.0), HE);
            let mut scene = Scene::new(&sides, &mut rng, None);
            let keeper = scene.goalkeeper();
            scene.agents[HE].skills.dribbling = his;
            scene.agents[keeper].skills.agility = theirs;
            scene.agents[keeper].skills.reflexes = theirs;
            let ended = (0..40).find_map(|_| {
                let ended = scene.goes_down_at_his_feet(keeper, HE);
                ended.or((scene.stats.men_beaten > 0).then_some(Outcome::Recycled))
            });
            past += u32::from(ended == Some(Outcome::Recycled));
        }
        f64::from(past) / 2_000.0
    }

    /// Given a man with the ball face to face with the goalkeeper,
    /// When he dribbles well or badly, and when the goalkeeper is quick or slow,
    /// Then each tells on who gets the better of it.
    #[test]
    fn a_goalkeeper_goes_down_at_a_mans_feet() {
        assert!((0.35..0.65).contains(&goes_round(0.0, 0.0)));
        assert!(goes_round(0.25, 0.0) > goes_round(-0.4, 0.0) + 0.1);
        assert!(goes_round(0.0, -0.4) > goes_round(0.0, 0.25) + 0.15);
    }
}
