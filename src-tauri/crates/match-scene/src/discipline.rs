//! Fouls and what they cost: cards for whoever commits them, and men who cannot go on.

use rand::{Rng, RngExt};

use crate::math::{chance, Vec2};
use crate::model::{GOAL, PITCH_LENGTH};
use crate::record::MomentKind;
use crate::sim::{Outcome, Scene, Side};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Yellow,
    /// The second, which sends him off.
    SecondYellow,
    Red,
}

impl Card {
    pub fn sends_off(self) -> bool {
        match self {
            Card::Yellow => false,
            Card::SecondYellow | Card::Red => true,
        }
    }
}

/// A foul that was whistled. Players are named by their place in `Setup::everybody`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Foul {
    pub by: usize,
    pub on: usize,
    pub card: Option<Card>,
}

const PENALTY_AREA: f64 = 16.5;
const HALF_THE_AREA: f64 = 20.15;

pub(crate) fn in_the_area(at: Vec2) -> bool {
    at.x > PITCH_LENGTH - PENALTY_AREA && (at.y - GOAL.y).abs() < HALF_THE_AREA
}

impl<R: Rng> Scene<'_, R> {
    /// The chance that a tackle which does not win the ball is a foul.
    pub(crate) fn comes_in_late(&self, defender: usize) -> f64 {
        let agent = &self.agents[defender];
        // In his own area he knows what it costs.
        let area = if in_the_area(agent.at) { 0.09 } else { 1.0 };
        let booked = if agent.booked { 0.75 } else { 1.0 };
        // Rather a free kick here than a run on goal: it is what stops most counter-attacks.
        let stops_a_break = 0.25 * self.hurry();
        (0.33 + stops_a_break)
            * area
            * booked
            * (1.0 + 0.7 * agent.skills.aggression)
            * (1.0 - 0.4 * agent.skills.tackling)
    }

    pub(crate) fn bring_down(&mut self, by: usize, on: usize) -> Outcome {
        self.mark_moment(MomentKind::Foul, by);
        let card = self.card_for(by, on);
        if let Some(card) = card {
            let kind = if card.sends_off() {
                MomentKind::RedCard
            } else {
                MomentKind::YellowCard
            };
            self.mark_moment(kind, by);
        }
        self.foul = Some(Foul { by, on, card });
        let hard = if card.is_some() { 2.0 } else { 1.0 };
        let hurts = 0.012 * hard * self.agents[on].injury_risk;
        if chance(self.rng, hurts) {
            self.cannot_go_on(on);
        }
        Outcome::Foul
    }

    fn card_for(&mut self, by: usize, on: usize) -> Option<Card> {
        let from_behind = self.reach_from_behind(by, on) < 1.0;
        let last_man = self.was_through(by, on);
        let agent = &self.agents[by];
        // In the area he has gone for the ball and given away a penalty: that is a caution.
        let outright = if last_man && !in_the_area(self.agents[on].at) {
            0.35
        } else {
            0.002 * (1.0 + 1.5 * agent.skills.aggression)
        };
        let reckless = 0.135
            * (1.0 + 1.1 * agent.skills.aggression - 0.5 * agent.skills.tackling)
            * if from_behind { 1.7 } else { 1.0 };
        let cynical = 0.35 * self.hurry() + if last_man { 0.5 } else { 0.0 };
        // Nobody sends a man off lightly.
        let second = if agent.booked { 0.22 } else { 1.0 };
        let caution = (reckless + cynical) * second;
        if chance(self.rng, outright) {
            Some(Card::Red)
        } else if !chance(self.rng, caution) {
            None
        } else if self.agents[by].booked {
            Some(Card::SecondYellow)
        } else {
            Some(Card::Yellow)
        }
    }

    /// Whether the man brought down had only the goalkeeper left to beat.
    fn was_through(&self, by: usize, on: usize) -> bool {
        let him = self.agents[on].at;
        let central = (him.y - GOAL.y).abs() < 16.0;
        him.x > 62.0
            && central
            && !self.agents.iter().enumerate().any(|(index, agent)| {
                let could_get_there = agent.at.x > him.x - 1.0;
                index != by && agent.side == Side::Defence && !agent.goalkeeper && could_get_there
            })
    }

    fn cannot_go_on(&mut self, index: usize) {
        if self.hurt.is_none() {
            self.hurt = Some(index);
            self.mark_moment(MomentKind::Hurt, index);
        }
    }

    /// Now and then a man near the play pulls a muscle, sooner with his legs gone.
    pub(crate) fn somebody_pulls_up(&mut self) {
        const A_SECOND: f64 = 0.000_003_7;
        let at_risk: Vec<(usize, f64)> = self
            .agents
            .iter()
            .enumerate()
            .filter(|(_, agent)| agent.involved && !agent.goalkeeper)
            .map(|(index, agent)| {
                let worn = 1.0 + 3.0 * (1.0 - agent.energy);
                (index, A_SECOND * self.now * worn * agent.injury_risk)
            })
            .collect();
        let mut draw = self.rng.random::<f64>();
        for (index, risk) in at_risk {
            draw -= risk;
            if draw < 0.0 {
                return self.cannot_go_on(index);
            }
        }
    }
}
