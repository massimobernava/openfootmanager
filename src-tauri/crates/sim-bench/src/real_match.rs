//! The next match of a saved career, played with scenes (`played_match`), many times over: how it
//! ends, what each man does in it, and what his role changes.

use std::path::Path;

use engine::{Side, TeamData};
use match_scene::flow::Start;
use match_scene::highlight::{rating, rating_in_a_match, Detail};
use match_scene::model::{Player, Role};
use match_scene::page::Example;
use match_scene::record::{Caption, MomentKind, Recording};
use match_scene::{play_recorded, Outcome};
use ofm_core::live_match_manager::{kick_off_live_match, MatchMode};
use rand::rngs::StdRng;
use rand::SeedableRng;

use crate::played_match::{
    eleven, next_fixture, open_a_copy, play_match, Absences, Fixture, Match, Totals,
};
use crate::scene_ab::in_parallel;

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
        eleven(&first, Side::Home, &fixture.feet, &Absences::default()),
        eleven(&first, Side::Away, &fixture.feet, &Absences::default()),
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

/// One match to look at, a half under each button.
fn watch(fixture: &Fixture, seed: u64) -> Result<Vec<Example>, String> {
    let mut halves = [Vec::new(), Vec::new()];
    let mut score = [0u32; 2];
    let played = play_match(fixture, seed)?;
    let names = &played.names;
    println!("\nOne match:");
    for one in &played.scenes {
        let side = one.side as usize;
        let ahead_by = i64::from(score[side]) - i64::from(score[1 - side]);
        score[side] += one.goals;
        let score = format!("{}-{}", score[0], score[1]);
        let minute = one.minute;
        let mut rng = StdRng::seed_from_u64(one.seed);
        let (result, mut recording) = play_recorded(&one.scene, &mut rng);
        if one.goals > 0 {
            let by = scorer(&recording).unwrap_or_default();
            println!(
                "  {minute:>3}' {}: {by} ({}), {score}",
                names[side],
                one.began()
            );
        } else if one.start == Start::Penalty {
            println!("  {minute:>3}' {}: penalty missed, {score}", names[side]);
        }
        if let Some((his, player, card)) = one.who_is_booked() {
            println!(
                "  {minute:>3}' {}: {card:?}, {}",
                names[his as usize], player.name
            );
        }
        if let Some((his, player)) = one.who_is_hurt() {
            println!(
                "  {minute:>3}' {}: {} is hurt",
                names[his as usize], player.name
            );
        }
        recording.caption = Some(Caption {
            minute,
            attacking: names[side].clone(),
            began: one.began(),
            score,
            at_home: one.side == Side::Home,
            rating: rating(&result),
            rating_in_match: rating_in_a_match(&result, minute, ahead_by),
            since_the_last: one.follows_on().then_some(one.settling),
        });
        recording.thin_out(2);
        halves[usize::from(one.second_half)].push(recording);
    }
    println!("  {} {}-{} {}", names[0], score[0], score[1], names[1]);
    let note = format!("{} {}-{} {}.", names[0], score[0], score[1], names[1]);
    let [first, second] = halves;
    let half = |title, scenes| Example {
        title,
        note: note.clone(),
        clubs: Some(played.names.clone()),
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
    for attack in &played.scenes {
        let mut scene = attack.scene.clone();
        if let Some((man, role)) = change {
            let man = &men[man];
            let side = if attack.side == man.side {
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
            let his = attack.side == man.side;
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
    sides: [Totals; 2],
    zone: [u32; 2],
    /// How many scenes are rated at each level of detail or above, and the minutes they last.
    shown: [(f64, f64); Detail::ALL.len()],
    /// Man by man.
    men: Vec<Tally>,
    /// The same with him a standard player of his position, for one who has a role.
    standard: Vec<Option<Tally>>,
}

fn outing(fixture: &Fixture, men: &[Starter], seed: u64) -> Result<Outing, String> {
    let played = play_match(fixture, seed)?;
    Ok(Outing {
        sides: [Side::Home, Side::Away].map(|side| played.totals(side)),
        zone: played.zone,
        shown: Detail::ALL.map(|detail| played.shown(detail)),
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
    println!("\n{matches} matches, the home side first");
    let scenes = |o: &Outing| [0, 1].map(|side: usize| o.sides[side].goals as u32);
    report_results("scenes", outings.iter().map(scenes).collect());
    report_results("zone engine", outings.iter().map(|o| o.zone).collect());
    let mut both = [Totals::default(); 2];
    for outing in &outings {
        for (sum, one) in both.iter_mut().zip(&outing.sides) {
            sum.add(one);
        }
    }
    crate::played_match::describe(&both);
    println!("\nWorth watching, a match");
    for (index, detail) in Detail::ALL.iter().enumerate() {
        let each = |value: fn(&(f64, f64)) -> f64| {
            outings.iter().map(|o| value(&o.shown[index])).sum::<f64>() / f64::from(matches.max(1))
        };
        println!(
            "  {:<12} rated {:>3} and up: {:>6.1} scenes, {:>5.1} minutes",
            format!("{detail:?}"),
            detail.from(),
            each(|shown| shown.0),
            each(|shown| shown.1)
        );
    }
    report_men(&men, &outings);
    report_roles(&men, &outings);
    Ok(())
}

fn report_results(name: &str, scores: Vec<[u32; 2]>) {
    let n = scores.len().max(1) as f64;
    let share = |wanted: std::cmp::Ordering| {
        let such = scores.iter().filter(|s| s[0].cmp(&s[1]) == wanted);
        100.0 * such.count() as f64 / n
    };
    let goals = |side: usize| scores.iter().map(|s| f64::from(s[side])).sum::<f64>() / n;
    println!(
        "  {name:<12} won {:>4.1}%  drawn {:>4.1}%  lost {:>4.1}%   goals {:.2} - {:.2}",
        share(std::cmp::Ordering::Greater),
        share(std::cmp::Ordering::Equal),
        share(std::cmp::Ordering::Less),
        goals(0),
        goals(1),
    );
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
