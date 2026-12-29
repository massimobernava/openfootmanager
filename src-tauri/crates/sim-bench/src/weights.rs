//! What each attribute is worth in each line, and each style, to both engines, against what it is worth
//! in a player's overall rating: where an engine leans on something the rating hardly counts, clubs of
//! the same strength end up far apart.
//!
//! Every couple of rounds each club has every attribute of each of its lines moved at random, all the men of the
//! line alike, and is given a style at random, so that one run tells them all apart: goals of
//! difference are then regressed on all of them together, and on which clubs are playing.

use std::path::Path;

use domain::player::{PlayerAttributes, Position as Slot};
use domain::team::PlayStyle;
use engine::Side;
use ofm_core::ai_tactics::blueprint_for;
use ofm_core::player_rating::natural_ovr;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::expected;
use crate::played_match::{play_fixture, Fixture, Match};
use crate::real_league::{league, STYLES};
use crate::scene_ab::in_parallel;

/// How far an attribute is moved, at most.
const MOVED_BY: i16 = 12;
/// And how far, at most, the whole line is moved besides: what a line is worth altogether shows
/// much more clearly this way than by adding up its attributes one by one.
const LINE_MOVED_BY: i16 = 10;
/// Matches played with the same draw: enough to keep every processor busy.
const TOGETHER: usize = 24;
const LINES: [&str; 4] = ["Goalkeeper", "Defence", "Midfield", "Attack"];

type Attribute = (&'static str, fn(&mut PlayerAttributes) -> &mut u8);
const ATTRIBUTES: [Attribute; 19] = [
    ("pace", |a| &mut a.pace),
    ("stamina", |a| &mut a.stamina),
    ("strength", |a| &mut a.strength),
    ("agility", |a| &mut a.agility),
    ("passing", |a| &mut a.passing),
    ("shooting", |a| &mut a.shooting),
    ("tackling", |a| &mut a.tackling),
    ("dribbling", |a| &mut a.dribbling),
    ("defending", |a| &mut a.defending),
    ("positioning", |a| &mut a.positioning),
    ("vision", |a| &mut a.vision),
    ("decisions", |a| &mut a.decisions),
    ("composure", |a| &mut a.composure),
    ("aggression", |a| &mut a.aggression),
    ("teamwork", |a| &mut a.teamwork),
    ("leadership", |a| &mut a.leadership),
    ("aerial", |a| &mut a.aerial),
    ("handling", |a| &mut a.handling),
    ("reflexes", |a| &mut a.reflexes),
];
const FIRST_STYLE: usize = LINES.len() * ATTRIBUTES.len();
const AT_HOME: usize = FIRST_STYLE + STYLES.len();
const RESTED: usize = AT_HOME + 1;
const FIRST_CLUB: usize = RESTED + 1;
/// How tired a whole side may come to a match, in points of condition.
const TIRED_BY: i16 = 30;

/// How a club differs this season from what it is.
struct Changed {
    /// Points on each attribute of each line, line by line.
    moved: Vec<i16>,
    style: usize,
    condition: i16,
}

impl Changed {
    fn at_random(rng: &mut StdRng) -> Self {
        let mut moved = Vec::with_capacity(FIRST_STYLE);
        for _ in LINES {
            let line = rng.random_range(-LINE_MOVED_BY..=LINE_MOVED_BY);
            for _ in ATTRIBUTES {
                moved.push(line + rng.random_range(-MOVED_BY..=MOVED_BY));
            }
        }
        Self {
            moved,
            style: rng.random_range(0..STYLES.len()),
            condition: 100 - rng.random_range(0..=TIRED_BY),
        }
    }

    fn apply(&self, line: usize, attributes: &mut PlayerAttributes) {
        let moved = &self.moved[line * ATTRIBUTES.len()..];
        for ((_, attribute), by) in ATTRIBUTES.iter().zip(moved) {
            let value = attribute(attributes);
            *value = (i16::from(*value) + by).clamp(1, 99) as u8;
        }
    }
}

/// What the home side has been given more of than the visitors: each attribute in each line, in tens of
/// points, then its style against theirs, the ground, how much fresher they are, and last which clubs they are.
fn differences(changed: &[Changed], home: usize, away: usize) -> Vec<f64> {
    let mut terms = vec![0.0; FIRST_CLUB + changed.len()];
    let moved = changed[home].moved.iter().zip(&changed[away].moved);
    for (term, (home, away)) in terms.iter_mut().zip(moved) {
        *term = f64::from(home - away) / 10.0;
    }
    terms[FIRST_STYLE + changed[home].style] += 1.0;
    terms[FIRST_STYLE + changed[away].style] -= 1.0;
    terms[AT_HOME] = 1.0;
    terms[RESTED] = f64::from(changed[home].condition - changed[away].condition) / 10.0;
    terms[FIRST_CLUB + home] = 1.0;
    terms[FIRST_CLUB + away] = -1.0;
    terms
}

/// The normal equations of three regressions on the same terms.
struct Regression {
    products: Vec<Vec<f64>>,
    against: [Vec<f64>; 3],
    squares: [f64; 3],
    matches: f64,
}

impl Regression {
    fn new(terms: usize) -> Self {
        Self {
            products: vec![vec![0.0; terms]; terms],
            against: [0, 1, 2].map(|_| vec![0.0; terms]),
            squares: [0.0; 3],
            matches: 0.0,
        }
    }

    fn add(&mut self, terms: &[f64], goals: [f64; 3]) {
        for (row, a) in self.products.iter_mut().zip(terms) {
            for (cell, b) in row.iter_mut().zip(terms) {
                *cell += a * b;
            }
        }
        for ((against, squares), goals) in self.against.iter_mut().zip(&mut self.squares).zip(goals)
        {
            for (cell, a) in against.iter_mut().zip(terms) {
                *cell += a * goals;
            }
            *squares += goals * goals;
        }
        self.matches += 1.0;
    }

    /// For each of the three, what every term is worth; and how far out the scenes' may be. A style is
    /// worth what it gives over the ordinary one. After the terms' own errors come the whole lines'.
    fn solve(&self) -> ([Vec<f64>; 3], Vec<f64>) {
        let terms = self.products.len();
        let mut inverse = self.products.clone();
        for (at, row) in inverse.iter_mut().enumerate() {
            // The styles add up to nothing between them, and so do the clubs, which leaves them short
            // of an answer. This gives one, and hardly moves the others.
            row[at] += 0.01;
            row.extend((0..terms).map(|other| f64::from(at == other)));
        }
        eliminate(&mut inverse);
        let of = |row: &[f64], which: usize| -> f64 {
            let pairs = row[terms..].iter().zip(&self.against[which]);
            pairs.map(|(a, b)| a * b).sum()
        };
        let mut worth = [0, 1, 2]
            .map(|which| -> Vec<f64> { inverse.iter().map(|row| of(row, which)).collect() });
        let explained: f64 = worth[1]
            .iter()
            .zip(&self.against[1])
            .map(|(a, b)| a * b)
            .sum();
        let variance = (self.squares[1] - explained) / (self.matches - terms as f64).max(1.0);
        let styles = FIRST_STYLE..AT_HOME;
        let error = |at: usize| {
            let own = inverse[at][terms + at];
            let spread = if styles.contains(&at) {
                let many = STYLES.len() as f64;
                let with = |other: usize| inverse[at][terms + other];
                let shared: f64 = styles.clone().map(with).sum();
                let all: f64 = styles
                    .clone()
                    .flat_map(|a| inverse[a][terms + FIRST_STYLE..terms + AT_HOME].iter())
                    .sum();
                own - 2.0 * shared / many + all / (many * many)
            } else {
                own
            };
            (variance * spread).max(0.0).sqrt()
        };
        let mut errors: Vec<f64> = (0..terms).map(error).collect();
        for line in 0..LINES.len() {
            let own = line * ATTRIBUTES.len()..(line + 1) * ATTRIBUTES.len();
            let rows = inverse[own.clone()].iter();
            let spread: f64 = rows
                .flat_map(|row| row[terms + own.start..terms + own.end].iter())
                .sum();
            errors.push((variance * spread).max(0.0).sqrt());
        }
        for worth in &mut worth {
            let ordinary = worth[styles.clone()].iter().sum::<f64>() / STYLES.len() as f64;
            for style in &mut worth[styles.clone()] {
                *style -= ordinary;
            }
        }
        (worth, errors)
    }
}

/// Gauss and Jordan, on a matrix that needs no change of rows: positive definite.
fn eliminate(rows: &mut [Vec<f64>]) {
    for pivot in 0..rows.len() {
        let by = rows[pivot][pivot];
        for cell in &mut rows[pivot] {
            *cell /= by;
        }
        let top = rows[pivot].clone();
        for (at, row) in rows.iter_mut().enumerate() {
            let by = row[pivot];
            if at != pivot && by != 0.0 {
                for (cell, above) in row.iter_mut().zip(&top) {
                    *cell -= by * above;
                }
            }
        }
    }
}

/// The line a man belongs to, by where he is at home.
fn line_of(position: &Slot) -> usize {
    match position.to_group_position() {
        Slot::Goalkeeper => 0,
        Slot::Defender => 1,
        Slot::Forward => 3,
        _ => 2,
    }
}

/// Plays `seasons`, each with other men and other styles, and prints what everything is worth.
pub fn run(save: &Path, seasons: u32, seed: u64) -> Result<(), String> {
    let mut league = league(save)?;
    let as_they_are: Vec<PlayerAttributes> = attributes_of(&league.fixture);
    let mut rng = StdRng::seed_from_u64(seed);
    let mut regression = Regression::new(FIRST_CLUB + league.clubs.len());
    for season in 0..seasons {
        let first = seed.wrapping_add(u64::from(season) * 1_000_003);
        for (round, meetings) in league.meetings.chunks(TOGETHER).enumerate() {
            let clubs = league.clubs.iter();
            let changed: Vec<Changed> = clubs.map(|_| Changed::at_random(&mut rng)).collect();
            change(&mut league.fixture, &league.clubs, &as_they_are, &changed);
            let fixture = &league.fixture;
            let first = first.wrapping_add((round * TOGETHER) as u64);
            let played = in_parallel(meetings.len() as u32, |nth| {
                let index = meetings[nth as usize].index;
                play_fixture(fixture, index, first.wrapping_add(u64::from(nth)))
            });
            for (meeting, one) in meetings.iter().zip(played) {
                let one = one?;
                let terms = differences(&changed, meeting.home, meeting.away);
                regression.add(&terms, goals_ahead(&one));
            }
        }
    }
    describe(&regression, &league.clubs);
    Ok(())
}

fn change(
    fixture: &mut Fixture,
    clubs: &[(String, String)],
    as_they_are: &[PlayerAttributes],
    changed: &[Changed],
) {
    let game = &mut fixture.game;
    let club_of = |id: &str| clubs.iter().position(|(club, _)| club == id);
    for (player, own) in game.players.iter_mut().zip(as_they_are) {
        if let Some(club) = player.team_id.as_deref().and_then(club_of) {
            player.attributes = own.clone();
            let line = line_of(&player.natural_position);
            changed[club].apply(line, &mut player.attributes);
            player.condition = changed[club].condition.clamp(0, 100) as u8;
            player.ovr = natural_ovr(player).round() as u8;
        }
    }
    for team in &mut game.teams {
        if let Some(club) = club_of(&team.id) {
            let style: PlayStyle = STYLES[changed[club].style].clone();
            team.tactics_phase = blueprint_for(&style);
            team.play_style = style;
        }
    }
}

fn attributes_of(fixture: &Fixture) -> Vec<PlayerAttributes> {
    let players = fixture.game.players.iter();
    players.map(|player| player.attributes.clone()).collect()
}

/// By how many goals the home side should win, and won, by the scenes and by the zone engine.
fn goals_ahead(played: &Match) -> [f64; 3] {
    let [home, away] = expected::goals(played.strength());
    let scenes = [Side::Home, Side::Away].map(|side| played.totals(side).goals);
    let zone = played.zone.map(f64::from);
    [home - away, scenes[0] - scenes[1], zone[0] - zone[1]]
}

fn describe(regression: &Regression, clubs: &[(String, String)]) {
    let ([should, scenes, zone], errors) = regression.solve();
    println!(
        "Goals of difference for ten points more in every man of a line, {} matches\n\
         (as it should be / scenes / zone engine, give or take)",
        regression.matches
    );
    print!("  {:<12}", "");
    for line in LINES {
        print!("{:>32}", line);
    }
    println!();
    let cell = |at: usize| {
        let of = [should[at], scenes[at], zone[at], errors[at]];
        format!("{:>8.2}{:>8.2}{:>8.2}  ±{:.2} ", of[0], of[1], of[2], of[3])
    };
    for (nth, (name, _)) in ATTRIBUTES.iter().enumerate() {
        let lines = (0..LINES.len()).map(|line| cell(line * ATTRIBUTES.len() + nth));
        println!("  {name:<12}{}", lines.collect::<Vec<_>>().concat());
    }
    let whole = |worth: &[f64], line: usize| -> f64 {
        let first = line * ATTRIBUTES.len();
        worth[first..first + ATTRIBUTES.len()].iter().sum()
    };
    let lines = (0..LINES.len()).map(|line| {
        let of = [&should, &scenes, &zone].map(|worth| whole(worth, line));
        let give_or_take = errors[should.len() + line];
        format!(
            "{:>8.2}{:>8.2}{:>8.2}  ±{give_or_take:.2} ",
            of[0], of[1], of[2]
        )
    });
    println!(
        "  {:<12}{}",
        "all of them",
        lines.collect::<Vec<_>>().concat()
    );
    for (nth, style) in STYLES.iter().enumerate() {
        println!("  {:<12}{}", format!("{style:?}"), cell(FIRST_STYLE + nth));
    }
    println!("  {:<12}{}", "at home", cell(AT_HOME));
    println!("  {:<12}{}", "10 fresher", cell(RESTED));
    println!("  Each club as it is, in an ordinary style");
    for (nth, (_, name)) in clubs.iter().enumerate() {
        println!("  {name:<28}{}", cell(FIRST_CLUB + nth));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Given matches decided by two things in known shares, and by the ground,
    /// When they are taken apart,
    /// Then each is given its share and the rest nothing.
    #[test]
    fn each_thing_is_given_its_own_share() {
        let mut rng = StdRng::seed_from_u64(3);
        let mut regression = Regression::new(FIRST_CLUB);
        for _ in 0..4_000 {
            let mut terms: Vec<f64> = (0..FIRST_CLUB)
                .map(|_| rng.random_range(-1.0..1.0))
                .collect();
            terms[AT_HOME] = 1.0;
            let goals = 0.8 * terms[0] - 0.3 * terms[25] + 0.2;
            regression.add(&terms, [goals, 2.0 * goals, 0.0]);
        }
        let ([one, twice, nothing], _) = regression.solve();
        let near = |value: f64, wanted: f64| (value - wanted).abs() < 0.01;
        assert!(near(one[0], 0.8) && near(one[25], -0.3) && near(one[7], 0.0));
        assert!(near(one[AT_HOME], 0.2));
        assert!(near(twice[0], 1.6) && near(nothing[0], 0.0));
    }
}
