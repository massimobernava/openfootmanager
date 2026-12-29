//! What a scene needs from the game's match engine: the players as it rates them, where a formation
//! puts them, how a side is told to play, and the attacks it brings into the final third.

use domain::player::{Footedness, Position as Slot};
use engine::{
    BreakSpeed, CounterPressDuration, DefensiveLine, DefensiveShape, EventType, MarkingStyle,
    MatchEvent, PlayStyle, PlayerData, PlayerRole, PressingIntensity, Side, TacticsBuildUpStyle,
    TacticsConfig, TacticsPitchWidth, Tempo, Zone,
};
use match_scene::model::{Attributes, Foot, Line, Player, Role, Tactics};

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
    100.0 - 0.15 * (100.0 - condition)
}

/// How the match stands for one side when an attack comes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    pub minute: u8,
    /// Its goals less the other side's.
    pub ahead_by: i64,
}

impl Standing {
    /// Metres its men go further forward for the score and the clock, whatever they were told: all
    /// of them for a goal at the end, and nobody with a lead to keep. My figures, not measured ones.
    fn pushes_up(self) -> f64 {
        let minute = f64::from(self.minute);
        match self.ahead_by {
            // One goal can be left for later, two cannot.
            -1 => 8.0 * ((minute - 65.0) / 25.0).clamp(0.0, 1.0),
            // Three down it is lost.
            -2 => 6.0 * ((minute - 45.0) / 35.0).clamp(0.0, 1.0),
            1 => -5.0 * ((minute - 70.0) / 20.0).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }
}

/// How a side plays its scenes: its style, its dials and what the score asks for.
pub fn tactics(style: PlayStyle, told: &TacticsConfig, standing: Standing) -> Tactics {
    let press_from = match told.pressing_intensity {
        PressingIntensity::Passive => 42.0,
        PressingIntensity::Medium => 32.0,
        PressingIntensity::Aggressive => 12.0,
    };
    let (commits, careful) = match style {
        PlayStyle::Balanced | PlayStyle::HighPress => (0.0, 1.0),
        PlayStyle::Attacking => (3.0, 0.95),
        PlayStyle::Defensive => (-1.0, 1.0),
        PlayStyle::Possession => (1.0, 1.1),
        PlayStyle::Counter => (-2.0, 0.95),
    };
    let patient = match told.tempo {
        Tempo::Patient => 1.08,
        Tempo::Direct => 1.0,
    };
    let pushes_up = standing.pushes_up();
    Tactics {
        width: match told.width {
            TacticsPitchWidth::Narrow => 0.85,
            TacticsPitchWidth::Normal => 1.0,
            TacticsPitchWidth::Wide => 1.12,
        },
        // The ball is already at the final third in most scenes: how high a side likes to stand shows
        // less there than it does in midfield.
        line_height: match told.defensive_line {
            DefensiveLine::VeryLow => -2.0,
            DefensiveLine::Low => -1.0,
            DefensiveLine::Medium => 0.0,
            DefensiveLine::High => 2.5,
        },
        pressers: 1,
        press_from,
        commits: commits + pushes_up,
        // Nobody keeps the ball for its own sake with a goal to find.
        careful: careful * patient * (1.0 - 0.03 * pushes_up),
        long_balls: match told.build_up_style {
            TacticsBuildUpStyle::Short => 0.75,
            TacticsBuildUpStyle::Mixed => 1.0,
            TacticsBuildUpStyle::Long => 1.3,
        },
        spread: match told.defensive_shape {
            DefensiveShape::Stretched => 1.12,
            DefensiveShape::Normal => 1.0,
            DefensiveShape::Compact => 0.88,
        },
        follows_his_man: match told.marking_style {
            MarkingStyle::Zonal => 0.0,
            MarkingStyle::Mixed => 0.15,
            MarkingStyle::ManToMan => 0.3,
        },
        closes_down: match told.pressing_intensity {
            PressingIntensity::Passive => -1.0,
            PressingIntensity::Medium => 0.0,
            PressingIntensity::Aggressive => 1.0,
        },
    }
}

/// How often a side that has just won the ball breaks at once: by its style and how fast it is told
/// to, by how long the other goes after the ball on losing it, and by how many men that side has
/// `committed` up the pitch. The rest of the time the other is back in its shape when the attack
/// comes. The shares are assumptions, chosen for how the styles compare.
pub fn breaks_at_once(
    style: PlayStyle,
    told: &TacticsConfig,
    against: &TacticsConfig,
    committed: f64,
) -> f64 {
    let looks_for_it = match style {
        // It is what the whole side is set up for.
        PlayStyle::Counter => 2.0,
        PlayStyle::Balanced | PlayStyle::HighPress => 1.0,
        PlayStyle::Attacking => 0.85,
        // The slow break it is told to make takes most of it away again: it lives on the few there are.
        PlayStyle::Defensive => 3.2,
        PlayStyle::Possession => 0.4,
    };
    let wants_to = match told.break_speed {
        BreakSpeed::Slow => 0.045,
        BreakSpeed::Medium => 0.06,
        BreakSpeed::Fast => 0.09,
    };
    let gets_out = match against.counter_press_duration {
        CounterPressDuration::None => 1.0,
        CounterPressDuration::Short => 0.8,
        CounterPressDuration::Long => 0.65,
    };
    let finds_room = (1.0 + 0.06 * committed).clamp(0.5, 1.7);
    (looks_for_it * wants_to * gets_out * finds_room).min(0.9)
}

/// How full the ground is when nobody has said: the middle of what the game's gates draw.
pub const ORDINARY_CROWD: f64 = 0.76;

/// What playing at home adds to a side's heads and hearts, and takes from the visitors', as a share
/// of their ratings. Not all of it is the crowd: it is about half as large in an empty ground. A
/// full one, `crowd` 1.0, gives most.
pub fn at_home(attributes: &mut Attributes, home: bool, crowd: f64) {
    let lift = 0.02 + 0.023 * crowd.clamp(0.0, 1.0);
    let by = if home { 1.0 + lift } else { 1.0 - lift };
    for rating in [
        &mut attributes.composure,
        &mut attributes.decisions,
        &mut attributes.teamwork,
        &mut attributes.positioning,
        &mut attributes.aggression,
        &mut attributes.stamina,
    ] {
        *rating *= by;
    }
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
        let often = |his: &TacticsConfig, theirs: &TacticsConfig| {
            breaks_at_once(PlayStyle::Balanced, his, theirs, 0.0)
        };
        let quiet = told(BreakSpeed::Slow, CounterPressDuration::None);
        let chasing = told(BreakSpeed::Slow, CounterPressDuration::Long);
        let fast = told(BreakSpeed::Fast, CounterPressDuration::None);
        assert!(often(&fast, &chasing) < often(&fast, &quiet));
        assert!(often(&fast, &chasing) > often(&quiet, &quiet));
    }

    /// Given a player who comes into the match tired,
    /// When an attack begins,
    /// Then he has some of his wind back, and less than a fresh one.
    #[test]
    fn a_tired_player_gets_most_of_his_wind_back_between_attacks() {
        assert!(wind(60.0) > 60.0 && wind(60.0) < wind(100.0));
    }

    /// Given two sides with the same dials,
    /// When one is told to play on the counter-attack,
    /// Then it breaks at once clearly more often, and most often against a side that attacks.
    #[test]
    fn a_counter_attacking_side_breaks_more_often() {
        let dials = TacticsConfig {
            break_speed: BreakSpeed::Fast,
            ..TacticsConfig::default()
        };
        let often = |style, committed| breaks_at_once(style, &dials, &dials, committed);
        let level = Standing {
            minute: 1,
            ahead_by: 0,
        };
        let committed = |style| tactics(style, &dials, level).commits;
        assert!(often(PlayStyle::Counter, 0.0) > 1.5 * often(PlayStyle::Attacking, 0.0));
        assert!(
            often(PlayStyle::Counter, committed(PlayStyle::Attacking))
                > often(PlayStyle::Counter, committed(PlayStyle::Defensive))
        );
    }

    /// Given a side a goal down and one a goal up,
    /// When the match nears its end,
    /// Then the first sends its men forward and the second keeps them back, and early on neither does.
    #[test]
    fn the_score_moves_a_side_up_or_back_late_on() {
        let commits = |minute, ahead_by| {
            let standing = Standing { minute, ahead_by };
            tactics(PlayStyle::Balanced, &TacticsConfig::default(), standing).commits
        };
        assert!(commits(88, -1) > 5.0 && commits(88, 1) < -3.0);
        assert_eq!((commits(20, -1), commits(20, 1)), (0.0, 0.0));
        assert!(commits(80, -1) < commits(90, -1));
    }

    /// Given the same players,
    /// When they play at home in front of nobody and of a full ground,
    /// Then the home side gains from both, more from the second, and the visitors lose as much.
    #[test]
    fn a_full_ground_helps_the_home_side_more() {
        let composure = |home, crowd| {
            let mut attributes = Attributes::all(70.0);
            at_home(&mut attributes, home, crowd);
            attributes.composure - 70.0
        };
        assert!(composure(true, 1.0) > composure(true, 0.0) && composure(true, 0.0) > 0.0);
        assert!((composure(true, 1.0) + composure(false, 1.0)).abs() < 1e-9);
    }
}
