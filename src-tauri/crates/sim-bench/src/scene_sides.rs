//! The attacks the zone engine brings into the final third.

use engine::{EventType, MatchEvent, Side, Zone};

/// One attack the zone engine brought into the final third.
#[derive(Debug, Clone, PartialEq)]
pub struct Attack {
    pub side: Side,
    pub minute: u8,
    /// Goals from a penalty, which are kept: a scene has none.
    pub penalty: bool,
    pub penalty_goals: u32,
}

/// Finds the attacks in a match's events as they come: unbroken runs of events in one side's final
/// third or box.
#[derive(Debug, Default)]
struct AttackReader {
    /// The side whose attack the last event belonged to.
    open: Option<Side>,
}

impl AttackReader {
    fn read(&mut self, events: &[MatchEvent]) -> Vec<Attack> {
        let mut found: Vec<Attack> = Vec::new();
        for event in events {
            // A pass out from the back, and one cut out there, happen in the other side's final third.
            let building_up = matches!(
                event.event_type,
                EventType::PassCompleted | EventType::PassIntercepted | EventType::Interception
            );
            let side = attacking(event.zone).filter(|_| !building_up);
            if let Some(side) = side.filter(|side| self.open != Some(*side)) {
                found.push(Attack {
                    side,
                    minute: event.minute,
                    penalty: false,
                    penalty_goals: 0,
                });
            }
            self.open = side;
            if let (Some(_), Some(attack)) = (side, found.last_mut()) {
                attack.penalty |= event.event_type == EventType::PenaltyAwarded;
                attack.penalty_goals += u32::from(event.event_type == EventType::PenaltyGoal);
            }
        }
        found
    }
}

/// The side a zone is the final third of.
fn attacking(zone: Zone) -> Option<Side> {
    match zone {
        Zone::AwayDefense | Zone::AwayBox => Some(Side::Home),
        Zone::HomeDefense | Zone::HomeBox => Some(Side::Away),
        Zone::Midfield => None,
    }
}

/// The attacks in a whole match's events.
pub fn attacks(events: &[MatchEvent]) -> Vec<Attack> {
    AttackReader::default().read(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(event_type: EventType, side: Side, zone: Zone) -> MatchEvent {
        MatchEvent::new(10, event_type, side, zone)
    }

    /// Given a home move that beats a man and shoots, then an away move after midfield play,
    /// When the attacks are read off the events,
    /// Then there is one for each side, however many events each had.
    #[test]
    fn a_run_of_events_in_one_final_third_is_one_attack() {
        let found = attacks(&[
            event(EventType::PassCompleted, Side::Home, Zone::Midfield),
            event(EventType::Dribble, Side::Home, Zone::AwayDefense),
            event(EventType::ShotSaved, Side::Home, Zone::AwayBox),
            event(EventType::GoalKick, Side::Away, Zone::AwayBox),
            event(EventType::PassCompleted, Side::Away, Zone::Midfield),
            event(EventType::DribbleTackled, Side::Away, Zone::HomeDefense),
        ]);
        let sides: Vec<Side> = found.iter().map(|attack| attack.side).collect();
        assert_eq!(sides, [Side::Home, Side::Away]);
    }

    /// Given the away side passing out from its own third,
    /// When the attacks are read off the events,
    /// Then it is not taken for a home attack there.
    #[test]
    fn a_pass_out_from_the_back_is_not_an_attack() {
        let found = attacks(&[
            event(EventType::PassCompleted, Side::Away, Zone::AwayDefense),
            event(EventType::PassIntercepted, Side::Away, Zone::AwayDefense),
            event(EventType::Interception, Side::Home, Zone::AwayDefense),
        ]);
        assert_eq!(found, []);
    }

    /// Given an attack that wins and scores a penalty,
    /// When the attacks are read off the events,
    /// Then the penalty goes with it, for both arms to keep.
    #[test]
    fn a_penalty_stays_with_its_attack() {
        let found = attacks(&[
            event(EventType::Foul, Side::Away, Zone::AwayBox),
            event(EventType::PenaltyAwarded, Side::Home, Zone::AwayBox),
            event(EventType::PenaltyGoal, Side::Home, Zone::AwayBox),
        ]);
        assert_eq!(
            (found.len(), found[0].penalty, found[0].penalty_goals),
            (1, true, 1)
        );
    }
}
