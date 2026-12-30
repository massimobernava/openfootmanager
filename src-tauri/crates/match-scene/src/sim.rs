//! The scene itself: its state, its clock and how it ends.

use rand::Rng;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ball::Ball;
use crate::discipline::Foul;
use crate::math::{normal, rounded, Vec2};
use crate::model::{
    Attributes, Foot, Line, Opening, Player, Role, Setup, Tactics, GOAL, PITCH_LENGTH,
};
use crate::record::{Frame, Moment, MomentKind, OptionKind, RecordedPlayer, Recording};
use crate::shape::{self, ENTRY};
use crate::value::kept_on_the_pitch;

pub(crate) const TICK: f64 = 0.1;
/// An attack that has made nothing of the final third by now has been turned back.
const LONGEST_SCENE: f64 = 25.0;
/// One that starts from the back has the whole pitch to cover.
const LONGEST_FROM_THE_BACK: f64 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(rename = "SceneOutcome")]
pub enum Outcome {
    Goal,
    Saved,
    OffTarget,
    Tackled,
    Intercepted,
    Cleared,
    /// The goalkeeper has come for it and has it in his hands.
    Claimed,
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
    /// Passes over the top, counted in `passes` as well.
    pub lofted: u32,
    pub lofted_received: u32,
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
    /// The best of them. Over many scenes, their sum.
    pub best_chance: f64,
    pub spilled: u32,
    pub energy_used: f64,
    /// Scenes in which a player had the ball in the final third, and in the penalty area.
    pub reached_final_third: u32,
    pub reached_the_box: u32,
    /// Scenes that ended with the ball given away in the attack's own third.
    pub lost_at_the_back: u32,
    /// Kicks upfield for a header.
    pub long_kicks: u32,
    pub penalties: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneResult {
    pub outcome: Outcome,
    /// The foul it ended with, if it did.
    pub foul: Option<Foul>,
    /// Who cannot go on, by his place in `Setup::everybody`.
    pub hurt: Option<usize>,
    /// Where the ball was at the end.
    pub ended_at: Vec2,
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
    pub own: Attributes,
    /// The same with what the leaders around him add.
    pub skills: Attributes,
    pub role: Role,
    pub foot: Foot,
    pub line: Line,
    /// Metres ahead of his line's ordinary place, by his position and his role.
    pub ahead: f64,
    /// Where his place in the shape would have him as the scene opens.
    pub anchor: Vec2,
    /// The same with the ball at the attack's goalkeeper's feet.
    pub at_the_back: Vec2,
    pub at: Vec2,
    pub velocity: Vec2,
    pub facing: Vec2,
    pub target: Vec2,
    /// How hard he is running, 0 to 1.
    pub urgency: f64,
    pub energy: f64,
    /// His wind, 0 to 1: a sprint takes it, a few seconds at a walk give some back.
    pub breath: f64,
    pub captain: bool,
    pub booked: bool,
    pub injury_risk: f64,
    pub thinks_at: f64,
    /// Beaten or off balance until then.
    pub recovers_at: f64,
    /// Shielding the ball rather than moving with it.
    pub shielding: bool,
    pub running_behind: bool,
    /// Beyond the line when the ball was last played to his side: he may not touch it.
    pub offside: bool,
    /// He has seen that he is beyond the line, and is on his way back.
    pub knows_he_is_offside: bool,
    /// Near enough to the play to think for himself; the others keep the shape.
    pub involved: bool,
    /// Until when he keeps in mind each player he noticed.
    pub noticed_until: Vec<f64>,
    /// What he made of his options when he last weighed them.
    pub impressions: Vec<Impression>,
}

/// How wrong a player on the ball is about one of his options. He does not start from nothing at
/// every look: what seemed a good idea half a second ago still does.
#[derive(Clone, Copy)]
pub(crate) struct Impression {
    pub of: OptionKind,
    pub mate: Option<usize>,
    /// Which of the options of its kind.
    pub nth: usize,
    /// Standard normal, for its worth and for what he adds to it.
    pub error: [f64; 2],
    pub at: f64,
}

pub(crate) struct Scene<'a, R: Rng> {
    pub agents: Vec<Agent>,
    pub ball: Ball,
    pub now: f64,
    /// When the players the play is near are next picked, and how many a side.
    pub looks_again_at: f64,
    pub thinking: usize,
    /// It started short of the final third, with both sides in place.
    pub builds_up: bool,
    /// How far up the back line has been told to be, until the next call.
    pub line_called: Option<f64>,
    pub attack: Tactics,
    pub defence: Tactics,
    pub stats: SceneStats,
    pub foul: Option<Foul>,
    pub hurt: Option<usize>,
    /// The ball in the air is a set piece: his side knows where it was meant to go.
    pub rehearsed: bool,
    pub rng: &'a mut R,
    pub recording: Option<&'a mut Recording>,
    /// Who did what, in order.
    pub moments: Vec<Moment>,
    /// Seconds the recording is behind the scene, which does not wait for a shot to fly.
    pub shown_late: f64,
}

/// Plays one attack to its end.
pub fn play(setup: &Setup, rng: &mut impl Rng) -> SceneResult {
    play_and_tell(setup, rng).0
}

/// Plays one attack and tells who did what in it, for a match report.
pub fn play_and_tell(setup: &Setup, rng: &mut impl Rng) -> (SceneResult, Vec<Moment>) {
    Scene::new(setup, rng, None).run(setup.opening)
}

/// Plays one attack and keeps what the viewer needs. The result is the one `play` gives for the
/// same generator state: recording draws nothing.
pub fn play_recorded(setup: &Setup, rng: &mut impl Rng) -> (SceneResult, Recording) {
    let mut recording = Recording {
        players: recorded_players(setup),
        ..Recording::default()
    };
    let (result, moments) = Scene::new(setup, rng, Some(&mut recording)).run(setup.opening);
    recording.moments = moments;
    recording.outcome = Some(result.outcome);
    (result, recording)
}

fn recorded_players(setup: &Setup) -> Vec<RecordedPlayer> {
    let recorded = |player: &Player, side| {
        let mut strengths: Vec<(&'static str, u8)> = crate::lab::ratings(&player.attributes);
        // An outfield player's hands are nobody's business.
        let in_goal = player.line == Line::Goalkeeper;
        strengths.retain(|(name, _)| in_goal || !matches!(*name, "handling" | "reflexes"));
        strengths.sort_by_key(|(_, rating)| std::cmp::Reverse(rating.abs_diff(70)));
        strengths.retain(|(_, rating)| rating.abs_diff(70) >= 8);
        strengths.truncate(5);
        RecordedPlayer {
            name: player.name.clone(),
            label: player.label.clone(),
            side,
            role: player.role.name,
            captain: player.captain,
            booked: player.booked,
            strengths,
        }
    };
    in_order(setup)
        .map(|(player, side)| {
            let side = match (side, player.line) {
                (_, Line::Goalkeeper) if side == Side::Defence => "goalkeeper",
                (Side::Attack, _) => "attack",
                (Side::Defence, _) => "defence",
            };
            recorded(player, side)
        })
        .collect()
}

impl Agent {
    fn new(
        player: &Player,
        side: Side,
        tactics: &Tactics,
        at: Vec2,
        thinks_at: f64,
        count: usize,
    ) -> Self {
        let forward = if side == Side::Attack { 1.0 } else { -1.0 };
        Self {
            side,
            goalkeeper: player.line == Line::Goalkeeper,
            own: player.skills(),
            skills: player.skills(),
            role: player.role,
            foot: player.foot,
            line: player.line,
            ahead: match side {
                Side::Attack => player.goes_forward(tactics),
                Side::Defence => player.stays_forward(tactics),
            },
            anchor: shape::settled(player, side, tactics),
            at_the_back: shape::with_the_ball_at_the_back(player, side, tactics),
            at,
            velocity: Vec2::default(),
            facing: Vec2::new(forward, 0.0),
            target: at,
            urgency: 0.5,
            energy: 0.8 + 0.2 * player.condition / 100.0,
            breath: (player.breath / 100.0).clamp(0.0, 1.0),
            captain: player.captain,
            booked: player.booked,
            injury_risk: player.injury_risk,
            thinks_at,
            recovers_at: 0.0,
            shielding: false,
            running_behind: false,
            offside: false,
            knows_he_is_offside: false,
            involved: false,
            noticed_until: vec![-1.0; count],
            impressions: Vec::new(),
        }
    }

    /// Whether he goes with a counter-attack: not the defenders, but for one told to go forward, nor
    /// a midfielder told to stay.
    pub fn joins_a_break(&self) -> bool {
        const SENT_FORWARD: f64 = 10.0;
        const HELD_BACK: f64 = -5.0;
        match self.line {
            Line::Goalkeeper => false,
            Line::Defence => self.role.depth >= SENT_FORWARD,
            Line::Midfield => self.role.depth > HELD_BACK,
            Line::Attack => true,
        }
    }

    /// How hard a man of the side without the ball runs back to `place`, if play has gone past him.
    /// The forwards leave it to the others, and stay up for when it is won.
    pub fn gets_back(&self, place: Vec2) -> Option<f64> {
        let left_behind = self.side == Side::Defence && self.at.x < place.x - 4.0;
        let gets_back = match self.line {
            Line::Attack => 0.5,
            Line::Goalkeeper | Line::Defence | Line::Midfield => 0.7 + 0.3 * self.skills.teamwork,
        };
        left_behind.then_some(gets_back)
    }
}

impl Setup {
    /// Everybody on the pitch, in the order results and recordings name them by.
    pub fn everybody(&self) -> impl Iterator<Item = &Player> {
        in_order(self).map(|(player, _)| player)
    }
}

/// Everybody on the pitch in the order of `Scene::agents`: the attackers, their goalkeeper, the
/// defenders and, last, the goalkeeper shot at.
fn in_order(setup: &Setup) -> impl Iterator<Item = (&Player, Side)> {
    let attack = setup.attackers.iter().chain([&setup.attacking_goalkeeper]);
    let defence = setup.defenders.iter().chain([&setup.goalkeeper]);
    attack
        .map(|player| (player, Side::Attack))
        .chain(defence.map(|player| (player, Side::Defence)))
}

fn opening_carrier(setup: &Setup, agents: &[Agent]) -> usize {
    let last = setup.attackers.len().saturating_sub(1);
    match setup.opening {
        Opening::Settled | Opening::Corner { .. } | Opening::FreeKick { .. } | Opening::Penalty => {
            setup.carrier.min(last)
        }
        Opening::Turnover { at } | Opening::InMidfield { at } => (0..=last)
            .min_by(|a, b| {
                let far = |index: usize| agents[index].at.distance(at);
                far(*a).total_cmp(&far(*b))
            })
            .unwrap_or(0),
        // `in_order` puts him after them.
        Opening::FromTheBack => setup.attackers.len(),
    }
}

impl<'a, R: Rng> Scene<'a, R> {
    pub(crate) fn new(setup: &Setup, rng: &'a mut R, recording: Option<&'a mut Recording>) -> Self {
        let count = setup.attackers.len() + setup.defenders.len() + 2;
        let mut agents: Vec<Agent> = Vec::with_capacity(count);
        for (player, side) in in_order(setup) {
            let tactics = match side {
                Side::Attack => &setup.attack,
                Side::Defence => &setup.defence,
            };
            let opens = shape::opening(player, side, tactics, setup.opening);
            let scatter = if player.line == Line::Goalkeeper {
                0.0
            } else {
                2.0
            };
            let at =
                kept_on_the_pitch(opens + Vec2::new(normal(rng) * scatter, normal(rng) * scatter));
            let thinks_at = 0.03 * (agents.len() % 13) as f64;
            agents.push(Agent::new(player, side, tactics, at, thinks_at, count));
        }
        let carrier = opening_carrier(setup, &agents);
        let ball = Ball::held_by(carrier, agents[carrier].at);
        let mut scene = Self {
            agents,
            ball,
            now: 0.0,
            looks_again_at: 0.0,
            thinking: setup.thinking,
            builds_up: matches!(
                setup.opening,
                Opening::FromTheBack | Opening::InMidfield { .. }
            ),
            line_called: None,
            attack: setup.attack,
            defence: setup.defence,
            stats: SceneStats::default(),
            foul: None,
            hurt: None,
            rehearsed: false,
            rng,
            recording,
            moments: Vec::new(),
            shown_late: 0.0,
        };
        if setup.opening.is_a_set_piece() {
            scene.line_up(setup.opening, carrier);
        } else {
            scene.open(setup.opening, carrier);
            scene.start_onside();
        }
        scene
    }

    /// Puts the player on the ball where it is, and after a turnover catches the other side going
    /// the wrong way.
    fn open(&mut self, opening: Opening, carrier: usize) {
        match opening {
            Opening::Settled => {
                // He receives where play has reached, not where his place in the shape will take him.
                let agent = &mut self.agents[carrier];
                agent.at.x = agent.at.x.min(ENTRY + 4.0);
            }
            Opening::Turnover { at } => {
                self.agents[carrier].at = at;
                for agent in self.agents.iter_mut().filter(|a| a.side == Side::Defence) {
                    if !agent.goalkeeper {
                        agent.velocity = Vec2::new(-2.0, 0.0);
                        // How soon he sees that it is lost.
                        agent.thinks_at += 0.9 - 0.7 * agent.skills.decisions;
                    }
                }
            }
            Opening::FromTheBack
            | Opening::Corner { .. }
            | Opening::FreeKick { .. }
            | Opening::Penalty => {}
            Opening::InMidfield { at } => self.agents[carrier].at = at,
        }
        self.agents[carrier].target = self.agents[carrier].at;
        self.ball.at = self.agents[carrier].at;
        self.find_who_is_involved();
    }

    fn run(mut self, opening: Opening) -> (SceneResult, Vec<Moment>) {
        let energy_at_start = self.attacking_energy();
        let longest = if self.builds_up {
            LONGEST_FROM_THE_BACK
        } else {
            LONGEST_SCENE
        };
        self.record_frame();
        let mut ended = if opening.is_a_set_piece() {
            self.wait_for_the_kick();
            self.take_the_kick(opening)
        } else {
            None
        };
        let outcome = loop {
            if let Some(outcome) = ended {
                break outcome;
            }
            ended = self.tick();
            if ended.is_none() && self.now >= longest {
                break Outcome::Recycled;
            }
        };
        self.stats.seconds = self.now;
        let gave_it_away = matches!(
            outcome,
            Outcome::Tackled | Outcome::Intercepted | Outcome::Cleared
        );
        self.stats.lost_at_the_back =
            u32::from(gave_it_away && self.ball.at.x < PITCH_LENGTH / 3.0);
        self.stats.energy_used = energy_at_start - self.attacking_energy();
        self.somebody_pulls_up();
        let result = SceneResult {
            outcome,
            foul: self.foul,
            hurt: self.hurt,
            ended_at: self.ball.at,
            stats: self.stats,
        };
        (result, self.moments)
    }

    fn attacking_energy(&self) -> f64 {
        let attackers = self.agents.iter().filter(|a| a.side == Side::Attack);
        attackers.map(|agent| agent.energy).sum()
    }

    pub(crate) fn tick(&mut self) -> Option<Outcome> {
        self.now += TICK;
        self.find_who_is_involved();
        for index in 0..self.agents.len() {
            if self.agents[index].thinks_at <= self.now {
                if let Some(outcome) = self.think(index) {
                    self.record_the_end(outcome);
                    return Some(outcome);
                }
            }
        }
        self.move_everyone();
        let outcome = self.move_ball().or_else(|| self.contest_ball());
        self.note_how_far_it_got();
        match outcome {
            Some(outcome) => self.record_the_end(outcome),
            None => self.record_frame(),
        }
        outcome
    }

    fn note_how_far_it_got(&mut self) {
        if self.ball.carrier().is_none() {
            return;
        }
        let at = self.ball.at;
        if at.x > PITCH_LENGTH * 2.0 / 3.0 {
            self.stats.reached_final_third = 1;
        }
        if at.x > PITCH_LENGTH - 16.5 && (at.y - GOAL.y).abs() < 20.15 {
            self.stats.reached_the_box = 1;
        }
    }

    fn think(&mut self, index: usize) -> Option<Outcome> {
        let agent = &self.agents[index];
        if self.ball.carrier() == Some(index) {
            return self.decide_on_the_ball(index);
        }
        let keeps_goal = agent.goalkeeper && agent.side == Side::Defence;
        if !agent.involved && !keeps_goal {
            self.keep_shape(index);
            return None;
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

    /// How much a player's head has gone with his legs, 0 to 1: short of breath after a run or two,
    /// and worn down by the match. He sees less, judges worse and kicks less cleanly. Being well led
    /// keeps him at it.
    pub(crate) fn weariness(&self, index: usize) -> f64 {
        let agent = &self.agents[index];
        let spent = 0.65 * (1.0 - agent.breath) + 0.6 * (1.0 - agent.energy);
        (spent * (1.0 - 0.4 * self.leadership_around(index))).clamp(0.0, 1.0)
    }

    pub(crate) fn mark_moment(&mut self, kind: MomentKind, player: usize) {
        let time = self.now + self.shown_late;
        self.moments.push(Moment {
            time,
            kind,
            player,
            likely: None,
        });
    }

    /// How likely what was marked last was to come off.
    pub(crate) fn was_likely(&mut self, likely: f64) {
        if let Some(moment) = self.moments.last_mut() {
            moment.likely = Some(likely);
        }
    }

    pub(crate) fn record_frame(&mut self) {
        self.record_ball(self.ball.carrier().is_none());
    }

    /// A shot's flight has already shown where the ball went; one more picture would have it back at
    /// the foot of whoever took it.
    fn record_the_end(&mut self, outcome: Outcome) {
        if !matches!(outcome, Outcome::Goal | Outcome::OffTarget) {
            self.record_frame();
        }
    }

    fn record_ball(&mut self, in_flight: bool) {
        if self.recording.is_none() {
            return;
        }
        let line = self.offside_line();
        let Some(recording) = self.recording.as_deref_mut() else {
            return;
        };
        recording.frames.push(Frame {
            time: rounded(self.now + self.shown_late),
            ball: self.ball.at.rounded(),
            carrier: self.ball.carrier(),
            players: self.agents.iter().map(|a| a.at.rounded()).collect(),
            speeds: self
                .agents
                .iter()
                .map(|a| rounded(a.velocity.length()))
                .collect(),
            breath: self.agents.iter().map(|a| rounded(a.breath)).collect(),
            involved: self.agents.iter().map(|a| a.involved).collect(),
            offside_line: rounded(line),
            offside: (0..self.agents.len())
                .filter(|index| in_flight && self.agents[*index].offside)
                .collect(),
        });
    }

    /// A second for whoever watches to see how they have lined up.
    fn wait_for_the_kick(&mut self) {
        for _ in 0..10 {
            self.shown_late += TICK;
            self.record_frame();
        }
    }

    /// The ball's flight to goal: the shot is decided, the viewer still wants to see it.
    /// `dive` is the goalkeeper going for it, and how far he gets.
    pub(crate) fn record_flight(&mut self, to: Vec2, seconds: f64, dive: Option<(usize, Vec2)>) {
        if self.recording.is_none() {
            return;
        }
        let from = self.ball.at;
        let stood = dive.map(|(keeper, _)| self.agents[keeper].at);
        let steps = (seconds / TICK).ceil().max(1.0) as usize;
        for step in 1..=steps {
            let gone = step as f64 / steps as f64;
            self.ball.at = from + (to - from) * gone;
            if let (Some((keeper, reaches)), Some(stood)) = (dive, stood) {
                self.agents[keeper].at = stood + (reaches - stood) * gone;
            }
            self.shown_late += TICK;
            self.record_ball(true);
        }
        self.ball.at = from;
        if let (Some((keeper, _)), Some(stood)) = (dive, stood) {
            self.agents[keeper].at = stood;
        }
    }
}

/// Where the goalkeeper stands for a ball at `ball`: on its line to the goal, a few metres out.
pub(crate) fn goalkeepers_spot(ball: Vec2) -> Vec2 {
    let out = (1.2 + ball.distance(GOAL) * 0.1).min(4.5);
    GOAL + (ball - GOAL).unit() * out
}
