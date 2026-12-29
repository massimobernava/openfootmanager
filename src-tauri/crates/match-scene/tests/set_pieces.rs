//! Corners, free kicks, penalties, and what a foul costs.

use match_scene::lab::{run, Totals};
use match_scene::model::{Attribute, Opening, Player, Setup, GOAL};
use match_scene::record::{MomentKind, Recording};
use match_scene::squads::{counter, even_side, set_piece, setup, won_at};
use match_scene::{play, play_recorded, Card, Outcome, SceneResult, Vec2};
use rand::rngs::StdRng;
use rand::SeedableRng;

const SCENES: u32 = 6_000;
const CORNER: Opening = Opening::Corner {
    from_the_left: true,
};
const IN_FRONT_OF_GOAL: Opening = Opening::FreeKick {
    at: Vec2::new(83.0, 34.0),
};
const OUT_WIDE: Opening = Opening::FreeKick {
    at: Vec2::new(86.0, 9.0),
};

/// An even side with these attributes at `rating` in everybody, or in the goalkeeper alone.
fn side_with(attributes: &[Attribute], rating: f64, only: Option<&str>) -> Vec<Player> {
    let mut side = even_side(70.0);
    for player in &mut side {
        if only.is_none_or(|name| name == player.name) {
            for attribute in attributes {
                player.attributes = player.attributes.with(*attribute, rating);
            }
        }
    }
    side
}

fn goals(attack: &[Player], defence: &[Player], opening: Opening) -> f64 {
    taken(attack, defence, opening).share(Outcome::Goal)
}

fn taken(attack: &[Player], defence: &[Player], opening: Opening) -> Totals {
    run(SCENES, 1, |_| set_piece(attack, defence, opening))
}

fn watched(opening: Opening, seed: u64) -> Recording {
    let side = even_side(70.0);
    let scene = set_piece(&side, &side, opening);
    play_recorded(&scene, &mut StdRng::seed_from_u64(seed)).1
}

/// Given ordinary professionals,
/// When many penalties are taken,
/// Then about three in four go in.
#[test]
fn three_penalties_in_four_are_scored() {
    let side = even_side(70.0);
    let scored = goals(&side, &side, Opening::Penalty);
    assert!((0.70..0.82).contains(&scored), "{scored:.3}");
}

/// Given a cool finisher and a man who is neither, against a goalkeeper of 70, and then a goalkeeper
/// with and without reflexes,
/// When they take and face penalties,
/// Then both men make a difference.
#[test]
fn a_penalty_is_between_the_taker_and_the_goalkeeper() {
    let side = even_side(70.0);
    let feet_and_nerve = [Attribute::Shooting, Attribute::Composure];
    let taken_by = |rating| {
        goals(
            &side_with(&feet_and_nerve, rating, None),
            &side,
            Opening::Penalty,
        )
    };
    let reactions = [Attribute::Reflexes, Attribute::Agility];
    let faced_by = |rating| {
        goals(
            &side,
            &side_with(&reactions, rating, Some("GK")),
            Opening::Penalty,
        )
    };
    assert!(taken_by(90.0) > taken_by(45.0) + 0.1);
    assert!(faced_by(90.0) + 0.05 < faced_by(45.0));
}

/// Given ordinary sides,
/// When many corners are taken,
/// Then two to four in a hundred are scored, as in real matches.
#[test]
fn few_corners_are_scored() {
    let side = even_side(70.0);
    let scored = goals(&side, &side, CORNER);
    assert!((0.017..0.04).contains(&scored), "{scored:.4}");
}

/// Given a side strong in the air and one that is not,
/// When each takes corners, and when each defends them,
/// Then the first scores more and concedes fewer.
#[test]
fn a_side_good_in_the_air_gains_at_both_ends_of_a_corner() {
    let side = even_side(70.0);
    let headers = [Attribute::Aerial, Attribute::Strength];
    let (tall, short) = (
        side_with(&headers, 88.0, None),
        side_with(&headers, 52.0, None),
    );
    assert!(goals(&tall, &side, CORNER) > 1.3 * goals(&short, &side, CORNER));
    assert!(1.3 * goals(&side, &tall, CORNER) < goals(&side, &short, CORNER));
}

/// Given a side that plays together and one that does not,
/// When they take corners,
/// Then the first gets to more of them: it knows where the ball is meant to go.
#[test]
fn teamwork_wins_headers_at_a_corner() {
    let side = even_side(70.0);
    let headers = |rating| {
        let attack = side_with(&[Attribute::Teamwork], rating, None);
        taken(&attack, &side, CORNER).sum.headers_won
    };
    let (strangers, together) = (headers(45.0), headers(90.0));
    assert!(
        f64::from(together) > 1.1 * f64::from(strangers),
        "{strangers} {together}"
    );
}

/// Given a man who strikes a dead ball well and one who does not,
/// When each has free kicks in front of goal,
/// Then the first scores several times as many, though never often.
#[test]
fn a_specialist_scores_from_free_kicks() {
    let side = even_side(70.0);
    let scored = |rating| {
        let technique = [Attribute::Shooting, Attribute::Passing, Attribute::Vision];
        goals(
            &side_with(&technique, rating, None),
            &side,
            IN_FRONT_OF_GOAL,
        )
    };
    let (poor, specialist) = (scored(50.0), scored(92.0));
    assert!(specialist > 2.5 * poor, "{poor:.3} {specialist:.3}");
    assert!(specialist < 0.25, "{specialist:.3}");
}

/// Given free kicks in front of goal and out near the touchline,
/// When they are taken,
/// Then the first are mostly shot and the second put into the box.
#[test]
fn a_free_kick_is_shot_from_in_front_and_crossed_from_the_side() {
    let side = even_side(70.0);
    let crossed = |opening| {
        let totals = taken(&side, &side, opening);
        totals.each(f64::from(totals.sum.crosses))
    };
    let (in_front, wide) = (crossed(IN_FRONT_OF_GOAL), crossed(OUT_WIDE));
    assert!(in_front < 0.3 && wide > 0.9, "{in_front:.2} {wide:.2}");
}

/// Given a free kick,
/// When it is about to be taken,
/// Then no opponent is nearer than ten yards and no team-mate of the taker is beyond the line.
#[test]
fn everybody_waits_where_the_rules_have_him_at_a_free_kick() {
    for opening in [IN_FRONT_OF_GOAL, OUT_WIDE] {
        for seed in 0..200 {
            let recording = watched(opening, seed);
            let first = &recording.frames[0];
            for (player, at) in recording.players.iter().zip(&first.players) {
                if player.side == "attack" {
                    assert!(
                        at.x <= first.offside_line + 0.05,
                        "{} at {at:?}",
                        player.name
                    );
                } else {
                    assert!(at.distance(first.ball) > 8.5, "{} at {at:?}", player.name);
                }
            }
        }
    }
}

/// Given corners with men between the goalkeeper and his goal line,
/// When the first man meets the ball,
/// Then he is never offside: nobody is from a corner.
#[test]
fn nobody_is_offside_from_a_corner() {
    for seed in 0..1_500 {
        let recording = watched(CORNER, seed);
        let after_the_kick = recording
            .moments
            .iter()
            .find(|m| m.kind != MomentKind::Cross);
        let whistled = after_the_kick.is_some_and(|m| m.kind == MomentKind::Offside);
        assert!(!whistled, "seed {seed}");
    }
}

/// Given a goalkeeper who rules his area and one who does not,
/// When corners come in,
/// Then the first takes more of them out of the air.
#[test]
fn a_goalkeeper_good_in_the_air_comes_for_corners() {
    let side = even_side(70.0);
    let claims = |rating| {
        let keeper = side_with(
            &[Attribute::Aerial, Attribute::Handling],
            rating,
            Some("GK"),
        );
        taken(&side, &keeper, CORNER).share(Outcome::Claimed)
    };
    let (poor, good) = (claims(45.0), claims(92.0));
    // Waiting on his line he would have hardly any.
    assert!(good > 0.06 && good > 1.5 * poor, "{poor:.3} {good:.3}");
}

/// The results of many attacks and breaks against these defenders.
fn fouled_by(defence: &[Player]) -> Vec<SceneResult> {
    let side = even_side(70.0);
    let scene = |index: usize| -> Setup {
        if index.is_multiple_of(2) {
            setup(&side, defence, index)
        } else {
            counter(&side, defence, won_at(index))
        }
    };
    let results =
        (0..12_000u64).map(|seed| play(&scene(seed as usize), &mut StdRng::seed_from_u64(seed)));
    results.collect()
}

fn cards(results: &[SceneResult], wanted: fn(Card) -> bool) -> usize {
    let shown = results.iter().filter_map(|r| r.foul?.card);
    shown.filter(|card| wanted(*card)).count()
}

/// Given a side of hotheads and a calm one,
/// When both defend the same attacks,
/// Then the hotheads are booked more often.
#[test]
fn an_aggressive_side_is_booked_more() {
    let booked = |rating| {
        let results = fouled_by(&side_with(&[Attribute::Aggression], rating, None));
        cards(&results, |_| true)
    };
    let (calm, hot) = (booked(40.0), booked(95.0));
    assert!(hot as f64 > 1.4 * calm as f64, "{calm} {hot}");
}

/// Given a side all booked already and one with a clean slate,
/// When both defend the same attacks,
/// Then the first commits fewer fouls, and a caution there is a second yellow that sends a man off.
#[test]
fn a_booked_man_is_careful_and_goes_off_at_the_next_one() {
    let clean = even_side(70.0);
    let mut booked = clean.clone();
    for player in &mut booked {
        player.booked = true;
    }
    let (clean, booked) = (fouled_by(&clean), fouled_by(&booked));
    let fouls = |results: &[SceneResult]| results.iter().filter(|r| r.foul.is_some()).count();
    assert!(fouls(&booked) < fouls(&clean));
    assert_eq!(cards(&booked, |card| card == Card::Yellow), 0);
    assert!(cards(&booked, |card| card == Card::SecondYellow) > 0);
    assert_eq!(cards(&clean, |card| card == Card::SecondYellow), 0);
}

/// Given many attacks and breaks,
/// When men are sent off outright,
/// Then most had brought down one with only the goalkeeper to beat.
#[test]
fn the_last_man_is_the_one_sent_off() {
    let side = even_side(70.0);
    let (mut red, mut last_man) = (0, 0);
    for seed in 0..30_000u64 {
        let scene = counter(&side, &side, won_at(seed as usize));
        let result = play(&scene, &mut StdRng::seed_from_u64(seed));
        let Some(foul) = result.foul.filter(|foul| foul.card == Some(Card::Red)) else {
            continue;
        };
        let (_, recording) = play_recorded(&scene, &mut StdRng::seed_from_u64(seed));
        let end = &recording.frames[recording.frames.len() - 1];
        let him = end.players[foul.on];
        let covered = (0..recording.players.len()).any(|index| {
            let defends = recording.players[index].side == "defence" && index != foul.by;
            defends && end.players[index].x > him.x
        });
        red += 1;
        last_man += u32::from(!covered && him.distance(GOAL) < 45.0);
    }
    assert!(red > 5 && 2 * last_man > red, "{last_man} of {red}");
}

/// Given men who get hurt easily and others who seldom do,
/// When both play the same attacks,
/// Then the first go off more often, brought down or with nobody near them, and nobody does often.
#[test]
fn a_man_prone_to_injury_is_hurt_more() {
    let hurt = |risk: f64| {
        let mut side = even_side(70.0);
        for player in &mut side {
            player.injury_risk = risk;
        }
        let scenes = (0..40_000u64).map(|seed| {
            play(
                &setup(&side, &side, seed as usize),
                &mut StdRng::seed_from_u64(seed),
            )
        });
        let hurt: Vec<SceneResult> = scenes.filter(|result| result.hurt.is_some()).collect();
        let fouled = hurt.iter().filter(|result| result.foul.is_some()).count();
        (fouled, hurt.len() - fouled)
    };
    let (sound, fragile) = (hurt(0.5), hurt(3.0));
    assert!(fragile.0 > 2 * sound.0, "fouled: {} {}", sound.0, fragile.0);
    assert!(fragile.1 > 2 * sound.1, "alone: {} {}", sound.1, fragile.1);
    assert!(fragile.0 + fragile.1 < 800, "{fragile:?}");
}
