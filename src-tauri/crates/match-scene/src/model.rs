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

            /// The attributes on the scale of [`skill`], for a fresh player.
            pub(crate) fn as_skills(self) -> Self {
                self.scaled(1.0)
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
    /// Metres nearer the ball than he is he counts as when somebody has to go to it: how keen he is
    /// to leave his place for it.
    pub hunts: f64,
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
        hunts: 0.0,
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
    /// In front of the back line whatever the others do, so that somebody is there when it is lost.
    pub const HOLDER: Role = Role {
        name: "Holder",
        depth: -7.0,
        run_behind: 0.2,
        shoot: 0.8,
        hunts: -2.0,
        ..Self::STANDARD
    };
    pub const BALL_WINNER: Role = Role {
        name: "BallWinner",
        depth: -3.0,
        run_behind: 0.4,
        shoot: 0.85,
        hunts: 4.0,
        ..Self::STANDARD
    };
    pub const PRESSING_FORWARD: Role = Role {
        name: "PressingForward",
        hunts: 5.0,
        ..Self::STANDARD
    };
    /// Up to the forwards when his side has the ball, and up there still when it loses it.
    pub const ATTACKING_BACK: Role = Role {
        name: "AttackingBack",
        width: 1.1,
        depth: 15.0,
        cross: 1.4,
        ..Self::STANDARD
    };
    pub const WING_BACK: Role = Role {
        name: "WingBack",
        width: 1.15,
        depth: 20.0,
        dribble: 1.1,
        cross: 1.5,
        ..Self::STANDARD
    };
    pub const DEFENSIVE_BACK: Role = Role {
        name: "DefensiveBack",
        depth: -6.0,
        run_behind: 0.2,
        dribble: 0.85,
        cross: 0.8,
        ..Self::STANDARD
    };
    /// Beside the holding midfielder when his side has the ball.
    pub const INVERTED_BACK: Role = Role {
        name: "InvertedBack",
        width: 0.4,
        depth: 8.0,
        pass: 1.1,
        cross: 0.6,
        ..Self::STANDARD
    };
    pub const STOPPER: Role = Role {
        name: "Stopper",
        hunts: 3.0,
        ..Self::STANDARD
    };
    pub const COVER: Role = Role {
        name: "Cover",
        depth: -2.0,
        hunts: -3.0,
        ..Self::STANDARD
    };
    pub const BUILDER: Role = Role {
        name: "Builder",
        pass: 1.15,
        dribble: 1.05,
        ..Self::STANDARD
    };
}

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// What tells him from another of the same name.
    pub id: String,
    pub name: String,
    /// His place in the side in two or three letters, for the viewer.
    pub label: String,
    pub line: Line,
    /// Across the pitch: -1 his own left touchline, 0 the centre, 1 the right.
    pub lane: f64,
    /// Metres ahead of the ordinary place of his line, for one who has another by his position: a
    /// playmaker behind the striker, a midfielder in front of the defence.
    pub ahead: f64,
    pub attributes: Attributes,
    /// How much of the match he has left in his legs, 0 to 100.
    pub condition: f64,
    /// How far he has got his wind back from the last thing he did, 0 to 100.
    pub breath: f64,
    pub captain: bool,
    /// He has a yellow card already.
    pub booked: bool,
    /// How much likelier than another he is to get hurt.
    pub injury_risk: f64,
    pub foot: Foot,
    pub role: Role,
}

impl Player {
    /// His attributes on the scale the formulas read, tiredness included.
    pub(crate) fn skills(&self) -> Attributes {
        self.attributes.scaled(condition_factor(self.condition))
    }

    /// Metres ahead of his line's ordinary place with his side on the ball: his position and what
    /// his role adds, and what the whole side does.
    pub(crate) fn goes_forward(&self, tactics: &Tactics) -> f64 {
        // The forwards are up there anyway, and somebody stays with theirs.
        let sent = match self.line {
            Line::Goalkeeper | Line::Attack => 0.0,
            Line::Midfield => 1.0,
            Line::Defence if self.lane.abs() > 0.7 => 1.0,
            Line::Defence => 0.4,
        };
        let forward = self.ahead + self.role.depth + sent * tactics.commits;
        // However deep he is told to sit, a midfielder shields the centre-backs from in front.
        if self.line == Line::Midfield {
            forward.max(-5.0)
        } else {
            forward
        }
    }

    /// The same without it. The side closes up, a role that holds him back keeps him in front of the
    /// defence, and one that sends him forward has no say.
    pub(crate) fn stays_forward(&self, tactics: &Tactics) -> f64 {
        // Men sent forward are not all back when it is the other side's turn.
        let late = if self.line == Line::Midfield {
            0.35 * tactics.commits
        } else {
            0.0
        };
        let forward = 0.6 * self.ahead + 0.4 * self.role.depth.min(0.0) + late;
        if self.line == Line::Midfield {
            forward.max(-3.5)
        } else {
            forward
        }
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
    /// Metres the men behind the forwards go further up with the ball. They are caught there when it
    /// is lost.
    pub commits: f64,
    /// How much giving the ball away weighs with them: above 1.0 they keep it until something is on.
    pub careful: f64,
    /// How readily they play it long or over the top.
    pub long_balls: f64,
    /// How far apart they stand without the ball: below 1.0 they close the middle and leave the
    /// flanks.
    pub spread: f64,
    /// From 0, everybody guards his own area, to 1, everybody follows his man wherever he goes.
    pub follows_his_man: f64,
    /// From -1, standing off the man on the ball, to 1, being on him at once and two of them where
    /// there is little to lose by it.
    pub closes_down: f64,
}

impl Default for Tactics {
    fn default() -> Self {
        Self {
            width: 1.0,
            line_height: 0.0,
            pressers: 1,
            press_from: 32.0,
            commits: 0.0,
            careful: 1.0,
            long_balls: 1.0,
            spread: 1.0,
            follows_his_man: 0.0,
            closes_down: 0.0,
        }
    }
}

/// How the scene begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Opening {
    /// The ball arrives in the final third, both sides in their shape.
    Settled,
    /// The attack has just won the ball at `at`, and the other side is caught in its own attack.
    Turnover {
        at: Vec2,
    },
    /// The attack's goalkeeper has the ball at his feet in front of his goal, everybody in place.
    FromTheBack,
    /// The attack has the ball at `at`, short of the final third, both sides in their shape: it still
    /// has the midfield to get through.
    InMidfield {
        at: Vec2,
    },
    /// A corner kick, from the attack's left or its right.
    Corner {
        from_the_left: bool,
    },
    /// A free kick at `at`, near enough to shoot from or to put into the box.
    FreeKick {
        at: Vec2,
    },
    Penalty,
}

impl Opening {
    /// Whether it starts with a kick at a ball that lies still, the others already in place for it.
    pub fn is_a_set_piece(self) -> bool {
        match self {
            Opening::Corner { .. } | Opening::FreeKick { .. } | Opening::Penalty => true,
            Opening::Settled
            | Opening::Turnover { .. }
            | Opening::FromTheBack
            | Opening::InMidfield { .. } => false,
        }
    }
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
    /// Index into `attackers` of the player on the ball in a settled attack, or of the man who takes
    /// a set piece. After a turnover it is
    /// whoever is nearest to where it was won, in midfield too, and from the back the goalkeeper.
    pub carrier: usize,
    /// How many outfield players a side think for themselves at a time; the others keep the shape.
    pub thinking: usize,
    pub attack: Tactics,
    pub defence: Tactics,
}

/// The outfield players of a side, the most advanced first when it attacks and the deepest first
/// when it defends. The order in a line is kept. The pitch is the attack's: a side that defends
/// faces the other way, and its left is the attack's right.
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
    if !attacking {
        for player in &mut outfield {
            player.lane = -player.lane;
        }
    }
    outfield
}
