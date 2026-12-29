//! Who plays the scene: attributes, roles, tactics and the starting positions.

use crate::math::Vec2;

pub const PITCH_LENGTH: f64 = 105.0;
pub const PITCH_WIDTH: f64 = 68.0;
pub const GOAL: Vec2 = Vec2::new(PITCH_LENGTH, PITCH_WIDTH / 2.0);

macro_rules! attributes {
    ($($field:ident => $variant:ident),+ $(,)?) => {
        /// The nineteen attributes the game rates a player on, 0 to 99.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Attributes { $(pub $field: f64),+ }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Attribute { $($variant),+ }

        impl Attribute {
            pub const ALL: &'static [Attribute] = &[$(Attribute::$variant),+];

            pub fn name(self) -> &'static str {
                match self { $(Attribute::$variant => stringify!($field)),+ }
            }
        }

        impl Attributes {
            pub fn all(value: f64) -> Self {
                Self { $($field: value),+ }
            }

            pub fn with(mut self, attribute: Attribute, value: f64) -> Self {
                match attribute { $(Attribute::$variant => self.$field = value),+ }
                self
            }

            pub fn get(&self, attribute: Attribute) -> f64 {
                match attribute { $(Attribute::$variant => self.$field),+ }
            }

            /// The attributes as a player this tired brings them, each on the scale of [`skill`].
            fn scaled(self, factor: f64) -> Self {
                Self { $($field: skill(self.$field * factor)),+ }
            }
        }
    };
}

attributes! {
    pace => Pace, stamina => Stamina, strength => Strength, agility => Agility,
    passing => Passing, shooting => Shooting, tackling => Tackling, dribbling => Dribbling,
    defending => Defending, positioning => Positioning, vision => Vision,
    decisions => Decisions, composure => Composure, aggression => Aggression,
    teamwork => Teamwork, leadership => Leadership, handling => Handling,
    reflexes => Reflexes, aerial => Aerial,
}

/// How far a rating is from a good professional's 70, in steps of 92 points: 0 at 70, 0.2 at 88,
/// -0.33 at 40. Every formula adds a share of it to an ordinary value, so 70 means "as measured".
///
/// The step is calibrated: attributes compound along a move, and at 30 points a side rated ten
/// better won 85% of its matches where the zone engine's wins 65% (`sim-bench --scene-ab`).
fn skill(rating: f64) -> f64 {
    ((rating - 70.0) / 92.0).clamp(-0.85, 0.42)
}

/// The share of his attributes a player keeps at `condition` (0 to 100). The live engine's own
/// curve (`engine::shared::condition_factor`), so the two are compared on equally tired players.
fn condition_factor(condition: f64) -> f64 {
    0.6 + 0.4 * condition.clamp(0.0, 100.0) / 100.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foot {
    Left,
    Right,
    Both,
}

/// The line a player lines up in, back to front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line {
    Goalkeeper,
    Defence,
    Midfield,
    Attack,
}

/// What a tactical role asks of a player, as preferences: where he wants to be and what he likes to
/// do there. A role never makes him better at anything. Multipliers are 1.0 when it has no view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Role {
    pub name: &'static str,
    /// Where he drifts across the pitch: 1.0 holds his lane, above it hugs the line, below cuts in.
    pub width: f64,
    /// Metres ahead of (or behind) the ordinary place of his line.
    pub depth: f64,
    pub run_behind: f64,
    pub shoot: f64,
    pub dribble: f64,
    pub pass: f64,
    pub cross: f64,
}

impl Role {
    pub const STANDARD: Role = Role {
        name: "Standard",
        width: 1.0,
        depth: 0.0,
        run_behind: 1.0,
        shoot: 1.0,
        dribble: 1.0,
        pass: 1.0,
        cross: 1.0,
    };
    pub const WIDE_FORWARD: Role = Role {
        name: "WideForward",
        width: 1.25,
        depth: 2.0,
        dribble: 1.2,
        cross: 1.5,
        shoot: 0.85,
        ..Self::STANDARD
    };
    pub const INSIDE_FORWARD: Role = Role {
        name: "InsideForward",
        width: 0.6,
        depth: 3.0,
        run_behind: 1.4,
        shoot: 1.25,
        dribble: 1.1,
        cross: 0.6,
        ..Self::STANDARD
    };
    pub const INVERTED_WINGER: Role = Role {
        name: "InvertedWinger",
        width: 0.75,
        pass: 1.2,
        cross: 0.7,
        ..Self::STANDARD
    };
    pub const POACHER: Role = Role {
        name: "Poacher",
        depth: 3.0,
        run_behind: 1.5,
        shoot: 1.25,
        pass: 0.85,
        ..Self::STANDARD
    };
    pub const TARGET_MAN: Role = Role {
        name: "TargetMan",
        depth: 2.0,
        run_behind: 0.5,
        dribble: 0.8,
        ..Self::STANDARD
    };
    pub const LINK_FORWARD: Role = Role {
        name: "LinkForward",
        depth: -6.0,
        run_behind: 0.5,
        pass: 1.2,
        ..Self::STANDARD
    };
    pub const PLAYMAKER: Role = Role {
        name: "Playmaker",
        pass: 1.25,
        shoot: 0.9,
        run_behind: 0.5,
        ..Self::STANDARD
    };
    pub const RUNNER: Role = Role {
        name: "Runner",
        depth: 4.0,
        run_behind: 1.7,
        ..Self::STANDARD
    };
    pub const HOLDER: Role = Role {
        name: "Holder",
        depth: -7.0,
        run_behind: 0.2,
        shoot: 0.8,
        ..Self::STANDARD
    };
}

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub name: String,
    pub line: Line,
    /// Across the pitch: -1 the attack's left touchline, 0 the centre, 1 the right.
    pub lane: f64,
    pub attributes: Attributes,
    /// How much of the match he has left in his legs, 0 to 100.
    pub condition: f64,
    /// How far he has got his wind back from the last thing he did, 0 to 100.
    pub breath: f64,
    pub captain: bool,
    pub foot: Foot,
    pub role: Role,
}

impl Player {
    /// His attributes on the scale the formulas read, tiredness included.
    pub(crate) fn skills(&self) -> Attributes {
        self.attributes.scaled(condition_factor(self.condition))
    }
}

/// How a side is told to play the scene. 1.0 and 0.0 are the neutral settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tactics {
    /// Stretches (above 1.0) or narrows the attack.
    pub width: f64,
    /// Metres the back line stands further up than usual.
    pub line_height: f64,
    /// How many defenders go to the ball.
    pub pressers: usize,
    /// How far from the other side's goal line the ball has to be before anybody goes to it, in
    /// metres: 0 presses their goalkeeper. It is read when they build from the back.
    pub press_from: f64,
}

impl Default for Tactics {
    fn default() -> Self {
        Self {
            width: 1.0,
            line_height: 0.0,
            pressers: 1,
            press_from: 32.0,
        }
    }
}

/// How the scene begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Opening {
    /// The ball arrives in the final third, both sides in their shape.
    Settled,
    /// The attack has just won the ball at `at`, and the other side is caught in its own attack.
    Turnover { at: Vec2 },
    /// The attack's goalkeeper has the ball at his feet in front of his goal, everybody in place.
    FromTheBack,
}

/// Two whole sides and how the scene begins.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    /// The outfield attackers, the most advanced first.
    pub attackers: Vec<Player>,
    pub attacking_goalkeeper: Player,
    /// The outfield defenders, the deepest first.
    pub defenders: Vec<Player>,
    pub goalkeeper: Player,
    pub opening: Opening,
    /// Index into `attackers` of the player on the ball in a settled attack. After a turnover it is
    /// whoever is nearest to where it was won, and from the back the goalkeeper.
    pub carrier: usize,
    /// How many outfield players a side think for themselves at a time; the others keep the shape.
    pub thinking: usize,
    pub attack: Tactics,
    pub defence: Tactics,
}

/// The outfield players of a side, the most advanced first when it attacks and the deepest first
/// when it defends. The order in a line is kept.
pub(crate) fn outfield(side: &[Player], attacking: bool) -> Vec<Player> {
    let mut outfield: Vec<Player> = side
        .iter()
        .filter(|player| player.line != Line::Goalkeeper)
        .cloned()
        .collect();
    outfield.sort_by_key(|player| {
        let line = player.line as i8;
        if attacking {
            -line
        } else {
            line
        }
    });
    outfield
}
