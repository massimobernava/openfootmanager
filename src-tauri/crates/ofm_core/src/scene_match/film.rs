//! The scenes of a match worth watching, kept to be played again on a screen: those of the match
//! under way, and those of every match of the round just played until the next one.
//!
//! What is kept is how each scene was set up and its dice, not what it looked like: a whole round
//! stays small, and the pictures are made again for whoever asks.

use std::sync::Arc;

use engine::{EventType, MatchEvent, Side};
use match_scene::flow::Began;
pub use match_scene::highlight::Detail;
use match_scene::highlight::rating_in_a_match;
use match_scene::model::{Line, PITCH_LENGTH, PITCH_WIDTH};
use match_scene::record::{MomentKind, Recording};
use match_scene::{Outcome, Vec2};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Played;
use crate::game::Game;
use crate::live_match_manager::LiveMatchSession;

/// A scene somebody may want to watch.
#[derive(Debug, Clone)]
pub struct Highlight {
    /// Its place among all the scenes of the match, from nought.
    index: u32,
    /// The score after it, the home side's first.
    score: [u32; 2],
    detail: Detail,
    played: Played,
    tells: Vec<SceneEvent>,
}

impl Highlight {
    /// The scene, if it is worth keeping. `score` is the one after it, `events` what the report
    /// heard of it.
    pub(super) fn of(
        played: &Played,
        index: u32,
        score: [u32; 2],
        events: &[MatchEvent],
    ) -> Option<Self> {
        let goals = |side: Side| i64::from(score[side as usize]);
        let his = goals(played.side) - i64::from(played.is_a_goal());
        let ahead_by = his - goals(played.side.opposite());
        let rating = rating_in_a_match(&played.result, played.minute, ahead_by);
        Some(Self {
            index,
            score,
            detail: Detail::of(rating)?,
            played: played.clone(),
            tells: events.iter().filter_map(SceneEvent::of).collect(),
        })
    }

    fn headline(&self) -> SceneHeadline {
        let played = &self.played;
        SceneHeadline {
            index: self.index,
            minute: played.minute,
            at_home: played.side == Side::Home,
            began: played.began(),
            outcome: played.result.outcome,
            home_goals: self.score[0],
            away_goals: self.score[1],
            detail: self.detail,
            sent_off: played
                .who_is_booked()
                .is_some_and(|(_, _, card)| card.sends_off()),
            hurt: played.who_is_hurt().is_some(),
            tells: self.tells.clone(),
        }
    }
}

/// An event of the match report that a scene tells of, so that the report can lead back to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SceneEvent {
    #[ts(type = "string")]
    pub kind: EventType,
    pub player_id: Option<String>,
}

impl SceneEvent {
    /// Nobody looks for a scene by its passes.
    fn of(event: &MatchEvent) -> Option<Self> {
        let is_a_pass = matches!(
            event.event_type,
            EventType::PassCompleted | EventType::PassIntercepted
        );
        (!is_a_pass).then(|| Self {
            kind: event.event_type.clone(),
            player_id: event.player_id.clone(),
        })
    }
}

/// A scene's line in a list of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SceneHeadline {
    /// Its place among all the scenes of the match, shown or not.
    pub index: u32,
    pub minute: u8,
    /// Whether the home side attacks.
    pub at_home: bool,
    pub began: Began,
    pub outcome: Outcome,
    /// The score after it.
    pub home_goals: u32,
    pub away_goals: u32,
    /// The least anybody has to ask for to be shown it.
    pub detail: Detail,
    pub sent_off: bool,
    pub hurt: bool,
    pub tells: Vec<SceneEvent>,
}

/// A scene to be watched. Places are metres on the pitch as the home side attacks it, to the right,
/// for the whole match and whoever has the ball.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SceneClip {
    pub scene: SceneHeadline,
    /// Whether the ball never went dead between the scene before this one and this one.
    pub follows_on: bool,
    pub players: Vec<ClipPlayer>,
    pub frames: Vec<ClipFrame>,
    pub moments: Vec<ClipMoment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ClipPlayer {
    pub id: String,
    pub name: String,
    pub at_home: bool,
    pub keeper: bool,
    pub captain: bool,
    pub booked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ClipFrame {
    /// Seconds from the start of the scene.
    pub time: f64,
    pub ball: [f64; 2],
    /// Index into the clip's players, as everywhere in it.
    pub carrier: Option<usize>,
    /// Where each player is, in the order of the clip's players.
    pub players: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ClipMoment {
    pub time: f64,
    pub kind: MomentKind,
    pub player: usize,
}

/// One picture in this many is sent: five a second, and the screen draws the way between two.
const ONE_PICTURE_IN: usize = 2;

fn clip(highlight: &Highlight) -> SceneClip {
    let played = &highlight.played;
    let (_, mut recording) = played.watched_again();
    recording.thin_out(ONE_PICTURE_IN);
    let turned = played.side == Side::Away;
    // To ten centimetres, less than the width of a line on the screen.
    let tenth = |metres: f64| (metres * 10.0).round() / 10.0;
    let place = move |at: Vec2| {
        if turned {
            [tenth(PITCH_LENGTH - at.x), tenth(PITCH_WIDTH - at.y)]
        } else {
            [tenth(at.x), tenth(at.y)]
        }
    };
    SceneClip {
        scene: highlight.headline(),
        follows_on: played.follows_on(),
        players: players(played),
        frames: frames(&recording, place),
        moments: recording
            .moments
            .iter()
            .map(|moment| ClipMoment {
                time: moment.time,
                kind: moment.kind,
                player: moment.player,
            })
            .collect(),
    }
}

fn players(played: &Played) -> Vec<ClipPlayer> {
    (0..played.scene.everybody().count())
        .filter_map(|index| played.man(index))
        .map(|(side, player)| ClipPlayer {
            id: player.id.clone(),
            name: player.name.clone(),
            at_home: side == Side::Home,
            keeper: player.line == Line::Goalkeeper,
            captain: player.captain,
            booked: player.booked,
        })
        .collect()
}

fn frames(recording: &Recording, place: impl Fn(Vec2) -> [f64; 2]) -> Vec<ClipFrame> {
    recording
        .frames
        .iter()
        .map(|frame| ClipFrame {
            time: frame.time,
            ball: place(frame.ball),
            carrier: frame.carrier,
            players: frame.players.iter().map(|at| place(*at)).collect(),
        })
        .collect()
}

/// The clips of `highlights` for somebody who asks for this much, in their order.
pub fn clips(highlights: &[Highlight], detail: Detail) -> Vec<SceneClip> {
    highlights
        .iter()
        .filter(|highlight| highlight.detail <= detail)
        .map(clip)
        .collect()
}

/// A match as far as it has been played, as it can still be watched.
#[derive(Debug)]
pub struct MatchFilm {
    competition_id: String,
    matchday: u32,
    pub fixture_id: String,
    pub home_team_id: String,
    pub away_team_id: String,
    highlights: Vec<Highlight>,
}

/// What a match has to show.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FilmSummary {
    pub fixture_id: String,
    pub home_team_id: String,
    pub away_team_id: String,
    pub scenes: Vec<SceneHeadline>,
}

impl MatchFilm {
    /// The film of a match, if it was played as scenes.
    pub fn of(session: &LiveMatchSession) -> Option<Arc<Self>> {
        let highlights = session.scenes()?.highlights().to_vec();
        Some(Arc::new(Self {
            competition_id: session.competition_id.clone(),
            matchday: session.round_matchday,
            fixture_id: session.fixture_id.clone(),
            home_team_id: session.home_team_id.clone(),
            away_team_id: session.away_team_id.clone(),
            highlights,
        }))
    }

    pub fn summary(&self) -> FilmSummary {
        FilmSummary {
            fixture_id: self.fixture_id.clone(),
            home_team_id: self.home_team_id.clone(),
            away_team_id: self.away_team_id.clone(),
            scenes: self.highlights.iter().map(Highlight::headline).collect(),
        }
    }

    /// The scene at this place in the match, to be watched.
    pub fn clip(&self, index: u32) -> Option<SceneClip> {
        self.highlights
            .iter()
            .find(|highlight| highlight.index == index)
            .map(clip)
    }

    fn is_of_the_round_of(&self, other: &Self) -> bool {
        self.competition_id == other.competition_id && self.matchday == other.matchday
    }
}

/// Puts a film with those of its round. The first of another round takes the place of them all.
pub fn keep(films: &mut Vec<Arc<MatchFilm>>, film: Option<Arc<MatchFilm>>) {
    let Some(film) = film else {
        return;
    };
    films.retain(|kept| kept.is_of_the_round_of(&film) && kept.fixture_id != film.fixture_id);
    films.push(film);
}

/// A scene the user keeps, for as long as he likes. It is kept as it was seen, picture by picture:
/// played again by a later engine its dice would tell another story.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SavedScene {
    pub id: String,
    /// The day of the game it was saved on.
    pub saved_on: String,
    pub home_team_id: String,
    pub away_team_id: String,
    /// The number each man wore, by his id.
    pub shirt_numbers: Vec<(String, u8)>,
    pub clip: SceneClip,
}

/// A saved scene's line in a list of them.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct SavedSceneSummary {
    pub id: String,
    pub saved_on: String,
    pub home_team_id: String,
    pub away_team_id: String,
    pub scene: SceneHeadline,
}

impl SavedScene {
    /// One of the scenes of `film`, to be kept with `game`; `None` when it is not there.
    pub fn of(game: &Game, film: &MatchFilm, index: u32) -> Option<Self> {
        let clip = film.clip(index)?;
        let worn = |player: &ClipPlayer| {
            let of_the_squad = game.players.iter().find(|p| p.id == player.id)?;
            Some((player.id.clone(), of_the_squad.jersey_number?))
        };
        Some(Self {
            id: format!("{}:{index}", film.fixture_id),
            saved_on: game.clock.current_date.format("%Y-%m-%d").to_string(),
            home_team_id: film.home_team_id.clone(),
            away_team_id: film.away_team_id.clone(),
            shirt_numbers: clip.players.iter().filter_map(worn).collect(),
            clip,
        })
    }

    pub fn summary(&self) -> SavedSceneSummary {
        SavedSceneSummary {
            id: self.id.clone(),
            saved_on: self.saved_on.clone(),
            home_team_id: self.home_team_id.clone(),
            away_team_id: self.away_team_id.clone(),
            scene: self.clip.scene.clone(),
        }
    }
}

impl Played {
    /// A break is under way: the ball has just been won and they went at once.
    pub fn breaks(&self) -> bool {
        self.began() == Began::CounterAttack
    }

    pub fn began(&self) -> Began {
        self.start.began(self.scene.opening)
    }

    /// Whether the ball never went dead between the scene before and this one.
    pub fn follows_on(&self) -> bool {
        matches!(
            self.began(),
            Began::CounterAttack | Began::BallWon | Began::BallKept
        )
    }
}
