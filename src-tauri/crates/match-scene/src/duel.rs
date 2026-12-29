//! One moment of play on its own, over and over, with only the two men in it changing: what a rating
//! is worth where it counts. It is how the chances in the formulas are set by eye: the best against
//! nobody has to win nearly always, and two men alike as often whatever their level.

use rand::rngs::StdRng;
use rand::SeedableRng;

use crate::math::Vec2;
use crate::model::{Attribute, Attributes, Opening, Player, Setup, GOAL};
use crate::sim::{goalkeepers_spot, play, Agent, Outcome, Scene};
use crate::squads::{even_side, setup};

/// A striker in `setup` of an even side.
const HE: usize = 1;
/// A team-mate of his.
const MATE: usize = 4;
const TRIES: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duel {
    /// Shooting from eleven metres, in front of goal, with only the goalkeeper to beat.
    AloneWithTheGoalkeeper,
    /// Away with the ball thirty metres out, everybody else beaten: he shoots when he likes, or goes
    /// round him.
    ThroughOnGoal,
    /// Shooting from the edge of the area, a defender on him.
    FromTheEdge,
    /// Running at a defender with the ball, nobody else about.
    TakingHimOn,
    /// Going up for a cross.
    InTheAir,
    /// Twenty metres along the ground to a marked team-mate.
    FindingAMate,
    /// From the spot, rebounds included.
    Penalty,
    /// A free kick in front of goal, twenty-two metres out.
    OverTheWall,
    /// A corner taken by a man of 70: five who go up for it against ten who defend it.
    CornerKick,
}

impl Duel {
    pub const ALL: [Duel; 9] = [
        Duel::AloneWithTheGoalkeeper,
        Duel::ThroughOnGoal,
        Duel::FromTheEdge,
        Duel::TakingHimOn,
        Duel::InTheAir,
        Duel::FindingAMate,
        Duel::Penalty,
        Duel::OverTheWall,
        Duel::CornerKick,
    ];

    /// The attributes that are his and his opponent's in it.
    pub fn attributes(self) -> (&'static [Attribute], &'static [Attribute]) {
        use Attribute::*;
        const KEEPING: &[Attribute] = &[Reflexes, Handling, Positioning, Agility];
        match self {
            Duel::AloneWithTheGoalkeeper | Duel::FromTheEdge => {
                (&[Shooting, Composure, Decisions], KEEPING)
            }
            Duel::ThroughOnGoal => (&[Shooting, Composure, Decisions, Dribbling], KEEPING),
            Duel::TakingHimOn => (
                &[Dribbling, Agility, Strength, Pace, Decisions],
                &[Tackling, Defending, Strength, Pace, Positioning],
            ),
            Duel::InTheAir | Duel::CornerKick => (&[Aerial, Strength], &[Aerial, Strength]),
            Duel::Penalty => (&[Shooting, Composure], KEEPING),
            Duel::OverTheWall => (&[Shooting, Passing, Vision, Composure], KEEPING),
            Duel::FindingAMate => (
                &[Passing, Vision, Composure],
                &[Positioning, Defending, Pace],
            ),
        }
    }

    /// How often he wins it, his attributes at `his` and his opponent's at `theirs`, everything else
    /// at 70.
    pub fn won(self, his: f64, theirs: f64) -> f64 {
        let won = (0..TRIES).filter(|seed| self.once(his, theirs, *seed));
        won.count() as f64 / TRIES as f64
    }

    fn once(self, his: f64, theirs: f64, seed: u64) -> bool {
        match self {
            Duel::Penalty => return self.dead_ball(Opening::Penalty, his, theirs, seed),
            Duel::OverTheWall => {
                let at = GOAL - Vec2::new(22.0, 0.0);
                return self.dead_ball(Opening::FreeKick { at }, his, theirs, seed);
            }
            Duel::CornerKick => {
                let from_the_left = seed.is_multiple_of(2);
                return self.dead_ball(Opening::Corner { from_the_left }, his, theirs, seed);
            }
            Duel::AloneWithTheGoalkeeper
            | Duel::ThroughOnGoal
            | Duel::FromTheEdge
            | Duel::TakingHimOn
            | Duel::InTheAir
            | Duel::FindingAMate => {}
        }
        let mut rng = StdRng::seed_from_u64(seed);
        let sides = setup(&even_side(70.0), &even_side(70.0), HE);
        let mut scene = Scene::new(&sides, &mut rng, None);
        let keeper = scene.agents.len() - 1;
        let defender = sides.attackers.len() + 1;
        let shot = matches!(
            self,
            Duel::AloneWithTheGoalkeeper | Duel::ThroughOnGoal | Duel::FromTheEdge
        );
        let (mine, his_opponents) = self.attributes();
        for (index, agent) in scene.agents.iter_mut().enumerate() {
            // Everybody else is out of it, far behind.
            if index != keeper {
                place(agent, Vec2::new(4.0, 3.0 * index as f64));
            }
            agent.thinks_at = 60.0;
        }
        rate(&mut scene.agents[HE], mine, his);
        let opponent = if shot { keeper } else { defender };
        rate(&mut scene.agents[opponent], his_opponents, theirs);
        match self {
            Duel::AloneWithTheGoalkeeper => {
                shoots(&mut scene, keeper, 11.0);
                scene.shoot(HE) == Some(Outcome::Goal)
            }
            Duel::ThroughOnGoal => {
                shoots(&mut scene, keeper, 30.0);
                goes_through(&mut scene, keeper)
            }
            Duel::FromTheEdge => {
                shoots(&mut scene, keeper, 18.0);
                let beside = scene.agents[HE].at + Vec2::new(-0.5, 1.5);
                place(&mut scene.agents[defender], beside);
                scene.shoot(HE) == Some(Outcome::Goal)
            }
            Duel::TakingHimOn => takes_him_on(&mut scene, defender),
            Duel::InTheAir => {
                let at = GOAL - Vec2::new(8.0, 0.0);
                place(&mut scene.agents[HE], at + Vec2::new(-0.8, 0.0));
                place(&mut scene.agents[defender], at + Vec2::new(0.8, 0.0));
                scene.ball.at = at;
                scene.contest_the_cross();
                scene.stats.headers_won > 0
            }
            Duel::FindingAMate => finds_him(&mut scene, defender),
            Duel::Penalty | Duel::OverTheWall | Duel::CornerKick => false,
        }
    }

    /// Whether it ends in a goal. In a corner everybody but the taker and the goalkeeper has the
    /// ratings, in the others the taker and the goalkeeper.
    fn dead_ball(self, opening: Opening, his: f64, theirs: f64, seed: u64) -> bool {
        let side = even_side(70.0);
        let mut setup = Setup {
            opening,
            ..setup(&side, &side, HE)
        };
        let (mine, his_opponents) = self.attributes();
        let rate = |player: &mut Player, attributes: &[Attribute], rating: f64| {
            for attribute in attributes {
                player.attributes = player.attributes.with(*attribute, rating);
            }
        };
        if self == Duel::CornerKick {
            for (index, player) in setup.attackers.iter_mut().enumerate() {
                if index != setup.carrier {
                    rate(player, mine, his);
                }
            }
            for player in &mut setup.defenders {
                rate(player, his_opponents, theirs);
            }
        } else {
            rate(&mut setup.attackers[HE], mine, his);
            rate(&mut setup.goalkeeper, his_opponents, theirs);
        }
        play(&setup, &mut StdRng::seed_from_u64(seed)).outcome == Outcome::Goal
    }
}

fn place(agent: &mut Agent, at: Vec2) {
    agent.at = at;
    agent.target = at;
    agent.velocity = Vec2::default();
}

fn rate(agent: &mut Agent, attributes: &[Attribute], rating: f64) {
    let scale = Attributes::all(rating).as_skills();
    for attribute in attributes {
        agent.skills = agent.skills.with(*attribute, scale.get(*attribute));
        agent.own = agent.skills;
    }
}

fn shoots(scene: &mut Scene<'_, StdRng>, keeper: usize, metres: f64) {
    let at = GOAL - Vec2::new(metres, 0.0);
    place(&mut scene.agents[HE], at);
    scene.agents[HE].facing = Vec2::new(1.0, 0.0);
    scene.ball.at = at;
    // Half a step off his line one way or the other.
    let shift = Vec2::new(0.0, 0.6 * crate::math::normal(scene.rng));
    place(&mut scene.agents[keeper], goalkeepers_spot(at) + shift);
}

/// Whether he scores, himself or from what the goalkeeper lets go.
fn goes_through(scene: &mut Scene<'_, StdRng>, keeper: usize) -> bool {
    scene.agents[HE].thinks_at = 0.0;
    scene.agents[keeper].thinks_at = 0.0;
    let ended = (0..100).find_map(|_| scene.tick());
    ended == Some(Outcome::Goal)
}

/// Whether, within five seconds, he is past the defender with the ball.
fn takes_him_on(scene: &mut Scene<'_, StdRng>, defender: usize) -> bool {
    let start = Vec2::new(74.0, GOAL.y);
    place(&mut scene.agents[HE], start);
    place(&mut scene.agents[defender], start + Vec2::new(6.0, 0.0));
    scene.ball.at = start;
    let goal_line = Vec2::new(104.0, GOAL.y);
    for _ in 0..50 {
        let him = &mut scene.agents[HE];
        // He goes at him rather than looking for something else to do.
        him.thinks_at = 60.0;
        him.target = goal_line;
        him.urgency = 1.0;
        scene.agents[defender].thinks_at = scene.now;
        if let Some(outcome) = scene.tick() {
            // Brought down, he had got the better of him.
            return outcome == Outcome::Foul;
        }
        let (him, his_man) = (&scene.agents[HE], &scene.agents[defender]);
        if scene.ball.carrier() == Some(HE) && him.at.x > his_man.at.x + 1.5 {
            return true;
        }
    }
    false
}

/// Whether the pass gets there and is kept.
fn finds_him(scene: &mut Scene<'_, StdRng>, defender: usize) -> bool {
    let from = Vec2::new(45.0, 24.0);
    let to = Vec2::new(62.0, 34.0);
    place(&mut scene.agents[HE], from);
    scene.agents[HE].facing = (to - from).unit();
    scene.ball.at = from;
    place(&mut scene.agents[MATE], to);
    // Goal side of him and a step towards where the ball comes from.
    place(&mut scene.agents[defender], to + Vec2::new(1.5, -2.0));
    scene.agents[MATE].involved = true;
    scene.pass(HE, MATE, to, false);
    scene.agents[defender].thinks_at = scene.now + 0.2;
    for _ in 0..40 {
        if scene.tick().is_some() {
            return false;
        }
        if scene.ball.carrier() == Some(MATE) {
            return true;
        }
    }
    false
}

/// How often an attack from the final third ends in a goal with everybody on both sides rated
/// `rating`: it should be the same in every league.
pub fn goals_at_level(rating: f64, scenes: u32) -> f64 {
    let side = even_side(rating);
    let totals = crate::lab::run(scenes, 1, |scene| setup(&side, &side, scene as usize));
    totals.share(Outcome::Goal)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Given each kind of duel,
    /// When the best there is meets a man who cannot do it, and the other way round,
    /// Then the first nearly always wins it, the second nearly never, and two alike in between.
    #[test]
    fn the_best_beat_the_worst() {
        for duel in Duel::ALL {
            let (best, even, worst) = (
                duel.won(99.0, 1.0),
                duel.won(70.0, 70.0),
                duel.won(1.0, 99.0),
            );
            assert!(
                best > even && even > worst,
                "{duel:?}: {best} {even} {worst}"
            );
        }
    }

    /// Given sides of the lower leagues and of the top,
    /// When each plays its own like,
    /// Then they score alike: a better striker meets a better goalkeeper.
    #[test]
    fn every_league_scores_alike() {
        let (low, high) = (goals_at_level(45.0, 12_000), goals_at_level(88.0, 12_000));
        assert!((low / high - 1.0).abs() < 0.3, "{low:.4} {high:.4}");
    }
}
