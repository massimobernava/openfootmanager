//! A match played as a chain of scenes (`match_scene`), each from where the last one ended:
//! possession, the attacks, the score, the cards and the injuries all come out of them.
//!
//! The clock, the players' legs, the substitutions and the managers stay the engine's
//! (`engine::LiveMatchState`), which is told each minute as it was played here.

pub mod film;
mod report;
pub mod sides;

use std::collections::{HashMap, HashSet};

use domain::player::{Player as SquadPlayer, Position as Slot};
use engine::{EventType, LiveMatchState, MatchEvent, Side, TeamData, ToldMinute};
use match_scene::flow::{Start, what_follows};
use match_scene::model::{Line, Opening, Player, Role, Setup, Tactics};
use match_scene::record::Recording;
use match_scene::set_piece::best_taker;
use match_scene::squads::setup;
use match_scene::{Card, Outcome, SceneResult, Vec2, play_and_tell, play_recorded};
use rand::RngExt;
use rand_chacha::ChaCha12Rng;

use crate::seed::rng_from_u64;
use film::Highlight;
use sides::{
    ORDINARY_CROWD, Standing, at_home, attributes, breaks_at_once, brings_it_up, foot, places,
    role, tactics, wind,
};

/// One scene as it was played.
#[derive(Debug, Clone)]
pub struct Played {
    pub side: Side,
    pub minute: u8,
    pub start: Start,
    /// How the scene after it starts.
    pub next: Start,
    pub scene: Setup,
    pub result: SceneResult,
    pub seed: u64,
    /// Seconds his side kept the ball before it began.
    pub settling: f64,
}

impl Played {
    fn man(&self, index: usize) -> Option<(Side, &Player)> {
        let his = if index <= self.scene.attackers.len() {
            self.side
        } else {
            self.side.opposite()
        };
        Some((his, self.scene.everybody().nth(index)?))
    }

    fn id_of(&self, index: usize) -> Option<String> {
        self.man(index).map(|(_, player)| player.id.clone())
    }

    pub fn who_is_hurt(&self) -> Option<(Side, &Player)> {
        self.man(self.result.hurt?)
    }

    /// The man shown a card, and the card.
    pub fn who_is_booked(&self) -> Option<(Side, &Player, Card)> {
        let foul = self.result.foul?;
        let (side, player) = self.man(foul.by)?;
        Some((side, player, foul.card?))
    }

    pub fn is_a_goal(&self) -> bool {
        self.result.outcome == Outcome::Goal
    }

    /// The same scene over again, for somebody to watch.
    pub fn watched_again(&self) -> (SceneResult, Recording) {
        play_recorded(&self.scene, &mut rng_from_u64(self.seed))
    }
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

/// What the scenes ask of the session the match belongs to.
#[derive(Clone, Copy)]
pub struct Match<'a> {
    pub state: &'a LiveMatchState,
    /// The slots each side fields now, the home side's first: entry i of its players plays slot i.
    pub slots: [&'a [Slot]; 2],
    pub squads: &'a HashMap<String, SquadPlayer>,
}

impl Match<'_> {
    /// A side as it stands on the pitch now, without those who are `gone` or sent off: who has come
    /// on has the place of the man he replaced.
    pub fn eleven(&self, side: Side, absences: &Absences) -> Vec<Player> {
        let state = self.state;
        let captain = &state.set_pieces(side).captain;
        let off = |id: &String| absences.gone.contains(id) || state.is_sent_off(id);
        let mut players: Vec<(Player, bool)> = state
            .team(side)
            .players
            .iter()
            .zip(places(self.slots[side as usize]))
            .filter(|(player, _)| !off(&player.id))
            .map(|(player, place)| {
                let mut ratings = attributes(player);
                at_home(&mut ratings, side == Side::Home, ORDINARY_CROWD);
                let condition = state
                    .condition_of(&player.id)
                    .unwrap_or(f64::from(player.condition));
                let squad_player = self.squads.get(&player.id);
                let his = Player {
                    id: player.id.clone(),
                    name: player.name.clone(),
                    label: place.label.to_string(),
                    line: place.line,
                    lane: place.lane,
                    ahead: place.ahead,
                    attributes: ratings,
                    condition,
                    breath: wind(condition),
                    captain: captain.as_ref() == Some(&player.id),
                    booked: absences.booked.contains(&player.id) || state.is_booked(&player.id),
                    injury_risk: player.injury_risk,
                    foot: foot(squad_player.map(|p| p.footedness).unwrap_or_default()),
                    role: role(player.role),
                };
                (his, player.position == engine::Position::Goalkeeper)
            })
            .collect();
        put_somebody_in_goal(&mut players);
        players.into_iter().map(|(player, _)| player).collect()
    }

    fn team(&self, side: Side) -> &TeamData {
        self.state.team(side)
    }

    /// The man who takes this set piece: the one named for it, or the best there is without him.
    fn who_takes_it(&self, side: Side, scene: &Setup) -> usize {
        let takers = self.state.set_pieces(side);
        let named = match scene.opening {
            Opening::Corner { .. } => &takers.corner_taker,
            Opening::FreeKick { .. } => &takers.free_kick_taker,
            Opening::Penalty
            | Opening::Settled
            | Opening::Turnover { .. }
            | Opening::FromTheBack
            | Opening::InMidfield { .. } => &takers.penalty_taker,
        };
        scene
            .attackers
            .iter()
            .position(|player| named.as_ref() == Some(&player.id))
            .unwrap_or_else(|| best_taker(&scene.attackers, scene.opening))
    }
}

/// Who has been booked in the minute being played, and who is no longer there: sent off in it, or
/// hurt earlier with nobody to replace him.
#[derive(Debug, Clone, Default)]
pub struct Absences {
    booked: HashSet<String>,
    gone: HashSet<String>,
}

fn who_brings_it_up(attackers: &[Player], rng: &mut ChaCha12Rng) -> usize {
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
#[derive(Debug, Clone, Copy)]
struct Turn {
    side: Side,
    start: Start,
}

/// A match under way.
#[derive(Debug, Clone)]
pub struct SceneMatch {
    absences: Absences,
    score: [u32; 2],
    turn: Turn,
    /// Seconds of the present half gone by, and minutes of it asked for.
    clock: f64,
    minutes: u32,
    rng: ChaCha12Rng,
    last_minute: Vec<Played>,
    /// How many scenes there have been.
    scenes: u32,
    highlights: Vec<Highlight>,
    /// How many of the highlights came before the last step.
    seen: usize,
}

impl SceneMatch {
    pub fn new(seed: u64) -> Self {
        Self {
            absences: Absences::default(),
            score: [0, 0],
            turn: Turn {
                side: Side::Home,
                start: Start::KickOff,
            },
            clock: 0.0,
            minutes: 0,
            rng: rng_from_u64(seed),
            last_minute: Vec::new(),
            scenes: 0,
            highlights: Vec::new(),
            seen: 0,
        }
    }

    /// The scenes that began in the last minute played.
    pub fn last_minute(&self) -> &[Played] {
        &self.last_minute
    }

    /// The scenes worth watching so far.
    pub fn highlights(&self) -> &[Highlight] {
        &self.highlights
    }

    /// Those of the last step of the match alone.
    pub fn new_highlights(&self) -> &[Highlight] {
        &self.highlights[self.seen..]
    }

    /// The match takes a step: what is worth watching so far is no longer new.
    pub fn step_on(&mut self) {
        self.seen = self.highlights.len();
    }

    /// A half kicks off, by `side`.
    pub fn kick_off(&mut self, side: Side) {
        (self.clock, self.minutes) = (0.0, 0);
        self.turn = Turn {
            side,
            start: Start::KickOff,
        };
    }

    /// Nobody can come on for him: his side goes on without.
    pub fn goes_on_without(&mut self, player_id: &str) {
        self.absences.gone.insert(player_id.to_string());
    }

    /// How a side plays now.
    fn plays(&self, match_now: &Match<'_>, side: Side, minute: u8) -> Tactics {
        let team = match_now.team(side);
        let goals = |side: Side| i64::from(self.score[side as usize]);
        let ahead_by = goals(side) - goals(side.opposite());
        let standing = Standing { minute, ahead_by };
        tactics(team.play_style, &team.tactics, standing)
    }

    /// The scene that starts now, on the break if the ball has just been won and they go at once.
    fn scene(&mut self, match_now: &Match<'_>, minute: u8) -> Setup {
        let Turn { side, start } = self.turn;
        let other = side.opposite();
        let mut scene = setup(
            &match_now.eleven(side, &self.absences),
            &match_now.eleven(other, &self.absences),
            0,
        );
        let against = self.plays(match_now, other, minute);
        let (his, theirs) = (match_now.team(side), match_now.team(other));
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
            match_now.who_takes_it(side, &scene)
        } else {
            who_brings_it_up(&scene.attackers, &mut self.rng)
        };
        scene.attack = self.plays(match_now, side, minute);
        scene.defence = against;
        scene
    }

    /// Plays the next scene, works out what follows, and tells what happened.
    fn play_on(&mut self, match_now: &Match<'_>, minute: u8) -> (Played, report::Told) {
        let Turn { side, start } = self.turn;
        self.clock += start.stoppage();
        let seed: u64 = self.rng.random();
        let scene = self.scene(match_now, minute);
        let (result, moments) = play_and_tell(&scene, &mut rng_from_u64(seed));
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
            start,
            next: next.start,
            scene,
            result,
            seed,
            settling,
        };
        self.score[side as usize] += u32::from(played.is_a_goal());
        self.note_who_leaves(&played);
        let told = report::tell(&played, &moments);
        self.highlights.extend(Highlight::of(
            &played,
            self.scenes,
            self.score,
            &told.events,
        ));
        self.scenes += 1;
        (played, told)
    }

    fn note_who_leaves(&mut self, played: &Played) {
        /// To treat a man on the pitch, and to show a card.
        const TREATMENT: f64 = 60.0;
        const A_CARD: f64 = 20.0;
        if let Some((_, player, card)) = played.who_is_booked() {
            self.clock += A_CARD;
            self.absences.booked.insert(player.id.clone());
            if card.sends_off() {
                self.absences.gone.insert(player.id.clone());
            }
        }
        if played.who_is_hurt().is_some() {
            self.clock += TREATMENT;
        }
    }

    /// Plays the match on for a minute, `minute` on its clock.
    pub fn play_minute(&mut self, match_now: &Match<'_>, minute: u8) -> ToldMinute {
        self.minutes += 1;
        self.last_minute.clear();
        let (mut events, mut craft) = (Vec::new(), Vec::new());
        let mut kept = [0.0; 2];
        while self.clock < 60.0 * f64::from(self.minutes) {
            let (played, told) = self.play_on(match_now, minute);
            kept[played.side as usize] += played.settling + played.result.stats.seconds;
            events.extend(told.events);
            craft.extend(told.craft);
            self.last_minute.push(played);
        }
        let Turn { side, start } = self.turn;
        ToldMinute {
            events,
            craft,
            possession: kept.map(|seconds| seconds.round() as u32),
            on_the_ball: side,
            ball_zone: match start {
                Start::Corner { .. } | Start::Penalty => engine::Zone::attacking_box(side),
                Start::KickOff => engine::Zone::Midfield,
                Start::GoalKick | Start::InHisHands => engine::Zone::defensive_third(side),
                Start::FreeKick { at }
                | Start::ThrowIn { at }
                | Start::Won { at }
                | Start::Kept { at } => report::zone(side, at.x),
            },
        }
    }
}

/// Everybody hurt in `events`, with his side.
pub(crate) fn hurt_in(events: &[MatchEvent]) -> Vec<(Side, String)> {
    events
        .iter()
        .filter(|event| event.event_type == EventType::Injury)
        .filter_map(|event| Some((event.side, event.player_id.clone()?)))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
