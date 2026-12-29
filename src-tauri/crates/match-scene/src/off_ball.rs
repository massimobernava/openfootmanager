//! Attackers without the ball: offering themselves, finding space, running in behind.

use rand::{Rng, RngExt};

use crate::ball::{passing_speed, Travel};
use crate::math::{chance, normal, Vec2};
use crate::model::{Line, GOAL, PITCH_LENGTH};
use crate::sim::{Scene, Side, TICK};
use crate::value::{freedom, kept_on_the_pitch, lane_open};

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn move_off_the_ball(&mut self, index: usize) {
        let agent = &self.agents[index];
        // Near the line he has to look at it more often, and one who reads the game does.
        let reads_again = if (self.offside_line() - agent.at.x).abs() < 3.0 {
            (0.4 - 0.9 * agent.skills.positioning).clamp(0.15, 0.7)
        } else {
            0.55 - 0.15 * agent.skills.positioning
        };
        if let Travel::Rolling { meant_for, .. } = self.ball.travel {
            let out_of_his_goal = agent.goalkeeper && self.ball.at.distance(agent.at) > 12.0;
            let goes_for_it = meant_for.map_or(!out_of_his_goal, |mate| mate == index);
            if goes_for_it && !self.leaves_it_to_a_mate(index) {
                self.chase(index);
                self.agents[index].thinks_at = self.now + 0.2;
                return;
            }
        }
        if self.agents[index].goalkeeper {
            return self.offer_from_goal(index);
        }
        if self.gets_back_onside(index) {
            return;
        }
        let agent = &self.agents[index];
        // A team player works for the man on the ball each time he looks up; the others watch.
        let works = chance(self.rng, 0.82 + 0.2 * agent.skills.teamwork);
        self.agents[index].thinks_at = self.now + reads_again;
        if !works {
            // He goes on where he was going, without conviction: easy to mark.
            let agent = &mut self.agents[index];
            agent.urgency *= 0.5;
            agent.running_behind = false;
            return;
        }
        if self.breaks_forward(index) || self.goes_in_behind(index) {
            return;
        }
        self.finds_space(index);
    }

    /// The goalkeeper of a side building up stays behind the ball, a pass back for whoever is stuck.
    fn offer_from_goal(&mut self, index: usize) {
        let ball = self.ball.at;
        let target = Vec2::new(
            (ball.x - 9.0).clamp(4.0, 16.0),
            GOAL.y + 0.25 * (ball.y - GOAL.y),
        );
        let agent = &mut self.agents[index];
        agent.target = target;
        agent.urgency = 0.6;
        agent.thinks_at = self.now + 0.4;
    }

    /// On the break everybody who can get ahead of the ball sprints there, spread across the pitch,
    /// so that the defenders still back have more men to follow than they are.
    fn breaks_forward(&mut self, index: usize) -> bool {
        let ball = self.ball_in(0.5);
        let agent = &self.agents[index];
        let too_far_back = agent.at.x < ball.x - 22.0 || agent.line == Line::Defence;
        if self.hurry() < 0.5 || ball.x > 85.0 || too_far_back {
            return false;
        }
        // Down his own side while there is ground to cover, and in towards the goal near it.
        let lane = GOAL.y + (agent.anchor.y - GOAL.y) * (1.0 - 0.5 * (ball.x / PITCH_LENGTH));
        let ahead = if agent.line == Line::Attack {
            24.0
        } else {
            14.0
        };
        let agent = &mut self.agents[index];
        agent.target = kept_on_the_pitch(Vec2::new(ball.x + ahead, lane));
        agent.urgency = 1.0;
        agent.running_behind = agent.line == Line::Attack;
        self.stay_onside(index);
        true
    }

    /// A run past the last defender, started level with him, when there is ground to run into.
    fn goes_in_behind(&mut self, index: usize) -> bool {
        let line = self.offside_line();
        let agent = &self.agents[index];
        let near_the_line = (0.0..9.0).contains(&(line - agent.at.x));
        if !near_the_line || line > 97.0 {
            self.agents[index].running_behind = false;
            return false;
        }
        let eager = (0.22 + 0.12 * agent.skills.positioning + 0.25 * agent.skills.teamwork)
            * agent.role.run_behind;
        if !agent.running_behind && !chance(self.rng, eager) {
            return false;
        }
        if !agent.running_behind && !self.run_helps(index) {
            return false;
        }
        let gap = self.widest_gap(self.agents[index].at.y);
        let agent = &mut self.agents[index];
        if !agent.running_behind {
            self.stats.runs += 1;
        }
        agent.running_behind = true;
        agent.target = kept_on_the_pitch(Vec2::new(line + 9.0, gap));
        agent.urgency = 1.0;
        self.stay_onside(index);
        true
    }

    /// Whether a run now is of use: the man on the ball can play it, and not everybody is on his way
    /// already. Seeing it is teamwork; the others go regardless.
    fn run_helps(&mut self, index: usize) -> bool {
        let playable = self.ball.carrier().is_some_and(|carrier| {
            self.felt_pressure(carrier) < 0.7
                && self.agents[carrier].at.distance(self.agents[index].at) < 32.0
        });
        let runners = self.agents.iter().filter(|a| a.running_behind).count();
        let sees_it = 0.6 + 0.4 * self.agents[index].skills.teamwork;
        (playable && runners < 3) || !chance(self.rng, sees_it)
    }

    /// Where, near `y`, the last line leaves most room.
    fn widest_gap(&self, y: f64) -> f64 {
        let mut best = (y, 0.0);
        for shift in [-7.0, -3.5, 0.0, 3.5, 7.0] {
            let across = y + shift;
            let room = self
                .opponents()
                .filter(|a| !a.goalkeeper)
                .map(|a| (a.at.y - across).abs())
                .fold(f64::INFINITY, f64::min);
            if room > best.1 {
                best = (across, room);
            }
        }
        best.0
    }

    /// Compares a few places near his own and goes to the one that offers most: worth having the
    /// ball in, free, and open to a pass. Positioning is how well he reads which one it is.
    fn finds_space(&mut self, index: usize) {
        let agent = &self.agents[index];
        let misreads = 0.5 - 0.35 * agent.skills.positioning;
        // On the break they go ahead of the ball rather than wait for it, and flat out.
        let breaking = self.hurry() > 0.3;
        let place = self.home(index);
        let mut best = (agent.at, f64::NEG_INFINITY);
        // A reader of the game has more of it in his head to choose from.
        let considers = (6.0 + 4.0 * agent.skills.positioning).round().max(2.0) as usize;
        for option in 0..considers {
            let from = if option % 2 == 0 {
                agent_at(self, index)
            } else {
                place
            };
            let spread = 7.0;
            let shift = Vec2::new(
                self.rng.random_range(-spread..spread),
                self.rng.random_range(-spread..spread),
            );
            let at = kept_on_the_pitch(match option {
                0 => from,
                1 => self.ball.at + self.beside_the_ball(index),
                _ => from + shift,
            });
            let offers = self.offers(index, at, place) * (1.0 + misreads * normal(self.rng));
            if offers > best.1 {
                best = (at, offers);
            }
        }
        let agent = &mut self.agents[index];
        agent.running_behind = false;
        agent.target = best.0;
        agent.urgency = if breaking && agent.at.x < best.0.x {
            1.0
        } else if agent.at.distance(best.0) > 5.0 {
            0.72
        } else {
            0.55
        };
        self.stay_onside(index);
    }

    /// The short pass: ten metres from the man on the ball, on this player's side of him.
    fn beside_the_ball(&self, index: usize) -> Vec2 {
        let across = self.agents[index].at.y - self.ball.at.y;
        Vec2::new(2.0, 9.0 * if across < 0.0 { -1.0 } else { 1.0 })
    }

    fn offers(&self, index: usize, at: Vec2, place: Vec2) -> f64 {
        let from = self.ball.at;
        let speed = passing_speed(from.distance(at));
        let open = lane_open(from, at, speed, self.opponents().map(|a| a.at));
        let crowded = self
            .agents
            .iter()
            .enumerate()
            .filter(|(mate, a)| *mate != index && a.side == Side::Attack)
            .map(|(_, a)| a.at.distance(at))
            .fold(f64::INFINITY, f64::min);
        let spacing = (crowded / 8.0).clamp(0.2, 1.0);
        let out_of_place = 1.0 / (1.0 + (at.distance(place) / 14.0).powi(2));
        self.prospect(at)
            * freedom(self.nearest_defender(at))
            * (0.3 + 0.7 * open)
            * spacing
            * out_of_place
    }

    /// Holds his run level with the line until the ball is played, more or less exactly: he goes by
    /// where it was a moment ago, so that a line stepping up leaves him behind it.
    fn stay_onside(&mut self, index: usize) {
        let (line, line_pace) = self.line_and_its_pace();
        let line = line - line_pace * self.looked_at_the_line_ago(index);
        let agent = &self.agents[index];
        let misjudges = normal(self.rng) * (1.1 - 0.6 * agent.skills.positioning).max(0.1);
        let speed_ahead = agent.velocity.x.max(0.0) * 0.4;
        let furthest = line - 0.4 + misjudges;
        let agent = &mut self.agents[index];
        if agent.at.x + speed_ahead > furthest {
            agent.target.x = agent.target.x.min(furthest);
            // He bends the run along the line instead of stopping.
            agent.urgency = agent.urgency.min(0.7);
        }
    }

    /// Where he can first reach a rolling ball, and in how many seconds. A ball that will get there
    /// a moment before him is still the one to go for: it may be slower than he thinks, and letting
    /// it by means chasing it.
    pub(crate) fn meets_the_ball(&self, index: usize) -> (Vec2, f64) {
        const NEARLY: f64 = 0.25;
        const LOOKS_AHEAD: u32 = 40;
        let agent = &self.agents[index];
        let speed = crate::movement::top_speed(agent);
        let mut nearly: Option<(Vec2, f64, f64)> = None;
        for step in 1..=LOOKS_AHEAD {
            let seconds = f64::from(step) * TICK;
            let at = self.ball_in(seconds);
            let away = at - agent.at;
            // Getting up to speed, longer when he is going the other way.
            let already = (agent.velocity.dot(away.unit()) / speed).clamp(-1.0, 1.0);
            let needs = 0.3 * (1.0 - already) + (away.length() - 0.6).max(0.0) / speed;
            if needs <= seconds {
                return match nearly {
                    Some((at, needs, _)) if step > 12 => (at, needs),
                    Some(_) | None => (at, needs),
                };
            }
            let late = needs - seconds;
            if late < NEARLY && nearly.is_none_or(|(_, _, least)| late < least) {
                nearly = Some((at, needs, late));
            }
        }
        let at = self.ball_in(f64::from(LOOKS_AHEAD) * TICK);
        nearly.map_or((at, agent.at.distance(at) / speed), |(at, needs, _)| {
            (at, needs)
        })
    }

    /// Goes to meet a rolling ball where he can first reach it.
    pub(crate) fn chase(&mut self, index: usize) {
        let (meeting, _) = self.meets_the_ball(index);
        let agent = &mut self.agents[index];
        agent.target = meeting;
        agent.urgency = 1.0;
    }

    /// With a cross in the air, those who can reach it go for it.
    pub(crate) fn attack_the_cross(&mut self, lands_at: Vec2, lands_in: f64) {
        for agent in &mut self.agents {
            if !agent.goalkeeper && agent.at.distance(lands_at) < 9.0 {
                agent.target = lands_at;
                agent.urgency = 1.0;
                agent.thinks_at = self.now + lands_in.max(2.5);
            }
        }
    }
}

fn agent_at<R: Rng>(scene: &Scene<'_, R>, index: usize) -> Vec2 {
    scene.agents[index].at
}
