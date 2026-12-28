//! What a scene has to get right: the same seed replays, watching changes nothing, and each
//! attribute shows in the part of the play it is there for.

use match_scene::lab::{rate, with_attribute, Totals, Whose};
use match_scene::model::{Attribute, Role};
use match_scene::record::MomentKind;
use match_scene::squads::{even_side, setup, PLAYERS_A_SIDE};
use match_scene::{play, play_recorded, Outcome};
use rand::rngs::StdRng;
use rand::SeedableRng;

const SCENES: u32 = 4_000;

/// `measure` over many scenes with the attribute at 50 and at 90.
fn low_and_high(whose: Whose, attribute: Attribute, measure: fn(&Totals) -> f64) -> (f64, f64) {
    (
        measure(&with_attribute(SCENES, whose, attribute, 50.0)),
        measure(&with_attribute(SCENES, whose, attribute, 90.0)),
    )
}

/// Given the same sides and the same seed,
/// When the scene is played twice, once recorded,
/// Then it ends the same way with the same numbers: watching does not change it.
#[test]
fn recording_a_scene_does_not_change_it() {
    let side = even_side(70.0);
    for seed in 0..200 {
        let scene = setup(&side, &side, PLAYERS_A_SIDE, seed as usize);
        let unwatched = play(&scene, &mut StdRng::seed_from_u64(seed));
        let (watched, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        assert_eq!(unwatched, watched, "seed {seed}");
        assert_eq!(recording.outcome, Some(watched.outcome), "seed {seed}");
    }
}

/// Given many recorded scenes between good players,
/// When every player's movement is read off the frames,
/// Then nobody runs faster than a man can.
#[test]
fn nobody_outruns_a_sprinter() {
    let side = even_side(95.0);
    let mut fastest = 0.0f64;
    for seed in 0..100 {
        let scene = setup(&side, &side, PLAYERS_A_SIDE, seed as usize);
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        for frame in &recording.frames {
            fastest = frame.speeds.iter().copied().fold(fastest, f64::max);
        }
    }
    // 27 to 38 km/h: they do sprint, and not faster than the quickest professionals.
    assert!((7.5..10.5).contains(&fastest), "{fastest} m/s");
}

/// Given many recorded scenes,
/// When one ends in a goal,
/// Then a shot or a header came before it: a goal is never drawn on its own.
#[test]
fn a_goal_always_comes_from_a_shot() {
    let side = even_side(70.0);
    let mut goals = 0;
    for seed in 0..600 {
        let scene = setup(&side, &side, PLAYERS_A_SIDE, seed as usize);
        let (result, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        if result.outcome == Outcome::Goal {
            goals += 1;
            let kinds: Vec<_> = recording.moments.iter().map(|m| m.kind).collect();
            assert!(
                kinds.ends_with(&[MomentKind::Shot, MomentKind::Goal]),
                "{kinds:?}"
            );
        }
    }
    assert!(goals > 5, "only {goals} goals to look at");
}

/// Given passers with poor and with good vision,
/// When they look up,
/// Then the good ones notice far more of the team-mates they could use.
#[test]
fn vision_is_how_many_team_mates_he_notices() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Vision, |t| {
        rate(t.sum.mates_seen, t.sum.mates)
    });
    assert!(high > 1.8 * low, "{low} -> {high}");
}

/// Given passers with poor and with good vision,
/// When a mate runs in behind,
/// Then the good ones play it ahead of him more often: they read where he will be.
#[test]
fn vision_is_also_the_ball_ahead_of_the_run() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Vision, |t| {
        rate(t.sum.through_balls, t.sum.passes)
    });
    assert!(high > low + 0.05, "{low} -> {high}");
}

/// Given poor and good decision makers who see the same,
/// When they choose,
/// Then the good ones leave less of what they saw unused.
#[test]
fn decisions_are_how_close_he_comes_to_the_best_he_saw() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Decisions, |t| {
        t.sum.worth_missed / f64::from(t.sum.decisions)
    });
    assert!(high < 0.75 * low, "{low} -> {high}");
}

/// Given poor and good passers,
/// When they pass,
/// Then more of the good ones' passes reach a team-mate.
#[test]
fn passing_is_how_many_passes_arrive() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Passing, |t| {
        rate(t.sum.passes_received, t.sum.passes)
    });
    assert!(high > low + 0.02, "{low} -> {high}");
}

/// Given clumsy and agile attackers of the same speed and dribbling,
/// When a defender goes in on them,
/// Then the agile ones ride more tackles.
#[test]
fn agility_rides_tackles() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Agility, |t| {
        rate(t.sum.men_beaten, t.sum.tackles_tried)
    });
    assert!(high > low + 0.03, "{low} -> {high}");
}

/// Given selfish players and team players,
/// When a team-mate has the ball,
/// Then the team players make more runs for him.
#[test]
fn teamwork_is_work_off_the_ball() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Teamwork, |t| {
        t.each(f64::from(t.sum.runs))
    });
    assert!(high > 1.2 * low, "{low} -> {high}");
}

/// Given poor and good headers of the ball,
/// When a cross comes in,
/// Then the good ones win more of them.
#[test]
fn aerial_wins_headers() {
    let (low, high) = low_and_high(Whose::Attack, Attribute::Aerial, |t| {
        rate(t.sum.headers_won, t.sum.aerial_duels)
    });
    assert!(high > low + 0.1, "{low} -> {high}");
}

/// Given slow and quick goalkeepers,
/// When a shot is on target,
/// Then fewer of them beat the quick one.
#[test]
fn reflexes_keep_shots_out() {
    // Goals are rare: it takes more scenes than the other measures to tell this from luck.
    let beaten = |reflexes: f64| {
        let t = with_attribute(24_000, Whose::Goalkeeper, Attribute::Reflexes, reflexes);
        f64::from(t.outcomes[&Outcome::Goal]) / f64::from(t.sum.on_target)
    };
    let (low, high) = (beaten(50.0), beaten(90.0));
    assert!(high < 0.92 * low, "{low} -> {high}");
}

/// Given an outfield player's every attribute raised on its own,
/// When the scenes are counted,
/// Then none of them is worth half as many goals again: no attribute decides the scene.
#[test]
fn no_single_attribute_decides_the_scene() {
    let level = with_attribute(12_000, Whose::Attack, Attribute::Pace, 70.0);
    for attribute in [
        Attribute::Pace,
        Attribute::Agility,
        Attribute::Dribbling,
        Attribute::Shooting,
        Attribute::Decisions,
    ] {
        let raised = with_attribute(12_000, Whose::Attack, attribute, 88.0);
        let more = raised.share(Outcome::Goal) / level.share(Outcome::Goal);
        assert!(more < 1.5, "{attribute:?}: {more:.2} times the goals");
    }
}

/// Given two otherwise equal wingers, one told to stay wide and one told to come inside,
/// When they attack without the ball,
/// Then the first plays nearer the touchline: a role is where he goes, not how good he is.
#[test]
fn a_wide_forward_stays_wider_than_an_inside_forward() {
    let distance_from_the_centre = |role: Role| {
        let mut attack = even_side(70.0);
        for player in attack.iter_mut().filter(|player| player.name == "RW") {
            player.role = role;
        }
        let defence = even_side(70.0);
        let (mut metres, mut frames) = (0.0, 0.0);
        for seed in 0..300 {
            // Carrier 1 is the striker; the right winger is the third of the attack line.
            let scene = setup(&attack, &defence, PLAYERS_A_SIDE, 1);
            let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
            for frame in &recording.frames {
                metres += (frame.players[2].y - 34.0).abs();
                frames += 1.0;
            }
        }
        metres / frames
    };
    let wide = distance_from_the_centre(Role::WIDE_FORWARD);
    let inside = distance_from_the_centre(Role::INSIDE_FORWARD);
    assert!(
        wide > inside + 5.0,
        "wide {wide:.1} m, inside {inside:.1} m"
    );
}
