//! The ball: at someone's feet, rolling, or in the air.

use rand::Rng;

use crate::math::{normal, Vec2};
use crate::movement::top_speed;
use crate::record::{MomentKind, OptionKind};
use crate::sim::{Outcome, Scene, Side, TICK};
use crate::value::on_the_pitch;

/// How much a rolling ball slows, in metres a second squared.
const ROLLING_DRAG: f64 = 2.2;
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
    /// Until when a lofted pass is out of everybody's reach.
    pub overhead_until: f64,
}

impl Ball {
    pub fn held_by(index: usize, at: Vec2) -> Self {
        Self {
            at,
            travel: Travel::Held(index),
            since: 0.0,
            overhead_until: 0.0,
        }
    }

    pub fn carrier(&self) -> Option<usize> {
        match self.travel {
            Travel::Held(index) => Some(index),
            Travel::Rolling { .. } | Travel::InTheAir { .. } => None,
        }
    }
}

/// The speed that has a pass still running when it arrives, 36 km/h or so: a slower one gives the
/// defence time to come across. Over a few metres it is played softer, to be controlled.
pub(crate) fn passing_speed(metres: f64) -> f64 {
    let arrives_at = (5.0 + 0.4 * metres).min(10.0);
    (arrives_at * arrives_at + 2.0 * ROLLING_DRAG * metres)
        .sqrt()
        .min(24.0)
}

/// How hard a player can hit a pass and still have it arrive playable, against `passing_speed`: a
/// firm pass gives the defenders on its way less time.
fn firmness(passing: f64) -> f64 {
    1.0 + 0.3 * passing
}

/// How long a lofted pass over `metres` is on its way.
pub(crate) fn flight_of_a_loft(metres: f64) -> f64 {
    0.6 + metres / 20.0
}

/// The speed of a pass over `metres` to a man who needs `seconds` to get there: hard to his feet,
/// and no harder into space than has the two arrive together.
fn weighted_pass(metres: f64, seconds: f64) -> f64 {
    let together = metres / seconds.max(0.1) + 0.5 * ROLLING_DRAG * seconds;
    // Any softer and it would stop on the way.
    let gets_there = (9.0 + 2.0 * ROLLING_DRAG * metres).sqrt();
    together.clamp(gets_there, passing_speed(metres).max(gets_there))
}

impl<R: Rng> Scene<'_, R> {
    /// How much a kick by this player strays, against an ordinary unpressed one's 1.0.
    pub(crate) fn unsteadiness(&self, index: usize, towards: Vec2) -> f64 {
        let agent = &self.agents[index];
        let pressure = self.felt_pressure(index);
        let nerves = pressure * (0.8 - 1.0 * agent.skills.composure);
        // Kicking across the body or behind it, and with the weaker foot.
        let twisted = (agent.facing.angle_to(towards) - 0.6).max(0.0) * 0.25;
        (1.0 + nerves + twisted + 0.5 * self.weariness(index)) * self.weaker_foot(index, towards)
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

    /// How good he is at this kind of ball. Passing alone finds a man's feet; a ball into space takes
    /// the vision to weigh it, and a long one over the top a clean strike besides, so that a tidy
    /// passer is not yet one who drops it on a team-mate's foot from thirty metres.
    pub(crate) fn technique(&self, index: usize, kind: OptionKind) -> f64 {
        let skills = &self.agents[index].skills;
        match kind {
            OptionKind::ThroughBall => 0.5 * skills.passing + 0.5 * skills.vision,
            OptionKind::LoftedPass | OptionKind::LongKick => {
                0.4 * skills.passing + 0.35 * skills.vision + 0.25 * skills.shooting
            }
            OptionKind::Pass
            | OptionKind::Cross
            | OptionKind::Shoot
            | OptionKind::Dribble
            | OptionKind::Hold => skills.passing,
        }
    }

    /// How much more a ball played first time strays, less for a player who keeps his head.
    fn first_time(&self, index: usize) -> f64 {
        const STILL_COMING_TO_HIM: f64 = 0.35;
        if self.now - self.ball.since < STILL_COMING_TO_HIM {
            1.3 - 0.9 * self.agents[index].skills.composure
        } else {
            1.0
        }
    }

    /// How hard this player hits a pass to `mate` at `to`.
    pub(crate) fn speed_of_a_pass(&self, index: usize, mate: usize, to: Vec2) -> f64 {
        let receiver = &self.agents[mate];
        let seconds = receiver.at.distance(to) / top_speed(receiver);
        weighted_pass(self.ball.at.distance(to), seconds)
            * firmness(self.agents[index].skills.passing)
    }

    pub(crate) fn pass(&mut self, index: usize, mate: usize, to: Vec2, through: bool) {
        let from = self.ball.at;
        let along = to - from;
        let kind = if through {
            OptionKind::ThroughBall
        } else {
            OptionKind::Pass
        };
        let skill = self.technique(index, kind);
        let stray =
            0.075 * (1.0 - 2.1 * skill) * self.unsteadiness(index, along) * self.first_time(index);
        let angle = normal(self.rng) * stray;
        let weight = 1.0 + normal(self.rng) * stray * 1.6;
        let velocity =
            along.unit().rotated(angle) * (self.speed_of_a_pass(index, mate, to) * weight);
        self.note_who_is_offside(index);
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
        // And he moves on himself: pass and go.
        self.agents[index].thinks_at = self.now + 0.2;
        self.catch_out_the_defence(index);
    }

    /// A pass over the men in between. It takes a better foot than one along the ground, and it comes
    /// down harder to control.
    pub(crate) fn loft(&mut self, index: usize, mate: usize, to: Vec2) {
        let along = to - self.ball.at;
        let skill = self.technique(index, OptionKind::LoftedPass);
        // The further the harder, on top of the same angle missing by more.
        let far = 1.0 + (along.length() - 17.0).max(0.0) / 25.0;
        let stray = 0.065
            * far
            * (1.0 - 2.0 * skill)
            * self.unsteadiness(index, along)
            * self.first_time(index);
        let angle = normal(self.rng) * stray;
        let metres = along.length() * (1.0 + normal(self.rng) * stray);
        let seconds = flight_of_a_loft(metres);
        // It lands short of him and runs on: the speed that covers the ground in that time.
        let speed = metres / seconds + 0.5 * ROLLING_DRAG * seconds;
        self.note_who_is_offside(index);
        self.set_travel(Travel::Rolling {
            velocity: along.unit().rotated(angle) * speed,
            passer: Some(index),
            meant_for: Some(mate),
            through: false,
        });
        self.ball.overhead_until = self.now + 0.85 * seconds;
        self.stats.passes += 1;
        self.stats.lofted += 1;
        self.mark_moment(MomentKind::LoftedPass, index);
        let receiver = &mut self.agents[mate];
        receiver.thinks_at = self.now + 0.25 - 0.22 * receiver.skills.teamwork;
        self.agents[index].thinks_at = self.now + 0.2;
        self.catch_out_the_defence(index);
    }

    /// The ball moves faster than a defence does: each defender needs a moment to see where it is
    /// going, less when he reads the game and makes up his mind, more when the passer saw it before anyone else did. It is
    /// what a quick pass is for.
    fn catch_out_the_defence(&mut self, passer: usize) {
        let unexpected = 0.25 * self.agents[passer].skills.vision;
        for index in 0..self.agents.len() {
            if self.agents[index].side != Side::Defence {
                continue;
            }
            let weary = self.weariness(index);
            // A leader sees it for the others, and shouts.
            let told = self.leadership_around(index);
            let agent = &mut self.agents[index];
            let reads_it = 0.15 + unexpected + 0.3 * weary
                - 0.2 * agent.skills.positioning
                - 0.3 * agent.skills.decisions
                - 0.6 * told;
            agent.thinks_at = agent.thinks_at.max(self.now + reads_it.max(0.0));
        }
    }

    pub(crate) fn cross(&mut self, index: usize, to: Vec2) {
        self.cross_as_well_as(self.agents[index].skills.passing, index, to);
    }

    /// A cross by one who is as good at this kind of it as `skill`.
    pub(crate) fn cross_as_well_as(&mut self, skill: f64, index: usize, to: Vec2) {
        let along = to - self.ball.at;
        let stray = along.length() * 0.1 * (1.0 - 1.1 * skill) * self.unsteadiness(index, along);
        let lands_at = to + Vec2::new(normal(self.rng) * stray, normal(self.rng) * stray);
        let lands_in = (lands_at - self.ball.at).length() / CROSS_SPEED;
        self.note_who_is_offside(index);
        self.set_travel(Travel::InTheAir { lands_at, lands_in });
        self.stats.crosses += 1;
        self.mark_moment(MomentKind::Cross, index);
        self.attack_the_cross(lands_at, lands_in);
    }

    /// High and far, for a man to win in the air.
    pub(crate) fn long_kick(&mut self, index: usize, mate: usize, to: Vec2) {
        let along = to - self.ball.at;
        let skill = self.technique(index, OptionKind::LongKick);
        let stray = along.length() * 0.1 * (1.0 - 1.1 * skill) * self.unsteadiness(index, along);
        let lands_at = to + Vec2::new(normal(self.rng) * stray, normal(self.rng) * stray);
        let lands_in = (lands_at - self.ball.at).length() / CROSS_SPEED;
        self.note_who_is_offside(index);
        self.set_travel(Travel::InTheAir { lands_at, lands_in });
        self.stats.long_kicks += 1;
        self.mark_moment(MomentKind::LongKick, index);
        self.attack_the_cross(lands_at, lands_in);
        // The man it is for goes under it however far it strays.
        let forward = &mut self.agents[mate];
        forward.target = lands_at;
        forward.urgency = 1.0;
        forward.thinks_at = self.now + lands_in;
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
        self.ball.overhead_until = self.now;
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
                // The bounce takes the pace off a lofted one.
                let up = self.ball.overhead_until;
                let lands = up > self.ball.since && self.now >= up && self.now - TICK < up;
                let kept = if lands { 0.45 } else { 1.0 };
                let speed = kept * (velocity.length() - ROLLING_DRAG * TICK).max(0.0);
                let slower = velocity.unit() * speed;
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
