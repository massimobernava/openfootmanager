//! The spatial scene against the zone engine: what it costs and what it changes in the results.
//!
//! The zone engine plays each match as the game does today. Every attack it brought into the final
//! third is then played again as a `match-scene` scene between the same players, so the two arms
//! share the possession, the number of attacks and the penalties, and differ only in how an attack
//! is resolved. A scene does not feed back into the match that follows it.

use std::thread;
use std::time::{Duration, Instant};

use engine::{
    EventType, LiveMatchState, MatchConfig, MatchEvent, PlayStyle, PlayerData, PlayerRole,
    Position, Side, TeamData, Zone,
};
use match_scene::model::{Attributes, Foot, Line, Player, Role, Setup};
use match_scene::squads::setup;
use match_scene::{play, Outcome};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::builder::build_team;

const FORMATION: &str = "4-3-3";

/// One match, resolved both ways.
#[derive(Debug, Clone, Copy, Default)]
struct Both {
    zone: (u32, u32),
    scene: (u32, u32),
    attacks: u32,
    zone_time: Duration,
    scene_time: Duration,
}

/// One attack the zone engine brought into the final third.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Attack {
    side: Side,
    minute: u8,
    /// Goals from a penalty, which both arms keep: a scene has none.
    penalty: bool,
    penalty_goals: u32,
}

/// The attacks in a match's events: unbroken runs of events in one side's final third or box.
fn attacks(events: &[MatchEvent]) -> Vec<Attack> {
    let attacking = |zone: Zone| match zone {
        Zone::AwayDefense | Zone::AwayBox => Some(Side::Home),
        Zone::HomeDefense | Zone::HomeBox => Some(Side::Away),
        Zone::Midfield => None,
    };
    let mut found: Vec<Attack> = Vec::new();
    let mut open: Option<Side> = None;
    for event in events {
        // A pass out from the back, and one cut out there, happen in the other side's final third.
        let building_up = matches!(
            event.event_type,
            EventType::PassCompleted | EventType::PassIntercepted | EventType::Interception
        );
        let side = attacking(event.zone).filter(|_| !building_up);
        if side.is_some() && side != open {
            found.extend(side.map(|side| Attack {
                side,
                minute: event.minute,
                penalty: false,
                penalty_goals: 0,
            }));
        }
        open = side;
        if let (Some(_), Some(attack)) = (side, found.last_mut()) {
            attack.penalty |= event.event_type == EventType::PenaltyAwarded;
            attack.penalty_goals += u32::from(event.event_type == EventType::PenaltyGoal);
        }
    }
    found
}

fn role(role: PlayerRole) -> Role {
    match role {
        PlayerRole::WideForward | PlayerRole::WingBack | PlayerRole::AttackingFB => {
            Role::WIDE_FORWARD
        }
        PlayerRole::InsideForward => Role::INSIDE_FORWARD,
        PlayerRole::InvertedWinger | PlayerRole::InvertedFB => Role::INVERTED_WINGER,
        PlayerRole::Poacher => Role::POACHER,
        PlayerRole::TargetMan => Role::TARGET_MAN,
        PlayerRole::False9 | PlayerRole::DeepLyingForward => Role::LINK_FORWARD,
        PlayerRole::AdvancedPlaymaker | PlayerRole::DeepLyingPlaymaker => Role::PLAYMAKER,
        PlayerRole::Mezzala | PlayerRole::BoxToBox | PlayerRole::ShadowStriker => Role::RUNNER,
        PlayerRole::AnchorMan | PlayerRole::BallWinner | PlayerRole::Carrilero => Role::HOLDER,
        PlayerRole::Standard
        | PlayerRole::BallPlayingKeeper
        | PlayerRole::SweeperKeeper
        | PlayerRole::Stopper
        | PlayerRole::CoverCB
        | PlayerRole::BallPlayingCB
        | PlayerRole::DefensiveFB
        | PlayerRole::PressingForward
        | PlayerRole::CompleteForward => Role::STANDARD,
    }
}

/// The scene's view of an eleven. The builder lists a back four as two centre-backs then two
/// full-backs, and every other line from one side to the other.
fn scene_side(team: &TeamData) -> Vec<Player> {
    let line_of = |position| match position {
        Position::Goalkeeper => Line::Goalkeeper,
        Position::Defender => Line::Defence,
        Position::Midfielder => Line::Midfield,
        Position::Forward => Line::Attack,
    };
    let mut placed = [0usize; 4];
    // The zone engine's captain is whoever the manager names; here it is the best leader.
    let captain = team.players.iter().max_by_key(|p| p.leadership);
    team.players
        .iter()
        .map(|p| {
            let line = line_of(p.position);
            let of_line = team.players.iter().filter(|q| q.position == p.position);
            let count = of_line.count();
            let place = placed[line as usize];
            placed[line as usize] += 1;
            Player {
                name: p.name.clone(),
                line,
                lane: lane(line, place, count),
                attributes: attributes(p),
                condition: f64::from(p.condition),
                breath: 100.0,
                captain: captain.is_some_and(|c| c.id == p.id),
                foot: Foot::Both,
                role: role(p.role),
            }
        })
        .collect()
}

fn lane(line: Line, place: usize, count: usize) -> f64 {
    if line == Line::Defence && count == 4 {
        return [-0.33, 0.33, -0.95, 0.95][place];
    }
    if count < 2 {
        return 0.0;
    }
    let widest = if line == Line::Midfield && count == 3 {
        0.5
    } else {
        0.9
    };
    widest * (2.0 * place as f64 / (count - 1) as f64 - 1.0)
}

fn attributes(p: &PlayerData) -> Attributes {
    Attributes {
        pace: f64::from(p.pace),
        stamina: f64::from(p.stamina),
        strength: f64::from(p.strength),
        agility: f64::from(p.agility),
        passing: f64::from(p.passing),
        shooting: f64::from(p.shooting),
        tackling: f64::from(p.tackling),
        dribbling: f64::from(p.dribbling),
        defending: f64::from(p.defending),
        positioning: f64::from(p.positioning),
        vision: f64::from(p.vision),
        decisions: f64::from(p.decisions),
        composure: f64::from(p.composure),
        aggression: f64::from(p.aggression),
        teamwork: f64::from(p.teamwork),
        leadership: f64::from(p.leadership),
        handling: f64::from(p.handling),
        reflexes: f64::from(p.reflexes),
        aerial: f64::from(p.aerial),
    }
}

/// How tired the live engine's players are by this minute, on its default wear.
fn tired(side: &[Player], minute: u8) -> Vec<Player> {
    let mut side = side.to_vec();
    for player in &mut side {
        let stamina = player.attributes.stamina / 100.0;
        // `deplete_stamina_tick` at an ordinary fitness of 77.
        let worn = 0.2 * (1.0 - stamina * 0.5) * 0.84 * f64::from(minute);
        player.condition = (player.condition - worn).max(5.0);
        // He gets his wind back between attacks, less of it the more the match has taken.
        player.breath = player.condition;
    }
    side
}

fn play_both(home: &TeamData, away: &TeamData, seed: u64, a_side: usize) -> Both {
    let mut rng = StdRng::seed_from_u64(seed);
    let started = Instant::now();
    let config = MatchConfig::default();
    let (home_team, away_team) = (home.clone(), away.clone());
    let mut state = LiveMatchState::new(home_team, away_team, config, vec![], vec![], false);
    let mut events = Vec::with_capacity(400);
    let mut both = Both::default();
    loop {
        let minute = state.step_minute(&mut rng);
        events.extend(minute.events);
        if minute.is_finished {
            both.zone = (u32::from(minute.home_score), u32::from(minute.away_score));
            break;
        }
    }
    both.zone_time = started.elapsed();

    let started = Instant::now();
    let (home, away) = (scene_side(home), scene_side(away));
    let mut rng = StdRng::seed_from_u64(seed ^ 0x5CE4E);
    for attack in attacks(&events) {
        both.attacks += 1;
        let goals = if attack.penalty {
            attack.penalty_goals
        } else {
            let (attacking, defending) = match attack.side {
                Side::Home => (&home, &away),
                Side::Away => (&away, &home),
            };
            let carrier = rng.random_range(0..a_side);
            let (attacking, defending) = (
                tired(attacking, attack.minute),
                tired(defending, attack.minute),
            );
            let scene = Setup {
                thinking: a_side,
                ..setup(&attacking, &defending, carrier)
            };
            u32::from(play(&scene, &mut rng).outcome == Outcome::Goal)
        };
        match attack.side {
            Side::Home => both.scene.0 += goals,
            Side::Away => both.scene.1 += goals,
        }
    }
    both.scene_time = started.elapsed();
    both
}

/// Runs `one` for every index over the machine's cores and returns the results in order.
fn in_parallel<T: Send>(count: u32, one: impl Fn(u32) -> T + Sync) -> Vec<T> {
    let workers = thread::available_parallelism().map_or(1, |n| n.get() as u32);
    let mut results: Vec<(u32, T)> = thread::scope(|scope| {
        let one = &one;
        let running: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    (worker..count)
                        .step_by(workers as usize)
                        .map(|index| (index, one(index)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(part) => part,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

/// What a run of matches came to in one arm, from the home side.
#[derive(Debug, Clone, Copy, Default)]
struct Results {
    games: f64,
    wins: f64,
    draws: f64,
    scored: f64,
    conceded: f64,
}

impl Results {
    fn of(scores: impl Iterator<Item = (u32, u32)>) -> Self {
        let mut results = Self::default();
        for (home, away) in scores {
            results.games += 1.0;
            results.wins += f64::from(u8::from(home > away));
            results.draws += f64::from(u8::from(home == away));
            results.scored += f64::from(home);
            results.conceded += f64::from(away);
        }
        results
    }

    fn points(&self) -> f64 {
        (3.0 * self.wins + self.draws) / self.games
    }
}

fn side(id: &str, rating: u8, seed: u64) -> TeamData {
    let mut rng = StdRng::seed_from_u64(seed);
    build_team(id, id, rating, PlayStyle::Balanced, FORMATION, &mut rng)
}

pub fn run(games: u32, seed: u64) {
    println!("Zone engine against scenes: {games} matches a row, seed {seed}\n");
    report_cost(seed);
    report_gaps(games, seed);
    report_scorelines(games, seed);
    report_profiles(games, seed);
    report_seasons((games / 380).max(20), seed);
}

/// One core, one match after another, as the game plays a day.
fn report_cost(seed: u64) {
    println!("COST, one core");
    for a_side in [6usize, 10] {
        let played: Vec<Both> = (0..150u64)
            .map(|game| {
                let (home, away) = (side("h", 70, seed + game), side("a", 70, !(seed + game)));
                play_both(&home, &away, seed + game, a_side)
            })
            .collect();
        let games = played.len() as f64;
        let milliseconds = |time: fn(&Both) -> Duration| {
            played.iter().map(time).sum::<Duration>().as_secs_f64() * 1000.0 / games
        };
        let (zone, scene) = (
            milliseconds(|b| b.zone_time),
            milliseconds(|b| b.scene_time),
        );
        let attacks = f64::from(played.iter().map(|b| b.attacks).sum::<u32>()) / games;
        println!(
            "  {a_side:>2} a side: zone match {zone:.3} ms; its {attacks:.0} attacks as scenes \
             {scene:.2} ms, {:.0} times as long",
            (zone + scene) / zone
        );
    }
}

fn arms(games: u32, seed: u64, sides: impl Fn(u64) -> (TeamData, TeamData) + Sync) -> [Results; 2] {
    let played = in_parallel(games, |game| {
        let game = seed.wrapping_add(u64::from(game));
        let (home, away) = sides(game);
        play_both(&home, &away, game, 6)
    });
    [
        Results::of(played.iter().map(|b| b.zone)),
        Results::of(played.iter().map(|b| b.scene)),
    ]
}

fn report_gaps(games: u32, seed: u64) {
    println!("\nRESULTS by the home side's lead in rating (sides around 70)");
    println!("   gap  engine   win%  draw%  loss%   scored  conceded  points");
    for gap in [-10i16, -5, 0, 5, 10, 15] {
        let (home, away) = ((70 + gap / 2) as u8, (70 - (gap - gap / 2)) as u8);
        let both = arms(games, seed, |game| {
            (side("h", home, game), side("a", away, !game))
        });
        for (name, r) in ["zone", "scene"].iter().zip(both) {
            println!(
                "  {gap:>+4}  {name:<6}  {:>5.1}  {:>5.1}  {:>5.1}   {:>6.2}  {:>8.2}  {:>6.2}",
                100.0 * r.wins / r.games,
                100.0 * r.draws / r.games,
                100.0 * (r.games - r.wins - r.draws) / r.games,
                r.scored / r.games,
                r.conceded / r.games,
                r.points()
            );
        }
    }
}

/// How far apart the two spread their scorelines over an even match, against how far apart two runs
/// of the zone engine land by luck alone.
fn report_scorelines(games: u32, seed: u64) {
    let play = |seed: u64| {
        in_parallel(games, |game| {
            let game = seed.wrapping_add(u64::from(game));
            play_both(&side("h", 70, game), &side("a", 70, !game), game, 6)
        })
    };
    let (played, again) = (play(seed), play(seed.wrapping_add(u64::from(games))));
    let count = |scores: &mut dyn Iterator<Item = (u32, u32)>| {
        let mut counts = [0u32; 36];
        for (home, away) in scores {
            counts[(home.min(5) * 6 + away.min(5)) as usize] += 1;
        }
        counts
    };
    let zone = count(&mut played.iter().map(|b| b.zone));
    let scene = count(&mut played.iter().map(|b| b.scene));
    let zone_again = count(&mut again.iter().map(|b| b.zone));
    let share = |part: u32| 100.0 * f64::from(part) / f64::from(games);
    let apart = |other: &[u32; 36]| {
        let moved = zone.iter().zip(other).map(|(a, b)| a.abs_diff(*b));
        share(moved.sum::<u32>()) / 2.0
    };
    println!(
        "\nSCORELINES, even sides: {:.1}% of matches would have to change score to turn one mix \
         into the other ({:.1}% between two zone runs); 0-0 in {:.1}% (zone) and {:.1}% (scene)",
        apart(&scene),
        apart(&zone_again),
        share(zone[0]),
        share(scene[0])
    );
}

/// Two sides of the same average, one built on running and one on reading the game.
fn report_profiles(games: u32, seed: u64) {
    let shaped = |id: &str, seed: u64, by: i16| {
        let mut team = side(id, 70, seed);
        let shift = |value: &mut u8, by: i16| *value = (i16::from(*value) + by).clamp(1, 99) as u8;
        for p in &mut team.players {
            for running in [&mut p.pace, &mut p.agility, &mut p.strength, &mut p.stamina] {
                shift(running, by);
            }
            for reading in [
                &mut p.vision,
                &mut p.decisions,
                &mut p.teamwork,
                &mut p.passing,
            ] {
                shift(reading, -by);
            }
        }
        team
    };
    println!("\nPROFILES, same average: +10 running and -10 reading (home) against the reverse");
    let both = arms(games, seed, |game| {
        (shaped("h", game, 10), shaped("a", !game, -10))
    });
    let level = arms(games, seed, |game| {
        (side("h", 70, game), side("a", 70, !game))
    });
    for (name, (shaped, level)) in ["zone", "scene"].iter().zip(both.iter().zip(level)) {
        println!(
            "  {name:<6} {:.2} points at home against {:.2} for an even side",
            shaped.points(),
            level.points()
        );
    }
}

/// Whole seasons of twenty clubs rated 61 to 80: does the table still follow strength?
fn report_seasons(seasons: u32, seed: u64) {
    const CLUBS: usize = 20;
    let tables = in_parallel(seasons, |season| {
        let season = seed.wrapping_add(u64::from(season) * 1_000);
        let clubs: Vec<TeamData> = (0..CLUBS)
            .map(|club| side(&format!("c{club}"), 61 + club as u8, season + club as u64))
            .collect();
        let mut points = [[0u32; CLUBS]; 2];
        for home in 0..CLUBS {
            for away in (0..CLUBS).filter(|away| *away != home) {
                let game = season + 100 + (home * CLUBS + away) as u64;
                let both = play_both(&clubs[home], &clubs[away], game, 6);
                for (arm, score) in [both.zone, both.scene].into_iter().enumerate() {
                    let (h, a) = match score.0.cmp(&score.1) {
                        std::cmp::Ordering::Greater => (3, 0),
                        std::cmp::Ordering::Equal => (1, 1),
                        std::cmp::Ordering::Less => (0, 3),
                    };
                    points[arm][home] += h;
                    points[arm][away] += a;
                }
            }
        }
        points
    });
    println!("\nSEASONS, {seasons} of 20 clubs rated 61 to 80");
    for (arm, name) in ["zone", "scene"].iter().enumerate() {
        let mean = |f: &dyn Fn(&[u32; CLUBS]) -> f64| {
            tables.iter().map(|table| f(&table[arm])).sum::<f64>() / f64::from(seasons)
        };
        let champion = mean(&|t| f64::from(t.iter().copied().max().unwrap_or(0)));
        let last = mean(&|t| f64::from(t.iter().copied().min().unwrap_or(0)));
        let top_four = mean(&|t| {
            let best = t.iter().copied().max();
            f64::from(u8::from(t[CLUBS - 4..].iter().copied().max() == best))
        });
        println!(
            "  {name:<6} champion {champion:.0} points, last {last:.0}; strength and points \
             correlate at {:.2}; a top-four side by rating wins it in {:.0}%",
            mean(&correlation_with_strength),
            100.0 * top_four
        );
    }
}

/// Pearson's correlation of a club's points with its rating, which is its index.
fn correlation_with_strength<const N: usize>(points: &[u32; N]) -> f64 {
    let n = N as f64;
    let mean = points.iter().map(|p| f64::from(*p)).sum::<f64>() / n;
    let middle = (n - 1.0) / 2.0;
    let (mut together, mut of_points, mut of_rating) = (0.0, 0.0, 0.0);
    for (club, points) in points.iter().enumerate() {
        let (r, p) = (club as f64 - middle, f64::from(*points) - mean);
        together += r * p;
        of_points += p * p;
        of_rating += r * r;
    }
    together / (of_points * of_rating).sqrt()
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

    /// Given clubs whose points rise with their rating,
    /// When the two are correlated,
    /// Then they agree completely, and disagree completely the other way round.
    #[test]
    fn points_in_order_of_strength_correlate_at_one() {
        assert!((correlation_with_strength(&[10, 20, 30, 40]) - 1.0).abs() < 1e-9);
        assert!((correlation_with_strength(&[40, 30, 20, 10]) + 1.0).abs() < 1e-9);
    }
}
