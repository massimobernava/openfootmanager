//! What a scene needs from the game's match engine: the players as it rates them, where a formation
//! puts them, how a side is told to play, and the attacks it brings into the final third.

use domain::player::{Footedness, Position as Slot};
use engine::{
    BreakSpeed, CounterPressDuration, DefensiveLine, EventType, MatchEvent, PlayerData, PlayerRole,
    PressingIntensity, Side, TacticsConfig, TacticsPitchWidth, Zone,
};
use match_scene::model::{Attributes, Foot, Line, Player, Role, Tactics};

/// One attack the zone engine brought into the final third.
#[derive(Debug, Clone, PartialEq)]
pub struct Attack {
    pub side: Side,
    pub minute: u8,
    /// Whether the side had only just won the ball, with no pass of its own in between.
    pub just_won: bool,
    /// Goals from a penalty, which are kept: a scene has none.
    pub penalty: bool,
    pub penalty_goals: u32,
}

/// Finds the attacks in a match's events as they come: unbroken runs of events in one side's final
/// third or box.
#[derive(Debug, Default)]
pub struct AttackReader {
    /// The side whose attack the last event belonged to.
    open: Option<Side>,
    /// The side that has passed the ball since it was last lost.
    building: Option<Side>,
}

impl AttackReader {
    pub fn read(&mut self, events: &[MatchEvent]) -> Vec<Attack> {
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
                    just_won: self.building != Some(side),
                    penalty: false,
                    penalty_goals: 0,
                });
            }
            self.open = side;
            match event.event_type {
                EventType::PassCompleted => self.building = Some(event.side),
                // A stoppage or a kick-off lets everybody get back into place.
                EventType::KickOff
                | EventType::SecondHalfStart
                | EventType::FreeKick
                | EventType::GoalKick
                | EventType::Corner => self.building = Some(event.side),
                _ if side.is_some() => self.building = None,
                _ => {}
            }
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

pub fn role(role: PlayerRole) -> Role {
    match role {
        PlayerRole::Standard
        | PlayerRole::Carrilero
        | PlayerRole::CompleteForward
        | PlayerRole::SweeperKeeper => Role::STANDARD,
        PlayerRole::BallPlayingKeeper | PlayerRole::BallPlayingCB => Role::BUILDER,
        PlayerRole::Stopper => Role::STOPPER,
        PlayerRole::CoverCB => Role::COVER,
        PlayerRole::AttackingFB => Role::ATTACKING_BACK,
        PlayerRole::DefensiveFB => Role::DEFENSIVE_BACK,
        PlayerRole::InvertedFB => Role::INVERTED_BACK,
        PlayerRole::WingBack => Role::WING_BACK,
        PlayerRole::AnchorMan => Role::HOLDER,
        PlayerRole::BallWinner => Role::BALL_WINNER,
        PlayerRole::DeepLyingPlaymaker | PlayerRole::AdvancedPlaymaker => Role::PLAYMAKER,
        PlayerRole::BoxToBox | PlayerRole::Mezzala | PlayerRole::ShadowStriker => Role::RUNNER,
        PlayerRole::WideForward => Role::WIDE_FORWARD,
        PlayerRole::InsideForward => Role::INSIDE_FORWARD,
        PlayerRole::InvertedWinger => Role::INVERTED_WINGER,
        PlayerRole::Poacher => Role::POACHER,
        PlayerRole::TargetMan => Role::TARGET_MAN,
        PlayerRole::DeepLyingForward | PlayerRole::False9 => Role::LINK_FORWARD,
        PlayerRole::PressingForward => Role::PRESSING_FORWARD,
    }
}

/// His ratings, times what the side he plays in makes of him: how at home he is in the line and his
/// mood, as the zone engine's duels count them.
pub fn attributes(p: &PlayerData) -> Attributes {
    let factor = p.familiarity_factor() * p.morale_factor;
    let of = |rating: u8| f64::from(rating) * factor;
    Attributes {
        pace: of(p.pace),
        stamina: of(p.stamina),
        strength: of(p.strength),
        agility: of(p.agility),
        passing: of(p.passing),
        shooting: of(p.shooting),
        tackling: of(p.tackling),
        dribbling: of(p.dribbling),
        defending: of(p.defending),
        positioning: of(p.positioning),
        vision: of(p.vision),
        decisions: of(p.decisions),
        composure: of(p.composure),
        aggression: of(p.aggression),
        teamwork: of(p.teamwork),
        leadership: of(p.leadership),
        handling: of(p.handling),
        reflexes: of(p.reflexes),
        aerial: of(p.aerial),
    }
}

pub fn foot(foot: Footedness) -> Foot {
    match foot {
        Footedness::Left => Foot::Left,
        Footedness::Right => Foot::Right,
        Footedness::Both => Foot::Both,
    }
}

/// The wind a man has as an attack begins, 0 to 100: most of it is back since the last one, less the
/// more tired he is. How tired he is tells on his ratings and his legs already.
pub fn wind(condition: f64) -> f64 {
    100.0 - 0.4 * (100.0 - condition)
}

/// How the scene plays a side's dials. It has none yet for the build-up, the tempo, the shape and
/// the marking. How hard a side presses shows only in a scene that starts at the other's goal: near
/// its own a second man on the ball is one fewer on somebody else.
pub fn tactics(told: &TacticsConfig) -> Tactics {
    let press_from = match told.pressing_intensity {
        PressingIntensity::Passive => 42.0,
        PressingIntensity::Medium => 32.0,
        PressingIntensity::Aggressive => 12.0,
    };
    Tactics {
        width: match told.width {
            TacticsPitchWidth::Narrow => 0.85,
            TacticsPitchWidth::Normal => 1.0,
            TacticsPitchWidth::Wide => 1.12,
        },
        // The ball is already at the final third in most scenes: how high a side likes to stand shows
        // less there than it does in midfield.
        line_height: match told.defensive_line {
            DefensiveLine::VeryLow => -4.0,
            DefensiveLine::Low => -2.0,
            DefensiveLine::Medium => 0.0,
            DefensiveLine::High => 2.5,
        },
        pressers: 1,
        press_from,
    }
}

/// How often a side that has just won the ball breaks at once: by how fast it is told to, and by how
/// long the other goes after it on losing it. The rest of the time the other side is back in its
/// shape when the attack comes.
pub fn breaks_at_once(told: &TacticsConfig, against: &TacticsConfig) -> f64 {
    let wants_to = match told.break_speed {
        BreakSpeed::Slow => 0.1,
        BreakSpeed::Medium => 0.2,
        BreakSpeed::Fast => 0.35,
    };
    let gets_out = match against.counter_press_duration {
        CounterPressDuration::None => 1.0,
        CounterPressDuration::Short => 0.8,
        CounterPressDuration::Long => 0.65,
    };
    wants_to * gets_out
}

/// How often a settled attack finds him on the ball as it reaches the final third, against the
/// others. It gets there through the midfield and down the flanks; the strikers are who it looks for
/// next.
pub fn brings_it_up(player: &Player) -> f64 {
    let by_line = match player.line {
        Line::Goalkeeper => 0.0,
        Line::Defence if player.role.depth > 0.0 => 0.7,
        Line::Defence => 0.15,
        Line::Midfield => 1.0,
        Line::Attack if player.lane.abs() > 0.7 => 0.8,
        Line::Attack => 0.3,
    };
    // A playmaker comes for it.
    by_line * player.role.pass.powi(2)
}

/// Where a formation's slot is on the pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub label: &'static str,
    pub line: Line,
    pub lane: f64,
    pub ahead: f64,
}

/// The places of a formation's slots, slot by slot. Those of one kind share the width out between
/// them, left to right.
pub fn places(slots: &[Slot]) -> Vec<Place> {
    slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let count = slots.iter().filter(|other| *other == slot).count();
            let nth = slots[..index].iter().filter(|other| *other == slot).count();
            place(slot, nth, count)
        })
        .collect()
}

fn place(slot: &Slot, nth: usize, count: usize) -> Place {
    // Two stand either side of the middle, three also hold it.
    let shared = |widest: f64| {
        if count < 2 {
            0.0
        } else {
            widest * (2.0 * nth as f64 / (count - 1) as f64 - 1.0)
        }
    };
    let several = if count > 2 { 0.55 } else { 0.35 };
    let (label, line, lane, ahead) = match slot {
        Slot::Goalkeeper => ("GK", Line::Goalkeeper, 0.0, 0.0),
        Slot::RightBack => ("RB", Line::Defence, 0.95, 0.0),
        Slot::LeftBack => ("LB", Line::Defence, -0.95, 0.0),
        Slot::RightWingBack => ("RWB", Line::Defence, 0.95, 4.0),
        Slot::LeftWingBack => ("LWB", Line::Defence, -0.95, 4.0),
        Slot::CenterBack | Slot::Defender => ("CB", Line::Defence, shared(several), 0.0),
        Slot::DefensiveMidfielder => ("DM", Line::Midfield, shared(several), -6.0),
        Slot::CentralMidfielder | Slot::Midfielder => {
            ("CM", Line::Midfield, shared(several + 0.05), 0.0)
        }
        Slot::AttackingMidfielder => ("AM", Line::Midfield, shared(several + 0.05), 9.0),
        Slot::RightMidfielder => ("RM", Line::Midfield, 0.9, 3.0),
        Slot::LeftMidfielder => ("LM", Line::Midfield, -0.9, 3.0),
        Slot::RightWinger => ("RW", Line::Attack, 0.9, 0.0),
        Slot::LeftWinger => ("LW", Line::Attack, -0.9, 0.0),
        Slot::Striker | Slot::Forward => ("ST", Line::Attack, shared(several), 0.0),
    };
    Place {
        label,
        line,
        lane,
        ahead,
    }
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

    /// Given a side that passes in midfield and attacks, and one that attacks as soon as it has the
    /// ball,
    /// When the attacks are read off the events,
    /// Then only the second comes with the ball just won.
    #[test]
    fn an_attack_with_no_pass_before_it_comes_with_the_ball_just_won() {
        let found = attacks(&[
            event(EventType::PassCompleted, Side::Home, Zone::Midfield),
            event(EventType::DribbleTackled, Side::Home, Zone::AwayDefense),
            event(EventType::Dribble, Side::Away, Zone::HomeDefense),
        ]);
        let just_won: Vec<bool> = found.iter().map(|attack| attack.just_won).collect();
        assert_eq!(just_won, [false, true]);
    }

    /// Given a 4-2-3-1 and a 3-5-2,
    /// When their slots are given places,
    /// Then nobody shares one, and the left-back is on the left.
    #[test]
    fn a_formation_gives_everybody_his_own_place() {
        for formation in ["4-2-3-1", "3-5-2", "4-4-2", "4-3-3"] {
            let places = places(&ofm_core::player_rating::formation_slots(formation));
            assert_eq!(places.len(), 11, "{formation}");
            for (index, one) in places.iter().enumerate() {
                let apart = |other: &Place| {
                    (one.lane - other.lane).abs() > 0.2
                        || one.line != other.line
                        || (one.ahead - other.ahead).abs() > 4.0
                };
                assert!(
                    places[index + 1..].iter().all(apart),
                    "{formation}: {one:?}"
                );
            }
            let left = places.iter().filter(|place| place.label.starts_with('L'));
            assert!(left.clone().all(|place| place.lane < 0.0), "{formation}");
        }
    }

    /// Given a side told to break fast,
    /// When the other goes after the ball for long on losing it,
    /// Then it gets away less often, and never less than one told to break slowly against one that
    /// does not.
    #[test]
    fn chasing_a_lost_ball_stops_some_counter_attacks() {
        let told = |break_speed, counter_press_duration| TacticsConfig {
            break_speed,
            counter_press_duration,
            ..TacticsConfig::default()
        };
        let quiet = told(BreakSpeed::Slow, CounterPressDuration::None);
        let chasing = told(BreakSpeed::Slow, CounterPressDuration::Long);
        let fast = told(BreakSpeed::Fast, CounterPressDuration::None);
        assert!(breaks_at_once(&fast, &chasing) < breaks_at_once(&fast, &quiet));
        assert!(breaks_at_once(&fast, &chasing) > breaks_at_once(&quiet, &quiet));
    }

    /// Given a player who comes into the match tired,
    /// When an attack begins,
    /// Then he has some of his wind back, and less than a fresh one.
    #[test]
    fn a_tired_player_gets_most_of_his_wind_back_between_attacks() {
        assert!(wind(60.0) > 60.0 && wind(60.0) < wind(100.0));
    }
}
