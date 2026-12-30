//! Defenders and the goalkeeper: who goes to the ball, who covers him, who stays with a man.

use rand::Rng;

use crate::ball::Travel;
use crate::math::{chance, normal, Vec2};
use crate::model::{Line, GOAL};
use crate::shape::ENTRY;
use crate::sim::{goalkeepers_spot, Scene, Side};
use crate::value::{kept_on_the_pitch, threat};

impl<R: Rng> Scene<'_, R> {
    pub(crate) fn defend(&mut self, index: usize) {
        let agent = &self.agents[index];
        self.agents[index].thinks_at =
            self.now + 0.3 - 0.1 * agent.skills.positioning - 0.1 * agent.skills.decisions;
        if let Travel::Rolling { meant_for, .. } = self.ball.travel {
            if self.goes_to_the_pass(index, meant_for) {
                return;
            }
        }
        if self.waits_for_them() {
            return self.stay_with_a_man(index);
        }
        let rank = self.rank_to_the_ball(index);
        let pressers = self.go_to_the_ball();
        if rank < pressers {
            self.contain(index);
        } else if rank == pressers
            && chance(self.rng, 0.7 + 0.28 * self.agents[index].skills.teamwork)
        {
            self.cover(index);
        } else {
            self.stay_with_a_man(index);
        }
    }

    /// How many go to the man on the ball. A side that closes down sends one more where it can afford
    /// to: near its goal he would leave somebody free to score.
    fn go_to_the_ball(&self) -> usize {
        const NOT_YET_DANGEROUS: f64 = 40.0;
        let sends_another =
            self.defence.closes_down > 0.5 && self.ball.at.distance(GOAL) > NOT_YET_DANGEROUS;
        self.defence.pressers + usize::from(sends_another)
    }

    /// Whether the ball is still where this side has decided to let the other have it.
    fn waits_for_them(&self) -> bool {
        self.builds_up && self.ball.at.x < self.defence.press_from
    }

    /// While a pass is on its way the two who can be there soonest, and whoever is nearest to the man
    /// it is for, run to where it is going, not to where it is: to cut it out, or to be on him, goal
    /// side, as he receives it.
    fn goes_to_the_pass(&mut self, index: usize, meant_for: Option<usize>) -> bool {
        let (_, mine) = self.meets_the_ball(index);
        let receives = meant_for.map(|man| self.meets_the_ball(man));
        let others = || {
            (0..self.agents.len()).filter(|other| {
                let agent = &self.agents[*other];
                *other != index && agent.side == Side::Defence && !agent.goalkeeper
            })
        };
        let sooner = others().filter(|other| self.meets_the_ball(*other).1 < mine);
        let is_nearest_to_him = receives.is_some_and(|(at, _)| {
            let my_way = self.agents[index].at.distance(at);
            others().all(|other| self.agents[other].at.distance(at) > my_way)
        });
        if !is_nearest_to_him && sooner.count() >= 2 {
            return false;
        }
        match receives {
            Some((at, theirs)) if mine > theirs => {
                let agent = &mut self.agents[index];
                agent.target = kept_on_the_pitch(at + (GOAL - at).unit() * 1.5);
                agent.urgency = 1.0;
            }
            Some(_) | None => self.chase(index),
        }
        self.agents[index].thinks_at = self.now + 0.2;
        true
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
            agent.at.distance(ball) + 0.8 * beaten + down - agent.role.hunts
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
        let guess = 0.25 + 0.4 * agent.skills.defending;
        let ball = self.ball_in(guess);
        let goal_side = (GOAL - ball).unit();
        let stand_off =
            (1.0 - 0.35 * agent.skills.aggression - 0.15 * self.defence.closes_down).max(0.4);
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
        agent.thinks_at = self.now + 0.2 - 0.15 * agent.skills.defending;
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
        // long, as a tired one does unless somebody is talking to him, and stays where he was going.
        let keeps_at_it =
            0.9 + 0.4 * self.agents[index].skills.teamwork + 0.35 * self.leadership_around(index)
                - 0.4 * self.weariness(index);
        if !chance(self.rng, keeps_at_it) {
            return;
        }
        let (man_at, running) = (self.agents[man].at, self.agents[man].velocity);
        // Tighter the closer the man is to scoring. With the side caught out he drops off instead, so
        // as not to be run past: the men coming back need the time.
        let drops = 9.0 * self.hurry() * ((92.0 - man_at.x) / 25.0).clamp(0.0, 1.0);
        let follows = self.defence.follows_his_man;
        let gap = (3.2 - 9.0 * threat(man_at)).clamp(0.9, 3.2) * (1.0 - 0.6 * follows) + drops;
        let guess = 0.35 + 0.5 * self.agents[index].skills.defending + 0.15 * follows;
        let expected = man_at + running * guess;
        let towards_ball = (self.ball.at - expected).unit();
        let target = expected
            + (GOAL - expected).unit() * gap
            + towards_ball * (0.35 * (gap - drops))
            + self.misplaced(index, 1.3);
        let target = self.hands_him_on(index, target);
        // The man out on the other flank is left to it: the ball takes long enough to get there.
        let target = self.close_to_the_others(index, target);
        // Going with his man is what breaks up a line.
        let in_line = self.with_the_line(index, target);
        let target = in_line + (target - in_line) * 0.5 * follows;
        let agent = &mut self.agents[index];
        agent.target = kept_on_the_pitch(target);
        agent.urgency = match agent.gets_back(target) {
            Some(gets_back) if agent.line == Line::Attack => gets_back,
            _ if agent.at.distance(target) > 3.0 || running.length() > 5.0 => 1.0,
            _ => 0.6,
        };
    }

    /// A midfielder goes with his man as far as the back line and leaves him to it there: behind it
    /// he would only be playing the others onside.
    fn hands_him_on(&self, index: usize, target: Vec2) -> Vec2 {
        if self.agents[index].line != Line::Midfield {
            return target;
        }
        let back_line = self.opponents().filter(|a| a.line == Line::Defence);
        let (sum, count) = back_line.fold((0.0, 0.0), |(sum, n), a| (sum + a.at.x, n + 1.0));
        if count == 0.0 {
            return target;
        }
        let in_front_of_it: f64 = sum / count - 1.5;
        Vec2::new(target.x.min(in_front_of_it), target.y)
    }

    /// The most dangerous attacker near him whom no better placed defender has.
    fn man_to_mark(&self, index: usize) -> Option<usize> {
        let me = self.agents[index].at;
        let carrier = self.ball.carrier();
        // Waiting, he leaves alone the men the ball may go to all the same, and the few further up are
        // not for everybody: whoever is not among the nearest to one holds his place in the block.
        const WITH_ONE_MAN: usize = 2;
        let (from, at_most) = if self.waits_for_them() {
            (self.defence.press_from, WITH_ONE_MAN)
        } else {
            (0.0, usize::MAX)
        };
        // Close together they let the men out wide have it.
        let leaves_the_flank = (0.5 + 2.0 * (1.0 - self.defence.spread)).max(0.0);
        let mut best: Option<(usize, f64)> = None;
        for (man, attacker) in self.agents.iter().enumerate() {
            let left_alone = Some(man) == carrier || attacker.goalkeeper || attacker.at.x < from;
            if attacker.side != Side::Attack || left_alone {
                continue;
            }
            let distance = attacker.at.distance(me);
            let closer = self
                .opponents()
                .filter(|a| !a.goalkeeper && a.at.distance(attacker.at) + 0.1 < distance)
                .count();
            if closer >= at_most {
                continue;
            }
            // Far from goal the middle comes first: a man out wide has further to go.
            let wide =
                (attacker.at.y - GOAL.y).abs() * ((95.0 - attacker.at.x) / 30.0).clamp(0.0, 1.0);
            let cost = distance + 7.0 * closer as f64 - 25.0 * threat(attacker.at)
                + leaves_the_flank * wide;
            if best.is_none_or(|(_, least)| cost < least) {
                best = Some((man, cost));
            }
        }
        let goes_as_far_as = 22.0 + 4.0 * self.defence.follows_his_man;
        best.filter(|(man, _)| self.agents[*man].at.distance(me) < goes_as_far_as)
            .map(|(man, _)| man)
    }

    fn hold_the_line(&mut self, index: usize) {
        let ball = self.ball.at;
        if self.builds_up && ball.x < ENTRY {
            let place = self.close_to_the_others(index, self.place_of(index, ball));
            let place = self.with_the_line(index, place);
            let agent = &mut self.agents[index];
            agent.target = place;
            agent.urgency = 0.7;
            return;
        }
        let agent = &self.agents[index];
        let back = if agent.line == Line::Defence {
            12.0
        } else {
            5.0
        };
        let x = agent.anchor.x.max((ball.x + back).min(98.0));
        let y = agent.anchor.y + (ball.y - agent.anchor.y) * 0.35;
        let place = self.close_to_the_others(index, Vec2::new(x, y));
        let target = self.with_the_line(index, place);
        let agent = &mut self.agents[index];
        agent.target = target;
        agent.urgency = 0.7;
    }

    /// How far off the right place he stands. A leader near him keeps him closer to it.
    fn misplaced(&mut self, index: usize, metres: f64) -> Vec2 {
        let reads = self.agents[index].skills.positioning;
        let led = self.leadership_around(index);
        let off = metres * (1.0 - 1.1 * reads) * (1.0 - 0.5 * led) * (1.0 + self.weariness(index));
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
        if let Travel::InTheAir { lands_at, lands_in } = self.ball.travel {
            if self.comes_for_it(index, lands_at, lands_in) {
                let agent = &mut self.agents[index];
                agent.target = lands_at;
                agent.urgency = 1.0;
                return;
            }
        }
        let target = goalkeepers_spot(ball) + self.misplaced(index, 0.8);
        let agent = &mut self.agents[index];
        agent.target = target;
        agent.urgency = 0.8;
    }

    /// Whether a goalkeeper leaves his line for a cross: near his goal, in time to get there, and
    /// further out the better he is in the air and the better he reads it.
    fn comes_for_it(&self, index: usize, lands_at: Vec2, lands_in: f64) -> bool {
        let agent = &self.agents[index];
        let his = 7.0 + 4.0 * agent.skills.aerial + 3.0 * agent.skills.positioning;
        let gets_there = (agent.at.distance(lands_at) - 1.5) / 5.5 < lands_in;
        lands_at.distance(GOAL) < his && gets_there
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
