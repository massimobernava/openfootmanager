//! What the match report hears of a scene: its moments as the engine's events, each against the name
//! of whoever did it.

use engine::{Craft, EventType, MatchEvent, Side, Zone};
use match_scene::flow::Start;
use match_scene::model::{Opening, PITCH_LENGTH};
use match_scene::record::{Moment, MomentKind};
use match_scene::{Card, Outcome};

use super::Played;

/// Where `x` metres from the goal line of the side attacking is.
pub(super) fn zone(attacking: Side, x: f64) -> Zone {
    if x > PITCH_LENGTH - 16.5 {
        Zone::attacking_box(attacking)
    } else if x > PITCH_LENGTH * 2.0 / 3.0 {
        Zone::attacking_third(attacking)
    } else if x > PITCH_LENGTH / 3.0 {
        Zone::Midfield
    } else {
        // His own third is where the others attack.
        Zone::attacking_third(attacking.opposite())
    }
}

/// What a scene tells the match: what happened, and how hard what each player tried in it was.
#[derive(Debug, Default)]
pub(super) struct Told {
    pub events: Vec<MatchEvent>,
    pub craft: Vec<(String, Craft)>,
}

/// Of a pass nobody weighed: about as many as arrive.
const AN_ORDINARY_PASS: f64 = 0.8;

/// How often a pass arrives that its passer took to be this `likely` to. A sure one goes astray more
/// than he thinks, and of the hopeless about half fall to one of his side all the same: measured over
/// a season of a league (`sim-bench --real-league`), 290,000 passes. Read as they are, the sure ones
/// would cost a man of many simple passes half a mark.
fn arrives_as_often_as(likely: f64) -> f64 {
    (likely - 0.09).max(0.49)
}

/// Reads a scene's moments in their order.
struct Reader<'a> {
    played: &'a Played,
    told: Told,
    /// Who has played a ball that has not arrived yet, and how likely it was to.
    pass: Option<(usize, f64)>,
    /// Who set up whoever has the ball now, while nobody of the other side has touched it since.
    maker: Option<usize>,
    shooter: Option<usize>,
    /// How likely the last shot was to go in.
    chance: f64,
}

impl Reader<'_> {
    fn note(&mut self, kind: EventType, side: Side, zone: Zone, by: Option<usize>) {
        let mut event = MatchEvent::new(self.played.minute, kind, side, zone);
        event.player_id = by.and_then(|index| self.played.id_of(index));
        self.told.events.push(event);
    }

    fn credit(&mut self, player: usize, craft: Craft) {
        if let Some(id) = self.played.id_of(player) {
            self.told.craft.push((id, craft));
        }
    }

    /// Whoever set the shot up made the chance, whatever becomes of it.
    fn takes_a_shot(&mut self, by: usize, moment: &Moment) {
        (self.shooter, self.chance) = (Some(by), moment.likely.unwrap_or(0.0));
        if let Some(maker) = self.maker.filter(|maker| *maker != by) {
            let craft = Craft {
                chances_made: self.chance as f32,
                ..Craft::default()
            };
            self.credit(maker, craft);
        }
    }

    /// Saved or wide. One a defender blocked was never as good as it looked.
    fn wasted(&mut self) {
        if let Some(shooter) = self.shooter {
            let craft = Craft {
                chances_wasted: self.chance as f32,
                ..Craft::default()
            };
            self.credit(shooter, craft);
        }
    }

    fn attack(&mut self, kind: EventType, by: usize) {
        let side = self.played.side;
        self.note(kind, side, Zone::attacking_third(side), Some(by));
    }

    fn defence(&mut self, kind: EventType, by: usize) {
        let side = self.played.side;
        self.note(kind, side.opposite(), self.ends_in(), Some(by));
    }

    /// A shot, which the engine places in the box wherever it came from.
    fn shot(&mut self, kind: EventType) {
        let (side, by) = (self.played.side, self.shooter.take());
        self.note(kind, side, Zone::attacking_box(side), by);
    }

    fn ends_in(&self) -> Zone {
        zone(self.played.side, self.played.result.ended_at.x)
    }

    /// The ball played last has got there, or it has not.
    fn settle_the_pass(&mut self, received: bool) {
        if let Some((passer, likely)) = self.pass.take() {
            let craft = Craft {
                passes_expected: likely as f32,
                ..Craft::default()
            };
            self.credit(passer, craft);
            let kind = if received {
                EventType::PassCompleted
            } else {
                EventType::PassIntercepted
            };
            self.note(kind, self.played.side, Zone::Midfield, Some(passer));
        }
    }

    /// Somebody of the other side has touched it: what comes of it now is nobody's assist.
    fn lose_it(&mut self) {
        self.settle_the_pass(false);
        self.maker = None;
    }

    fn read(&mut self, moment: &Moment) {
        let by = moment.player;
        let penalty = self.played.scene.opening == Opening::Penalty;
        match moment.kind {
            MomentKind::Pass
            | MomentKind::ThroughBall
            | MomentKind::LoftedPass
            | MomentKind::LongKick => {
                self.settle_the_pass(false);
                let likely = moment.likely.map_or(AN_ORDINARY_PASS, arrives_as_often_as);
                (self.pass, self.maker) = (Some((by, likely)), Some(by));
            }
            MomentKind::Cross => {
                self.settle_the_pass(false);
                self.maker = Some(by);
                self.attack(EventType::Cross, by);
            }
            MomentKind::Received | MomentKind::HeaderWon => self.settle_the_pass(true),
            MomentKind::Miscontrolled | MomentKind::Offside => self.settle_the_pass(false),
            MomentKind::BeatHisMan | MomentKind::RoundsTheKeeper => {
                self.attack(EventType::Dribble, by);
            }
            MomentKind::Tackled => {
                self.lose_it();
                self.defence(EventType::Tackle, by);
            }
            MomentKind::Intercepted => {
                self.lose_it();
                self.defence(EventType::Interception, by);
            }
            MomentKind::Cleared => {
                self.lose_it();
                self.defence(EventType::Clearance, by);
            }
            MomentKind::Claimed => self.lose_it(),
            MomentKind::Shot => {
                self.settle_the_pass(true);
                self.takes_a_shot(by, moment);
            }
            MomentKind::Blocked => {
                self.shot(EventType::ShotBlocked);
                self.maker = None;
            }
            MomentKind::Saved => {
                self.wasted();
                let saved = Craft {
                    chances_saved: self.chance as f32,
                    ..Craft::default()
                };
                self.credit(by, saved);
                self.shot(if penalty {
                    EventType::PenaltyMiss
                } else {
                    EventType::ShotSaved
                });
                self.maker = None;
            }
            MomentKind::OffTarget => {
                self.wasted();
                self.shot(if penalty && self.shooter == Some(by) {
                    EventType::PenaltyMiss
                } else {
                    EventType::ShotOffTarget
                });
            }
            MomentKind::Goal => self.goal(by, penalty),
            // The outcome tells of fouls, with the card and who was hurt; the rest is for the viewer.
            MomentKind::Foul
            | MomentKind::YellowCard
            | MomentKind::RedCard
            | MomentKind::Hurt
            | MomentKind::Spilled => {}
        }
    }

    fn goal(&mut self, scorer: usize, penalty: bool) {
        // One put in on the rebound of a penalty is a goal like another.
        let from_the_spot = penalty && !self.saved_already();
        self.shot(if from_the_spot {
            EventType::PenaltyGoal
        } else {
            EventType::Goal
        });
        let maker = self.maker.take().filter(|maker| *maker != scorer);
        if let (false, Some(maker)) = (from_the_spot, maker) {
            let maker = self.played.id_of(maker);
            if let Some(goal) = self.told.events.last_mut() {
                goal.secondary_player_id = maker;
            }
        }
    }

    fn saved_already(&self) -> bool {
        let missed = |event: &MatchEvent| event.event_type == EventType::PenaltyMiss;
        self.told.events.iter().any(missed)
    }

    fn how_it_started(&mut self) {
        let (side, taker) = (self.played.side, Some(self.played.scene.carrier));
        match self.played.start {
            Start::Corner { .. } => {
                self.note(EventType::Corner, side, Zone::attacking_third(side), taker);
            }
            Start::GoalKick | Start::InHisHands => {
                let own_box = Zone::attacking_box(side.opposite());
                self.note(EventType::GoalKick, side, own_box, None);
            }
            Start::KickOff
            | Start::FreeKick { .. }
            | Start::Penalty
            | Start::ThrowIn { .. }
            | Start::Won { .. }
            | Start::Kept { .. } => {}
        }
    }

    fn the_foul(&mut self) {
        let Some(foul) = self.played.result.foul else {
            return;
        };
        let (side, at) = (self.played.side, self.ends_in());
        self.note(EventType::Foul, side.opposite(), at, Some(foul.by));
        if let Some(event) = self.told.events.last_mut() {
            event.secondary_player_id = self.played.id_of(foul.on);
        }
        let next = if self.played.next == Start::Penalty {
            EventType::PenaltyAwarded
        } else {
            EventType::FreeKick
        };
        self.note(next, side, at, None);
        if let Some(card) = foul.card {
            let card = match card {
                Card::Yellow => EventType::YellowCard,
                Card::SecondYellow => EventType::SecondYellow,
                Card::Red => EventType::RedCard,
            };
            self.note(card, side.opposite(), at, Some(foul.by));
        }
    }
}

/// What one scene tells, its events in order.
pub(super) fn tell(played: &Played, moments: &[Moment]) -> Told {
    let mut reader = Reader {
        played,
        told: Told::default(),
        pass: None,
        maker: None,
        shooter: None,
        chance: 0.0,
    };
    reader.how_it_started();
    for moment in moments {
        reader.read(moment);
    }
    // One still rolling when time was called was never lost.
    reader.settle_the_pass(played.result.outcome == Outcome::Recycled);
    reader.the_foul();
    if let Some((side, _)) = played.who_is_hurt() {
        let at = reader.ends_in();
        reader.note(EventType::Injury, side, at, played.result.hurt);
    }
    reader.told
}
