//! What a scene looked like, for the viewer: positions ten times a second, the player on the ball's
//! choices with what he saw and what he missed, and the moments worth a line of text.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::flow::Began;
use crate::math::Vec2;
use crate::sim::Outcome;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Recording {
    pub players: Vec<RecordedPlayer>,
    pub frames: Vec<Frame>,
    pub choices: Vec<Choice>,
    pub moments: Vec<Moment>,
    pub outcome: Option<Outcome>,
    /// Where it comes in a match, for one that belongs to one.
    pub caption: Option<Caption>,
}

impl Recording {
    /// Keeps one frame in `every` and the last: the viewer draws the way between two, and a whole
    /// match stays small enough for a page.
    pub fn thin_out(&mut self, every: usize) {
        let last = self.frames.len().saturating_sub(1);
        let mut index = 0;
        self.frames.retain(|_| {
            let kept = index % every.max(1) == 0 || index == last;
            index += 1;
            kept
        });
    }
}

/// A scene's place in a match.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Caption {
    pub minute: u8,
    pub attacking: String,
    pub began: Began,
    /// The score after it.
    pub score: String,
    /// Whether the home side attacks: the viewer keeps each club on its half and in its colour.
    pub at_home: bool,
    /// How much it is worth watching, 0 to 100, on its own and in the match as it stood.
    pub rating: u8,
    pub rating_in_match: u8,
    /// Seconds the ball was kept, out of sight, since the scene before it. None if play had stopped,
    /// when nobody wonders how the players got where they are.
    pub since_the_last: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordedPlayer {
    pub name: String,
    pub label: String,
    pub side: &'static str,
    pub role: &'static str,
    pub captain: bool,
    pub booked: bool,
    /// The attributes that set him apart, as `(name, rating)`.
    pub strengths: Vec<(&'static str, u8)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Frame {
    pub time: f64,
    pub ball: Vec2,
    pub carrier: Option<usize>,
    pub players: Vec<Vec2>,
    /// Metres a second, player by player.
    pub speeds: Vec<f64>,
    /// Each player's wind, 0 to 1.
    pub breath: Vec<f64>,
    /// Who thinks for himself at this moment; the others keep the shape.
    pub involved: Vec<bool>,
    /// How far up an attacker may stand.
    pub offside_line: f64,
    /// Who may not touch the ball: beyond the line when it was last played.
    pub offside: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OptionKind {
    Shoot,
    Pass,
    ThroughBall,
    /// Over the heads of those in between, to a man further away.
    LoftedPass,
    /// High and far from the back, for a forward to win in the air.
    LongKick,
    Cross,
    Dribble,
    Hold,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Considered {
    pub kind: OptionKind,
    pub at: Vec2,
    pub mate: Option<usize>,
    /// What it was worth, as a chance of a goal.
    pub worth: f64,
    /// What he took it to be worth; none for a mate he did not see.
    pub judged: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub time: f64,
    pub player: usize,
    pub options: Vec<Considered>,
    /// Index into `options`.
    pub chosen: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "SceneMomentKind")]
pub enum MomentKind {
    Pass,
    ThroughBall,
    LoftedPass,
    LongKick,
    Cross,
    Received,
    Miscontrolled,
    BeatHisMan,
    RoundsTheKeeper,
    Tackled,
    Intercepted,
    Cleared,
    HeaderWon,
    Shot,
    Blocked,
    Saved,
    Spilled,
    Goal,
    OffTarget,
    Offside,
    Foul,
    /// The goalkeeper takes it out of the air.
    Claimed,
    YellowCard,
    RedCard,
    /// He cannot go on.
    Hurt,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moment {
    pub time: f64,
    pub kind: MomentKind,
    pub player: usize,
    /// How likely it was to come off as he did it, 0 to 1: a pass to arrive, a shot to go in. Only for
    /// those two, and only where somebody weighed it.
    pub likely: Option<f64>,
}
