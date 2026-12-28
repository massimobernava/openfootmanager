//! The ball: at someone's feet, rolling, or in the air.

use rand::Rng;

use crate::math::{normal, Vec2};
use crate::record::MomentKind;
use crate::sim::{Outcome, Scene, Side, TICK};
use crate::value::on_the_pitch;

/// How much a rolling ball slows, in metres a second squared.
const ROLLING_DRAG: f64 = 3.0;
const CROSS_SPEED: f64 = 17.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Travel {
    Held(usize),
    /// `passer` cannot be the one to pick it up again until he has let it go.
    Rolling {
        velocity: Vec2,
        passer: Option<usize>,
        meant_for: Option<usize>,
        through: bool,
    },
    InTheAir {
        lands_at: Vec2,
        lands_in: f64,
    },
}

pub(crate) struct Ball {
    pub at: Vec2,
    pub travel: Travel,
    /// When the present travel began.
    pub since: f64,
}

impl Ball {
    pub fn held_by(index: usize, at: Vec2) -> Self {
        Self {
            at,
            travel: Travel::Held(index),
            since: 0.0,
        }
    }

    pub fn carrier(&self) -> Option<usize> {
        match self.travel {
            Travel::Held(index) => Some(index),
            Travel::Rolling { .. } | Travel::InTheAir { .. } => None,
        }
    }
}

/// The speed that has a pass still moving at a comfortable pace when it arrives.
pub(crate) fn passing_speed(metres: f64) -> f64 {
    (25.0 + 2.0 * ROLLING_DRAG * metres).sqrt().clamp(8.0, 21.0)
}

/// How hard a player can hit a pass and still have it arrive playable, against `passing_speed`: a
/// firm pass gives the defenders on its way less time.
pub(crate) fn firmness(passing: f64) -> f64 {
    1.0 + 0.4 * passing
}

impl<R: Rng> Scene<'_, R> {
    /// How much a kick by this player strays, against an ordinary unpressed one's 1.0.
    pub(crate) fn unsteadiness(&self, index: usize, towards: Vec2) -> f64 {
        let agent = &self.agents[index];
        let pressure = self.felt_pressure(index);
        let nerves = pressure * (0.8 - 1.0 * agent.skills.composure);
        // Kicking across the body or behind it, and with the weaker foot.
        let twisted = (agent.facing.angle_to(towards) - 0.6).max(0.0) * 0.25;
        (1.0 + nerves + twisted) * self.weaker_foot(index, towards)
    }

    /// 1.0 on his better foot, more when the side the ball goes to asks for the other.
    fn weaker_foot(&self, index: usize, towards: Vec2) -> f64 {
        use crate::model::Foot;
        let agent = &self.agents[index];
        // Positive to the right of a player facing the way he does (y grows to the attack's right).
        let side = agent.facing.x * towards.unit().y - agent.facing.y * towards.unit().x;
        match agent.foot {
            Foot::Right if side > 0.5 => 1.2,
            Foot::Left if side < -0.5 => 1.2,
            Foot::Right | Foot::Left | Foot::Both => 1.0,
        }
    }

    pub(crate) fn pass(&mut self, index: usize, mate: usize, to: Vec2, through: bool) {
        let from = self.ball.at;
        let along = to - from;
        let skill = self.agents[index].skills.passing;
        let stray = 0.065 * (1.0 - 1.9 * skill) * self.unsteadiness(index, along);
        let angle = normal(self.rng) * stray;
        let weight = 1.0 + normal(self.rng) * stray * 1.6;
        let velocity = along.unit().rotated(angle)
            * (passing_speed(along.length()) * firmness(skill) * weight);
        self.set_travel(Travel::Rolling {
            velocity,
            passer: Some(index),
            meant_for: Some(mate),
            through,
        });
        self.stats.passes += 1;
        self.stats.through_balls += u32::from(through);
        self.mark_moment(
            if through {
                MomentKind::ThroughBall
            } else {
                MomentKind::Pass
            },
            index,
        );
        // The man it is meant for goes to it, as soon as he has understood it is for him: at once
        // between players who play for each other, late for one who was not expecting it.
        let receiver = &mut self.agents[mate];
        receiver.thinks_at = self.now + 0.25 - 0.22 * receiver.skills.teamwork;
        self.agents[index].thinks_at = self.now + 0.4;
        self.catch_out_the_defence(index);
    }

    /// The ball moves faster than a defence does: each defender needs a moment to see where it is
    /// going, less when he reads the game, more when the passer saw it before anyone else did. It is
    /// what a quick pass is for.
    fn catch_out_the_defence(&mut self, passer: usize) {
        let now = self.now;
        let unexpected = 0.6 * self.agents[passer].skills.vision;
        for agent in self.agents.iter_mut().filter(|a| a.side == Side::Defence) {
            let reads_it = (0.3 + unexpected - 0.3 * agent.skills.positioning).max(0.0);
            agent.thinks_at = agent.thinks_at.max(now + reads_it);
        }
    }

    pub(crate) fn cross(&mut self, index: usize, to: Vec2) {
        let along = to - self.ball.at;
        let skill = self.agents[index].skills.passing;
        let stray = along.length() * 0.1 * (1.0 - 1.1 * skill) * self.unsteadiness(index, along);
        let lands_at = to + Vec2::new(normal(self.rng) * stray, normal(self.rng) * stray);
        self.set_travel(Travel::InTheAir {
            lands_at,
            lands_in: (lands_at - self.ball.at).length() / CROSS_SPEED,
        });
        self.stats.crosses += 1;
        self.mark_moment(MomentKind::Cross, index);
        self.attack_the_cross(lands_at);
    }

    /// A ball nobody has: spilled, blocked or knocked too far ahead.
    pub(crate) fn let_loose(&mut self, towards: Vec2, speed: f64) {
        let velocity = towards.unit() * speed;
        self.set_travel(Travel::Rolling {
            velocity,
            passer: None,
            meant_for: None,
            through: false,
        });
        for agent in &mut self.agents {
            agent.thinks_at = agent.thinks_at.min(self.now + 0.25);
        }
    }

    pub(crate) fn set_travel(&mut self, travel: Travel) {
        self.ball.travel = travel;
        self.ball.since = self.now;
    }

    /// Where a rolling ball will be, or a held one is.
    pub(crate) fn ball_in(&self, seconds: f64) -> Vec2 {
        match self.ball.travel {
            Travel::Held(index) => self.ball.at + self.agents[index].velocity * seconds,
            Travel::Rolling { velocity, .. } => {
                let speed = velocity.length();
                let rolls_for = seconds.min(speed / ROLLING_DRAG);
                let metres = speed * rolls_for - 0.5 * ROLLING_DRAG * rolls_for * rolls_for;
                self.ball.at + velocity.unit() * metres
            }
            Travel::InTheAir { lands_at, .. } => lands_at,
        }
    }

    pub(crate) fn move_ball(&mut self) -> Option<Outcome> {
        match self.ball.travel {
            Travel::Held(index) => {
                let agent = &self.agents[index];
                // The faster he goes the further ahead he knocks it; a dribbler keeps it closer.
                let ahead = 0.4 + agent.velocity.length() * (0.11 - 0.035 * agent.skills.dribbling);
                self.ball.at = agent.at + agent.facing * ahead;
                None
            }
            Travel::Rolling {
                velocity,
                passer,
                meant_for,
                through,
            } => {
                self.ball.at = self.ball_in(TICK);
                let slower = velocity.unit() * (velocity.length() - ROLLING_DRAG * TICK).max(0.0);
                self.ball.travel = Travel::Rolling {
                    velocity: slower,
                    passer,
                    meant_for,
                    through,
                };
                (!on_the_pitch(self.ball.at)).then_some(Outcome::OutOfPlay)
            }
            Travel::InTheAir { lands_at, lands_in } => {
                let left = lands_in - TICK;
                if left > 0.0 {
                    let share = TICK / lands_in;
                    self.ball.at = self.ball.at + (lands_at - self.ball.at) * share;
                    self.ball.travel = Travel::InTheAir {
                        lands_at,
                        lands_in: left,
                    };
                    return None;
                }
                self.ball.at = lands_at;
                if on_the_pitch(lands_at) {
                    self.contest_the_cross()
                } else {
                    Some(Outcome::OutOfPlay)
                }
            }
        }
    }
}
