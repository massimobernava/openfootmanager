//! The player on the ball: what he notices, what he makes of it, what he does.

use rand::Rng;

use crate::ball::flight_of_a_loft;
use crate::math::{chance, logistic, normal, Vec2};
use crate::model::{Line, GOAL, PITCH_LENGTH, PITCH_WIDTH};
use crate::movement::{top_speed, OPEN_ROAD};
use crate::record::{Choice, Considered, OptionKind};
use crate::shape::ENTRY;
use crate::sim::{Agent, Impression, Outcome, Scene, Side};
use crate::value::{freedom, kept_on_the_pitch, lane_open, pressure, shot_quality, threat};

/// What losing the ball costs, in the same unit as `threat`.
const COST_OF_LOSING_IT: f64 = 0.03;
/// Metres from goal within which a shot is an option at all.
const SHOOTING_RANGE: f64 = 35.0;
/// What an open field ahead adds to a position, at most.
const OPEN_FIELD: f64 = 0.12;
/// How often an ordinary player alone with the goalkeeper scores.
const ONE_ON_ONE: f64 = 0.4;
/// The share of a clear run on goal that goes with each second it still takes.
const LOST_ON_THE_WAY: f64 = 0.1;
/// How much less the ball is worth in front of one's own goal than at the halfway line.
const STILL_TO_COME: f64 = 0.008;
/// Metres from his line a goalkeeper takes the ball at his feet.
const AS_FAR_AS_A_KEEPER_GOES: f64 = 13.0;
/// How often, against an attack that brings the ball there, the other side makes the most of being
/// given it.
const THEY_PUNISH_IT: f64 = 0.7;

#[derive(Clone, Copy)]
pub(crate) struct Play {
    kind: OptionKind,
    pub at: Vec2,
    mate: Option<usize>,
    pub worth: f64,
    /// The same going by whom he takes to be onside, before he misjudges anything else.
    seems: f64,
    /// The chance the ball is still the attack's after it, for a pass.
    arrives: f64,
}

impl Play {
    fn new(kind: OptionKind, at: Vec2, worth: f64) -> Self {
        Self {
            kind,
            at,
            mate: None,
            worth,
            seems: worth,
            arrives: 1.0,
        }
    }

    pub(crate) fn to(mate: usize, kind: OptionKind, at: Vec2, worth: f64, arrives: f64) -> Self {
        Self {
            mate: Some(mate),
            arrives,
            ..Self::new(kind, at, worth)
        }
    }
}

impl<R: Rng> Scene<'_, R> {
    /// How pressed a player feels: the nearest opponent, eased by a leader close by.
    pub(crate) fn felt_pressure(&self, index: usize) -> f64 {
        let nearest = self.nearest_defender(self.agents[index].at);
        (pressure(nearest) * (1.0 - 0.35 * self.leadership_around(index))).clamp(0.0, 1.0)
    }

    pub(crate) fn decide_on_the_ball(&mut self, index: usize) -> Option<Outcome> {
        self.stats.decisions += 1;
        self.look_around(index);
        let mut seen = vec![self.shielding(index)];
        if self.ball.at.distance(GOAL) < SHOOTING_RANGE {
            seen.push(self.shooting(index));
        }
        self.add_dribbles(index, &mut seen);
        self.add_long_kick(index, &mut seen);
        let mut unseen = Vec::new();
        for mate in 0..self.agents.len() {
            if mate == index || !self.is_a_mate_in_play(mate) {
                continue;
            }
            self.stats.mates += 1;
            let noticed = self.agents[index].noticed_until[mate] >= self.now;
            self.stats.mates_seen += u32::from(noticed);
            let plays = if noticed { &mut seen } else { &mut unseen };
            let already = plays.len();
            self.add_passes(index, mate, plays);
            let offside = self.is_beyond_the_line(mate);
            let looks_offside = self.takes_him_for_offside(index, mate);
            let whistled = -self.cost_of_losing_it(self.agents[mate].at);
            for play in &mut plays[already..] {
                if looks_offside {
                    play.seems = whistled;
                }
                if offside {
                    play.worth = whistled;
                }
            }
        }
        let judged = self.judge_them(index, &seen);
        let chosen = (0..seen.len()).fold(0, |best, option| {
            if judged[option] > judged[best] {
                option
            } else {
                best
            }
        });
        let best = seen.iter().map(|play| play.worth);
        self.stats.worth_missed += best.fold(0.0, f64::max) - seen[chosen].worth;
        self.record_choice(index, &seen, &unseen, &judged, chosen);
        self.carry_out(index, seen[chosen])
    }

    /// Notices some of the team-mates: near ones and those in front of him easily, the far and the
    /// wide only with vision, and fewer of them with an opponent on him.
    fn look_around(&mut self, index: usize) {
        let pressure = self.felt_pressure(index);
        let weary = self.weariness(index);
        for mate in 0..self.agents.len() {
            if mate == index || !self.is_a_mate_in_play(mate) {
                continue;
            }
            let me = &self.agents[index];
            let to_mate = self.agents[mate].at - me.at;
            // A team player shows himself and calls for it.
            let calls = self.agents[mate].skills.teamwork;
            let range = 24.0 + 22.0 * me.skills.vision + 14.0 * calls;
            // Wider than where he runs: he looks over his shoulder.
            let field = 1.75 + 0.5 * me.skills.vision + 0.4 * calls;
            let distracted = pressure * (0.35 - 0.35 * me.skills.composure);
            let notices = logistic((range - to_mate.length()) / 4.0)
                * logistic((field - me.facing.angle_to(to_mate)) * 4.0)
                * (1.0 - distracted)
                * (1.0 - 0.4 * weary);
            let remembers = 1.0 + 0.6 * me.skills.vision;
            if chance(self.rng, notices) {
                self.agents[index].noticed_until[mate] = self.now + remembers;
            }
        }
    }

    fn is_a_mate_in_play(&self, index: usize) -> bool {
        let agent = &self.agents[index];
        agent.side == Side::Attack && agent.involved
    }

    /// What having the ball at `at` is worth, open field included: with few opponents left between
    /// the ball and the goal an attack is worth finishing now, however far away it is.
    pub(crate) fn prospect(&self, at: Vec2) -> f64 {
        let away = at.distance(GOAL);
        let to_beat = self
            .opponents()
            .filter(|a| !a.goalkeeper && a.at.distance(GOAL) < away + 1.0)
            .count();
        let open_field = (1.0 - to_beat as f64 / 7.0).max(0.0);
        // Near the goal `threat` says it all.
        let far_enough = ((away - 18.0) / 22.0).clamp(0.0, 1.0);
        let near_enough = 1.0 - away / (1.15 * PITCH_LENGTH);
        // In his own half a yard gained is worth little, but it is what there is to gain.
        let still_to_come = STILL_TO_COME * (1.0 - at.x / (PITCH_LENGTH / 2.0)).max(0.0);
        threat(at) + OPEN_FIELD * open_field * far_enough * near_enough - still_to_come
    }

    /// What having the ball at `at` is worth to this player: the ground and the room he has there or,
    /// with nobody left to beat, the goal itself, however far off it still is.
    ///
    /// It takes `seconds` for the ball to be there, and the defenders do not stand and wait.
    fn worth_to(&self, index: usize, at: Vec2, nearest: f64, seconds: f64) -> f64 {
        let in_play = self.prospect(at) * freedom(nearest);
        in_play
            .max(self.beats_the_keeper(index) * self.clear_run(index, at, seconds))
            .max(self.cross_from(index, at) * freedom(nearest))
    }

    /// How often this player scores alone with the goalkeeper: his team-mates know who finishes.
    fn beats_the_keeper(&self, index: usize) -> f64 {
        let skills = &self.agents[index].skills;
        ONE_ON_ONE * (1.0 + 0.75 * skills.shooting + 0.4 * skills.composure).max(0.2)
    }

    /// What having it out wide at `at` is worth for the ball that can be put in from there: what makes
    /// a full-back who has come up worth finding, though he is as far from goal as the man who has it.
    fn cross_from(&self, index: usize, at: Vec2) -> f64 {
        /// Seconds until he has it under control and looks up.
        const LOOKS_UP: f64 = 1.0;
        if !is_out_wide(at) || at.x < 76.0 {
            return 0.0;
        }
        let mates = self.agents.iter().enumerate();
        mates
            .filter(|(mate, a)| *mate != index && a.side == Side::Attack && !a.goalkeeper)
            .map(|(_, a)| kept_on_the_pitch(a.at + a.velocity * LOOKS_UP))
            .filter(|there| there.x > 85.0 && !is_out_wide(*there))
            .map(|there| self.cross_to(there).1)
            .fold(0.0, f64::max)
    }

    /// The chance a cross to `at` is won, and what it is worth.
    fn cross_to(&self, at: Vec2) -> (f64, f64) {
        let wins = 0.3 + 0.25 * (self.nearest_defender(at) / 4.0).min(1.0);
        (wins, wins * shot_quality(at) * 0.4)
    }

    /// The chance that, with the ball at `at`, he gets to within ten metres of goal before anybody
    /// but the goalkeeper can stop him. The longer the way there the less of it is left, even with
    /// nobody in sight: were it not so, a man alone would as soon wander off to the corner flag.
    fn clear_run(&self, index: usize, at: Vec2, seconds: f64) -> f64 {
        let in_front_of_goal = GOAL - Vec2::new(10.0, 0.0);
        if at.x < 50.0 {
            return 0.0;
        }
        let speed = top_speed(&self.agents[index]) * OPEN_ROAD;
        let mine = seconds + at.distance(in_front_of_goal) / speed;
        self.opponents()
            .filter(|a| !a.goalkeeper && a.recovers_at <= self.now)
            .map(|a| {
                let theirs = 0.2 + (a.at.distance(in_front_of_goal) - 1.0).max(0.0) / 7.6;
                logistic((theirs - mine) * 3.0)
            })
            .fold((-LOST_ON_THE_WAY * mine).exp(), f64::min)
    }

    /// How much is at stake where the ball is, against the final third's 1.0. Losing the ball and
    /// misjudging an option are both measured in it, so that far from goal, where every option is
    /// worth little, neither drowns the difference between them.
    fn stakes(&self) -> f64 {
        (self.prospect(self.ball.at) / 0.035).clamp(0.5, 1.0)
    }

    /// What giving the ball away at `at` costs: the attack, and near one's own goal the chance it
    /// hands to the others.
    fn cost_of_losing_it(&self, at: Vec2) -> f64 {
        let theirs = Vec2::new(PITCH_LENGTH - at.x, at.y);
        // Short of the final third there is always somebody to give it back to, and nothing yet worth
        // risking the ball for.
        let nothing_on = if self.builds_up && self.ball.at.x < ENTRY {
            3.0
        } else {
            1.0
        };
        self.attack.careful
            * nothing_on
            * (COST_OF_LOSING_IT * self.stakes()).max(THEY_PUNISH_IT * threat(theirs))
    }

    /// The share of the other side caught behind the ball, 0 to 1: how much there is to lose by
    /// waiting.
    pub(crate) fn hurry(&self) -> f64 {
        let ball = self.ball.at.x;
        let caught = self.opponents().filter(|a| a.at.x < ball - 2.0).count();
        (caught as f64 / 6.0).min(1.0)
    }

    fn shooting(&self, index: usize) -> Play {
        let agent = &self.agents[index];
        let pressure = self.felt_pressure(index);
        let blocked = self.shot_blockers(self.ball.at).count() as f64;
        let worth = shot_quality(self.ball.at)
            * (1.0 + 0.6 * agent.skills.shooting)
            * (1.25 - 0.4 * pressure)
            * 0.72f64.powf(blocked)
            // A shot gives the ball away as well, if less dangerously than a tackle does.
            - 0.5 * self.cost_of_losing_it(self.ball.at);
        Play::new(OptionKind::Shoot, GOAL, worth)
    }

    fn shielding(&self, index: usize) -> Play {
        let agent = &self.agents[index];
        let near = self.nearest_defender(agent.at);
        // With nobody about there is nobody to take it.
        let alone = 0.11 * ((near - 6.0) / 8.0).clamp(0.0, 1.0);
        let keeps =
            (0.88 + alone - 0.22 * pressure(near) + 0.08 * agent.skills.strength).min(0.995);
        let worth = keeps * self.prospect(agent.at) * freedom(near) * (1.0 - 0.5 * self.hurry())
            - (1.0 - keeps) * self.cost_of_losing_it(agent.at);
        Play::new(OptionKind::Hold, agent.at, worth)
    }

    /// Carrying it a few metres, one way or another: can he be there before the nearest defender?
    fn add_dribbles(&self, index: usize, plays: &mut Vec<Play>) {
        let agent = &self.agents[index];
        let speed = top_speed(agent) * self.pace_on_the_ball(index);
        // With nobody near he looks further ahead,
        // but not past where he means to shoot from.
        let to_shoot = (agent.at.distance(GOAL) - 9.0).max(5.0);
        let stride = (0.6 * self.nearest_defender(agent.at))
            .clamp(5.0, 12.0)
            .min(to_shoot);
        let keeper = self.goalkeeper();
        // A settled attack has a few opponents behind the ball too, and time.
        let hurry = ((self.hurry() - 0.4) / 0.6).max(0.0);
        let upfield = Vec2::new(1.0, 0.0);
        let turned = [-1.6, -0.9, -0.4, 0.0, 0.4, 0.9, 1.6].map(|turn| upfield.rotated(turn));
        for towards in turned.into_iter().chain([(GOAL - agent.at).unit()]) {
            let at = kept_on_the_pitch(agent.at + towards * stride);
            if agent.goalkeeper && at.x > AS_FAR_AS_A_KEEPER_GOES {
                continue;
            }
            // Turning away from where he faces takes time, less for an agile player.
            let turning = agent.facing.angle_to(towards) * (0.22 - 0.05 * agent.skills.agility);
            let my_time = turning + agent.at.distance(at) / speed;
            // The goalkeeper does not come out to race him: he is a risk only to who runs into him.
            let round_him = if self.agents[keeper].at.distance(at) < 3.0 {
                0.6
            } else {
                1.0
            };
            let keeps = self
                .opponents()
                .filter(|a| a.recovers_at <= self.now && !a.goalkeeper)
                .map(|a| {
                    let theirs = 0.2 + (a.at.distance(at) - 0.8).max(0.0) / 7.0;
                    logistic((theirs - my_time) * 3.0 + 0.7 + 0.1 * agent.skills.dribbling)
                })
                .fold(round_him, f64::min);
            // On the break, ground not made is an advantage lost.
            let gained = (agent.at.distance(GOAL) - at.distance(GOAL)) / stride;
            let in_time = 1.0 - 0.45 * hurry * (1.0 - gained).clamp(0.0, 1.0);
            let worth = keeps
                * self.worth_to(index, at, self.nearest_defender(at).max(2.5), my_time)
                * in_time
                - (1.0 - keeps) * self.cost_of_losing_it(at);
            plays.push(Play::new(OptionKind::Dribble, at, worth));
        }
    }

    /// The passes to one mate: to feet, ahead of his run if the passer reads that far, and a cross.
    fn add_passes(&self, index: usize, mate: usize, plays: &mut Vec<Play>) {
        let receiver = &self.agents[mate];
        // How far ahead of the play he thinks. A passer without it plays behind a man who runs.
        let reads = (1.25 + 0.9 * self.agents[index].skills.vision).max(0.0);
        let run = self.run_of(mate);
        let flight = self.flight_to(receiver.at, run);
        for further in [0.0, 0.5, 1.0] {
            if further > 0.0 && (0.6 * further > reads - 0.8 || run.length() < 3.0) {
                break;
            }
            let at = kept_on_the_pitch(receiver.at + run * (flight.min(reads) + further));
            let distance = self.ball.at.distance(at);
            if distance < 4.0 {
                continue;
            }
            let speed = self.speed_of_a_pass(index, mate, at);
            // Where it is cut out, more or less.
            let halfway = (self.ball.at + at) * 0.5;
            let arrives = lane_open(self.ball.at, at, speed, self.opponents().map(|a| a.at))
                * self.first_to(mate, at);
            let kind = if further > 0.0 {
                OptionKind::ThroughBall
            } else {
                OptionKind::Pass
            };
            // A ball he runs on to costs him no time; one to his feet he has to bring under control.
            let settles = if further > 0.0 { 0.0 } else { 0.3 };
            let there = distance / speed + settles;
            let worth = arrives * self.worth_to(mate, at, self.nearest_defender(at), there)
                - (1.0 - arrives) * self.cost_of_losing_it(halfway);
            plays.push(Play::to(mate, kind, at, worth, arrives));
        }
        self.add_loft(index, mate, plays);
        self.add_cross(mate, plays);
    }

    /// Over whoever stands between them: what matters is who can be where it comes down.
    fn add_loft(&self, index: usize, mate: usize, plays: &mut Vec<Play>) {
        let receiver = &self.agents[mate];
        let away = self.ball.at.distance(receiver.at);
        // Into the box it is a cross, or nothing: there is no room left behind it.
        let near_goal = receiver.at.distance(GOAL) < 20.0;
        if near_goal || !(17.0..45.0).contains(&away) {
            return;
        }
        let reads = (1.25 + 0.9 * self.agents[index].skills.vision).max(0.0);
        let lead = flight_of_a_loft(away).min(reads);
        let at = kept_on_the_pitch(receiver.at + self.run_of(mate) * lead);
        let flight = flight_of_a_loft(self.ball.at.distance(at));
        let theirs = self.nearest_defender(at) / 7.5 + 0.35;
        let skill = self.technique(index, OptionKind::LoftedPass);
        let finds_him = (0.48 + 2.0 * skill - 0.012 * (away - 17.0)).clamp(0.1, 0.92);
        let arrives = finds_him * logistic((theirs - 0.8 * flight) * 3.5 + 0.8);
        let worth = arrives * self.worth_to(mate, at, self.nearest_defender(at), flight)
            - (1.0 - arrives) * self.cost_of_losing_it(at);
        plays.push(Play::to(mate, OptionKind::LoftedPass, at, worth, arrives));
    }

    /// Out of defence and up to a forward's head. He need not look for him: he knows where his
    /// forwards are, and it is what is left when nobody nearer is free.
    fn add_long_kick(&self, index: usize, plays: &mut Vec<Play>) {
        const FROM_HIS_OWN_THIRD: f64 = 35.0;
        const FURTHEST: f64 = 62.0;
        if !self.builds_up || self.ball.at.x > FROM_HIS_OWN_THIRD {
            return;
        }
        let line = self.offside_line();
        for (mate, forward) in self.agents.iter().enumerate() {
            let away = forward.at.distance(self.ball.at);
            let up_front = forward.side == Side::Attack && forward.line == Line::Attack;
            if mate == index
                || !up_front
                || forward.at.x > line
                || !(30.0..FURTHEST).contains(&away)
            {
                continue;
            }
            let strong = |a: &Agent| 2.2 * a.skills.aerial + 0.9 * a.skills.strength;
            let against = self
                .opponents()
                .filter(|a| a.at.distance(forward.at) < 9.0)
                .map(strong)
                .fold(-1.0, f64::max);
            let comes_down_right = 0.75 + 0.5 * self.technique(index, OptionKind::LongKick);
            let wins = comes_down_right * logistic(strong(forward) - against - 0.9);
            // Not at the touchline: a kick that long strays.
            let at = Vec2::new(forward.at.x, forward.at.y.clamp(14.0, PITCH_WIDTH - 14.0));
            // Winning it is not yet having it under control, let alone being away with it.
            let worth = wins * self.prospect(forward.at) * freedom(2.0)
                - (1.0 - wins) * self.cost_of_losing_it(forward.at);
            plays.push(Play::to(mate, OptionKind::LongKick, at, worth, wins));
        }
    }

    /// How long a pass takes to a man at `at` who goes on running.
    fn flight_to(&self, at: Vec2, run: Vec2) -> f64 {
        const METRES_A_SECOND: f64 = 11.5;
        let first = self.ball.at.distance(at) / METRES_A_SECOND;
        self.ball.at.distance(at + run * first) / METRES_A_SECOND
    }

    /// How a mate is moving, or about to: a run in behind waits for the ball at the offside line,
    /// and a passer who sees it plays the ball where it is going.
    fn run_of(&self, mate: usize) -> Vec2 {
        let receiver = &self.agents[mate];
        if receiver.running_behind {
            Vec2::new(1.0, 0.25 * (receiver.velocity.y / 6.0)).unit() * (0.85 * top_speed(receiver))
        } else {
            receiver.velocity
        }
    }

    fn add_cross(&self, mate: usize, plays: &mut Vec<Play>) {
        let from = self.ball.at;
        let receiver = &self.agents[mate];
        let in_the_box = receiver.at.x > 87.0 && !is_out_wide(receiver.at);
        if !is_out_wide(from) || from.x < 80.0 || !in_the_box {
            return;
        }
        let at = kept_on_the_pitch(receiver.at + receiver.velocity * 0.6);
        let (wins, worth) = self.cross_to(at);
        plays.push(Play::to(mate, OptionKind::Cross, at, worth, wins));
    }

    /// The chance the mate gets to `at` ahead of the defenders.
    fn first_to(&self, mate: usize, at: Vec2) -> f64 {
        let receiver = &self.agents[mate];
        let mine = receiver.at.distance(at) / top_speed(receiver);
        let theirs = self.nearest_defender(at) / 7.5 + 0.35;
        logistic((theirs - mine) * 3.5 + 1.0)
    }

    fn judge_them(&mut self, index: usize, seen: &[Play]) -> Vec<f64> {
        let mut judged = Vec::with_capacity(seen.len());
        let mut impressions: Vec<Impression> = Vec::with_capacity(seen.len());
        for play in seen {
            let alike = |i: &&Impression| i.of == play.kind && i.mate == play.mate;
            let nth = impressions.iter().filter(alike).count();
            let error = self.goes_on_thinking(index, play, nth);
            judged.push(self.judge(index, play, error));
            impressions.push(Impression {
                of: play.kind,
                mate: play.mate,
                nth,
                error,
                at: self.now,
            });
        }
        self.agents[index].impressions = impressions;
        judged
    }

    /// How wrong he is about an option: mostly as wrong as at his last look, if it was a moment ago.
    /// Were it drawn afresh, a man with ten looks on his way to goal would sooner or later talk
    /// himself into passing.
    fn goes_on_thinking(&mut self, index: usize, play: &Play, nth: usize) -> [f64; 2] {
        const A_MOMENT: f64 = 1.0;
        // Bringing it up from the back he has the time to look again.
        let of_the_same_mind: f64 = if self.builds_up { 0.6 } else { 0.9 };
        let before = self.agents[index]
            .impressions
            .iter()
            .find(|i| i.of == play.kind && i.mate == play.mate && i.nth == nth)
            .filter(|i| self.now - i.at < A_MOMENT)
            .map(|i| i.error);
        let fresh = [normal(self.rng), normal(self.rng)];
        let Some(before) = before else {
            return fresh;
        };
        let changes = (1.0 - of_the_same_mind * of_the_same_mind).sqrt();
        [0, 1].map(|part| of_the_same_mind * before[part] + changes * fresh[part])
    }

    /// What he takes an option to be worth: its worth, his role's and his own leanings, and an
    /// error that grows with poor judgement and, without composure, with pressure.
    fn judge(&self, index: usize, play: &Play, [of_it, besides]: [f64; 2]) -> f64 {
        let pressure = self.felt_pressure(index);
        // Building from the back there is time to weigh it, and less between one option and the next.
        let unhurried = if self.builds_up { 0.5 } else { 1.0 };
        let stakes = self.stakes() * unhurried;
        let weary = self.weariness(index);
        let agent = &self.agents[index];
        let error = (1.0 - 1.5 * agent.skills.decisions)
            * (1.0 + pressure * (0.5 - 0.8 * agent.skills.composure))
            * (1.0 + 0.7 * weary);
        let role = &agent.role;
        // A selfish player sees more in going alone than there is; a team player sees it as it is.
        let selfish = -agent.skills.teamwork.min(0.0);
        let leaning = match play.kind {
            OptionKind::Shoot => role.shoot * (1.0 + 0.3 * selfish),
            OptionKind::Dribble => role.dribble * (1.0 + 0.3 * selfish),
            OptionKind::Hold => 1.0,
            OptionKind::Cross => role.cross,
            OptionKind::Pass | OptionKind::ThroughBall => role.pass,
            OptionKind::LoftedPass | OptionKind::LongKick => role.pass * self.attack.long_balls,
        };
        // Without vision he takes a mate for free who is not, or misses that he is.
        let sees_it_clearly = match play.kind {
            OptionKind::Pass
            | OptionKind::ThroughBall
            | OptionKind::LoftedPass
            | OptionKind::Cross => 1.1 - 1.5 * agent.skills.vision,
            OptionKind::Shoot | OptionKind::Dribble | OptionKind::Hold | OptionKind::LongKick => {
                1.0
            }
        };
        let misjudged = 0.3 * error * sees_it_clearly;
        play.seems * leaning * (1.0 + misjudged * of_it) + 0.008 * stakes * error * besides
    }

    fn carry_out(&mut self, index: usize, play: Play) -> Option<Outcome> {
        let agent = &mut self.agents[index];
        agent.shielding = play.kind == OptionKind::Hold;
        agent.thinks_at = self.now + 0.45 - 0.25 * agent.skills.decisions;
        match play.kind {
            OptionKind::Shoot => return self.shoot(index),
            OptionKind::Dribble => {
                agent.target = agent.at + (play.at - agent.at) * 1.6;
                agent.urgency = 1.0;
            }
            OptionKind::Hold => {
                agent.target = agent.at + Vec2::new(-1.0, 0.0);
                agent.urgency = 0.3;
            }
            OptionKind::Cross => self.cross(index, play.at),
            OptionKind::LongKick => {
                if let Some(mate) = play.mate {
                    self.long_kick(index, mate, play.at);
                    self.was_likely(play.arrives);
                }
            }
            OptionKind::Pass | OptionKind::ThroughBall | OptionKind::LoftedPass => {
                if let Some(mate) = play.mate {
                    self.stats.passes_expected += play.arrives;
                    if play.kind == OptionKind::LoftedPass {
                        self.loft(index, mate, play.at);
                    } else {
                        self.pass(index, mate, play.at, play.kind == OptionKind::ThroughBall);
                    }
                    self.was_likely(play.arrives);
                }
            }
        }
        None
    }

    pub(crate) fn record_choice(
        &mut self,
        player: usize,
        seen: &[Play],
        unseen: &[Play],
        judged: &[f64],
        chosen: usize,
    ) {
        let time = self.now + self.shown_late;
        let Some(recording) = self.recording.as_deref_mut() else {
            return;
        };
        let considered = |play: &Play, judged: Option<f64>| Considered {
            kind: play.kind,
            at: play.at,
            mate: play.mate,
            worth: play.worth,
            judged,
        };
        let options = seen
            .iter()
            .zip(judged)
            .map(|(play, judged)| considered(play, Some(*judged)))
            .chain(unseen.iter().map(|play| considered(play, None)))
            .collect();
        recording.choices.push(Choice {
            time,
            player,
            options,
            chosen,
        });
    }
}

/// Where the ball is crossed from rather than shot.
fn is_out_wide(at: Vec2) -> bool {
    (at.y - PITCH_WIDTH / 2.0).abs() > 14.0
}

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::squads::{even_side, setup};

    /// Given a full-back alone near the corner of the box,
    /// When a forward is in front of goal and when nobody is,
    /// Then the ball is worth more to him in the first case: he can cross it.
    #[test]
    fn a_man_out_wide_is_worth_more_with_somebody_to_cross_to() {
        const FORWARD: usize = 1;
        const FULL_BACK: usize = 6;
        let out_wide = Vec2::new(90.0, 6.0);
        let worth = |forward: Vec2| {
            let mut rng = StdRng::seed_from_u64(1);
            let sides = setup(&even_side(70.0), &even_side(70.0), 4);
            let mut scene = Scene::new(&sides, &mut rng, None);
            for agent in &mut scene.agents {
                if agent.side == Side::Attack {
                    agent.at.x = 60.0;
                    agent.velocity = Vec2::default();
                }
            }
            scene.agents[FORWARD].at = forward;
            scene.worth_to(FULL_BACK, out_wide, 6.0, 0.0)
        };
        let (with, without) = (worth(Vec2::new(97.0, 34.0)), worth(Vec2::new(60.0, 34.0)));
        assert!(with > 1.3 * without, "{with:.3} against {without:.3}");
    }

    const STRIKER: usize = 1;

    /// Given a man weighing up the same options twice,
    /// When half a second has gone by, and when he had the ball long ago,
    /// Then he is still of much the same mind in the first case, and starts afresh in the second.
    #[test]
    fn he_does_not_change_his_mind_at_every_look() {
        let changes = |seconds: f64| {
            let mut changed = 0.0;
            for seed in 0..400 {
                let mut rng = StdRng::seed_from_u64(seed);
                let sides = setup(&even_side(70.0), &even_side(70.0), STRIKER);
                let mut scene = Scene::new(&sides, &mut rng, None);
                let option = [Play::new(OptionKind::Shoot, GOAL, 0.3)];
                let first = scene.judge_them(STRIKER, &option)[0];
                scene.now += seconds;
                changed += (scene.judge_them(STRIKER, &option)[0] - first).abs();
            }
            changed / 400.0
        };
        let (at_once, much_later) = (changes(0.5), changes(5.0));
        assert!(at_once < 0.6 * much_later, "{at_once:.3} {much_later:.3}");
    }

    /// Given a man away on his own thirty metres out,
    /// When he finishes well, when he does not, and when the ball takes longer to be with him,
    /// Then his being there is worth more in the first case, and less in the last.
    #[test]
    fn a_clear_run_is_worth_what_the_man_who_has_it_makes_of_it() {
        let worth = |shooting: f64, seconds: f64| {
            let mut rng = StdRng::seed_from_u64(1);
            let sides = setup(&even_side(70.0), &even_side(70.0), STRIKER);
            let mut scene = Scene::new(&sides, &mut rng, None);
            for agent in scene.agents.iter_mut().filter(|a| a.side == Side::Defence) {
                agent.at = Vec2::new(70.0, 10.0);
            }
            scene.agents[STRIKER].skills.shooting = shooting;
            let at = GOAL - Vec2::new(30.0, 0.0);
            scene.worth_to(STRIKER, at, 20.0, seconds)
        };
        assert!(worth(0.3, 0.0) > 1.2 * worth(-0.3, 0.0));
        assert!(worth(0.0, 1.5) < 0.9 * worth(0.0, 0.0));
    }
}
