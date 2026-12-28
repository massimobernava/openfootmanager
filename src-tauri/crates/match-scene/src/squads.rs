//! Elevens to play scenes with: a flat one to measure against, and a pair with characters.

use crate::math::Vec2;
use crate::model::{
    outfield, Attribute, Attributes, Foot, Line, Opening, Player, Role, Setup, Tactics,
};

/// Outfield players a side who think for themselves at a time, unless told otherwise.
pub const PLAYERS_THINKING: usize = 6;

const FOUR_THREE_THREE: [(&str, Line, f64, Role); 11] = [
    ("GK", Line::Goalkeeper, 0.0, Role::STANDARD),
    ("LB", Line::Defence, -0.95, Role::STANDARD),
    ("LCB", Line::Defence, -0.33, Role::STANDARD),
    ("RCB", Line::Defence, 0.33, Role::STANDARD),
    ("RB", Line::Defence, 0.95, Role::STANDARD),
    ("LCM", Line::Midfield, -0.5, Role::STANDARD),
    ("DM", Line::Midfield, 0.0, Role::STANDARD),
    ("RCM", Line::Midfield, 0.5, Role::STANDARD),
    ("LW", Line::Attack, -0.9, Role::STANDARD),
    ("ST", Line::Attack, 0.0, Role::STANDARD),
    ("RW", Line::Attack, 0.9, Role::STANDARD),
];

/// A 4-3-3 of players rated `rating` in everything, on the Standard role.
pub fn even_side(rating: f64) -> Vec<Player> {
    FOUR_THREE_THREE
        .iter()
        .map(|(name, line, lane, role)| Player {
            name: (*name).to_string(),
            line: *line,
            lane: *lane,
            attributes: Attributes::all(rating),
            condition: 100.0,
            foot: Foot::Both,
            role: *role,
        })
        .collect()
}

/// One side bringing the ball into the final third against another, both in their shape. `carrier`
/// goes round the players who may have it. A side without a goalkeeper has its first player in goal.
pub fn setup(attack: &[Player], defence: &[Player], carrier: usize) -> Setup {
    let goalkeeper = |side: &[Player]| {
        side.iter()
            .find(|player| player.line == Line::Goalkeeper)
            .unwrap_or(&side[0])
            .clone()
    };
    Setup {
        attackers: outfield(attack, true),
        attacking_goalkeeper: goalkeeper(attack),
        defenders: outfield(defence, false),
        goalkeeper: goalkeeper(defence),
        opening: Opening::Settled,
        carrier: carrier % PLAYERS_THINKING,
        thinking: PLAYERS_THINKING,
        attack: Tactics::default(),
        defence: Tactics::default(),
    }
}

/// One side breaking from where it has just won the ball.
pub fn counter(attack: &[Player], defence: &[Player], at: Vec2) -> Setup {
    Setup {
        opening: Opening::Turnover { at },
        ..setup(attack, defence, 0)
    }
}

/// Where the ball is won in the `index`th of many turnovers: spread over the ground from a side's
/// own box to the halfway line.
pub fn won_at(index: usize) -> Vec2 {
    Vec2::new(
        24.0 + (index * 7 % 27) as f64,
        14.0 + (index * 11 % 41) as f64,
    )
}

/// The attacking side of the viewer's examples, with `winger` on the right.
pub fn example_attack(winger: Player) -> Vec<Player> {
    let mut side = even_side(70.0);
    let set = |player: &mut Player, foot, role, ratings: &[(Attribute, f64)]| {
        player.foot = foot;
        player.role = role;
        for (attribute, rating) in ratings {
            player.attributes = player.attributes.with(*attribute, *rating);
        }
    };
    for player in &mut side {
        match player.name.as_str() {
            "LCM" => set(
                player,
                Foot::Left,
                Role::PLAYMAKER,
                &[(Attribute::Vision, 86.0), (Attribute::Passing, 84.0)],
            ),
            "RCM" => set(
                player,
                Foot::Right,
                Role::RUNNER,
                &[(Attribute::Positioning, 82.0), (Attribute::Teamwork, 85.0)],
            ),
            "LW" => set(
                player,
                Foot::Right,
                Role::INSIDE_FORWARD,
                &[(Attribute::Dribbling, 82.0), (Attribute::Agility, 84.0)],
            ),
            "ST" => set(
                player,
                Foot::Right,
                Role::TARGET_MAN,
                &[
                    (Attribute::Aerial, 86.0),
                    (Attribute::Strength, 84.0),
                    (Attribute::Shooting, 78.0),
                ],
            ),
            _ => {}
        }
    }
    side.retain(|player| player.name != "RW");
    side.push(winger);
    side
}

/// A right winger, 70 in everything but what is listed.
pub fn winger(name: &str, role: Role, ratings: &[(Attribute, f64)]) -> Player {
    let attributes = ratings
        .iter()
        .fold(Attributes::all(70.0), |all, (attribute, rating)| {
            all.with(*attribute, *rating)
        });
    Player {
        name: name.to_string(),
        line: Line::Attack,
        lane: 0.9,
        attributes,
        condition: 100.0,
        foot: Foot::Right,
        role,
    }
}
