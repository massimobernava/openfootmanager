//! A whole match of a saved career played as a chain of scenes: the game's own kick-off,
//! substitutions, tiredness and AI managers minute by minute, and between one minute and the next
//! the scenes that follow from one another, each from where the last one ended.
//!
//! Possession, the attacks and the score come out of the scenes, and the managers see that score.
//! The zone engine still decides who is booked, sent off or hurt.

use std::collections::HashMap;
use std::path::Path;

use db::game_database::GameDatabase;
use db::game_persistence::GamePersistenceReader;
use domain::league::FixtureStatus;
use domain::player::Player as SquadPlayer;
use engine::{EventType, MatchPhase, MatchSnapshot, Side, TeamData};
use match_scene::flow::{what_follows, Start};
use match_scene::highlight::{rating, Detail};
use match_scene::model::{Foot, Opening, Player, Setup, Tactics};
use match_scene::squads::setup;
use match_scene::{play, Outcome, SceneResult, Vec2};
use ofm_core::game::Game;
use ofm_core::live_match_manager::{create_live_match, LiveMatchSession, MatchMode};
use ofm_core::player_rating::formation_slots;
use ofm_core::seed::rng_from_u64;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::scene_sides::{
    at_home, attributes, breaks_at_once, brings_it_up, foot, places, role, tactics, wind, Standing,
    ORDINARY_CROWD,
};

/// How often a penalty is scored, until it is played as one.
const PENALTY_SCORED: f64 = 0.76;

/// The match about to be played: the game on its day, and what the scenes need besides.
pub(crate) struct Fixture {
    pub game: Game,
    pub index: usize,
    pub extra_time: bool,
    pub feet: HashMap<String, Foot>,
}

/// One scene as it was played, or a penalty.
pub(crate) struct Played {
    pub side: Side,
    pub minute: u8,
    pub second_half: bool,
    pub start: Start,
    /// None for a penalty.
    pub scene: Option<Setup>,
    pub result: Option<SceneResult>,
    pub seed: u64,
    /// Seconds his side kept the ball before it began.
    pub settling: f64,
    pub goals: u32,
}

impl Played {
    /// A break that got as far as the final third.
    pub(crate) fn is_counter(&self) -> bool {
        self.breaks() && self.result.is_some_and(|r| r.stats.reached_final_third > 0)
    }

    fn breaks(&self) -> bool {
        let opening = self.scene.as_ref().map(|scene| scene.opening);
        matches!(opening, Some(Opening::Turnover { .. }))
    }

    /// Key of how it began in the viewer's texts.
    pub(crate) fn began(&self) -> &'static str {
        match self.start {
            Start::KickOff => "kickOff",
            Start::GoalKick => "goalKick",
            Start::InHisHands => "fromTheKeeper",
            Start::Corner => "corner",
            Start::FreeKick { .. } => "freeKick",
            Start::Penalty => "penalty",
            Start::ThrowIn { .. } => "throwIn",
            Start::Won { .. } if self.breaks() => "counterAttack",
            Start::Won { .. } => "ballWon",
            Start::Kept { .. } => "ballKept",
        }
    }
}

/// A whole match: its scenes in order, and the score the zone engine would have given.
pub(crate) struct Match {
    pub names: [String; 2],
    pub scenes: Vec<Played>,
    pub zone: [u32; 2],
}

/// What a side did in a match, or in many.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Totals {
    pub matches: f64,
    pub goals: f64,
    seconds: f64,
    spells: f64,
    final_third: f64,
    breaks: f64,
    pub counters: f64,
    counter_goals: f64,
    shots: f64,
    on_target: f64,
    chance_quality: f64,
    passes: f64,
    passes_received: f64,
    corners: f64,
    fouls_won: f64,
    offsides: f64,
    penalties: f64,
}

macro_rules! add_up {
    ($sum:expr, $one:expr, $($field:ident),+ $(,)?) => { $($sum.$field += $one.$field;)+ };
}

impl Totals {
    pub(crate) fn add(&mut self, one: &Self) {
        add_up!(
            self,
            one,
            matches,
            goals,
            seconds,
            spells,
            final_third,
            breaks,
            counters,
            counter_goals,
            shots,
            on_target,
            chance_quality,
            passes,
            passes_received,
            corners,
            fouls_won,
            offsides,
            penalties,
        );
    }

    fn count(&mut self, played: &Played) {
        let goals = f64::from(played.goals);
        self.goals += goals;
        let Some(result) = &played.result else {
            self.penalties += 1.0;
            return;
        };
        let stats = &result.stats;
        let is = |yes: bool| f64::from(u8::from(yes));
        self.seconds += played.settling + stats.seconds;
        self.spells += 1.0;
        self.final_third += f64::from(stats.reached_final_third);
        self.breaks += is(played.breaks());
        self.counters += is(played.is_counter());
        self.counter_goals += goals * is(played.breaks());
        self.shots += f64::from(stats.shots);
        self.on_target += f64::from(stats.on_target);
        self.chance_quality += stats.chance_quality;
        self.passes += f64::from(stats.passes);
        self.passes_received += f64::from(stats.passes_received);
        self.corners += is(result.outcome == Outcome::Corner);
        self.fouls_won += is(result.outcome == Outcome::Foul);
        self.offsides += is(result.outcome == Outcome::Offside);
    }
}

impl Match {
    pub(crate) fn totals(&self, side: Side) -> Totals {
        let mut totals = Totals {
            matches: 1.0,
            ..Totals::default()
        };
        for played in self.scenes.iter().filter(|played| played.side == side) {
            totals.count(played);
        }
        totals
    }

    /// The scenes somebody who asks for this much would be shown, and how many minutes they last.
    pub(crate) fn shown(&self, detail: Detail) -> (f64, f64) {
        let results = self
            .scenes
            .iter()
            .filter_map(|played| played.result.as_ref());
        let wanted = results.filter(|result| rating(result) >= detail.from());
        wanted.fold((0.0, 0.0), |(count, minutes), result| {
            (count + 1.0, minutes + result.stats.seconds / 60.0)
        })
    }
}

/// How the scenes of each start went, over some matches: how often it happens, how far it gets.
#[derive(Debug, Clone, Default)]
pub(crate) struct Starts(std::collections::BTreeMap<&'static str, [f64; 5]>);

impl Starts {
    pub(crate) fn count(&mut self, played: &Match) {
        for one in &played.scenes {
            let Some(result) = &one.result else {
                continue;
            };
            let sums = self.0.entry(one.began()).or_default();
            let counts = [
                1.0,
                f64::from(result.stats.reached_final_third),
                f64::from(result.stats.shots),
                f64::from(one.goals),
                result.stats.seconds,
            ];
            for (sum, count) in sums.iter_mut().zip(counts) {
                *sum += count;
            }
        }
    }

    pub(crate) fn add(&mut self, other: &Self) {
        for (start, counts) in &other.0 {
            let sums = self.0.entry(start).or_default();
            for (sum, count) in sums.iter_mut().zip(counts) {
                *sum += count;
            }
        }
    }

    pub(crate) fn describe(&self, matches: f64) {
        println!(
            "\n  {:<16}{:>9}{:>14}{:>9}{:>9}{:>9}",
            "how it starts", "a match", "final third", "shots", "goals", "seconds"
        );
        for (start, [scenes, third, shots, goals, seconds]) in &self.0 {
            println!(
                "  {start:<16}{:>9.1}{:>13.0}%{:>9.2}{:>9.3}{:>9.1}",
                scenes / matches,
                100.0 * third / scenes,
                shots / matches,
                goals / matches,
                seconds / scenes
            );
        }
    }
}

/// What the two sides did, a match.
pub(crate) fn describe(both: &[Totals; 2]) {
    let whole = (both[0].seconds + both[1].seconds).max(1.0);
    let share = |part: f64, of: f64| 100.0 * part / of.max(1.0);
    let row = |name: &str, value: &dyn Fn(&Totals) -> f64| {
        println!(
            "  {name:<22}{:>8.2} - {:.2}",
            value(&both[0]),
            value(&both[1])
        );
    };
    let each = |name: &str, value: fn(&Totals) -> f64| {
        row(name, &|t| value(t) / t.matches.max(1.0));
    };
    row("possession %", &|t| share(t.seconds, whole));
    each("minutes with the ball", |t| t.seconds / 60.0);
    each("spells with the ball", |t| t.spells);
    each("in the final third", |t| t.final_third);
    each("passes", |t| t.passes);
    row("passes received %", &|t| share(t.passes_received, t.passes));
    each("shots", |t| t.shots);
    each("on target", |t| t.on_target);
    each("chance quality", |t| t.chance_quality);
    each("corners", |t| t.corners);
    each("fouls won", |t| t.fouls_won);
    each("offside", |t| t.offsides);
    each("penalties", |t| t.penalties);
    each("breaks tried", |t| t.breaks);
    each("counter-attacks", |t| t.counters);
    each("goals from breaks", |t| t.counter_goals);
}

/// Reads a career without touching it: opening a save may bring it up to date, so a copy is opened.
pub(crate) fn open_a_copy(save: &Path) -> Result<Game, String> {
    let copy = std::env::temp_dir().join(format!("ofm-real-match-{}.db", std::process::id()));
    std::fs::copy(save, &copy).map_err(|e| e.to_string())?;
    let game = GameDatabase::open(&copy).and_then(|db| GamePersistenceReader::read_game(&db));
    std::fs::remove_file(&copy).map_err(|e| e.to_string())?;
    game
}

/// Lives the days up to the user's next match, as the game does, so that the players come to it as
/// rested as they will.
pub(crate) fn next_fixture(mut game: Game) -> Result<Fixture, String> {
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

/// How a side plays now, with the score as the scenes have it.
fn plays(match_now: &MatchSnapshot, side: Side, minute: u8, score: [u32; 2]) -> Tactics {
    let team = team(match_now, side);
    let goals = |side: Side| i64::from(score[side as usize]);
    let ahead_by = goals(side) - goals(side.opposite());
    tactics(
        team.play_style,
        &team.tactics,
        Standing { minute, ahead_by },
    )
}

/// A side as it stands on the pitch now: who has been sent off is gone, who has come on has the
/// place of the man he replaced.
pub(crate) fn eleven(
    match_now: &MatchSnapshot,
    side: Side,
    feet: &HashMap<String, Foot>,
) -> Vec<Player> {
    let team = team(match_now, side);
    let takers = match side {
        Side::Home => &match_now.home_set_pieces,
        Side::Away => &match_now.away_set_pieces,
    };
    team.players
        .iter()
        .zip(places(&formation_slots(&team.formation)))
        .filter(|(player, _)| !match_now.sent_off.contains(&player.id))
        .map(|(player, place)| {
            let mut ratings = attributes(player);
            at_home(&mut ratings, side == Side::Home, ORDINARY_CROWD);
            (player, place, ratings)
        })
        .map(|(player, place, ratings)| Player {
            name: player.name.clone(),
            label: place.label.to_string(),
            line: place.line,
            lane: place.lane,
            ahead: place.ahead,
            attributes: ratings,
            condition: f64::from(player.condition),
            breath: wind(f64::from(player.condition)),
            captain: takers.captain.as_ref() == Some(&player.id),
            foot: feet.get(&player.id).copied().unwrap_or(Foot::Right),
            role: role(player.role),
        })
        .collect()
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

/// Who has the ball and how the next scene starts.
#[derive(Clone, Copy)]
struct Turn {
    side: Side,
    start: Start,
}

/// A match under way.
struct Chain<'a> {
    feet: &'a HashMap<String, Foot>,
    score: [u32; 2],
    turn: Turn,
    /// Seconds of the present half gone by, and those played.
    clock: f64,
    rng: StdRng,
}

impl Chain<'_> {
    /// The scene that starts now, on the break if the ball has just been won and they go at once.
    fn scene(&mut self, match_now: &MatchSnapshot, minute: u8) -> Setup {
        let Turn { side, start } = self.turn;
        let other = side.opposite();
        let mut scene = setup(
            &eleven(match_now, side, self.feet),
            &eleven(match_now, other, self.feet),
            0,
        );
        let against = plays(match_now, other, minute, self.score);
        let (his, theirs) = (team(match_now, side), team(match_now, other));
        let often = breaks_at_once(
            his.play_style,
            &his.tactics,
            &theirs.tactics,
            against.commits,
        );
        scene.opening = match start {
            Start::Won { at } if self.rng.random_bool(often) => Opening::Turnover {
                // Won further up than this there is no pitch left to break into.
                at: Vec2::new(at.x.min(62.0), at.y),
            },
            _ => start.in_place(),
        };
        scene.carrier = who_brings_it_up(&scene.attackers, &mut self.rng);
        scene.attack = plays(match_now, side, minute, self.score);
        scene.defence = against;
        scene
    }

    /// Plays the next scene, or the penalty, and works out what follows.
    fn play_on(&mut self, match_now: &MatchSnapshot, minute: u8, second_half: bool) -> Played {
        let Turn { side, start } = self.turn;
        self.clock += start.stoppage();
        let seed: u64 = self.rng.random();
        let mut played = Played {
            side,
            minute,
            second_half,
            start,
            scene: None,
            result: None,
            seed,
            settling: 0.0,
            goals: 0,
        };
        if start == Start::Penalty {
            let scored = self.rng.random_bool(PENALTY_SCORED);
            played.goals = u32::from(scored);
            self.turn = Turn {
                side: side.opposite(),
                start: if scored {
                    Start::KickOff
                } else {
                    Start::InHisHands
                },
            };
        } else {
            let scene = self.scene(match_now, minute);
            let result = play(&scene, &mut StdRng::seed_from_u64(seed));
            if !matches!(scene.opening, Opening::Turnover { .. }) {
                played.settling = start.settling();
            }
            self.clock += played.settling + result.stats.seconds;
            played.goals = u32::from(result.outcome == Outcome::Goal);
            let next = what_follows(&result, &mut self.rng);
            self.turn = Turn {
                side: if next.same_side {
                    side
                } else {
                    side.opposite()
                },
                start: next.start,
            };
            played.scene = Some(scene);
            played.result = Some(result);
        }
        self.score[side as usize] += played.goals;
        played
    }
}

/// Plays the match from its kick-off.
pub(crate) fn play_match(fixture: &Fixture, seed: u64) -> Result<Match, String> {
    play_fixture(fixture, fixture.index, seed)
}

/// Plays another match of the same day's game.
pub(crate) fn play_fixture(fixture: &Fixture, index: usize, seed: u64) -> Result<Match, String> {
    let mut session: LiveMatchSession =
        create_live_match(&fixture.game, index, MatchMode::Instant, fixture.extra_time)?;
    session.rng = rng_from_u64(seed);
    let names = [Side::Home, Side::Away].map(|side| session.match_state.team(side).name.clone());
    let mut played = Match {
        names,
        scenes: Vec::new(),
        zone: [0, 0],
    };
    let mut chain = Chain {
        feet: &fixture.feet,
        score: [0, 0],
        turn: Turn {
            side: Side::Home,
            start: Start::KickOff,
        },
        clock: 0.0,
        rng: StdRng::seed_from_u64(seed ^ 0x5CE4E),
    };
    let (mut minutes, mut second_half) = (0u32, false);
    loop {
        let in_play = matches!(
            session.match_state.phase(),
            MatchPhase::FirstHalf | MatchPhase::SecondHalf
        );
        let minute = session.step();
        for goal in minute.events.iter().filter(|event| event.is_goal()) {
            played.zone[goal.side as usize] += 1;
        }
        let begins = |wanted| minute.events.iter().any(|e| e.event_type == wanted);
        if begins(EventType::SecondHalfStart) {
            (minutes, second_half, chain.clock) = (0, true, 0.0);
            chain.turn = Turn {
                side: Side::Away,
                start: Start::KickOff,
            };
        }
        if in_play {
            minutes += 1;
            let match_now = session.match_state.snapshot();
            while chain.clock < 60.0 * f64::from(minutes) {
                let one = chain.play_on(&match_now, minute.minute, second_half);
                played.scenes.push(one);
            }
        }
        if minute.is_finished {
            return Ok(played);
        }
        // The managers answer the score the scenes made, not the zone engine's.
        let shown = chain
            .score
            .map(|goals| u8::try_from(goals).unwrap_or(u8::MAX));
        session.match_state.test_set_score(shown[0], shown[1]);
    }
}
