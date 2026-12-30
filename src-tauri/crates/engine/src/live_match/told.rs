//! A match played by somebody else: whoever simulates it tells this state what happened in each
//! minute, and the clock, the players' legs, the substitutions, the managers and the report stay here.

use rand::Rng;

use super::{LiveMatchState, MatchPhase, MinuteResult, SetPieceTakers};
use crate::event::{EventDetail, EventType, MatchEvent};
use crate::rating::Craft;
use crate::types::{Side, Zone};

/// A minute as it was played elsewhere.
#[derive(Debug, Clone)]
pub struct ToldMinute {
    /// In the order they happened. Goals and cards count: nothing else has to be told of them.
    pub events: Vec<MatchEvent>,
    /// How hard what the players tried in it was, for their marks: a player may come more than once.
    pub craft: Vec<(String, Craft)>,
    /// Seconds each side had the ball, the home side first.
    pub possession: [u32; 2],
    /// Who has the ball at the end of it, and where it is.
    pub on_the_ball: Side,
    pub ball_zone: Zone,
}

impl LiveMatchState {
    /// The minute the next step plays, while the ball is in play. `None` before the kick-off, at an
    /// interval, in a shootout and once it is over: those steps are this state's own.
    pub fn next_minute(&self) -> Option<u8> {
        matches!(
            self.phase,
            MatchPhase::FirstHalf
                | MatchPhase::SecondHalf
                | MatchPhase::ExtraTimeFirstHalf
                | MatchPhase::ExtraTimeSecondHalf
        )
        .then(|| self.current_minute + 1)
    }

    /// Steps one minute forward as [`Self::step_minute`] does, with what `told` says happened in it
    /// instead of playing it. Only for a minute [`Self::next_minute`] announced: at any other time
    /// the step is this state's own and `told` is not read.
    pub fn step_minute_told<R: Rng>(&mut self, told: ToldMinute, rng: &mut R) -> MinuteResult {
        if self.next_minute().is_none() {
            return self.step_minute(rng);
        }
        self.begin_minute();
        self.home_possession_ticks += told.possession[0];
        self.away_possession_ticks += told.possession[1];
        self.possession = told.on_the_ball;
        self.ball_zone = told.ball_zone;
        for (player_id, craft) in told.craft {
            self.craft.entry(player_id).or_default().add(craft);
        }
        let mut events = std::mem::take(&mut self.unreported_events);
        for event in told.events {
            events.push(self.count(event));
        }
        self.end_minute(events, rng)
    }

    /// Puts an event on the record: a goal on the scoreboard, a card against the man's name.
    fn count(&mut self, mut event: MatchEvent) -> MatchEvent {
        match event.event_type {
            EventType::Goal | EventType::PenaltyGoal => {
                let context = self.goal_context(event.side);
                event = event.with_detail(EventDetail::Goal { context });
                self.add_goal(event.side);
            }
            EventType::YellowCard | EventType::SecondYellow | EventType::RedCard => {
                if let Some(id) = event.player_id.clone() {
                    if event.event_type != EventType::RedCard {
                        *self.yellows.entry(id.clone()).or_insert(0) += 1;
                    }
                    if event.event_type != EventType::YellowCard {
                        self.sent_off.insert(id);
                    }
                }
            }
            _ => {}
        }
        self.events.push(event.clone());
        event
    }

    /// How fresh a man of either side is now, 0 to 100. A substitute who has not played yet is as
    /// he came to the match, and has no entry here.
    pub fn condition_of(&self, player_id: &str) -> Option<f64> {
        self.player_conditions.get(player_id).copied()
    }

    pub fn is_booked(&self, player_id: &str) -> bool {
        self.yellows.contains_key(player_id)
    }

    pub fn is_sent_off(&self, player_id: &str) -> bool {
        self.sent_off.contains(player_id)
    }

    /// The captain and the set-piece takers of a side.
    pub fn set_pieces(&self, side: Side) -> &SetPieceTakers {
        self.set_pieces_ref(side)
    }

    /// Goals so far, the home side's first.
    pub fn score(&self) -> [u8; 2] {
        [self.home_score, self.away_score]
    }
}
