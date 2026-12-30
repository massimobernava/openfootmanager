//! The shot, the block and the save.

use rand::{Rng, RngExt};

use crate::math::{chance, closest_on_segment, logistic, normal, Vec2};
use crate::model::{GOAL, PITCH_LENGTH};
use crate::record::MomentKind;
use crate::sim::{Agent, Outcome, Scene};
use crate::value::{scored_from, shot_quality, GOAL_HALF_WIDTH};

const CROSSBAR: f64 = 2.44;

/// How a ball is struck at goal: a header is slower and strays more, on another attribute.
pub(crate) struct Strike {
    pub speed: f64,
    /// Metres it strays for each metre it travels.
    pub stray: f64,
    /// How likely a man in the way is to stop it, against a shot along the ground.
    pub blocked: f64,
    /// Seconds the goalkeeper loses with men between him and the ball.
    pub hidden: f64,
}

impl<R: Rng> Scene<'_, R> {
    /// The defenders between a shot from here and the goal.
    pub(crate) fn shot_blockers(&self, from: Vec2) -> impl Iterator<Item = (usize, &Agent)> {
        self.agents.iter().enumerate().filter(move |(_, agent)| {
            let in_front = agent.at.x > from.x && agent.at.distance(from) < 9.0;
            agent.side == crate::sim::Side::Defence
                && !agent.goalkeeper
                && in_front
                && closest_on_segment(from, GOAL, agent.at).distance(agent.at) < 1.6
        })
    }

    pub(crate) fn shoot(&mut self, index: usize) -> Option<Outcome> {
        let skill = self.agents[index].skills.shooting;
        let towards = GOAL - self.ball.at;
        // With nobody on him he can pick his spot.
        let time_to_aim = 0.66 + 0.46 * self.felt_pressure(index);
        let strike = Strike {
            speed: 23.0 + 9.0 * skill,
            stray: 0.265 * (-1.9 * skill).exp() * time_to_aim * self.unsteadiness(index, towards),
            blocked: 1.0,
            hidden: 0.0,
        };
        self.strike(index, strike)
    }

    pub(crate) fn head_at_goal(&mut self, index: usize) -> Option<Outcome> {
        let skills = &self.agents[index].skills;
        let strike = Strike {
            speed: 14.0 + 2.0 * skills.strength,
            stray: 0.19 * (1.0 - 0.6 * skills.aerial - 0.3 * skills.shooting),
            // It goes off his head above theirs.
            blocked: 0.35,
            hidden: 0.0,
        };
        self.strike(index, strike)
    }

    pub(crate) fn strike(&mut self, index: usize, strike: Strike) -> Option<Outcome> {
        let from = self.ball.at;
        self.note_who_is_offside(index);
        self.stats.shots += 1;
        let quality = shot_quality(from);
        self.stats.chance_quality += quality;
        self.stats.best_chance = self.stats.best_chance.max(quality);
        self.mark_moment(MomentKind::Shot, index);
        let blockers: Vec<(usize, f64)> = self
            .shot_blockers(from)
            .map(|(blocker, a)| (blocker, strike.blocked * (0.6 + 0.5 * a.skills.defending)))
            .collect();
        let gets_through: f64 = blockers.iter().map(|(_, blocks)| 1.0 - blocks).product();
        self.was_likely(scored_from(from) * gets_through.max(0.0));
        for (blocker, blocks) in blockers {
            if chance(self.rng, blocks) {
                let in_the_way = self.agents[blocker].at;
                self.record_flight(in_the_way, from.distance(in_the_way) / strike.speed, None);
                return self.block(blocker);
            }
        }
        let distance = from.distance(GOAL);
        let keeper = self.goalkeeper();
        // He aims for the corner the goalkeeper leaves, inside the post.
        let corner = if self.agents[keeper].at.y > GOAL.y {
            -1.0
        } else {
            1.0
        };
        let off = strike.stray * distance;
        let across = corner * (GOAL_HALF_WIDTH - 1.0) + normal(self.rng) * off;
        let height = (self.rng.random_range(0.2..1.6f64) + normal(self.rng) * off * 0.6).max(0.0);
        let to = Vec2::new(PITCH_LENGTH, GOAL.y + across);
        if across.abs() > GOAL_HALF_WIDTH || height > CROSSBAR {
            self.record_flight(to, distance / strike.speed, None);
            self.mark_moment(MomentKind::OffTarget, index);
            return Some(Outcome::OffTarget);
        }
        self.stats.on_target += 1;
        let at = self.agents[keeper].at;
        let mut passes = closest_on_segment(from, to, at);
        // Got to on the line, it is kept in front of it.
        passes.x = passes.x.min(PITCH_LENGTH - 0.3);
        if self.saves(keeper, from, to, &strike) {
            let dive = Some((keeper, passes));
            self.record_flight(passes, from.distance(passes) / strike.speed, dive);
            return self.save(keeper, passes);
        }
        // He goes for it and does not get there.
        let short = at + (passes - at) * 0.6;
        self.record_flight(to, distance / strike.speed, Some((keeper, short)));
        self.mark_moment(MomentKind::Goal, index);
        Some(Outcome::Goal)
    }

    pub(crate) fn block(&mut self, blocker: usize) -> Option<Outcome> {
        self.stats.blocked += 1;
        self.mark_moment(MomentKind::Blocked, blocker);
        if chance(self.rng, 0.35) {
            return Some(Outcome::Corner);
        }
        self.ball.at = self.agents[blocker].at;
        let away = Vec2::new(-1.0, normal(self.rng));
        self.let_loose(away, 6.0);
        None
    }

    pub(crate) fn goalkeeper(&self) -> usize {
        // `Scene::new` puts him last.
        self.agents.len() - 1
    }

    /// Whether he gets to it: how far the ball passes from him against how far he can throw
    /// himself in the time it takes, once he has seen it.
    fn saves(&mut self, keeper: usize, from: Vec2, to: Vec2, strike: &Strike) -> bool {
        let agent = &self.agents[keeper];
        let passes = closest_on_segment(from, to, agent.at);
        let away = passes.distance(agent.at);
        let seconds = from.distance(passes) / strike.speed;
        let sees_it = strike.hidden + 0.2 - 0.08 * agent.skills.reflexes;
        let dives = 5.0 + 0.5 * agent.skills.agility + 0.45 * agent.skills.reflexes;
        // Being in the right place and set for it counts for as much as the dive: it is what a good
        // goalkeeper takes back from a good finisher, so that the same two do alike in any league.
        // Getting there is not all: safe hands keep out what others only touch.
        let set_for_it = 0.2 * agent.skills.reflexes
            + 0.25 * agent.skills.positioning
            + 0.35 * agent.skills.handling;
        // Beaten by the man with the ball, he is on the ground behind him.
        let up = if agent.recovers_at > self.now {
            0.0
        } else {
            1.0
        };
        let reach = up * (1.31 + set_for_it + (seconds - sees_it).max(0.0) * dives);
        chance(self.rng, logistic((reach - away) * 2.6).min(0.96))
    }

    /// Whether he keeps hold of the ball he has got to `at`.
    pub(crate) fn save(&mut self, keeper: usize, at: Vec2) -> Option<Outcome> {
        self.stand(keeper, at);
        self.ball.at = at;
        self.mark_moment(MomentKind::Saved, keeper);
        let holds = 0.58 + 0.9 * self.agents[keeper].skills.handling;
        if chance(self.rng, holds) {
            return Some(Outcome::Saved);
        }
        if chance(self.rng, 0.6) {
            return Some(Outcome::Corner);
        }
        self.stats.spilled += 1;
        self.mark_moment(MomentKind::Spilled, keeper);
        // Pushed out in front of him.
        self.ball.at.x -= 1.5;
        self.agents[keeper].recovers_at = self.now + 0.7;
        let away = Vec2::new(-1.0, normal(self.rng) * 0.8);
        self.let_loose(away, 7.0);
        None
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::squads::{even_side, setup};

    /// How many of four thousand shots at the corner a goalkeeper of 70, with these hands, keeps out.
    fn saves_with(handling: f64) -> usize {
        let side = even_side(70.0);
        let scene = setup(&side, &side, 0);
        let mut rng = StdRng::seed_from_u64(1);
        let mut scene = Scene::new(&scene, &mut rng, None);
        let keeper = scene.goalkeeper();
        scene.agents[keeper].at = GOAL - Vec2::new(1.0, 0.0);
        scene.agents[keeper].skills.handling = handling;
        let strike = Strike {
            speed: 27.0,
            stray: 0.0,
            blocked: 1.0,
            hidden: 0.0,
        };
        let from = GOAL - Vec2::new(9.0, 0.0);
        let corner = GOAL + Vec2::new(0.0, GOAL_HALF_WIDTH - 1.0);
        (0..4_000)
            .filter(|_| scene.saves(keeper, from, corner, &strike))
            .count()
    }

    /// Given the same shots at two goalkeepers alike in all but their hands,
    /// When each goes for them,
    /// Then the safer hands keep out clearly more.
    #[test]
    fn safe_hands_keep_out_more_shots() {
        let (unsafe_hands, safe_hands) = (saves_with(-0.4), saves_with(0.4));
        assert!(
            safe_hands as f64 > 1.1 * unsafe_hands as f64,
            "{safe_hands} against {unsafe_hands}"
        );
    }
}
