//! A whole match of a saved career played as a chain of scenes: the game's own kick-off,
//! substitutions, tiredness and AI managers minute by minute, and between one minute and the next
//! the scenes that follow from one another, each from where the last one ended.
//!
//! Possession, the attacks and the score come out of the scenes, and the managers see that score.
//! So do the cards and the injuries: a man sent off or hurt is gone from the next scene on.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use db::game_database::GameDatabase;
use db::game_persistence::GamePersistenceReader;
use domain::league::FixtureStatus;
use domain::player::Player as SquadPlayer;
use engine::{
    EventType, LiveMatchState, MatchCommand, MatchPhase, MatchSnapshot, PlayerData, Position, Side,
    TeamData,
};
use match_scene::flow::{what_follows, Start};
use match_scene::highlight::{rating, Detail};
use match_scene::model::{Attribute, Foot, Line, Opening, Player, Role, Setup, Tactics};
use match_scene::set_piece::best_taker;
use match_scene::squads::setup;
use match_scene::{play, Card, Outcome, SceneResult, Vec2};
use ofm_core::game::Game;
use ofm_core::live_match_manager::{create_live_match, LiveMatchSession, MatchMode};
use ofm_core::player_rating::formation_slots;
use ofm_core::seed::rng_from_u64;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::expected::strength;
use crate::scene_sides::{
    at_home, attributes, breaks_at_once, brings_it_up, foot, places, role, tactics, wind, Standing,
    ORDINARY_CROWD,
};

/// The match about to be played: the game on its day, and what the scenes need besides.
pub(crate) struct Fixture {
    pub game: Game,
    pub index: usize,
    pub extra_time: bool,
    pub feet: HashMap<String, Foot>,
}

/// One scene as it was played.
pub(crate) struct Played {
    pub side: Side,
    pub minute: u8,
    pub second_half: bool,
    pub start: Start,
    pub scene: Setup,
    pub result: SceneResult,
    pub seed: u64,
    /// Seconds his side kept the ball before it began.
    pub settling: f64,
    pub goals: u32,
}

impl Played {
    /// A break that got as far as the final third.
    pub(crate) fn is_counter(&self) -> bool {
        self.breaks() && self.result.stats.reached_final_third > 0
    }

    fn breaks(&self) -> bool {
        matches!(self.scene.opening, Opening::Turnover { .. })
    }

    fn man(&self, index: usize) -> Option<(Side, &Player)> {
        let his = if index <= self.scene.attackers.len() {
            self.side
        } else {
            self.side.opposite()
        };
        Some((his, self.scene.everybody().nth(index)?))
    }

    pub(crate) fn who_is_hurt(&self) -> Option<(Side, &Player)> {
        self.man(self.result.hurt?)
    }

    /// The man shown a card, and the card.
    pub(crate) fn who_is_booked(&self) -> Option<(Side, &Player, Card)> {
        let foul = self.result.foul?;
        let (side, player) = self.man(foul.by)?;
        Some((side, player, foul.card?))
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
        let goals = f64::from(played.goals);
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
        self.set_piece_goals += goals * is(played.scene.opening.is_a_set_piece());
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

/// Who has been booked, and who is no longer there: sent off, or hurt with nobody to replace him.
#[derive(Debug, Clone, Default)]
pub(crate) struct Absences {
    booked: HashSet<String>,
    gone: HashSet<String>,
}

/// Somebody has to stand in goal: a goalkeeper sent on into another man's place, or whoever is best
/// with his hands.
fn put_somebody_in_goal(players: &mut [(Player, bool)]) {
    if players.iter().any(|(p, _)| p.line == Line::Goalkeeper) {
        return;
    }
    let hands = |(player, a_goalkeeper): &(Player, bool)| {
        let by_trade = if *a_goalkeeper { 1_000.0 } else { 0.0 };
        by_trade + player.attributes.handling + player.attributes.reflexes
    };
    let best = players
        .iter_mut()
        .max_by(|a, b| hands(a).total_cmp(&hands(b)));
    if let Some((player, _)) = best {
        player.line = Line::Goalkeeper;
        player.label = "GK".to_string();
        player.role = Role::STANDARD;
    }
}

/// A side as it stands on the pitch now: who has been sent off is gone, who has come on has the
/// place of the man he replaced.
pub(crate) fn eleven(
    match_now: &MatchSnapshot,
    side: Side,
    feet: &HashMap<String, Foot>,
    absences: &Absences,
) -> Vec<Player> {
    let team = team(match_now, side);
    let takers = match side {
        Side::Home => &match_now.home_set_pieces,
        Side::Away => &match_now.away_set_pieces,
    };
    let mut players: Vec<(Player, bool)> = team
        .players
        .iter()
        .zip(places(&formation_slots(&team.formation)))
        .filter(|(player, _)| !absences.gone.contains(&player.id))
        .map(|(player, place)| {
            let mut ratings = attributes(player);
            at_home(&mut ratings, side == Side::Home, ORDINARY_CROWD);
            (player, place, ratings)
        })
        .map(|(player, place, ratings)| {
            let his = Player {
                id: player.id.clone(),
                name: player.name.clone(),
                label: place.label.to_string(),
                line: place.line,
                lane: place.lane,
                ahead: place.ahead,
                attributes: ratings,
                condition: f64::from(player.condition),
                breath: wind(f64::from(player.condition)),
                captain: takers.captain.as_ref() == Some(&player.id),
                booked: absences.booked.contains(&player.id),
                injury_risk: player.injury_risk,
                foot: feet.get(&player.id).copied().unwrap_or(Foot::Right),
                role: role(player.role),
            };
            (his, player.position == Position::Goalkeeper)
        })
        .collect();
    put_somebody_in_goal(&mut players);
    players.into_iter().map(|(player, _)| player).collect()
}

/// The man who takes this set piece: the one named for it, or the best there is without him.
fn who_takes_it(match_now: &MatchSnapshot, side: Side, scene: &Setup) -> usize {
    let takers = match side {
        Side::Home => &match_now.home_set_pieces,
        Side::Away => &match_now.away_set_pieces,
    };
    let named = match scene.opening {
        Opening::Corner { .. } => &takers.corner_taker,
        Opening::FreeKick { .. } => &takers.free_kick_taker,
        _ => &takers.penalty_taker,
    };
    let is_he = |player: &Player| named.as_ref() == Some(&player.id);
    scene
        .attackers
        .iter()
        .position(is_he)
        .unwrap_or_else(|| best_taker(&scene.attackers, scene.opening))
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
    absences: Absences,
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
            &eleven(match_now, side, self.feet, &self.absences),
            &eleven(match_now, other, self.feet, &self.absences),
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
        scene.carrier = if scene.opening.is_a_set_piece() {
            who_takes_it(match_now, side, &scene)
        } else {
            who_brings_it_up(&scene.attackers, &mut self.rng)
        };
        scene.attack = plays(match_now, side, minute, self.score);
        scene.defence = against;
        scene
    }

    /// Plays the next scene and works out what follows.
    fn play_on(&mut self, match_now: &MatchSnapshot, minute: u8, second_half: bool) -> Played {
        let Turn { side, start } = self.turn;
        self.clock += start.stoppage();
        let seed: u64 = self.rng.random();
        let scene = self.scene(match_now, minute);
        let result = play(&scene, &mut StdRng::seed_from_u64(seed));
        let settling = if matches!(scene.opening, Opening::Turnover { .. }) {
            0.0
        } else {
            start.settling()
        };
        self.clock += settling + result.stats.seconds;
        let next = what_follows(&result, &mut self.rng);
        self.turn = Turn {
            side: if next.same_side {
                side
            } else {
                side.opposite()
            },
            start: next.start,
        };
        let played = Played {
            side,
            minute,
            second_half,
            start,
            goals: u32::from(result.outcome == Outcome::Goal),
            scene,
            result,
            seed,
            settling,
        };
        self.score[side as usize] += played.goals;
        played
    }

    /// Takes off whoever has been sent off or cannot go on, sending on a man for the second. True if
    /// somebody has left.
    fn who_leaves(&mut self, played: &Played, state: &mut LiveMatchState) -> bool {
        /// To treat a man on the pitch, and to show a card.
        const TREATMENT: f64 = 60.0;
        const A_CARD: f64 = 20.0;
        let mut left = false;
        if let Some((_, player, card)) = played.who_is_booked() {
            self.clock += A_CARD;
            self.absences.booked.insert(player.id.clone());
            if card.sends_off() {
                self.absences.gone.insert(player.id.clone());
                state.test_send_off(&player.id);
                left = true;
            }
        }
        if let Some((side, player)) = played.who_is_hurt() {
            self.clock += TREATMENT;
            if !self.absences.gone.contains(&player.id) {
                let replaced = send_on_for(state, side, &player.id);
                if !replaced {
                    self.absences.gone.insert(player.id.clone());
                }
                left = true;
            }
        }
        left
    }
}

/// Sends on the best man on the bench for one who is hurt, of his position if there is one. False if
/// nobody may come on.
fn send_on_for(state: &mut LiveMatchState, side: Side, hurt: &str) -> bool {
    let players = &state.team(side).players;
    let Some(position) = players.iter().find(|p| p.id == hurt).map(|p| p.position) else {
        return false;
    };
    let good = |player: &PlayerData| {
        let a = attributes(player);
        let keeps_goal = player.position == Position::Goalkeeper;
        let all: f64 = Attribute::ALL.iter().map(|each| a.get(*each)).sum();
        (player.position == position, !keeps_goal, all as u32)
    };
    let mut bench: Vec<&PlayerData> = state.bench(side).iter().collect();
    bench.sort_by_key(|player| std::cmp::Reverse(good(player)));
    let ids: Vec<String> = bench.into_iter().map(|player| player.id.clone()).collect();
    // The engine refuses whoever has already been taken off.
    ids.into_iter().any(|player_on_id| {
        let change = MatchCommand::Substitute {
            side,
            player_off_id: hurt.to_string(),
            player_on_id,
        };
        state.apply_command(change).is_ok()
    })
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
        sides: [Side::Home, Side::Away].map(|side| session.match_state.team(side).clone()),
    };
    let mut chain = Chain {
        feet: &fixture.feet,
        absences: Absences::default(),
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
            let mut match_now = session.match_state.snapshot();
            while chain.clock < 60.0 * f64::from(minutes) {
                let one = chain.play_on(&match_now, minute.minute, second_half);
                if chain.who_leaves(&one, &mut session.match_state) {
                    match_now = session.match_state.snapshot();
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::build_squad_with_bench;
    use engine::{MatchConfig, PlayStyle};
    use match_scene::{Foul, SceneStats};

    fn match_under_way() -> LiveMatchState {
        let mut rng = StdRng::seed_from_u64(1);
        let mut club =
            |id| build_squad_with_bench(id, id, 70, 5, PlayStyle::Balanced, "4-4-2", &mut rng);
        let ((home, home_bench), (away, away_bench)) = (club("home"), club("away"));
        LiveMatchState::new(
            home,
            away,
            MatchConfig::default(),
            home_bench,
            away_bench,
            false,
        )
    }

    fn chain(feet: &HashMap<String, Foot>) -> Chain<'_> {
        Chain {
            feet,
            absences: Absences::default(),
            score: [0, 0],
            turn: Turn {
                side: Side::Home,
                start: Start::KickOff,
            },
            clock: 0.0,
            rng: StdRng::seed_from_u64(1),
        }
    }

    /// A scene of the home side's as it would have ended with this foul or this injury.
    fn ending(
        chain: &mut Chain<'_>,
        state: &LiveMatchState,
        foul: Option<Foul>,
        hurt: Option<usize>,
    ) -> Played {
        Played {
            side: Side::Home,
            minute: 10,
            second_half: false,
            start: Start::KickOff,
            scene: chain.scene(&state.snapshot(), 10),
            result: SceneResult {
                outcome: Outcome::Foul,
                foul,
                hurt,
                ended_at: Vec2::new(60.0, 30.0),
                stats: SceneStats::default(),
            },
            seed: 1,
            settling: 0.0,
            goals: 0,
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

    /// Given an away defender shown a yellow card and then a second,
    /// When the scenes go on,
    /// Then he is booked in the first and gone after the second, and his side plays with ten.
    #[test]
    fn a_man_sent_off_is_gone_from_the_next_scene() {
        let (mut state, feet) = (match_under_way(), HashMap::new());
        let mut chain = chain(&feet);
        let booked = ending(&mut chain, &state, a_foul(Card::Yellow), None);
        let id = booked
            .who_is_booked()
            .map(|(_, player, _)| player.id.clone());
        assert!(!chain.who_leaves(&booked, &mut state));
        let after = chain.scene(&state.snapshot(), 11);
        let his = after.defenders.iter().find(|p| Some(&p.id) == id.as_ref());
        assert!(his.is_some_and(|player| player.booked));

        let off = ending(&mut chain, &state, a_foul(Card::SecondYellow), None);
        assert!(chain.who_leaves(&off, &mut state));
        let after = chain.scene(&state.snapshot(), 12);
        assert_eq!((after.attackers.len(), after.defenders.len()), (10, 9));
        assert!(after.everybody().all(|p| Some(&p.id) != id.as_ref()));
    }

    /// Given a home forward who is hurt,
    /// When his side still has substitutions, and when it has none left,
    /// Then a man of his position comes on for him, and after that nobody does.
    #[test]
    fn a_man_who_is_hurt_is_replaced_while_there_are_substitutions() {
        let (mut state, feet) = (match_under_way(), HashMap::new());
        let mut chain = chain(&feet);
        for left in (0..6).rev() {
            let hurt = ending(&mut chain, &state, None, Some(0));
            let (id, line) = {
                let him = &hurt.scene.attackers[0];
                (him.id.clone(), him.line)
            };
            assert!(chain.who_leaves(&hurt, &mut state));
            let after = chain.scene(&state.snapshot(), 20);
            assert!(after.everybody().all(|p| p.id != id));
            assert_eq!(after.attackers.len(), if left > 0 { 10 } else { 9 });
            if left == 5 {
                assert_eq!(
                    (after.attackers[0].line, line),
                    (Line::Attack, Line::Attack)
                );
            }
        }
    }

    /// Given a side whose goalkeeper is sent off,
    /// When the next scene is set up,
    /// Then one of the others is in goal and no longer in the outfield.
    #[test]
    fn somebody_goes_in_goal_when_the_goalkeeper_is_sent_off() {
        let (mut state, feet) = (match_under_way(), HashMap::new());
        let mut chain = chain(&feet);
        let keeper = 21;
        let foul = Some(Foul {
            by: keeper,
            on: 0,
            card: Some(Card::Red),
        });
        let off = ending(&mut chain, &state, foul, None);
        assert!(chain.who_leaves(&off, &mut state));
        let after = chain.scene(&state.snapshot(), 30);
        assert_eq!(after.goalkeeper.line, Line::Goalkeeper);
        assert_eq!(after.defenders.len(), 9);
        assert!(after.defenders.iter().all(|p| p.id != after.goalkeeper.id));
    }

    /// Given a side with a man named for its corners,
    /// When it has one, and when that man has been sent off,
    /// Then he takes it, and after that somebody else does.
    #[test]
    fn the_man_named_for_it_takes_the_corner() {
        let (mut state, feet) = (match_under_way(), HashMap::new());
        let mut chain = chain(&feet);
        let named = state.team(Side::Home).players[2].id.clone();
        let order = MatchCommand::SetCornerTaker {
            side: Side::Home,
            player_id: named.clone(),
        };
        assert!(state.apply_command(order).is_ok());
        chain.turn.start = Start::Corner {
            from_the_left: true,
        };
        let scene = chain.scene(&state.snapshot(), 40);
        assert_eq!(scene.attackers[scene.carrier].id, named);
        chain.absences.gone.insert(named.clone());
        let scene = chain.scene(&state.snapshot(), 41);
        assert_ne!(scene.attackers[scene.carrier].id, named);
    }
}
