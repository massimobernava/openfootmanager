//! The situations the viewer shows: different sides, orders and moments, so that each part of the
//! play can be watched where it matters.

use match_scene::model::{Attribute, Line, Opening, Player, Role, Setup, Tactics};
use match_scene::page::Example;
use match_scene::record::Recording;
use match_scene::squads::{
    counter, even_side, from_the_back, high_press, set_piece, setup, won_at,
};
use match_scene::{play_recorded, Outcome, SceneResult, Vec2};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

/// How far, either way, a player's attributes are from his side's level: nobody is 70 in everything.
const CHARACTER: f64 = 11.0;

pub fn all(scenes: u32, seed: u64) -> Vec<Example> {
    let ending_in = |title, end: End, situation: Situation| Example {
        title,
        note: String::new(),
        clubs: None,
        scenes: recorded(scenes, seed, end, situation),
    };
    let example = |title, situation| ending_in(title, |result| result.stats.shots > 0, situation);
    let mut examples = vec![
        example("counter", |index, rng| {
            counter(&side(70.0, rng), &side(70.0, rng), won_at(index))
        }),
        example("back", |_, rng| {
            from_the_back(&side(70.0, rng), &side(70.0, rng), Tactics::default())
        }),
        example("pressed", |_, rng| {
            let mut attack = side(70.0, rng);
            for name in ["GK", "LCB", "RCB", "DM"] {
                rate(&mut attack, name, Role::STANDARD, &BUILDER);
            }
            from_the_back(&attack, &side(70.0, rng), high_press())
        }),
        example("playmaker", |_, rng| {
            let mut attack = side(70.0, rng);
            rate(&mut attack, "LCM", Role::PLAYMAKER, &PLAYMAKER);
            setup(&attack, &side(70.0, rng), LEFT_MIDFIELDER)
        }),
        example("crosses", |index, rng| {
            let mut attack = side(70.0, rng);
            for wide in ["LW", "RW"] {
                rate(&mut attack, wide, Role::WIDE_FORWARD, &CROSSER);
            }
            rate(&mut attack, "ST", Role::TARGET_MAN, &HEADER);
            let wing = if index % 2 == 0 {
                LEFT_WINGER
            } else {
                RIGHT_WINGER
            };
            setup(&attack, &side(70.0, rng), wing)
        }),
        example("highLine", |index, rng| {
            let mut attack = side(70.0, rng);
            rate(&mut attack, "ST", Role::POACHER, &SPRINTER);
            Setup {
                defence: Tactics {
                    line_height: 11.0,
                    ..Tactics::default()
                },
                ..setup(&attack, &side(70.0, rng), LEFT_MIDFIELDER + index % 3)
            }
        }),
        ending_in(
            "trap",
            |result| result.outcome == Outcome::Offside,
            |index, rng| {
                let mut defence = side(70.0, rng);
                for name in ["LB", "LCB", "RCB", "RB"] {
                    rate(&mut defence, name, Role::STANDARD, &TOGETHER);
                }
                Setup {
                    defence: Tactics {
                        line_height: 5.0,
                        ..Tactics::default()
                    },
                    ..setup(&side(70.0, rng), &defence, index)
                }
            },
        ),
        example("press", |index, rng| Setup {
            defence: Tactics {
                pressers: 2,
                line_height: 4.0,
                ..Tactics::default()
            },
            ..setup(&side(70.0, rng), &side(70.0, rng), index)
        }),
        example("mismatch", |index, rng| {
            setup(&side(82.0, rng), &side(60.0, rng), index)
        }),
        example("tired", |index, rng| {
            let mut defence = side(70.0, rng);
            for player in &mut defence {
                player.condition = 50.0;
                player.breath = 40.0;
            }
            setup(&side(70.0, rng), &defence, index)
        }),
        example("dribbler", |_, rng| {
            let mut attack = side(70.0, rng);
            rate(&mut attack, "RW", Role::INSIDE_FORWARD, &DRIBBLER);
            setup(&attack, &side(70.0, rng), RIGHT_WINGER)
        }),
    ];
    examples.extend(set_pieces(scenes, seed));
    examples
}

fn set_pieces(scenes: u32, seed: u64) -> Vec<Example> {
    let example = |title, situation| Example {
        title,
        note: String::new(),
        clubs: None,
        scenes: recorded(scenes, seed, |result| result.stats.shots > 0, situation),
    };
    vec![
        example("corners", |index, rng| {
            let from_the_left = index % 2 == 0;
            let opening = Opening::Corner { from_the_left };
            set_piece(&side(70.0, rng), &side(70.0, rng), opening)
        }),
        example("freeKicks", |index, rng| {
            let places = [(83.0, 36.0), (86.0, 9.0), (79.0, 28.0), (90.0, 58.0)];
            let (x, y) = places[index % places.len()];
            let at = Vec2::new(x, y);
            set_piece(&side(70.0, rng), &side(70.0, rng), Opening::FreeKick { at })
        }),
        example("penalties", |_, rng| {
            set_piece(&side(70.0, rng), &side(70.0, rng), Opening::Penalty)
        }),
    ]
}

/// Places in `Setup::attackers` of an `even_side`: the forwards first, each line left to right.
const LEFT_WINGER: usize = 0;
const RIGHT_WINGER: usize = 2;
const LEFT_MIDFIELDER: usize = 3;

/// What the second half of an example's scenes have in common.
type End = fn(&SceneResult) -> bool;
type Situation = fn(usize, &mut StdRng) -> Setup;

type Ratings = [(Attribute, f64); 3];
const PLAYMAKER: Ratings = [
    (Attribute::Passing, 90.0),
    (Attribute::Vision, 91.0),
    (Attribute::Shooting, 80.0),
];
const BUILDER: Ratings = [
    (Attribute::Passing, 88.0),
    (Attribute::Vision, 86.0),
    (Attribute::Composure, 90.0),
];
const CROSSER: Ratings = [
    (Attribute::Passing, 86.0),
    (Attribute::Pace, 82.0),
    (Attribute::Dribbling, 80.0),
];
const HEADER: Ratings = [
    (Attribute::Aerial, 90.0),
    (Attribute::Strength, 86.0),
    (Attribute::Positioning, 82.0),
];
const SPRINTER: Ratings = [
    (Attribute::Pace, 92.0),
    (Attribute::Positioning, 84.0),
    (Attribute::Shooting, 82.0),
];
const TOGETHER: Ratings = [
    (Attribute::Positioning, 90.0),
    (Attribute::Teamwork, 88.0),
    (Attribute::Leadership, 86.0),
];
const DRIBBLER: Ratings = [
    (Attribute::Agility, 90.0),
    (Attribute::Dribbling, 90.0),
    (Attribute::Teamwork, 45.0),
];

/// Half of the scenes as they come, and half the next that end as asked, because most attacks
/// break down before anything happens.
fn recorded(scenes: u32, seed: u64, end: End, situation: Situation) -> Vec<Recording> {
    let as_they_come = scenes / 2;
    let mut played = (0u32..).map(|scene| {
        let mut rng = StdRng::seed_from_u64(seed.wrapping_add(u64::from(scene)));
        let setup = situation(scene as usize, &mut rng);
        play_recorded(&setup, &mut rng)
    });
    let first = played.by_ref().take(as_they_come as usize);
    let mut recorded: Vec<Recording> = first.map(|(_, recording)| recording).collect();
    let ending_so = played.filter(|(result, _)| end(result));
    recorded.extend(
        ending_so
            .take((scenes - as_they_come) as usize)
            .map(|(_, recording)| recording),
    );
    recorded
}

/// A side at this level whose players are not all alike.
fn side(level: f64, rng: &mut StdRng) -> Vec<Player> {
    let mut side = even_side(level);
    for player in &mut side {
        for attribute in Attribute::ALL.iter().copied() {
            let rating = level + rng.random_range(-CHARACTER..CHARACTER);
            player.attributes = player.attributes.with(attribute, rating.round());
        }
        if player.line == Line::Goalkeeper {
            player.role = Role::STANDARD;
        }
    }
    side
}

fn rate(side: &mut [Player], name: &str, role: Role, ratings: &Ratings) {
    for player in side.iter_mut().filter(|player| player.name == name) {
        player.role = role;
        for (attribute, rating) in ratings {
            player.attributes = player.attributes.with(*attribute, *rating);
        }
    }
}
