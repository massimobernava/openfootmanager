//! Defenders and the goalkeeper: who goes to the ball, who covers him, who stays with a man.

use rand::Rng;

use crate::ball::Travel;
use crate::math::{chance, normal, Vec2};
use crate::model::{Line, GOAL};
use crate::sim::{goalkeepers_spot, Scene, Side};
use crate::value::{kept_on_the_pitch, threat};

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn defend(&mut self, index: usize) {
        let agent = &self.agents[index];
        self.agents[index].thinks_at = self.now + 0.35 - 0.1 * agent.skills.positioning;
        if matches!(self.ball.travel, Travel::Rolling { .. }) && self.rank_to_the_ball(index) < 2 {
            self.chase(index);
            return;
        }
        let rank = self.rank_to_the_ball(index);
        if rank < self.defence.pressers {
            self.contain(index);
        } else if rank == self.defence.pressers
            && chance(self.rng, 0.7 + 0.28 * self.agents[index].skills.teamwork)
        {
            self.cover(index);
        } else {
            self.stay_with_a_man(index);
        }
    }

    /// 0 for the defender best placed to go to the ball. One goal side of it counts as closer.
    fn rank_to_the_ball(&self, index: usize) -> usize {
        let ball = self.ball_in(0.4);
        let cost = |agent: &crate::sim::Agent| {
            let beaten = (ball.x - agent.at.x).max(0.0);
            let down = if agent.recovers_at > self.now {
                8.0
            } else {
                0.0
            };
            agent.at.distance(ball) + 0.8 * beaten + down
        };
        let mine = cost(&self.agents[index]);
        self.opponents()
            .filter(|a| !a.goalkeeper && cost(a) < mine)
            .count()
    }

    /// Goes to the man on the ball and stands him up, goal side: nearer, and better guessed where
    /// he is heading, for a better defender. The tackle itself is `contest`'s.
    fn contain(&mut self, index: usize) {
        let agent = &self.agents[index];
        let guess = 0.25 + 0.2 * agent.skills.defending;
        let ball = self.ball_in(guess);
        let goal_side = (GOAL - ball).unit();
        let stand_off = (1.0 - 0.35 * agent.skills.aggression).max(0.4);
        // Against a man running at him he gives ground rather than being passed on the turn.
        let coming = self
            .ball
            .carrier()
            .map_or(0.0, |man| self.agents[man].velocity.dot(goal_side).max(0.0));
        let delays = if self.is_outnumbered() { 3.0 } else { 0.0 };
        let target =
            ball + goal_side * (stand_off + delays + 0.16 * coming) + self.misplaced(index, 0.7);
        let agent = &mut self.agents[index];
        agent.target = target;
        agent.urgency = 1.0;
        // He watches the man's feet: he answers each change of direction sooner.
        agent.thinks_at = self.now + 0.2 - 0.07 * agent.skills.defending;
    }

    /// A counter-attack with as many attackers up as there are defenders behind the ball: going in
    /// and missing would leave the goal open, so he backs off and lets the others get home.
    fn is_outnumbered(&self) -> bool {
        let ball = self.ball.at;
        if ball.x > 78.0 {
            return false;
        }
        let ahead = |side: Side| {
            self.agents
                .iter()
                .filter(|a| a.side == side && !a.goalkeeper && a.at.x > ball.x - 4.0)
                .count()
        };
        ahead(Side::Attack) >= ahead(Side::Defence)
    }

    /// Behind the man who went to the ball, on the way to goal.
    fn cover(&mut self, index: usize) {
        let ball = self.ball.at;
        let target = ball + (GOAL - ball).unit() * 6.0 + self.misplaced(index, 1.0);
        let agent = &mut self.agents[index];
        agent.target = kept_on_the_pitch(target);
        agent.urgency = 0.9;
    }

    fn stay_with_a_man(&mut self, index: usize) {
        let Some(man) = self.man_to_mark(index) else {
            return self.hold_the_line(index);
        };
        // Marking is done together: one who does not play for the others watches the ball a moment too
        // long, and stays where he was going.
        if !chance(self.rng, 0.85 + 0.5 * self.agents[index].skills.teamwork) {
            return;
        }
        let (man_at, running) = (self.agents[man].at, self.agents[man].velocity);
        // Tighter the closer the man is to scoring.
        let gap = (3.2 - 9.0 * threat(man_at)).clamp(0.9, 3.2);
        let guess = 0.35 + 0.25 * self.agents[index].skills.defending;
        let expected = man_at + running * guess;
        let towards_ball = (self.ball.at - expected).unit();
        let target = expected
            + (GOAL - expected).unit() * gap
            + towards_ball * (0.35 * gap)
            + self.misplaced(index, 1.3);
        let agent = &mut self.agents[index];
        agent.target = kept_on_the_pitch(target);
        agent.urgency = if agent.at.distance(target) > 3.0 || running.length() > 5.0 {
            1.0
        } else {
            0.6
        };
    }

    /// The most dangerous attacker near him whom no better placed defender has.
    fn man_to_mark(&self, index: usize) -> Option<usize> {
        let me = self.agents[index].at;
        let carrier = self.ball.carrier();
        let mut best: Option<(usize, f64)> = None;
        for (man, attacker) in self.agents.iter().enumerate() {
            if attacker.side != Side::Attack || Some(man) == carrier {
                continue;
            }
            let distance = attacker.at.distance(me);
            let closer = self
                .opponents()
                .filter(|a| !a.goalkeeper && a.at.distance(attacker.at) + 0.1 < distance)
                .count();
            let cost = distance + 7.0 * closer as f64 - 25.0 * threat(attacker.at);
            if best.is_none_or(|(_, least)| cost < least) {
                best = Some((man, cost));
            }
        }
        best.filter(|(man, _)| self.agents[*man].at.distance(me) < 22.0)
            .map(|(man, _)| man)
    }

    fn hold_the_line(&mut self, index: usize) {
        let ball = self.ball.at;
        let agent = &mut self.agents[index];
        let back = if agent.line == Line::Defence {
            12.0
        } else {
            5.0
        };
        let x = agent.anchor.x.max((ball.x + back).min(98.0));
        let y = agent.anchor.y + (ball.y - agent.anchor.y) * 0.35;
        agent.target = Vec2::new(x, y);
        agent.urgency = 0.7;
    }

    /// How far off the right place he stands. A leader near him keeps him closer to it.
    fn misplaced(&mut self, index: usize, metres: f64) -> Vec2 {
        let reads = self.agents[index].skills.positioning;
        let led = self.leadership_around(index);
        let off = metres * (1.0 - 0.7 * reads) * (1.0 - 0.35 * led);
        Vec2::new(normal(self.rng) * off, normal(self.rng) * off)
    }

    pub(crate) fn keep_goal(&mut self, index: usize) {
        let ball = self.ball_in(0.3);
        let comes_out = matches!(
            self.ball.travel,
            Travel::Rolling {
                meant_for: None,
                ..
            } | Travel::Rolling { through: true, .. }
        ) && self.is_first_to_the_ball(index);
        self.agents[index].thinks_at = self.now + 0.2;
        if comes_out {
            self.chase(index);
            return;
        }
        let target = goalkeepers_spot(ball) + self.misplaced(index, 0.8);
        let agent = &mut self.agents[index];
        agent.target = target;
        agent.urgency = 0.8;
    }

    fn is_first_to_the_ball(&self, index: usize) -> bool {
        let meeting = self.ball_in(1.0);
        let mine = self.agents[index].at.distance(meeting);
        let attackers = self.agents.iter().filter(|a| a.side == Side::Attack);
        meeting.x > 90.0
            && attackers
                .map(|a| a.at.distance(meeting))
                .all(|theirs| mine + 1.0 < theirs)
    }
}
