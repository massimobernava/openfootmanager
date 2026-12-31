use super::*;
use crate::live_match_manager::{LiveMatchSession, MatchMode, create_live_match};
use crate::scene_match::report::{Told, tell};
use domain::player::PlayerAttributes;
use engine::{Craft, MatchCommand};
use match_scene::record::{Moment, MomentKind};
use match_scene::{Foul, SceneStats};

const FOUR_FOUR_TWO: [Slot; 11] = [
    Slot::Goalkeeper,
    Slot::LeftBack,
    Slot::CenterBack,
    Slot::CenterBack,
    Slot::RightBack,
    Slot::LeftMidfielder,
    Slot::CentralMidfielder,
    Slot::CentralMidfielder,
    Slot::RightMidfielder,
    Slot::Striker,
    Slot::Striker,
];

fn squad_player(id: String, club: &str, position: Slot, defending: u8) -> SquadPlayer {
    let attributes: PlayerAttributes = serde_json::from_value(serde_json::json!({
        "pace": 65, "stamina": 65, "strength": 65, "agility": 65, "passing": 65,
        "shooting": 65, "tackling": defending, "dribbling": 65, "defending": defending,
        "positioning": 65, "vision": 65, "decisions": 65, "composure": 65,
        "aggression": 65, "teamwork": 65, "leadership": 65, "handling": 65,
        "reflexes": 65, "aerial": 65
    }))
    .unwrap();
    let born = "1995-01-01".to_string();
    let mut player = SquadPlayer::new(
        id.clone(),
        id.clone(),
        id,
        born,
        "GB".into(),
        position.clone(),
        attributes,
    );
    player.natural_position = position;
    player.team_id = Some(club.to_string());
    player
}

/// A game with one match to play, "home" against "away", each a 4-4-2 with `bench` to come on:
/// (position, how good he is at defending), named "home-b0", "home-b1"...
pub(crate) fn game(bench: &[(Slot, u8)]) -> crate::game::Game {
    use chrono::{TimeZone, Utc};
    use domain::league::{Fixture, FixtureStatus, League};
    let (mut teams, mut players) = (Vec::new(), Vec::new());
    for club in ["home", "away"] {
        let name = || club.to_string();
        let mut team = domain::team::Team::new(
            name(),
            name(),
            name(),
            "GB".into(),
            "City".into(),
            "Ground".into(),
            10_000,
        );
        for (index, slot) in FOUR_FOUR_TWO.iter().enumerate() {
            let id = format!("{club}-{index}");
            team.starting_xi_ids.push(id.clone());
            players.push(squad_player(id, club, slot.clone(), 65));
        }
        for (index, (slot, defending)) in bench.iter().enumerate() {
            let id = format!("{club}-b{index}");
            players.push(squad_player(id, club, slot.clone(), *defending));
        }
        teams.push(team);
    }
    let day = Utc.with_ymd_and_hms(2025, 6, 15, 12, 0, 0).unwrap();
    let mut manager = domain::manager::Manager::new(
        "mgr".into(),
        "Test".into(),
        "Manager".into(),
        "1980-01-01".into(),
        "GB".into(),
    );
    manager.hire("home".into());
    let clock = crate::clock::GameClock::new(day);
    let mut game = crate::game::Game::new(clock, manager, teams, players, vec![], vec![]);
    game.league = Some(League {
        id: "league".into(),
        participant_ids: vec!["home".into(), "away".into()],
        fixtures: vec![Fixture {
            id: "fixture".into(),
            home_team_id: "home".into(),
            away_team_id: "away".into(),
            status: FixtureStatus::Scheduled,
            ..Default::default()
        }],
        ..Default::default()
    });
    game
}

/// The match kicked off and played as scenes, with the user on the home bench in a `Live` one.
fn session(bench: &[(Slot, u8)], mode: MatchMode) -> LiveMatchSession {
    let mut session = create_live_match(&game(bench), 0, mode, false).unwrap();
    session.play_as_scenes();
    session.step();
    session
}

/// What the scenes are asked with, for a session nobody has changed the shape of.
fn with_match<T>(session: &LiveMatchSession, ask: impl FnOnce(&Match<'_>) -> T) -> T {
    ask(&Match {
        state: &session.match_state,
        slots: [&FOUR_FOUR_TWO, &FOUR_FOUR_TWO],
        squads: &session.squad_players,
    })
}

/// A scene of the home side's, ended with this foul or this injury.
fn ending(session: &LiveMatchSession, foul: Option<Foul>, hurt: Option<usize>) -> Played {
    let mut scenes = SceneMatch::new(1);
    Played {
        side: Side::Home,
        minute: 10,
        start: Start::KickOff,
        next: Start::FreeKick {
            at: Vec2::new(60.0, 30.0),
        },
        scene: with_match(session, |match_now| scenes.scene(match_now, 10)),
        result: SceneResult {
            outcome: Outcome::Foul,
            foul,
            hurt,
            ended_at: Vec2::new(60.0, 30.0),
            stats: SceneStats::default(),
        },
        seed: 1,
        settling: 0.0,
    }
}

/// The place among everybody of the first of the defending side's outfield players.
const A_DEFENDER: usize = 11;

fn a_foul(card: Card) -> Option<Foul> {
    Some(Foul {
        by: A_DEFENDER,
        on: 2,
        card: Some(card),
    })
}

fn moment(kind: MomentKind, player: usize) -> Moment {
    Moment {
        time: 1.0,
        kind,
        player,
        likely: None,
    }
}

fn events(played: &Played, moments: &[Moment]) -> Vec<MatchEvent> {
    tell(played, moments).events
}

fn kinds(told: &[MatchEvent]) -> Vec<EventType> {
    told.iter().map(|event| event.event_type.clone()).collect()
}

/// Given an away defender shown a yellow card and then a second,
/// When the scenes go on within the minute,
/// Then he is booked in the first and gone after the second, and his side plays with ten.
#[test]
fn a_man_sent_off_is_gone_from_the_next_scene() {
    let session = session(&[], MatchMode::Instant);
    let mut scenes = SceneMatch::new(1);
    let booked = ending(&session, a_foul(Card::Yellow), None);
    let id = booked.who_is_booked().unwrap().1.id.clone();
    scenes.note_who_leaves(&booked);
    let after = with_match(&session, |m| scenes.scene(m, 11));
    assert!(after.defenders.iter().any(|p| p.id == id && p.booked));

    scenes.note_who_leaves(&ending(&session, a_foul(Card::SecondYellow), None));
    let after = with_match(&session, |m| scenes.scene(m, 12));

    assert_eq!((after.attackers.len(), after.defenders.len()), (10, 9));
    assert!(after.everybody().all(|p| p.id != id));
}

/// Given a side whose goalkeeper is sent off,
/// When the next scene is set up,
/// Then one of the others is in goal and no longer in the outfield.
#[test]
fn somebody_goes_in_goal_when_the_goalkeeper_is_sent_off() {
    let session = session(&[], MatchMode::Instant);
    let mut scenes = SceneMatch::new(1);
    scenes.goes_on_without("away-0");
    let after = with_match(&session, |m| scenes.scene(m, 30));
    assert_eq!(after.goalkeeper.line, Line::Goalkeeper);
    assert_eq!(after.defenders.len(), 9);
    assert!(after.defenders.iter().all(|p| p.id != after.goalkeeper.id));
}

/// Given a side with a man named for its corners,
/// When it has one, and when that man is no longer there,
/// Then he takes it, and after that somebody else does.
#[test]
fn the_man_named_for_it_takes_the_corner() {
    let mut session = session(&[], MatchMode::Instant);
    let order = MatchCommand::SetCornerTaker {
        side: Side::Home,
        player_id: "home-2".into(),
    };
    session.match_state.apply_command(order).unwrap();
    let mut scenes = SceneMatch::new(1);
    scenes.turn.start = Start::Corner {
        from_the_left: true,
    };
    let scene = with_match(&session, |m| scenes.scene(m, 40));
    assert_eq!(scene.attackers[scene.carrier].id, "home-2");
    scenes.goes_on_without("home-2");
    let scene = with_match(&session, |m| scenes.scene(m, 41));
    assert_ne!(scene.attackers[scene.carrier].id, "home-2");
}

/// Given a full-back and a winger who trade places,
/// When the next scene is set up,
/// Then each stands where the other stood.
#[test]
fn two_men_who_trade_places_trade_them_in_the_scenes_too() {
    let mut session = session(&[], MatchMode::Live);
    let where_is = |session: &LiveMatchSession, id: &str| {
        let [home, _] = session.elevens();
        let him = home.iter().find(|p| p.id == id).unwrap().clone();
        (him.line, him.label)
    };
    let (back, winger) = (where_is(&session, "home-4"), where_is(&session, "home-5"));
    assert_ne!(back, winger);

    session
        .apply_command(MatchCommand::SwapPlaces {
            side: Side::Home,
            player_id: "home-4".into(),
            other_player_id: "home-5".into(),
        })
        .unwrap();

    assert_eq!(where_is(&session, "home-4"), winger);
    assert_eq!(where_is(&session, "home-5"), back);
}

/// Given a pass that arrives, a shot and a goal,
/// When the report is told,
/// Then the pass counts, the goal is the shooter's and the passer has the assist.
#[test]
fn the_man_who_played_the_last_ball_has_the_assist() {
    let mut played = ending(&session(&[], MatchMode::Instant), None, None);
    played.result.outcome = Outcome::Goal;
    let told = events(
        &played,
        &[
            moment(MomentKind::Pass, 5),
            moment(MomentKind::Received, 9),
            moment(MomentKind::Shot, 9),
            moment(MomentKind::Goal, 9),
        ],
    );
    assert_eq!(kinds(&told), [EventType::PassCompleted, EventType::Goal]);
    assert_eq!(told[1].player_id, played.id_of(9));
    assert_eq!(told[1].secondary_player_id, played.id_of(5));
}

/// Given a pass, a rival who wins the ball, and a goal by a man who takes it back,
/// When the report is told,
/// Then nobody has the assist.
#[test]
fn a_ball_the_rivals_touched_is_nobodys_assist() {
    let mut played = ending(&session(&[], MatchMode::Instant), None, None);
    played.result.outcome = Outcome::Goal;
    let told = events(
        &played,
        &[
            moment(MomentKind::Pass, 5),
            moment(MomentKind::Intercepted, A_DEFENDER),
            moment(MomentKind::Shot, 9),
            moment(MomentKind::Goal, 9),
        ],
    );
    let goal = told.last().unwrap();
    assert_eq!(goal.event_type, EventType::Goal);
    assert_eq!(goal.secondary_player_id, None);
    assert_eq!(told[1].side, Side::Away);
}

/// Given a penalty saved and the rebound put in,
/// When the report is told,
/// Then it is a penalty missed and a goal like any other.
#[test]
fn the_rebound_of_a_penalty_is_not_a_goal_from_the_spot() {
    let mut played = ending(&session(&[], MatchMode::Instant), None, None);
    played.scene.opening = Opening::Penalty;
    played.result.outcome = Outcome::Goal;
    let scored = [moment(MomentKind::Shot, 9), moment(MomentKind::Goal, 9)];
    assert_eq!(kinds(&events(&played, &scored)), [EventType::PenaltyGoal]);

    let saved = [
        moment(MomentKind::Shot, 9),
        moment(MomentKind::Saved, 21),
        moment(MomentKind::Shot, 8),
        moment(MomentKind::Goal, 8),
    ];
    let told = events(&played, &saved);
    assert_eq!(kinds(&told), [EventType::PenaltyMiss, EventType::Goal]);
}

/// What a scene told of one player, added up.
fn craft_of(told: &Told, id: Option<String>) -> Craft {
    let mut all = Craft::default();
    for (player, craft) in &told.craft {
        if Some(player) == id.as_ref() {
            all.add(*craft);
        }
    }
    all
}

fn likely(kind: MomentKind, player: usize, likely: f64) -> Moment {
    Moment {
        likely: Some(likely),
        ..moment(kind, player)
    }
}

/// Given a difficult pass that puts a man in front of goal, and his shot wide,
/// When the report is told,
/// Then the passer made the chance, the shooter wasted it, and the pass was a hard one.
#[test]
fn a_missed_chance_is_told_of_both_who_made_it_and_who_missed_it() {
    let played = ending(&session(&[], MatchMode::Instant), None, None);
    let told = tell(
        &played,
        &[
            likely(MomentKind::ThroughBall, 5, 0.4),
            moment(MomentKind::Received, 9),
            likely(MomentKind::Shot, 9, 0.5),
            moment(MomentKind::OffTarget, 9),
        ],
    );
    let made = Craft {
        passes_expected: 0.49,
        chances_made: 0.5,
        ..Craft::default()
    };
    let wasted = Craft {
        chances_wasted: 0.5,
        ..Craft::default()
    };
    assert_eq!(craft_of(&told, played.id_of(5)), made);
    assert_eq!(craft_of(&told, played.id_of(9)), wasted);
}

/// Given a pass the passer took for all but certain, and one he took for hopeless,
/// When the report is told,
/// Then each was expected to arrive as often as such passes do, not as he saw it.
#[test]
fn a_pass_is_expected_to_arrive_as_often_as_such_passes_do() {
    let played = ending(&session(&[], MatchMode::Instant), None, None);
    let expected = |arrives: f64| {
        let told = tell(
            &played,
            &[
                likely(MomentKind::Pass, 5, arrives),
                moment(MomentKind::Received, 9),
            ],
        );
        craft_of(&told, played.id_of(5)).passes_expected
    };
    assert!((expected(0.98) - 0.89).abs() < 0.02, "{}", expected(0.98));
    assert!((expected(0.03) - 0.49).abs() < 0.08, "{}", expected(0.03));
}

/// Given a shot saved and the rebound put in,
/// When the report is told,
/// Then the goalkeeper kept out the first chance, and is credited with nothing for the second.
#[test]
fn a_save_is_told_of_the_goalkeeper_by_how_good_the_chance_was() {
    const THE_GOALKEEPER: usize = 21;
    let played = ending(&session(&[], MatchMode::Instant), None, None);
    let told = tell(
        &played,
        &[
            likely(MomentKind::Shot, 9, 0.3),
            moment(MomentKind::Saved, THE_GOALKEEPER),
            likely(MomentKind::Shot, 8, 0.6),
            moment(MomentKind::Goal, 8),
        ],
    );
    let saved = Craft {
        chances_saved: 0.3,
        ..Craft::default()
    };
    assert_eq!(craft_of(&told, played.id_of(THE_GOALKEEPER)), saved);
}

/// Given one good chance scored and one a defender blocked,
/// When the report is told,
/// Then the shooter wasted neither.
#[test]
fn a_goal_and_a_blocked_shot_are_no_wasted_chances() {
    let played = ending(&session(&[], MatchMode::Instant), None, None);
    let told = tell(
        &played,
        &[
            likely(MomentKind::Shot, 9, 0.5),
            moment(MomentKind::Blocked, A_DEFENDER),
            likely(MomentKind::Shot, 9, 0.5),
            moment(MomentKind::Goal, 9),
        ],
    );
    assert_eq!(craft_of(&told, played.id_of(9)), Craft::default());
}

/// Given matches between two clubs,
/// When they are played as scenes to the end,
/// Then the score, the shots and the cards of the report are those of the scenes.
#[test]
fn the_report_says_what_the_scenes_played() {
    let bench = [(Slot::CenterBack, 60), (Slot::Striker, 60)];
    let mut session = create_live_match(&game(&bench), 0, MatchMode::Instant, false).unwrap();
    session.play_as_scenes();
    let (mut goals, mut shots, mut cards) = ([0_u32; 2], [0_u32; 2], 0);
    loop {
        let in_play = session.match_state.next_minute().is_some();
        let finished = session.step().is_finished;
        if in_play {
            for one in session.scenes().unwrap().last_minute() {
                goals[one.side as usize] += u32::from(one.is_a_goal());
                shots[one.side as usize] += one.result.stats.shots;
                cards += u32::from(one.who_is_booked().is_some());
            }
        }
        if finished {
            break;
        }
    }
    let report = session.match_state.into_report();

    let shown = |event: &&MatchEvent| {
        matches!(
            event.event_type,
            EventType::YellowCard | EventType::SecondYellow | EventType::RedCard
        )
    };
    let reported = [report.home_goals, report.away_goals].map(u32::from);
    assert_eq!(reported, goals);
    let reported = [&report.home_stats, &report.away_stats].map(|side| u32::from(side.shots));
    assert_eq!(reported, shots);
    assert_eq!(report.events.iter().filter(shown).count(), cards as usize);
    assert!(shots.iter().sum::<u32>() > 5, "a match has shots in it");
}

/// Given an AI side with a better centre-back and a right-back on the bench,
/// When its right-back is hurt,
/// Then the right-back comes on; with nobody left to come on it plays with ten.
#[test]
fn an_ai_replaces_a_hurt_man_with_one_of_his_own_place() {
    let bench = [(Slot::CenterBack, 80), (Slot::RightBack, 66)];
    let mut session = session(&bench, MatchMode::Live);
    let mut scenes = SceneMatch::new(1);
    session.see_to_the_hurt(&mut scenes, Side::Away, "away-4");
    assert_eq!(
        session.match_state.team(Side::Away).players[4].id,
        "away-b1"
    );

    session.see_to_the_hurt(&mut scenes, Side::Away, "away-9");
    session.see_to_the_hurt(&mut scenes, Side::Away, "away-10");
    let scene = with_match(&session, |m| scenes.scene(m, 50));
    assert_eq!(scene.defenders.len(), 9);
}

/// Given the user's own man hurt and men on the bench,
/// When the minute ends,
/// Then nobody is sent on for him: that is the user's to do.
#[test]
fn the_users_hurt_man_waits_for_the_user() {
    let mut session = session(&[(Slot::RightBack, 66)], MatchMode::Live);
    let mut scenes = SceneMatch::new(1);
    session.see_to_the_hurt(&mut scenes, Side::Home, "home-4");
    assert_eq!(session.match_state.team(Side::Home).players[4].id, "home-4");
    let scene = with_match(&session, |m| scenes.scene(m, 50));
    assert!(scene.everybody().any(|p| p.id == "home-4"));
}

/// Given a club match,
/// When it kicks off with the experimental engine off, and on,
/// Then it is played as scenes only with it on.
#[test]
fn a_match_is_played_as_scenes_only_when_asked() {
    let mut game = game(&[]);
    assert!(!is_played_as_scenes(&game));
    game.scene_matches = true;
    assert!(is_played_as_scenes(&game));
}

/// Given the experimental engine on,
/// When two clubs the user has nothing to do with play in a league,
/// Then their match is played as scenes too.
#[test]
fn a_league_far_from_the_user_is_played_as_scenes() {
    let mut game = game(&[]);
    game.scene_matches = true;
    game.manager.team_id = Some("elsewhere".into());
    assert!(is_played_as_scenes(&game));
}

/// Given the experimental engine on,
/// When a cup and a tournament of national teams are asked how they are played,
/// Then the cup is played as scenes and the national teams are not.
#[test]
fn a_cup_is_played_as_scenes_and_national_teams_are_not() {
    use domain::league::CompetitionType;
    let mut game = game(&[]);
    game.scene_matches = true;
    let mut competition = domain::league::League {
        kind: CompetitionType::Cup,
        ..Default::default()
    };
    assert!(game.plays_as_scenes(&competition));
    competition.kind = CompetitionType::InternationalNation;
    assert!(!game.plays_as_scenes(&competition));
}

/// Given cup ties that must have a winner, played as scenes,
/// When they are level after ninety minutes,
/// Then the scenes go on in extra time, and a tie still level is settled on penalties.
#[test]
fn a_level_cup_tie_goes_to_extra_time_and_penalties() {
    let (mut extra_time, mut shootouts) = (0, 0);
    for seed in 1..=24 {
        let mut game = game(&[]);
        (game.scene_matches, game.seed) = (true, seed);
        let mut session = create_live_match(&game, 0, MatchMode::Instant, true).unwrap();
        let mut scenes_after_ninety = 0;
        while !session.step().is_finished {
            let minute = session.scenes().unwrap().last_minute();
            scenes_after_ninety += minute.iter().filter(|p| p.minute > 100).count();
        }
        let report = session.match_state.into_report();
        extra_time += usize::from(scenes_after_ninety > 0);
        if report.home_goals == report.away_goals {
            assert!(scenes_after_ninety > 0, "penalties with no extra time");
            assert_ne!(report.home_penalties, report.away_penalties);
            shootouts += 1;
        }
    }
    assert!(
        extra_time > shootouts && shootouts > 0,
        "{extra_time} {shootouts}"
    );
    assert!(extra_time < 24, "every tie went to extra time");
}

fn is_played_as_scenes(game: &crate::game::Game) -> bool {
    let session = create_live_match(game, 0, MatchMode::Instant, false).unwrap();
    session.scenes().is_some()
}

/// Given a match played as scenes, looked at after every step,
/// When it is over,
/// Then every goal was shown the minute it came, each scene once, and the film has the same scenes.
#[test]
fn every_goal_is_shown_once_when_it_comes() {
    use crate::scene_match::film::{Detail, MatchFilm, clips};
    let mut session = create_live_match(&game(&[]), 0, MatchMode::Instant, false).unwrap();
    session.play_as_scenes();
    let mut shown = Vec::new();
    loop {
        let minute = session.match_state.next_minute();
        let finished = session.step().is_finished;
        let new = session.scenes().unwrap().new_highlights();
        assert!(
            minute.is_some() || new.is_empty(),
            "an interval has no scenes"
        );
        shown.extend(clips(new, Detail::Promising));
        if finished {
            break;
        }
    }
    let film = MatchFilm::of(&session).unwrap();
    let report = session.match_state.into_report();
    let headlines: Vec<_> = shown.iter().map(|clip| clip.scene.clone()).collect();
    assert_eq!(film.summary().scenes, headlines);
    let goals = headlines.iter().filter(|h| h.outcome == Outcome::Goal);
    assert_eq!(
        goals.count(),
        usize::from(report.home_goals + report.away_goals)
    );
    let last = headlines.last().unwrap();
    assert_eq!(film.clip(last.index).as_ref(), shown.last());
    let fewer = headlines
        .iter()
        .filter(|h| h.detail <= Detail::Chances)
        .count();
    assert!(0 < fewer && fewer < headlines.len());
}

/// Given matches with goals for both sides,
/// When the goals are watched,
/// Then the ball ends in the goal on the right for the home side, on the left for the away side.
#[test]
fn each_side_scores_at_its_own_end_of_the_screen() {
    use crate::scene_match::film::{Detail, clips};
    let mut seen = [0; 2];
    for seed in 0..12 {
        let mut session = create_live_match(&game(&[]), 0, MatchMode::Instant, false).unwrap();
        session.rng = rng_from_u64(seed);
        session.play_as_scenes();
        session.run_to_completion();
        let highlights = session.scenes().unwrap().highlights().to_vec();
        for clip in clips(&highlights, Detail::Goals) {
            let end = clip.frames.last().unwrap().ball[0];
            assert!(if clip.scene.at_home {
                end > 100.0
            } else {
                end < 5.0
            });
            seen[usize::from(clip.scene.at_home)] += 1;
        }
    }
    assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
}

/// Given the league's round of today played with the experimental engine, then the next one,
/// When the films are asked for after each,
/// Then they are of the round just played alone.
#[test]
fn a_round_can_be_watched_until_the_next_one() {
    let mut game = game(&[]);
    game.scene_matches = true;
    let league = game.league.as_mut().unwrap();
    league.fixtures[0].date = "2025-06-15".into();
    league.fixtures[0].matchday = 1;
    let mut next = league.fixtures[0].clone();
    (next.id, next.date, next.matchday) = ("next".into(), "2025-06-22".into(), 2);
    league.fixtures.push(next);
    let watchable = |game: &crate::game::Game| -> Vec<String> {
        let films = game.round_films.iter();
        films.map(|film| film.fixture_id.clone()).collect()
    };
    crate::turn::simulate_other_matches(&mut game, "2025-06-15", None);
    assert_eq!(watchable(&game), ["fixture"]);
    crate::turn::simulate_other_matches(&mut game, "2025-06-22", None);
    assert_eq!(watchable(&game), ["next"]);
}

/// Given a round played as scenes in a league the user's club is not in,
/// When the films are asked for,
/// Then there are none: those of the user's own round stay.
#[test]
fn a_round_far_from_the_user_leaves_no_film() {
    let mut game = game(&[]);
    game.scene_matches = true;
    game.manager.team_id = Some("elsewhere".into());
    game.league.as_mut().unwrap().fixtures[0].date = "2025-06-15".into();
    crate::turn::simulate_other_matches(&mut game, "2025-06-15", None);
    let played = &game.league.as_ref().unwrap().fixtures[0];
    assert!(played.result.is_some());
    assert!(game.round_films.is_empty());
}

/// Given a match played as scenes to its end,
/// When the scene of each goal in the report is looked for by who scored it and when,
/// Then there is one, and it ends in a goal.
#[test]
fn every_goal_in_the_report_leads_to_its_scene() {
    let mut goals = 0;
    for seed in 1..=6 {
        let mut game = game(&[]);
        game.seed = seed;
        let mut session = create_live_match(&game, 0, MatchMode::Instant, false).unwrap();
        session.play_as_scenes();
        while !session.step().is_finished {}
        let film = film::MatchFilm::of(&session).unwrap().summary();
        let report = session.match_state.into_report();
        for goal in &report.events {
            if goal.event_type != EventType::Goal {
                continue;
            }
            let of_it = |event: &film::SceneEvent| {
                event.kind == EventType::Goal && event.player_id == goal.player_id
            };
            let scene = film
                .scenes
                .iter()
                .find(|scene| scene.minute == goal.minute && scene.tells.iter().any(of_it));
            assert_eq!(scene.expect("a goal nobody can see").outcome, Outcome::Goal);
            goals += 1;
        }
    }
    assert!(goals > 0, "nobody scored in six matches");
}
