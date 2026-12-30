//! Elevens to play scenes with, and the ways one can open.

use crate::math::Vec2;
use crate::model::{outfield, Attributes, Foot, Line, Opening, Player, Role, Setup, Tactics};
use crate::set_piece::best_taker;
use crate::shape::share_the_flanks;

/// Outfield players a side who think for themselves: all of them. With six, those away from the ball
/// only kept the shape, and were seen standing where nobody would; the other four cost a tenth of a
/// second a match.
pub const PLAYERS_THINKING: usize = 10;
/// How many of the most advanced may have the ball as a settled attack opens.
const MAY_START_WITH_IT: usize = 6;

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

/// A 4-3-3 of players rated `rating` in everything, on the Standard role. The holding midfielder is
/// captain.
pub fn even_side(rating: f64) -> Vec<Player> {
    FOUR_THREE_THREE
        .iter()
        .map(|(name, line, lane, role)| Player {
            id: (*name).to_string(),
            name: (*name).to_string(),
            label: (*name).to_string(),
            line: *line,
            lane: *lane,
            ahead: 0.0,
            attributes: Attributes::all(rating),
            condition: 100.0,
            breath: 100.0,
            captain: *name == "DM",
            booked: false,
            injury_risk: 1.0,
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
    let mut attackers = outfield(attack, true);
    share_the_flanks(&mut attackers);
    Setup {
        attackers,
        attacking_goalkeeper: goalkeeper(attack),
        defenders: outfield(defence, false),
        goalkeeper: goalkeeper(defence),
        opening: Opening::Settled,
        carrier: carrier % MAY_START_WITH_IT,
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

/// One side with the ball in midfield at `at`, both in their shape.
pub fn in_midfield(attack: &[Player], defence: &[Player], at: Vec2) -> Setup {
    Setup {
        opening: Opening::InMidfield { at },
        ..setup(attack, defence, 0)
    }
}

/// One side taking a set piece, whoever is best at it on the ball.
pub fn set_piece(attack: &[Player], defence: &[Player], opening: Opening) -> Setup {
    let mut setup = setup(attack, defence, 0);
    setup.carrier = best_taker(&setup.attackers, opening);
    Setup { opening, ..setup }
}

/// One side starting from its goalkeeper's feet, the other set up as `defence_plays`.
pub fn from_the_back(attack: &[Player], defence: &[Player], defence_plays: Tactics) -> Setup {
    Setup {
        opening: Opening::FromTheBack,
        defence: defence_plays,
        ..setup(attack, defence, 0)
    }
}

/// A side that goes after the ball as far as the other's goalkeeper, two men at a time, with the
/// back line up behind them.
pub fn high_press() -> Tactics {
    Tactics {
        line_height: 4.0,
        pressers: 2,
        press_from: 0.0,
        ..Tactics::default()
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
