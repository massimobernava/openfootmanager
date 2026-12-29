//! Leaders: what those around them do better for having them there.

use rand::Rng;

use crate::model::{Attributes, Line};
use crate::sim::{Agent, Scene, Side};

const WITHIN_EARSHOT: f64 = 20.0;
/// The share of what he does better that the best of leaders passes on to a man near him.
const PASSED_ON: f64 = 0.4;
/// How much of that a captain passes on to those too far away to hear him.
const BY_EXAMPLE: f64 = 0.5;
/// `Attributes::leadership` of the best of leaders, on `model::skill`'s scale.
const BEST_LEADER: f64 = 0.42;

/// How much a leader has to say to a side that is doing this: a defender knows defending, a forward
/// attacking, and a midfielder something of both. It is his line that counts, not that of the man
/// he helps.
fn has_a_say(leader: Line, side: Side) -> f64 {
    match (leader, side) {
        (Line::Defence | Line::Goalkeeper, Side::Defence) | (Line::Attack, Side::Attack) => 1.0,
        (Line::Midfield, Side::Attack | Side::Defence) => 0.8,
        (Line::Defence, Side::Attack) | (Line::Attack, Side::Defence) => 0.3,
        (Line::Goalkeeper, Side::Attack) => 0.0,
    }
}

/// `own`, with this share of what `leader` does better. Only what is in the head can be passed on:
/// nobody runs faster for being told to.
fn lifted(own: &Attributes, leader: &Attributes, share: f64, side: Side) -> Attributes {
    let towards = |mine: f64, his: f64| mine + share * (his - mine).max(0.0);
    let mut lifted = *own;
    lifted.positioning = towards(own.positioning, leader.positioning);
    lifted.decisions = towards(own.decisions, leader.decisions);
    lifted.composure = towards(own.composure, leader.composure);
    lifted.teamwork = towards(own.teamwork, leader.teamwork);
    match side {
        Side::Attack => lifted.vision = towards(own.vision, leader.vision),
        Side::Defence => lifted.defending = towards(own.defending, leader.defending),
    }
    lifted
}

/// The better of the two in everything: a man listens to whoever has most to teach him.
fn best_of(a: &Attributes, b: &Attributes) -> Attributes {
    let mut best = *a;
    best.positioning = a.positioning.max(b.positioning);
    best.decisions = a.decisions.max(b.decisions);
    best.composure = a.composure.max(b.composure);
    best.teamwork = a.teamwork.max(b.teamwork);
    best.vision = a.vision.max(b.vision);
    best.defending = a.defending.max(b.defending);
    best
}

fn leads(agent: &Agent) -> f64 {
    (agent.own.leadership / BEST_LEADER).clamp(0.0, 1.0)
}

impl<R: Rng> Scene<'_, R> {
    /// Lets the leaders pass on some of what they know, to whoever is near them now.
    pub(crate) fn follow_the_leaders(&mut self) {
        let leaders: Vec<usize> = (0..self.agents.len())
            .filter(|index| leads(&self.agents[*index]) > 0.0)
            .collect();
        if leaders.is_empty() {
            return;
        }
        for index in 0..self.agents.len() {
            let me = &self.agents[index];
            let mut skills = me.own;
            for leader in leaders.iter().map(|leader| &self.agents[*leader]) {
                let near = leader.at.distance(me.at) < WITHIN_EARSHOT;
                let reaches = match (near, leader.captain) {
                    (true, _) => 1.0,
                    (false, true) => BY_EXAMPLE,
                    (false, false) => 0.0,
                };
                if leader.side != me.side || reaches == 0.0 {
                    continue;
                }
                let share =
                    PASSED_ON * leads(leader) * reaches * has_a_say(leader.line, leader.side);
                skills = best_of(&skills, &lifted(&me.own, &leader.own, share, me.side));
            }
            self.agents[index].skills = skills;
        }
    }

    /// How steadied a player is, 0 for ordinarily: by whoever near him leads best, and by the
    /// captain, wherever on the pitch he is. Both count for more at what their own line does.
    pub(crate) fn leadership_around(&self, index: usize) -> f64 {
        const OF_ANOTHER_LINE: f64 = 0.15;
        let me = &self.agents[index];
        let mates = self.agents.iter().filter(|a| a.side == me.side);
        let mut near = -0.85f64;
        let mut captain = 0.0;
        for mate in mates {
            let say = has_a_say(mate.line, mate.side);
            if mate.captain {
                captain = mate.own.leadership * say;
            }
            if mate.at.distance(me.at) < WITHIN_EARSHOT {
                let further = if mate.line == me.line {
                    0.0
                } else {
                    OF_ANOTHER_LINE
                };
                near = near.max(mate.own.leadership * say - further);
            }
        }
        1.0 * near + 0.6 * captain
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::model::{Attribute, Player};
    use crate::squads::{even_side, setup};

    /// What a side's centre-back and striker read of the game, 0 for a 70, with `leader` of that
    /// side a leader who reads it better than anybody.
    fn positioning_led_by(leader: &str, defending: bool) -> (f64, f64) {
        let mut side: Vec<Player> = even_side(70.0);
        for player in side.iter_mut().filter(|player| player.name == leader) {
            player.captain = true;
            for attribute in [Attribute::Leadership, Attribute::Positioning] {
                player.attributes = player.attributes.with(attribute, 95.0);
            }
        }
        for player in side.iter_mut().filter(|player| player.name != leader) {
            player.captain = false;
        }
        let other = even_side(70.0);
        let scene = if defending {
            setup(&other, &side, 0)
        } else {
            setup(&side, &other, 0)
        };
        let mut rng = StdRng::seed_from_u64(1);
        let mut scene = Scene::new(&scene, &mut rng, None);
        scene.follow_the_leaders();
        // Places in `Scene::agents`: a side attacking has its forwards first, one defending its backs,
        // eleven further on.
        let (centre_back, striker) = if defending { (12, 19) } else { (7, 1) };
        let reads = |index: usize| scene.agents[index].skills.positioning;
        (reads(centre_back), reads(striker))
    }

    /// Given a captain who leads and reads the game, once a centre-back and once a winger,
    /// When their side defends and when it attacks,
    /// Then the centre-back teaches more in defence and the winger more in attack, to a team-mate of
    /// either line.
    #[test]
    fn a_leader_passes_on_what_his_own_line_is_good_at() {
        let (from_a_back, forward_from_a_back) = positioning_led_by("RCB", true);
        let (from_a_winger, forward_from_a_winger) = positioning_led_by("RW", true);
        assert!(from_a_back > from_a_winger && from_a_winger > 0.0);
        assert!(forward_from_a_back > forward_from_a_winger);
        let (attacking_back, attacking_forward) = positioning_led_by("RCB", false);
        let (back_from_a_winger, forward_from_a_winger) = positioning_led_by("RW", false);
        assert!(back_from_a_winger > attacking_back);
        assert!(forward_from_a_winger > attacking_forward);
    }

    /// Given a leader no better at anything than his team-mates,
    /// When he leads them,
    /// Then they are what they were: he has nothing to pass on.
    #[test]
    fn a_leader_with_nothing_to_teach_teaches_nothing() {
        let own = Attributes::all(0.1);
        let leader = Attributes::all(-0.2);
        assert_eq!(lifted(&own, &leader, 0.4, Side::Defence), own);
    }
}
