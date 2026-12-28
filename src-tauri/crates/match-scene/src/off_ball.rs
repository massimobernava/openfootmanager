//! Attackers without the ball: offering themselves, finding space, running in behind.

use rand::{Rng, RngExt};

use crate::ball::{passing_speed, Travel};
use crate::math::{chance, normal, Vec2};
use crate::shape::ENTRY;
use crate::sim::{Scene, Side};
use crate::value::{freedom, kept_on_the_pitch, lane_open};

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn move_off_the_ball(&mut self, index: usize) {
        let agent = &self.agents[index];
        let reads_again = 0.55 - 0.15 * agent.skills.positioning;
        if let Travel::Rolling { meant_for, .. } = self.ball.travel {
            if meant_for.is_none_or(|mate| mate == index) {
                self.chase(index);
                self.agents[index].thinks_at = self.now + 0.2;
                return;
            }
        }
        // A team player works for the man on the ball each time he looks up; the others watch.
        let works = chance(self.rng, 0.6 + 0.4 * agent.skills.teamwork);
        self.agents[index].thinks_at = self.now + reads_again;
        if !works {
            let agent = &mut self.agents[index];
            // Standing where he is, he is easy to mark.
            agent.target = agent.at;
            agent.urgency = 0.25;
            agent.running_behind = false;
            return;
        }
        if self.goes_in_behind(index) {
            return;
        }
        self.finds_space(index);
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
        let eager = (0.22 + 0.12 * agent.skills.positioning + 0.12 * agent.skills.teamwork)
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
        // The shape moves up with the ball.
        let moved = self.ball.at.x - ENTRY;
        // On the break they go ahead of the ball rather than wait for it, and flat out.
        let breaking = self.hurry() > 0.3;
        let up = if moved > 0.0 {
            0.8 * moved
        } else {
            moved + 14.0 * self.hurry()
        };
        let place = agent.anchor + Vec2::new(up, 0.0);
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
            0.8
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

    /// Holds his run level with the line until the ball is played, more or less exactly.
    fn stay_onside(&mut self, index: usize) {
        let line = self.offside_line();
        let agent = &self.agents[index];
        let misjudges = normal(self.rng) * (0.7 - 0.45 * agent.skills.positioning).max(0.1);
        let speed_ahead = agent.velocity.x.max(0.0) * 0.4;
        let furthest = line - 0.4 + misjudges;
        let agent = &mut self.agents[index];
        if agent.at.x + speed_ahead > furthest {
            agent.target.x = agent.target.x.min(furthest);
            // He bends the run along the line instead of stopping.
            agent.urgency = agent.urgency.min(0.7);
        }
    }

    /// Goes to meet a rolling ball where he can first reach it.
    pub(crate) fn chase(&mut self, index: usize) {
        let agent = &self.agents[index];
        let speed = crate::movement::top_speed(agent);
        let mut meeting = self.ball_in(3.0);
        for step in 1..=12 {
            let seconds = f64::from(step) * 0.25;
            let at = self.ball_in(seconds);
            if agent.at.distance(at) <= speed * seconds {
                meeting = at;
                break;
            }
        }
        let agent = &mut self.agents[index];
        agent.target = meeting;
        agent.urgency = 1.0;
    }

    /// With a cross in the air, those who can reach it go for it.
    pub(crate) fn attack_the_cross(&mut self, lands_at: Vec2) {
        for agent in &mut self.agents {
            if !agent.goalkeeper && agent.at.distance(lands_at) < 9.0 {
                agent.target = lands_at;
                agent.urgency = 1.0;
                agent.thinks_at = self.now + 2.5;
            }
        }
    }
}

fn agent_at<R: Rng>(scene: &Scene<'_, R>, index: usize) -> Vec2 {
    scene.agents[index].at
}
