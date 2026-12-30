//! A whole match of a saved career played as a chain of scenes, as the game plays it with the
//! experimental engine on (`ofm_core::scene_match`), and what each side did in it. The same match is
//! played by the zone engine too, to compare them.

use std::path::Path;

use db::game_database::GameDatabase;
use db::game_persistence::GamePersistenceReader;
use domain::league::FixtureStatus;
use engine::{MatchPhase, Side, TeamData};
use match_scene::flow::Start;
use match_scene::highlight::{rating, Detail};
use match_scene::model::Opening;
use match_scene::{Card, Outcome};
use ofm_core::game::Game;
use ofm_core::live_match_manager::{create_live_match, LiveMatchSession, MatchMode};
use ofm_core::scene_match;
use ofm_core::seed::rng_from_u64;

use crate::expected::strength;

/// The match about to be played: the game on its day.
pub(crate) struct Fixture {
    pub game: Game,
    pub index: usize,
    pub extra_time: bool,
}

/// One scene as it was played.
pub(crate) struct Played {
    pub scene: scene_match::Played,
    pub second_half: bool,
}

impl std::ops::Deref for Played {
    type Target = scene_match::Played;

    fn deref(&self) -> &scene_match::Played {
        &self.scene
    }
}

impl Played {
    /// A break that got as far as the final third.
    pub(crate) fn is_counter(&self) -> bool {
        self.breaks() && self.result.stats.reached_final_third > 0
    }

    fn breaks(&self) -> bool {
        matches!(self.scene.scene.opening, Opening::Turnover { .. })
    }

    pub(crate) fn goals(&self) -> u32 {
        u32::from(self.is_a_goal())
    }

    /// Whether the ball never went dead between the scene before and this one.
    pub(crate) fn follows_on(&self) -> bool {
        matches!(self.start, Start::Won { .. } | Start::Kept { .. })
    }

    /// Key of how it began in the viewer's texts.
    pub(crate) fn began(&self) -> &'static str {
        match self.start {
            Start::KickOff => "kickOff",
            Start::GoalKick => "goalKick",
            Start::InHisHands => "fromTheKeeper",
            Start::Corner { .. } => "corner",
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
    /// Both sides as they kicked off.
    pub sides: [TeamData; 2],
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
    penalties_scored: f64,
    set_piece_goals: f64,
    yellows: f64,
    sent_off: f64,
    hurt: f64,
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
            penalties_scored,
            set_piece_goals,
            yellows,
            sent_off,
            hurt,
        );
    }

    fn count(&mut self, played: &Played) {
        let goals = f64::from(played.goals());
        self.goals += goals;
        let result = &played.result;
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
        self.corners += is(matches!(played.start, Start::Corner { .. }));
        self.fouls_won += is(result.outcome == Outcome::Foul);
        self.offsides += is(result.outcome == Outcome::Offside);
        let penalty = is(played.start == Start::Penalty);
        self.penalties += penalty;
        self.penalties_scored += penalty * goals;
        self.set_piece_goals += goals * is(played.scene.scene.opening.is_a_set_piece());
    }
}

impl Totals {
    /// Cards and injuries come to either side, whoever has the ball.
    fn count_the_absent(&mut self, played: &Played, side: Side) {
        let is = |yes: bool| f64::from(u8::from(yes));
        if let Some(card) = played.result.foul.and_then(|foul| foul.card) {
            if side != played.side {
                self.yellows += is(card != Card::Red);
                self.sent_off += is(card.sends_off());
            }
        }
        self.hurt += is(played.who_is_hurt().is_some_and(|(his, _)| his == side));
    }
}

impl Match {
    pub fn strength(&self) -> [f64; 2] {
        [strength(&self.sides[0]), strength(&self.sides[1])]
    }

    pub(crate) fn totals(&self, side: Side) -> Totals {
        let mut totals = Totals {
            matches: 1.0,
            ..Totals::default()
        };
        for played in self.scenes.iter().filter(|played| played.side == side) {
            totals.count(played);
        }
        for played in &self.scenes {
            totals.count_the_absent(played, side);
        }
        totals
    }

    /// The scenes somebody who asks for this much would be shown, and how many minutes they last.
    pub(crate) fn shown(&self, detail: Detail) -> (f64, f64) {
        let results = self.scenes.iter().map(|played| &played.result);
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
            let result = &one.result;
            let sums = self.0.entry(one.began()).or_default();
            let counts = [
                1.0,
                f64::from(result.stats.reached_final_third),
                f64::from(result.stats.shots),
                f64::from(one.goals()),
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
    row("penalties scored %", &|t| {
        share(t.penalties_scored, t.penalties)
    });
    each("goals from set pieces", |t| t.set_piece_goals);
    each("yellow cards", |t| t.yellows);
    each("sent off", |t| t.sent_off);
    each("hurt and off", |t| t.hurt);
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
            return Ok(Fixture {
                extra_time: ofm_core::matchday::fixture_allows_extra_time(&game, index),
                game,
                index,
            });
        }
        ofm_core::turn::process_day(&mut game);
    }
}

/// Plays the match from its kick-off.
pub(crate) fn play_match(fixture: &Fixture, seed: u64) -> Result<Match, String> {
    play_fixture(fixture, fixture.index, seed)
}

/// Plays another match of the same day's game.
pub(crate) fn play_fixture(fixture: &Fixture, index: usize, seed: u64) -> Result<Match, String> {
    let kick_off = |seed| -> Result<LiveMatchSession, String> {
        let mut session =
            create_live_match(&fixture.game, index, MatchMode::Instant, fixture.extra_time)?;
        session.rng = rng_from_u64(seed);
        Ok(session)
    };
    let mut by_zones = kick_off(seed ^ 0x20E)?;
    by_zones.run_to_completion();
    let mut session = kick_off(seed)?;
    session.play_as_scenes();
    let team = |side| session.match_state.team(side);
    let sides = [Side::Home, Side::Away];
    let mut played = Match {
        names: sides.map(|side| team(side).name.clone()),
        scenes: Vec::new(),
        zone: by_zones.match_state.score().map(u32::from),
        sides: sides.map(|side| team(side).clone()),
    };
    loop {
        let phase = session.match_state.phase();
        let in_play = session.match_state.next_minute().is_some();
        let finished = session.step().is_finished;
        if let (true, Some(match_)) = (in_play, session.scenes()) {
            let second_half = phase == MatchPhase::SecondHalf;
            let scenes = match_.last_minute().iter().cloned();
            played
                .scenes
                .extend(scenes.map(|scene| Played { scene, second_half }));
        }
        if finished {
            return Ok(played);
        }
    }
}
