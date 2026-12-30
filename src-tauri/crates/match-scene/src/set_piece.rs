//! Corners, free kicks near goal and penalties: who goes where before the kick, and the kick itself.
//! Once it is taken the scene goes on like any other.

use rand::Rng;

use crate::decision::Play;
use crate::math::{chance, normal, Vec2};
use crate::model::{Attribute, Attributes, Line, Opening, Player, GOAL, PITCH_LENGTH, PITCH_WIDTH};
use crate::record::{MomentKind, OptionKind};
use crate::shot::Strike;
use crate::sim::{goalkeepers_spot, Agent, Outcome, Scene, Side};
use crate::value::{kept_on_the_pitch, shot_quality, GOAL_HALF_WIDTH};

/// A free kick from here on, in metres from the attack's own goal line, is a set piece. Further back
/// the ball is played to the nearest man and the game goes on.
pub const WITHIN_REACH: f64 = 68.0;
/// How far from the ball the other side has to stand.
const TEN_YARDS: f64 = 9.15;
const PENALTY_SPOT: Vec2 = Vec2::new(PITCH_LENGTH - 11.0, PITCH_WIDTH / 2.0);
/// How far out a free kick may be to have a go from it.
const SHOOTING_DISTANCE: f64 = 32.0;
/// How many go up for a ball put into the box.
const IN_THE_BOX: usize = 5;
/// How many a side think for themselves while the box is full.
const THINKING: usize = 8;

/// The place in `attackers` of the man to take it: the one who is best at that kind of kick.
pub fn best_taker(attackers: &[Player], opening: Opening) -> usize {
    let how_good = |player: &Player| {
        let of = |attribute| player.attributes.get(attribute);
        match opening {
            Opening::Penalty => of(Attribute::Shooting) + of(Attribute::Composure),
            Opening::FreeKick { .. } => {
                of(Attribute::Passing) + of(Attribute::Vision) + 0.5 * of(Attribute::Shooting)
            }
            // The best in the air are wanted in the box.
            _ => of(Attribute::Passing) + of(Attribute::Vision) - 0.5 * of(Attribute::Aerial),
        }
    };
    let ranked = attackers.iter().enumerate();
    ranked
        .max_by(|(_, a), (_, b)| how_good(a).total_cmp(&how_good(b)))
        .map_or(0, |(index, _)| index)
}

fn in_the_air(skills: &Attributes) -> f64 {
    2.2 * skills.aerial + 0.9 * skills.strength
}

/// How well he puts a ball that lies still where he wants it, over everybody.
fn delivery(skills: &Attributes) -> f64 {
    0.6 * skills.passing + 0.4 * skills.vision
}

/// How well he strikes one over a wall and under the bar.
fn over_a_wall(skills: &Attributes) -> f64 {
    0.55 * skills.shooting + 0.25 * skills.passing + 0.1 * skills.vision + 0.1 * skills.composure
}

/// How many stand in the wall for a free kick from here.
fn men_in_the_wall(ball: Vec2) -> usize {
    let wide = (ball.y - GOAL.y).abs() > 18.0;
    match ball.distance(GOAL) {
        _ if wide => 2,
        metres if metres < 23.0 => 5,
        metres if metres < 27.0 => 4,
        metres if metres < SHOOTING_DISTANCE => 3,
        _ => 2,
    }
}

/// Where the two sides wait for a ball into the box. Across is from the middle, positive on the far
/// side of the kick.
struct Box {
    attackers: [Vec2; IN_THE_BOX],
    /// The defenders who guard a place rather than a man.
    places: [Vec2; 2],
}

impl Box {
    /// They run in from the penalty spot, but for one in front of the goalkeeper.
    const FOR_A_CORNER: Box = Box {
        attackers: [
            Vec2::new(94.0, 0.5),
            Vec2::new(93.0, -3.0),
            Vec2::new(94.5, 4.0),
            Vec2::new(99.5, -1.0),
            Vec2::new(92.0, 7.0),
        ],
        places: [Vec2::new(100.0, -4.0), Vec2::new(99.5, 0.5)],
    };

    /// Everybody is on the line the defence holds.
    fn for_a_free_kick(ball: Vec2) -> Box {
        let line = (ball.x + 9.0).clamp(84.0, 92.0);
        Box {
            attackers: [0.5, -5.0, 6.0, -1.5, 10.0].map(|across| Vec2::new(line - 0.8, across)),
            places: [Vec2::new(line, -8.0), Vec2::new(line, 3.0)],
        }
    }
}

impl<R: Rng> Scene<'_, R> {
    /// Everybody in his place for the kick.
    pub(crate) fn line_up(&mut self, opening: Opening, taker: usize) {
        self.thinking = self.thinking.max(THINKING);
        match opening {
            Opening::Corner { from_the_left } => {
                let y = if from_the_left {
                    0.4
                } else {
                    PITCH_WIDTH - 0.4
                };
                let flag = Vec2::new(PITCH_LENGTH - 0.4, y);
                self.fill_the_box(taker, flag, &Box::FOR_A_CORNER, 0);
            }
            Opening::FreeKick { at } => {
                let wall = men_in_the_wall(at);
                self.fill_the_box(taker, at, &Box::for_a_free_kick(at), wall);
            }
            Opening::Penalty => self.wait_outside_the_area(taker),
            Opening::Settled
            | Opening::Turnover { .. }
            | Opening::FromTheBack
            | Opening::InMidfield { .. } => {}
        }
        self.ball.at = self.agents[taker].at;
        let keeper = self.goalkeeper();
        let spot = match opening {
            Opening::Penalty => GOAL - Vec2::new(0.3, 0.0),
            // In the middle, to come out either way.
            Opening::Corner { .. } => GOAL - Vec2::new(1.8, 0.0),
            _ => goalkeepers_spot(self.ball.at),
        };
        self.stand(keeper, spot);
        self.find_who_is_involved();
    }

    pub(crate) fn stand(&mut self, index: usize, at: Vec2) {
        let towards = GOAL - at;
        let agent = &mut self.agents[index];
        agent.at = kept_on_the_pitch(at);
        agent.target = agent.at;
        agent.velocity = Vec2::default();
        if agent.side == Side::Attack {
            agent.facing = towards.unit();
        }
    }

    /// The outfield players of a side but for `without`, the best at `quality` first.
    fn ranked(&self, side: Side, without: Option<usize>, quality: fn(&Agent) -> f64) -> Vec<usize> {
        let mut men: Vec<usize> = (0..self.agents.len())
            .filter(|index| {
                let agent = &self.agents[*index];
                agent.side == side && !agent.goalkeeper && Some(*index) != without
            })
            .collect();
        men.sort_by(|a, b| quality(&self.agents[*b]).total_cmp(&quality(&self.agents[*a])));
        men
    }

    fn fill_the_box(&mut self, taker: usize, ball: Vec2, places: &Box, wall: usize) {
        // Across the goal, away from the kick.
        let far = if ball.y < GOAL.y { 1.0 } else { -1.0 };
        let on_the_pitch = |place: Vec2| Vec2::new(place.x, GOAL.y + far * place.y);
        self.stand(taker, ball);
        self.agents[taker].facing = (GOAL - ball).unit();
        let mut men = self.ranked(Side::Attack, Some(taker), |a| in_the_air(&a.skills));
        let rest = men.split_off(men.len().min(IN_THE_BOX));
        for (man, place) in men.iter().zip(places.attackers) {
            self.stand(*man, on_the_pitch(place));
        }
        self.wait_behind(rest);
        self.guard_the_box(&men, ball, places, wall, far);
        self.keep_ten_yards(ball);
    }

    /// Those who do not go up: at the edge of the box for what comes out of it, and near the halfway
    /// line in case the others break.
    fn wait_behind(&mut self, mut rest: Vec<usize>) {
        const A_MAN_MORE: f64 = 4.0;
        let more = (self.attack.commits / A_MAN_MORE).clamp(-1.0, 1.0).trunc() as isize;
        let stay = 2_usize.saturating_add_signed(-more).min(rest.len());
        rest.sort_by(|a, b| {
            let keeps_them_out = |index: &usize| {
                let skills = &self.agents[*index].skills;
                skills.defending + skills.pace
            };
            keeps_them_out(b).total_cmp(&keeps_them_out(a))
        });
        let edge = rest.split_off(stay);
        for (man, y) in rest.into_iter().zip([28.0, 42.0, 35.0]) {
            self.stand(man, Vec2::new(56.0, y));
        }
        for (man, y) in edge.into_iter().zip([29.0, 41.0, 20.0, 50.0]) {
            self.stand(man, Vec2::new(83.0, y));
        }
    }

    /// The best in the air take the best in the air, two guard the goalmouth, one waits for the break
    /// and the others stand in the wall or at the edge.
    fn guard_the_box(&mut self, up: &[usize], ball: Vec2, places: &Box, wall: usize, far: f64) {
        let mut men = self.ranked(Side::Defence, None, |a| in_the_air(&a.skills));
        let runs_away = men
            .iter()
            .copied()
            .filter(|index| self.agents[*index].line != Line::Defence)
            .max_by(|a, b| {
                let pace = |index: usize| self.agents[index].skills.pace;
                pace(*a).total_cmp(&pace(*b))
            });
        if let Some(forward) = runs_away {
            men.retain(|index| *index != forward);
            self.stand(forward, Vec2::new(66.0, GOAL.y));
        }
        let mut men = men.into_iter();
        for (man, marker) in up.iter().zip(men.by_ref()) {
            // Goal side of him, as close as he is told to be and as his reading of it lets him.
            let gap = 1.3
                - 0.8 * self.agents[marker].skills.positioning
                - 0.4 * self.defence.follows_his_man;
            let at = self.agents[*man].at;
            let off = Vec2::new(0.3 * normal(self.rng), 0.3 * normal(self.rng));
            self.stand(marker, at + (GOAL - at).unit() * gap + off);
        }
        let to_goal = (GOAL - ball).unit();
        let across = Vec2::new(-to_goal.y, to_goal.x);
        // The wall comes first where there is a shot to stop, and it takes who is left over.
        let mut left: Vec<usize> = men.collect();
        let in_the_wall = left.split_off(left.len().saturating_sub(wall));
        for (place, man) in in_the_wall.into_iter().enumerate() {
            let beside = 0.6 * (place as f64 - 0.5 * (wall as f64 - 1.0));
            self.stand(man, ball + to_goal * TEN_YARDS + across * beside);
        }
        let mouth = places.places.map(|p| Vec2::new(p.x, GOAL.y + far * p.y));
        let edge = [
            Vec2::new(90.0, GOAL.y),
            Vec2::new(96.0, GOAL.y - far * 14.0),
        ];
        for (man, place) in left.into_iter().zip(mouth.into_iter().chain(edge)) {
            self.stand(man, place);
        }
    }

    /// The referee sends back whoever stands too near the ball.
    fn keep_ten_yards(&mut self, ball: Vec2) {
        for index in self.ranked(Side::Defence, None, |_| 0.0) {
            let from_the_ball = self.agents[index].at - ball;
            if from_the_ball.length() < TEN_YARDS {
                self.stand(index, ball + from_the_ball.unit() * TEN_YARDS);
            }
        }
    }

    fn wait_outside_the_area(&mut self, taker: usize) {
        self.stand(taker, PENALTY_SPOT - Vec2::new(0.6, 0.0));
        // The quickest to a rebound come nearest.
        let quick = |a: &Agent| a.skills.pace + a.skills.positioning;
        let attackers = self.ranked(Side::Attack, Some(taker), quick);
        let defenders = self.ranked(Side::Defence, None, quick);
        // One of each, all the way round.
        for (rank, man) in attackers.into_iter().enumerate() {
            self.stand(man, around_the_area(2 * rank + 1 - rank % 2));
        }
        for (rank, man) in defenders.into_iter().enumerate() {
            self.stand(man, around_the_area(2 * rank + rank % 2));
        }
    }

    pub(crate) fn take_the_kick(&mut self, opening: Opening) -> Option<Outcome> {
        let taker = self.ball.carrier()?;
        self.stats.decisions += 1;
        self.stats.reached_final_third = 1;
        match opening {
            Opening::Penalty => self.penalty(taker),
            // Nobody can be offside from it: the ball is on the goal line already.
            Opening::Corner { .. } => {
                self.put_it_in_the_box(taker);
                None
            }
            Opening::FreeKick { .. } => self.free_kick(taker),
            Opening::Settled
            | Opening::Turnover { .. }
            | Opening::FromTheBack
            | Opening::InMidfield { .. } => None,
        }
    }

    fn free_kick(&mut self, taker: usize) -> Option<Outcome> {
        let distance = self.ball.at.distance(GOAL);
        let skills = self.agents[taker].skills;
        let (shoots, _) = self.of_a_shot(taker);
        // He fancies himself more or less rightly.
        let err = 0.012 * (1.0 - 1.2 * skills.decisions).max(0.2);
        let tempted = shoots * self.agents[taker].role.shoot + err * normal(self.rng);
        let the_best_cross = self
            .balls_into_the_box()
            .first()
            .map_or(0.0, |play| play.worth);
        if distance < SHOOTING_DISTANCE && tempted > the_best_cross {
            return self.shoot_over_the_wall(taker);
        }
        self.put_it_in_the_box(taker);
        None
    }

    /// The chance a free kick from here goes in, and that it hits the wall.
    fn of_a_shot(&self, taker: usize) -> (f64, f64) {
        let skill = over_a_wall(&self.agents[taker].skills);
        let from = self.ball.at;
        let sees = ((GOAL - from).unit().x - 0.4).max(0.0) / 0.6;
        let near = ((36.0 - from.distance(GOAL)) / 14.0).clamp(0.0, 1.2);
        let wall = 0.07 * men_in_the_wall(from) as f64 * (1.0 - 1.1 * skill);
        (0.07 * (2.2 * skill).exp() * near * sees, wall)
    }

    fn shoot_over_the_wall(&mut self, taker: usize) -> Option<Outcome> {
        let (_, hits_the_wall) = self.of_a_shot(taker);
        let skill = over_a_wall(&self.agents[taker].skills);
        let in_the_wall = self.nearest_in_front();
        if let Some(man) = in_the_wall {
            if chance(self.rng, hits_the_wall) {
                self.note_who_is_offside(taker);
                self.stats.shots += 1;
                self.stats.chance_quality += shot_quality(self.ball.at);
                self.mark_moment(MomentKind::Shot, taker);
                return self.block(man);
            }
        }
        // Up and down again: slower than from open play, and there is all the time to aim it.
        let strike = Strike {
            speed: 23.0 + 5.0 * skill,
            stray: 0.095 * (-1.6 * skill).exp(),
            blocked: 1.0,
            hidden: 0.33 + 0.2 * skill,
        };
        self.strike(taker, strike)
    }

    /// The nearest man of the wall.
    fn nearest_in_front(&self) -> Option<usize> {
        let ball = self.ball.at;
        let away = |index: usize| self.agents[index].at.distance(ball);
        (0..self.agents.len())
            .filter(|index| {
                let agent = &self.agents[*index];
                agent.side == Side::Defence && !agent.goalkeeper && away(*index) < 11.0
            })
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
    }

    /// Where the ball may be dropped, the best first: near post, middle or far post, by who can be
    /// there on either side.
    fn balls_into_the_box(&self) -> Vec<Play> {
        let from = self.ball.at;
        let far = if from.y < GOAL.y { 1.0 } else { -1.0 };
        let mut plays: Vec<Play> = [(6.0, -4.5), (8.0, 0.0), (7.5, 5.0)]
            .into_iter()
            .filter_map(|(out, across)| {
                let at = Vec2::new(PITCH_LENGTH - out, GOAL.y + far * across);
                let (mut ours, mut everybody, mut nearest) = (0.0, 0.0, None);
                for (index, agent) in self.agents.iter().enumerate() {
                    let away = agent.at.distance(at);
                    if agent.goalkeeper || away > 9.0 || agent.at == from {
                        continue;
                    }
                    let claim = (in_the_air(&agent.skills) - 0.2 * away).exp();
                    everybody += claim;
                    if agent.side == Side::Attack {
                        ours += claim;
                        if nearest.is_none_or(|(_, least)| away < least) {
                            nearest = Some((index, away));
                        }
                    }
                }
                let (mate, _) = nearest?;
                let wins = 0.75 * ours / everybody;
                Some(Play::to(
                    mate,
                    OptionKind::Cross,
                    at,
                    wins * shot_quality(at) * 0.45,
                    wins,
                ))
            })
            .collect();
        plays.sort_by(|a, b| b.worth.total_cmp(&a.worth));
        plays
    }

    fn put_it_in_the_box(&mut self, taker: usize) {
        let plays = self.balls_into_the_box();
        let skills = self.agents[taker].skills;
        // Seeing where they are short is half of it.
        let err = 0.35 * (1.0 - 0.7 * skills.vision - 0.7 * skills.decisions).max(0.2);
        let judged: Vec<f64> = plays
            .iter()
            .map(|play| play.worth * (1.0 + err * normal(self.rng)))
            .collect();
        let best = (0..plays.len()).max_by(|a, b| judged[*a].total_cmp(&judged[*b]));
        let to = best.map_or(GOAL - Vec2::new(9.0, 0.0), |best| plays[best].at);
        if let Some(best) = best {
            self.record_choice(taker, &plays, &[], &judged, best);
        }
        self.rehearsed = true;
        self.cross_as_well_as(delivery(&skills), taker, to);
    }

    /// He picks a side and the goalkeeper guesses one.
    fn penalty(&mut self, taker: usize) -> Option<Outcome> {
        /// How often one is scored.
        const A_PENALTY: f64 = 0.77;
        let keeper = self.goalkeeper();
        let (his, theirs) = (self.agents[taker].skills, self.agents[keeper].skills);
        // The longest wait of the match: it is nerves as much as feet.
        let nerve = 0.55 * his.shooting + 0.45 * his.composure - 0.3 * self.weariness(taker);
        let side = if chance(self.rng, 0.5) { 1.0 } else { -1.0 };
        let reads = 0.5 + 0.12 * theirs.positioning + 0.1 * theirs.decisions - 0.12 * his.composure;
        let guessed = chance(self.rng, reads);
        let misses = chance(self.rng, 0.075 * (-2.6 * nerve).exp());
        let reaches = 0.38 * (1.1 * (theirs.reflexes + theirs.agility) - 1.6 * nerve).exp();
        let across = if misses {
            side * (GOAL_HALF_WIDTH + 0.6)
        } else {
            side * (2.6 + 0.35 * normal(self.rng)).clamp(1.2, GOAL_HALF_WIDTH - 0.2)
        };
        let to = Vec2::new(PITCH_LENGTH, GOAL.y + across);
        self.stats.shots += 1;
        self.stats.penalties += 1;
        self.mark_moment(MomentKind::Shot, taker);
        self.was_likely(A_PENALTY);
        let dives = if guessed { side } else { -side };
        let stretched = GOAL + Vec2::new(-0.5, dives * 2.2);
        let saved = !misses && guessed && chance(self.rng, reaches.min(0.9));
        let (ends, reached) = if saved {
            let hands = to - Vec2::new(0.5, 0.0);
            (hands, hands)
        } else {
            (to, stretched)
        };
        let flight = self.ball.at.distance(ends) / 24.0;
        self.record_flight(ends, flight, Some((keeper, reached)));
        if misses {
            self.mark_moment(MomentKind::OffTarget, taker);
            return Some(Outcome::OffTarget);
        }
        self.stats.on_target += 1;
        if saved {
            return self.save(keeper, ends);
        }
        self.mark_moment(MomentKind::Goal, taker);
        Some(Outcome::Goal)
    }
}

/// The places round the edge of the area, the middle first.
fn around_the_area(rank: usize) -> Vec2 {
    let side = if rank.is_multiple_of(2) { 1.0 } else { -1.0 };
    let step = (rank as f64 / 2.0).ceil();
    let across = side * step * 2.6;
    // The arc keeps them back in front of the ball.
    let x = if across.abs() < 7.5 { 84.3 } else { 87.8 };
    Vec2::new(x - 0.4 * step, GOAL.y + across)
}
