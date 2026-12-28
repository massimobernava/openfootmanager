//! The scene itself: its state, its clock and how it ends.

use rand::Rng;
use serde::Serialize;

use crate::ball::Ball;
use crate::math::{normal, Vec2};
use crate::model::{Attributes, Foot, Line, Player, Role, Setup, Tactics, GOAL, PITCH_WIDTH};
use crate::record::{Frame, Moment, MomentKind, RecordedPlayer, Recording};
use crate::value::kept_on_the_pitch;

pub(crate) const TICK: f64 = 0.1;
/// An attack that has made nothing of the final third by now has been turned back.
const LONGEST_SCENE: f64 = 25.0;
/// Where the ball enters the scene, metres from the attack's own goal line.
const ENTRY: f64 = 72.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Outcome {
    Goal,
    Saved,
    OffTarget,
    Tackled,
    Intercepted,
    Cleared,
    Corner,
    Offside,
    Foul,
    OutOfPlay,
    /// Time ran out with the ball still kept.
    Recycled,
}

/// What a scene produced, to compare players and settings over many of them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SceneStats {
    pub seconds: f64,
    pub decisions: u32,
    /// Mates the player on the ball could have used, and how many he had noticed.
    pub mates: u32,
    pub mates_seen: u32,
    /// How far the choices fell short of the best option noticed, in chances of a goal.
    pub worth_missed: f64,
    pub passes: u32,
    /// How many of them the passers' own reckoning had arriving.
    pub passes_expected: f64,
    pub passes_received: u32,
    pub through_balls: u32,
    pub through_balls_received: u32,
    pub crosses: u32,
    pub headers_won: u32,
    pub aerial_duels: u32,
    pub tackles_tried: u32,
    pub men_beaten: u32,
    pub miscontrols: u32,
    pub runs: u32,
    pub shots: u32,
    pub on_target: u32,
    pub blocked: u32,
    /// The quality of the chances shot from, before who shot.
    pub chance_quality: f64,
    pub spilled: u32,
    pub energy_used: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneResult {
    pub outcome: Outcome,
    pub stats: SceneStats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Attack,
    Defence,
}

pub(crate) struct Agent {
    pub side: Side,
    pub goalkeeper: bool,
    /// His attributes on `model::skill`'s scale: 0 is a 70.
    pub skills: Attributes,
    pub role: Role,
    pub foot: Foot,
    pub line: Line,
    /// Where his place in the shape would have him as the scene opens.
    pub anchor: Vec2,
    pub at: Vec2,
    pub velocity: Vec2,
    pub facing: Vec2,
    pub target: Vec2,
    /// How hard he is running, 0 to 1.
    pub urgency: f64,
    pub energy: f64,
    pub thinks_at: f64,
    /// Beaten or off balance until then.
    pub recovers_at: f64,
    /// Shielding the ball rather than moving with it.
    pub shielding: bool,
    pub running_behind: bool,
    /// Until when he keeps in mind each player he noticed.
    pub noticed_until: Vec<f64>,
}

pub(crate) struct Scene<'a, R: Rng> {
    pub agents: Vec<Agent>,
    pub ball: Ball,
    pub now: f64,
    pub defence: Tactics,
    pub stats: SceneStats,
    pub rng: &'a mut R,
    pub recording: Option<&'a mut Recording>,
}

/// Plays one attack to its end.
pub fn play(setup: &Setup, rng: &mut impl Rng) -> SceneResult {
    Scene::new(setup, rng, None).run()
}

/// Plays one attack and keeps what the viewer needs. The result is the one `play` gives for the
/// same generator state: recording draws nothing.
pub fn play_recorded(setup: &Setup, rng: &mut impl Rng) -> (SceneResult, Recording) {
    let mut recording = Recording {
        players: recorded_players(setup),
        ..Recording::default()
    };
    let result = Scene::new(setup, rng, Some(&mut recording)).run();
    recording.outcome = Some(result.outcome);
    (result, recording)
}

fn recorded_players(setup: &Setup) -> Vec<RecordedPlayer> {
    let recorded = |player: &Player, side| {
        let mut strengths: Vec<(&'static str, u8)> = crate::lab::ratings(&player.attributes);
        strengths.sort_by_key(|(_, rating)| std::cmp::Reverse(rating.abs_diff(70)));
        strengths.retain(|(_, rating)| rating.abs_diff(70) >= 8);
        strengths.truncate(5);
        RecordedPlayer {
            name: player.name.clone(),
            side,
            role: player.role.name,
            strengths,
        }
    };
    let attackers = setup.attackers.iter().map(|p| recorded(p, "attack"));
    let defenders = setup.defenders.iter().map(|p| recorded(p, "defence"));
    attackers
        .chain(defenders)
        .chain([recorded(&setup.goalkeeper, "goalkeeper")])
        .collect()
}

/// Where a player's place in the shape puts him as the ball enters the final third.
fn anchor(player: &Player, side: Side, tactics: &Tactics) -> Vec2 {
    let centre = PITCH_WIDTH / 2.0;
    match side {
        Side::Attack => {
            let ahead = match player.line {
                Line::Attack => 13.0,
                Line::Midfield => 1.0,
                Line::Defence | Line::Goalkeeper => -9.0,
            };
            let across = player.lane * 25.0 * player.role.width * tactics.width;
            Vec2::new(ENTRY + ahead + player.role.depth, centre + across)
        }
        Side::Defence => {
            let depth = match player.line {
                Line::Goalkeeper => 101.5,
                Line::Defence => 88.0 - tactics.line_height,
                Line::Midfield => 79.0 - tactics.line_height,
                Line::Attack => 68.0,
            };
            Vec2::new(depth, centre + player.lane * 19.0)
        }
    }
}

impl<'a, R: Rng> Scene<'a, R> {
    fn new(setup: &Setup, rng: &'a mut R, recording: Option<&'a mut Recording>) -> Self {
        let count = setup.attackers.len() + setup.defenders.len() + 1;
        let attackers = setup.attackers.iter().map(|p| (p, Side::Attack));
        let defenders = setup.defenders.iter().map(|p| (p, Side::Defence));
        let mut agents = Vec::with_capacity(count);
        for (player, side) in attackers
            .chain(defenders)
            .chain([(&setup.goalkeeper, Side::Defence)])
        {
            let tactics = match side {
                Side::Attack => &setup.attack,
                Side::Defence => &setup.defence,
            };
            let anchor = anchor(player, side, tactics);
            let scatter = if player.line == Line::Goalkeeper {
                0.0
            } else {
                2.0
            };
            let at =
                kept_on_the_pitch(anchor + Vec2::new(normal(rng) * scatter, normal(rng) * scatter));
            let forward = if side == Side::Attack { 1.0 } else { -1.0 };
            agents.push(Agent {
                side,
                goalkeeper: player.line == Line::Goalkeeper,
                skills: player.skills(),
                role: player.role,
                foot: player.foot,
                line: player.line,
                anchor,
                at,
                velocity: Vec2::default(),
                facing: Vec2::new(forward, 0.0),
                target: at,
                urgency: 0.5,
                energy: 0.5 + 0.5 * player.condition / 100.0,
                thinks_at: 0.03 * agents.len() as f64,
                recovers_at: 0.0,
                shielding: false,
                running_behind: false,
                noticed_until: vec![-1.0; count],
            });
        }
        let carrier = setup.carrier.min(setup.attackers.len().saturating_sub(1));
        if let Some(agent) = agents.get_mut(carrier) {
            // He receives where play has reached, not where his place in the shape will take him.
            agent.at.x = agent.at.x.min(ENTRY + 4.0);
            agent.target = agent.at;
        }
        let ball = Ball::held_by(carrier, agents[carrier].at);
        Self {
            agents,
            ball,
            now: 0.0,
            defence: setup.defence,
            stats: SceneStats::default(),
            rng,
            recording,
        }
    }

    fn run(mut self) -> SceneResult {
        let energy_at_start = self.attacking_energy();
        self.record_frame();
        let outcome = loop {
            if let Some(outcome) = self.tick() {
                break outcome;
            }
            if self.now >= LONGEST_SCENE {
                break Outcome::Recycled;
            }
        };
        self.stats.seconds = self.now;
        self.stats.energy_used = energy_at_start - self.attacking_energy();
        SceneResult {
            outcome,
            stats: self.stats,
        }
    }

    fn attacking_energy(&self) -> f64 {
        let attackers = self.agents.iter().filter(|a| a.side == Side::Attack);
        attackers.map(|agent| agent.energy).sum()
    }

    fn tick(&mut self) -> Option<Outcome> {
        self.now += TICK;
        for index in 0..self.agents.len() {
            if self.agents[index].thinks_at <= self.now {
                if let Some(outcome) = self.think(index) {
                    self.record_frame();
                    return Some(outcome);
                }
            }
        }
        self.move_everyone();
        let outcome = self.move_ball().or_else(|| self.contest_ball());
        self.record_frame();
        outcome
    }

    fn think(&mut self, index: usize) -> Option<Outcome> {
        let agent = &self.agents[index];
        if self.ball.carrier() == Some(index) {
            return self.decide_on_the_ball(index);
        }
        match (agent.side, agent.goalkeeper) {
            (Side::Attack, _) => self.move_off_the_ball(index),
            (Side::Defence, true) => self.keep_goal(index),
            (Side::Defence, false) => self.defend(index),
        }
        None
    }

    /// The opponents of the attack, goalkeeper included.
    pub(crate) fn opponents(&self) -> impl Iterator<Item = &Agent> {
        self.agents.iter().filter(|a| a.side == Side::Defence)
    }

    /// Metres from `point` to the nearest defender who is on his feet, the goalkeeper left out.
    pub(crate) fn nearest_defender(&self, point: Vec2) -> f64 {
        self.opponents()
            .filter(|a| !a.goalkeeper && a.recovers_at <= self.now)
            .map(|a| a.at.distance(point))
            .fold(f64::INFINITY, f64::min)
    }

    /// How far up an attacker may stand: level with the second last opponent, or with the ball.
    pub(crate) fn offside_line(&self) -> f64 {
        let (mut last, mut second) = (0.0f64, 0.0f64);
        for opponent in self.opponents() {
            if opponent.at.x > last {
                second = last;
                last = opponent.at.x;
            } else {
                second = second.max(opponent.at.x);
            }
        }
        second.max(self.ball.at.x)
    }

    /// The best leader's hold on the team-mates around him, 0 for an ordinary one.
    pub(crate) fn leadership_around(&self, index: usize) -> f64 {
        let me = &self.agents[index];
        self.agents
            .iter()
            .filter(|a| a.side == me.side && a.at.distance(me.at) < 20.0)
            .map(|a| a.skills.leadership)
            .fold(-0.85, f64::max)
    }

    pub(crate) fn mark_moment(&mut self, kind: MomentKind, player: usize) {
        let time = self.now;
        if let Some(recording) = self.recording.as_deref_mut() {
            recording.moments.push(Moment { time, kind, player });
        }
    }

    pub(crate) fn record_frame(&mut self) {
        let Some(recording) = self.recording.as_deref_mut() else {
            return;
        };
        recording.frames.push(Frame {
            time: self.now,
            ball: self.ball.at,
            carrier: self.ball.carrier(),
            players: self.agents.iter().map(|a| a.at).collect(),
            speeds: self.agents.iter().map(|a| a.velocity.length()).collect(),
        });
    }

    /// The ball's flight to goal: the scene is decided, the viewer still wants to see it.
    pub(crate) fn record_flight(&mut self, to: Vec2, seconds: f64) {
        if self.recording.is_none() {
            return;
        }
        let from = self.ball.at;
        let started = self.now;
        let steps = (seconds / TICK).ceil().max(1.0) as usize;
        for step in 1..=steps {
            self.ball.at = from + (to - from) * (step as f64 / steps as f64);
            self.now += TICK;
            self.record_frame();
        }
        self.now = started;
        self.ball.at = from;
    }
}

/// Where the goalkeeper stands for a ball at `ball`: on its line to the goal, a few metres out.
pub(crate) fn goalkeepers_spot(ball: Vec2) -> Vec2 {
    let out = (1.2 + ball.distance(GOAL) * 0.1).min(4.5);
    GOAL + (ball - GOAL).unit() * out
}
