//! A match played elsewhere and told to the engine minute by minute, and the command that has two
//! men trade places.

mod common;

use common::equal_side;
use engine::{
    Craft, EventType, LiveMatchState, MatchCommand, MatchConfig, MatchEvent, MatchPhase,
    PlayerRole, Position, Side, ToldMinute, Zone,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

fn kicked_off(rng: &mut StdRng) -> LiveMatchState {
    let (home, away) = (equal_side("home"), equal_side("away"));
    let mut state = LiveMatchState::new(home, away, MatchConfig::default(), vec![], vec![], false);
    state.step_minute(rng);
    assert_eq!(state.next_minute(), Some(1));
    state
}

fn told(events: Vec<MatchEvent>) -> ToldMinute {
    ToldMinute {
        events,
        craft: Vec::new(),
        possession: [45, 15],
        on_the_ball: Side::Away,
        ball_zone: Zone::Midfield,
    }
}

fn event(kind: EventType, side: Side, player: &str) -> MatchEvent {
    MatchEvent::new(1, kind, side, Zone::Midfield).with_player(player)
}

/// Given a match under way,
/// When it is told of a minute with a goal, a booking and a sending-off,
/// Then the score, the cards, the ball and the possession are those, and nothing else is.
#[test]
fn a_told_minute_counts_what_it_was_told_and_no_more() {
    let mut rng = StdRng::seed_from_u64(3);
    let mut state = kicked_off(&mut rng);
    let result = state.step_minute_told(
        told(vec![
            event(EventType::Goal, Side::Home, "home_9"),
            event(EventType::YellowCard, Side::Away, "away_2"),
            event(EventType::RedCard, Side::Away, "away_3"),
        ]),
        &mut rng,
    );

    assert_eq!(
        (result.minute, result.home_score, result.away_score),
        (1, 1, 0)
    );
    assert_eq!(result.possession, Side::Away);
    assert_eq!(result.events.len(), 3);
    assert!(state.is_booked("away_2") && !state.is_sent_off("away_2"));
    assert!(state.is_sent_off("away_3") && !state.is_booked("away_3"));
    assert!((state.snapshot().home_possession_pct - 75.0).abs() < 1e-9);
}

/// Given a whole match told of nothing but one goal,
/// When it is stepped to the end,
/// Then it goes through half time to a 0-1 with no event of the engine's own making.
#[test]
fn the_engine_adds_nothing_to_a_match_it_is_told() {
    let mut rng = StdRng::seed_from_u64(4);
    let mut state = kicked_off(&mut rng);
    let mut saw_half_time = false;
    let mut to_tell = vec![event(EventType::Goal, Side::Away, "away_9")];
    for _ in 0..200 {
        saw_half_time |= state.phase() == MatchPhase::HalfTime;
        let minute = told(std::mem::take(&mut to_tell));
        if state.step_minute_told(minute, &mut rng).is_finished {
            break;
        }
    }
    let report = state.into_report();

    assert!(saw_half_time);
    assert_eq!((report.home_goals, report.away_goals), (0, 1));
    let of_play =
        |event: &&MatchEvent| event.player_id.is_some() && event.event_type != EventType::Goal;
    assert_eq!(report.events.iter().filter(of_play).count(), 0);
}

fn trade(state: &mut LiveMatchState, one: &str, other: &str) -> Result<(), String> {
    state.apply_command(MatchCommand::SwapPlaces {
        side: Side::Home,
        player_id: one.to_string(),
        other_player_id: other.to_string(),
    })
}

/// Given an attacking full-back and a midfielder,
/// When they trade places,
/// Then each stands in the other's slot and line, and the role the new line refuses is dropped.
#[test]
fn two_men_who_trade_places_take_each_others_slot_and_line() {
    let mut rng = StdRng::seed_from_u64(5);
    let mut state = kicked_off(&mut rng);
    state
        .apply_command(MatchCommand::ChangePlayerRole {
            side: Side::Home,
            player_id: "home_1".to_string(),
            role: PlayerRole::AttackingFB,
        })
        .unwrap();

    trade(&mut state, "home_1", "home_6").unwrap();

    let players = &state.team(Side::Home).players;
    assert_eq!(
        (players[1].id.as_str(), players[1].position),
        ("home_6", Position::Defender)
    );
    assert_eq!(
        (players[6].id.as_str(), players[6].position),
        ("home_1", Position::Midfielder)
    );
    assert_eq!(players[6].role, PlayerRole::Standard);
}

/// Given a man who has been sent off and one who is not in the match,
/// When either is asked to trade places,
/// Then it is refused and nobody moves.
#[test]
fn nobody_trades_places_with_a_man_who_is_not_on_the_pitch() {
    let mut rng = StdRng::seed_from_u64(6);
    let mut state = kicked_off(&mut rng);
    let off = event(EventType::RedCard, Side::Home, "home_3");
    state.step_minute_told(told(vec![off]), &mut rng);
    let before: Vec<String> = state
        .team(Side::Home)
        .players
        .iter()
        .map(|p| p.id.clone())
        .collect();

    for gone in ["home_3", "away_3", "nobody"] {
        assert_eq!(
            trade(&mut state, "home_1", gone),
            Err("be.error.liveMatch.playerNotOnPitch".to_string())
        );
    }

    let after: Vec<String> = state
        .team(Side::Home)
        .players
        .iter()
        .map(|p| p.id.clone())
        .collect();
    assert_eq!(before, after);
}

/// Given two men who each set up a chance of the same worth, one of them in two different minutes,
/// When the match is rated,
/// Then what was told of a player adds up, and shows in his mark.
#[test]
fn what_is_told_of_a_players_craft_adds_up_in_his_mark() {
    let made = |player: &str| {
        let craft = Craft {
            chances_made: 0.3,
            ..Craft::default()
        };
        (player.to_string(), craft)
    };
    let mut rng = StdRng::seed_from_u64(3);
    let mut state = kicked_off(&mut rng);
    for minute in 0..45 {
        let craft = match minute {
            0 => vec![made("home_5"), made("home_6")],
            1 => vec![made("home_5")],
            _ => vec![],
        };
        let told = ToldMinute {
            craft,
            ..told(vec![])
        };
        state.step_minute_told(told, &mut rng);
    }
    let report = state.into_report();
    let [twice, once, never] =
        ["home_5", "home_6", "home_7"].map(|id| report.player_stats[id].rating);
    assert!(twice > once && once > never, "{twice}, {once}, {never}");
}
