//! The next match of a saved career, played with scenes: the squads, formations, roles and tactics
//! of the save, the game's own kick-off, substitutions and AI managers, and a scene for every
//! attack the zone engine brings into the final third.
//!
//! The scenes keep the score, and the managers see it. The zone engine still decides who has the
//! ball, when an attack comes, who is booked or hurt, and the penalties: a scene has none of them.

use std::collections::HashMap;
use std::path::Path;

use db::game_database::GameDatabase;
use db::game_persistence::GamePersistenceReader;
use domain::league::FixtureStatus;
use domain::player::Player as SquadPlayer;
use engine::{MatchSnapshot, Side, TacticsConfig, TeamData};
use match_scene::model::{Foot, Opening, Player, Role, Setup};
use match_scene::page::Example;
use match_scene::record::{Caption, MomentKind, Recording};
use match_scene::squads::{counter, setup, won_at};
use match_scene::{play, play_recorded, Outcome};
use ofm_core::game::Game;
use ofm_core::live_match_manager::{
    create_live_match, kick_off_live_match, LiveMatchSession, MatchMode,
};
use ofm_core::player_rating::formation_slots;
use ofm_core::seed::rng_from_u64;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::scene_ab::in_parallel;
use crate::scene_sides::{
    attributes, breaks_at_once, brings_it_up, foot, places, role, tactics, wind, Attack,
    AttackReader,
};

/// The match about to be played: the game on its day, and what the scenes need besides.
struct Fixture {
    game: Game,
    index: usize,
    extra_time: bool,
    feet: HashMap<String, Foot>,
}

/// One attack as it was played.
struct Played {
    attack: Attack,
    /// None for one that came to a penalty.
    scene: Option<Setup>,
    seed: u64,
    goals: u32,
}

impl Played {
    fn is_counter(&self) -> bool {
        let opening = self.scene.as_ref().map(|scene| scene.opening);
        matches!(opening, Some(Opening::Turnover { .. }))
    }
}

/// A whole match: its attacks, and the score the zone engine would have given.
struct Match {
    attacks: Vec<Played>,
    zone: [u32; 2],
}

/// One of the twenty-two who start.
struct Starter {
    side: Side,
    name: String,
    label: String,
    role: Role,
}

impl Starter {
    fn is(&self, player: &Player) -> bool {
        player.name == self.name && player.label == self.label
    }
}

pub fn run(save: &Path, matches: u32, seed: u64, page: Option<&Path>) -> Result<(), String> {
    let mut fixture = next_fixture(open_a_copy(save)?)?;
    let session = kick_off_live_match(
        &mut fixture.game,
        fixture.index,
        MatchMode::Instant,
        fixture.extra_time,
    )?;
    let first = session.match_state.snapshot();
    let sides = [
        eleven(&first, Side::Home, &fixture.feet),
        eleven(&first, Side::Away, &fixture.feet),
    ];
    println!("{}", fixture.game.clock.current_date.format("%d %b %Y"));
    describe(&first.home_team, &sides[0]);
    describe(&first.away_team, &sides[1]);
    if let Some(page) = page {
        let shown = watch(&fixture, seed)?;
        let html = match_scene::page::html(&shown).map_err(|e| e.to_string())?;
        std::fs::write(page, html).map_err(|e| e.to_string())?;
        println!("\nviewer: {}", page.display());
    }
    report(&fixture, &sides, matches, seed)
}

/// Reads a career without touching it: opening a save may bring it up to date, so a copy is opened.
fn open_a_copy(save: &Path) -> Result<Game, String> {
    let copy = std::env::temp_dir().join(format!("ofm-real-match-{}.db", std::process::id()));
    std::fs::copy(save, &copy).map_err(|e| e.to_string())?;
    let game = GameDatabase::open(&copy).and_then(|db| GamePersistenceReader::read_game(&db));
    std::fs::remove_file(&copy).map_err(|e| e.to_string())?;
    game
}

/// Lives the days up to the user's next match, as the game does, so that the players come to it as
/// rested as they will.
fn next_fixture(mut game: Game) -> Result<Fixture, String> {
    let club = game
        .manager
        .team_id
        .clone()
        .ok_or("nobody manages a club")?;
    let next = |game: &Game| {
        let fixtures = &game.league.as_ref()?.fixtures;
        fixtures
            .iter()
            .enumerate()
            .filter(|(_, f)| f.status == FixtureStatus::Scheduled)
            .filter(|(_, f)| f.home_team_id == club || f.away_team_id == club)
            .min_by(|(_, a), (_, b)| a.date.cmp(&b.date))
            .map(|(index, f)| (index, f.date.clone()))
    };
    loop {
        let (index, date) = next(&game).ok_or("no match left to play")?;
        let today = game.clock.current_date.format("%Y-%m-%d").to_string();
        if today >= date {
            let feet = game.players.iter().map(his_foot).collect();
            return Ok(Fixture {
                extra_time: ofm_core::matchday::fixture_allows_extra_time(&game, index),
                game,
                index,
                feet,
            });
        }
        ofm_core::turn::process_day(&mut game);
    }
}

fn his_foot(player: &SquadPlayer) -> (String, Foot) {
    (player.id.clone(), foot(player.footedness))
}

fn team(match_now: &MatchSnapshot, side: Side) -> &TeamData {
    match side {
        Side::Home => &match_now.home_team,
        Side::Away => &match_now.away_team,
    }
}

fn tactics_of(match_now: &MatchSnapshot, side: Side) -> &TacticsConfig {
    &team(match_now, side).tactics
}

/// A side as it stands on the pitch now: who has been sent off is gone, who has come on has the
/// place of the man he replaced.
fn eleven(match_now: &MatchSnapshot, side: Side, feet: &HashMap<String, Foot>) -> Vec<Player> {
    let team = team(match_now, side);
    let takers = match side {
        Side::Home => &match_now.home_set_pieces,
        Side::Away => &match_now.away_set_pieces,
    };
    team.players
        .iter()
        .zip(places(&formation_slots(&team.formation)))
        .filter(|(player, _)| !match_now.sent_off.contains(&player.id))
        .map(|(player, place)| Player {
            name: player.name.clone(),
            label: place.label.to_string(),
            line: place.line,
            lane: place.lane,
            ahead: place.ahead,
            attributes: attributes(player),
            condition: f64::from(player.condition),
            breath: wind(f64::from(player.condition)),
            captain: takers.captain.as_ref() == Some(&player.id),
            foot: feet.get(&player.id).copied().unwrap_or(Foot::Right),
            role: role(player.role),
        })
        .collect()
}

/// The scene an attack is played as.
fn scene_of(
    attack: &Attack,
    match_now: &MatchSnapshot,
    feet: &HashMap<String, Foot>,
    rng: &mut StdRng,
) -> Setup {
    let other = attack.side.opposite();
    let attacking = eleven(match_now, attack.side, feet);
    let defending = eleven(match_now, other, feet);
    let told = tactics_of(match_now, attack.side);
    let against = tactics_of(match_now, other);
    let breaks = attack.just_won && rng.random_bool(breaks_at_once(told, against));
    let mut scene = if breaks {
        let at = won_at(rng.random_range(0..1000));
        counter(&attacking, &defending, at)
    } else {
        setup(&attacking, &defending, 0)
    };
    scene.carrier = who_brings_it_up(&scene.attackers, rng);
    scene.attack = tactics(told);
    scene.defence = tactics(against);
    scene
}

fn who_brings_it_up(attackers: &[Player], rng: &mut StdRng) -> usize {
    let all: f64 = attackers.iter().map(brings_it_up).sum();
    let mut left = rng.random::<f64>() * all;
    attackers
        .iter()
        .position(|player| {
            left -= brings_it_up(player);
            left < 0.0
        })
        .unwrap_or(0)
}

/// Plays the match from its kick-off.
fn play_match(fixture: &Fixture, seed: u64) -> Result<Match, String> {
    let mut session: LiveMatchSession = create_live_match(
        &fixture.game,
        fixture.index,
        MatchMode::Instant,
        fixture.extra_time,
    )?;
    session.rng = rng_from_u64(seed);
    let mut rng = StdRng::seed_from_u64(seed ^ 0x5CE4E);
    let mut reader = AttackReader::default();
    let mut played = Match {
        attacks: Vec::new(),
        zone: [0, 0],
    };
    let mut score = [0u32; 2];
    loop {
        let minute = session.step();
        for goal in minute.events.iter().filter(|event| event.is_goal()) {
            played.zone[goal.side as usize] += 1;
        }
        let found = reader.read(&minute.events);
        if !found.is_empty() {
            let match_now = session.match_state.snapshot();
            for attack in found {
                let seed: u64 = rng.random();
                let scene = (!attack.penalty)
                    .then(|| scene_of(&attack, &match_now, &fixture.feet, &mut rng));
                let goals = scene.as_ref().map_or(attack.penalty_goals, |scene| {
                    let mut rng = StdRng::seed_from_u64(seed);
                    u32::from(play(scene, &mut rng).outcome == Outcome::Goal)
                });
                score[attack.side as usize] += goals;
                played.attacks.push(Played {
                    attack,
                    scene,
                    seed,
                    goals,
                });
            }
        }
        if minute.is_finished {
            return Ok(played);
        }
        // The managers answer the score the scenes made, not the zone engine's.
        let shown = score.map(|goals| u8::try_from(goals).unwrap_or(u8::MAX));
        session.match_state.test_set_score(shown[0], shown[1]);
    }
}

/// One match to look at, a half under each button.
fn watch(fixture: &Fixture, seed: u64) -> Result<Vec<Example>, String> {
    let state = create_live_match(
        &fixture.game,
        fixture.index,
        MatchMode::Instant,
        fixture.extra_time,
    )?;
    let names = [Side::Home, Side::Away].map(|side| state.match_state.team(side).name.clone());
    let mut halves = [Vec::new(), Vec::new()];
    let mut score = [0u32; 2];
    println!("\nOne match:");
    for played in play_match(fixture, seed)?.attacks {
        let side = played.attack.side as usize;
        score[side] += played.goals;
        let score = format!("{}-{}", score[0], score[1]);
        let minute = played.attack.minute;
        let Some(scene) = &played.scene else {
            println!("  {minute:>3}' {}: penalty, {score}", names[side]);
            continue;
        };
        let mut rng = StdRng::seed_from_u64(played.seed);
        let (_, mut recording) = play_recorded(scene, &mut rng);
        if played.goals > 0 {
            let by = scorer(&recording).unwrap_or_default();
            println!("  {minute:>3}' {}: {by}, {score}", names[side]);
        }
        recording.caption = Some(Caption {
            minute,
            attacking: names[side].clone(),
            began: if played.is_counter() {
                "counterAttack"
            } else {
                "settledAttack"
            },
            score,
        });
        halves[usize::from(minute > 45)].push(recording);
    }
    println!("  {} {}-{} {}", names[0], score[0], score[1], names[1]);
    let note = format!("{} {}-{} {}.", names[0], score[0], score[1], names[1]);
    let [first, second] = halves;
    let half = |title, scenes| Example {
        title,
        note: note.clone(),
        scenes,
    };
    Ok(vec![half("firstHalf", first), half("secondHalf", second)])
}

fn scorer(recording: &Recording) -> Option<String> {
    let shot = recording
        .moments
        .iter()
        .rfind(|moment| moment.kind == MomentKind::Shot)?;
    Some(recording.players[shot.player].name.clone())
}

fn describe(team: &TeamData, players: &[Player]) {
    println!(
        "\n{} · {} · {:?}",
        team.name, team.formation, team.play_style
    );
    println!("  {:?}", team.tactics);
    for player in players {
        println!(
            "  {:<4}{:<14}{:<16}condition {:.0}{}",
            player.label,
            player.name,
            player.role.name,
            player.condition,
            if player.captain { "  captain" } else { "" }
        );
    }
}

/// What a man did over some scenes, his side's goals with them.
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    scored: f64,
    conceded: f64,
    /// Mean metres from his own goal line with his side attacking and with it defending, as sums
    /// over the moments counted.
    up: (f64, f64),
    back: (f64, f64),
    touches: f64,
    shots: f64,
    goals: f64,
}

impl Tally {
    fn add(&mut self, other: &Self) {
        self.scored += other.scored;
        self.conceded += other.conceded;
        self.up = (self.up.0 + other.up.0, self.up.1 + other.up.1);
        self.back = (self.back.0 + other.back.0, self.back.1 + other.back.1);
        self.touches += other.touches;
        self.shots += other.shots;
        self.goals += other.goals;
    }
}

/// Plays a match's scenes again, with one of `men` in another role if `change` says so, and counts
/// what each of them did.
fn again(played: &Match, men: &[Starter], change: Option<(usize, Role)>) -> Vec<Tally> {
    let mut tallies = vec![Tally::default(); men.len()];
    for attack in &played.attacks {
        let Some(mut scene) = attack.scene.clone() else {
            continue;
        };
        if let Some((man, role)) = change {
            let man = &men[man];
            let side = if attack.attack.side == man.side {
                &mut scene.attackers
            } else {
                &mut scene.defenders
            };
            for player in side.iter_mut().filter(|player| man.is(player)) {
                player.role = role;
            }
        }
        let mut rng = StdRng::seed_from_u64(attack.seed);
        let (result, recording) = play_recorded(&scene, &mut rng);
        let goal = f64::from(u8::from(result.outcome == Outcome::Goal));
        for (man, tally) in men.iter().zip(&mut tallies) {
            let his = attack.attack.side == man.side;
            if his {
                tally.scored += goal;
            } else {
                tally.conceded += goal;
            }
            count(tally, &recording, man, his);
        }
    }
    tallies
}

fn count(tally: &mut Tally, recording: &Recording, man: &Starter, attacking: bool) {
    let him = recording.players.iter().position(|player| {
        player.name == man.name
            && player.label == man.label
            && (player.side == "attack") == attacking
    });
    let Some(him) = him else {
        return;
    };
    for frame in recording.frames.iter().step_by(5) {
        let at = frame.players[him].x;
        if attacking {
            tally.up = (tally.up.0 + at, tally.up.1 + 1.0);
        } else {
            tally.back = (tally.back.0 + 105.0 - at, tally.back.1 + 1.0);
        }
    }
    let his = recording.moments.iter().filter(|m| m.player == him);
    let shots = his.filter(|m| m.kind == MomentKind::Shot).count() as f64;
    tally.shots += shots;
    if recording.outcome == Some(Outcome::Goal) {
        let last = recording
            .moments
            .iter()
            .rfind(|m| m.kind == MomentKind::Shot);
        tally.goals += f64::from(u8::from(last.is_some_and(|m| m.player == him)));
    }
    // Every spell with the ball at his feet.
    let mut last = None;
    for frame in &recording.frames {
        if frame.carrier == Some(him) && last != Some(him) {
            tally.touches += 1.0;
        }
        last = frame.carrier;
    }
}

fn starters(sides: &[Vec<Player>; 2]) -> Vec<Starter> {
    let mut found = Vec::new();
    for (side, players) in [Side::Home, Side::Away].into_iter().zip(sides) {
        found.extend(players.iter().map(|player| Starter {
            side,
            name: player.name.clone(),
            label: player.label.clone(),
            role: player.role,
        }));
    }
    found
}

/// What one match of many came to.
struct Outing {
    scenes: [u32; 2],
    zone: [u32; 2],
    attacks: [u32; 2],
    counters: [u32; 2],
    counter_goals: [u32; 2],
    /// Man by man.
    men: Vec<Tally>,
    /// The same with him a standard player of his position, for one who has a role.
    standard: Vec<Option<Tally>>,
}

fn outing(fixture: &Fixture, men: &[Starter], seed: u64) -> Result<Outing, String> {
    let played = play_match(fixture, seed)?;
    let of = |side: Side, value: fn(&Played) -> u32| {
        let his = played.attacks.iter().filter(|p| p.attack.side == side);
        his.map(value).sum::<u32>()
    };
    let both = |value: fn(&Played) -> u32| [of(Side::Home, value), of(Side::Away, value)];
    Ok(Outing {
        scenes: both(|p| p.goals),
        zone: played.zone,
        attacks: both(|_| 1),
        counters: both(|p| u32::from(p.is_counter())),
        counter_goals: both(|p| p.goals * u32::from(p.is_counter())),
        men: again(&played, men, None),
        standard: (0..men.len())
            .map(|man| {
                (men[man].role != Role::STANDARD)
                    .then(|| again(&played, men, Some((man, Role::STANDARD)))[man])
            })
            .collect(),
    })
}

fn report(
    fixture: &Fixture,
    sides: &[Vec<Player>; 2],
    matches: u32,
    seed: u64,
) -> Result<(), String> {
    let men = starters(sides);
    let outings: Vec<Outing> = in_parallel(matches, |index| {
        outing(fixture, &men, seed.wrapping_add(1 + u64::from(index)))
    })
    .into_iter()
    .collect::<Result<_, _>>()?;
    let n = f64::from(matches.max(1));
    println!("\n{matches} matches, the home side first");
    for (name, score) in [
        ("scenes", (|o| o.scenes) as fn(&Outing) -> [u32; 2]),
        ("zone engine", |o| o.zone),
    ] {
        let share = |wanted: std::cmp::Ordering| {
            let such = outings
                .iter()
                .map(score)
                .filter(|s| s[0].cmp(&s[1]) == wanted);
            100.0 * such.count() as f64 / n
        };
        println!(
            "  {name:<12} won {:>4.1}%  drawn {:>4.1}%  lost {:>4.1}%   goals {:.2} - {:.2}",
            share(std::cmp::Ordering::Greater),
            share(std::cmp::Ordering::Equal),
            share(std::cmp::Ordering::Less),
            mean(&outings, |o| score(o)[0]),
            mean(&outings, |o| score(o)[1]),
        );
    }
    for (name, value) in [
        ("attacks", (|o| o.attacks) as fn(&Outing) -> [u32; 2]),
        ("counter-attacks", |o| o.counters),
        ("goals from them", |o| o.counter_goals),
    ] {
        let [home, away] = [0, 1].map(|side| mean(&outings, |o| value(o)[side]));
        println!("  {name:<16}{home:>6.2} - {away:.2}");
    }
    report_men(&men, &outings);
    report_roles(&men, &outings);
    Ok(())
}

fn mean(outings: &[Outing], value: impl Fn(&Outing) -> u32) -> f64 {
    outings.iter().map(|o| f64::from(value(o))).sum::<f64>() / outings.len().max(1) as f64
}

fn total<'a>(tallies: impl Iterator<Item = &'a Tally>) -> Tally {
    let mut sum = Tally::default();
    for tally in tallies {
        sum.add(tally);
    }
    sum
}

fn metres(sum: (f64, f64)) -> f64 {
    sum.0 / sum.1.max(1.0)
}

fn report_men(men: &[Starter], outings: &[Outing]) {
    let n = outings.len().max(1) as f64;
    println!("\nEach starter, a match; metres from his own goal line");
    println!(
        "  {:<34}{:>10}{:>10}{:>12}{:>8}{:>8}",
        "", "attacking", "defending", "on the ball", "shots", "goals"
    );
    for (index, man) in men.iter().enumerate() {
        let sum = total(outings.iter().map(|outing| &outing.men[index]));
        println!(
            "  {:<4}{:<13}{:<17}{:>10.1}{:>10.1}{:>12.1}{:>8.2}{:>8.2}",
            man.label,
            man.name,
            man.role.name,
            metres(sum.up),
            metres(sum.back),
            sum.touches / n,
            sum.shots / n,
            sum.goals / n
        );
    }
}

/// Each man's role against the same scenes with him in none.
fn report_roles(men: &[Starter], outings: &[Outing]) {
    let n = outings.len().max(1) as f64;
    println!("\nWhat each role changes a match, against the same man standard");
    println!(
        "  {:<34}{:>12}{:>12}{:>12}{:>14}{:>14}",
        "", "m attacking", "m defending", "on the ball", "goals for", "goals against"
    );
    for (index, man) in men.iter().enumerate() {
        let pairs: Vec<(&Tally, &Tally)> = outings
            .iter()
            .filter_map(|o| Some((&o.men[index], o.standard[index].as_ref()?)))
            .collect();
        if pairs.is_empty() {
            continue;
        }
        let his = total(pairs.iter().map(|pair| pair.0));
        let standard = total(pairs.iter().map(|pair| pair.1));
        // Give or take one standard error.
        let changed = |value: fn(&Tally) -> f64| {
            let each = pairs.iter().map(|(with, out)| value(with) - value(out));
            let mean = each.clone().sum::<f64>() / n;
            let spread = each.map(|d| (d - mean).powi(2)).sum::<f64>() / n;
            format!("{mean:+.2} ±{:.2}", (spread / n).sqrt())
        };
        println!(
            "  {:<4}{:<13}{:<17}{:>+12.1}{:>+12.1}{:>+12.1}{:>14}{:>14}",
            man.label,
            man.name,
            man.role.name,
            metres(his.up) - metres(standard.up),
            metres(his.back) - metres(standard.back),
            (his.touches - standard.touches) / n,
            changed(|t| t.scored),
            changed(|t| t.conceded),
        );
    }
}
