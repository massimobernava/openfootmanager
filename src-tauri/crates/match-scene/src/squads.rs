//! Elevens to play scenes with: a flat one to measure against, and a pair with characters.

use crate::model::{
    nearest_to_the_scene, Attribute, Attributes, Foot, Line, Player, Role, Setup, Tactics,
};

/// Outfield players a side the scene is played with unless told otherwise.
pub const PLAYERS_A_SIDE: usize = 6;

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

/// One side attacking another with `count` outfield players each. A side without a goalkeeper
/// has its first player in goal.
pub fn setup(attack: &[Player], defence: &[Player], count: usize, carrier: usize) -> Setup {
    let attackers = nearest_to_the_scene(attack, count, true);
    let goalkeeper = defence
        .iter()
        .find(|player| player.line == Line::Goalkeeper)
        .unwrap_or(&defence[0])
        .clone();
    Setup {
        carrier: carrier % attackers.len(),
        attackers,
        defenders: nearest_to_the_scene(defence, count, false),
        goalkeeper,
        attack: Tactics::default(),
        defence: Tactics::default(),
    }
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
