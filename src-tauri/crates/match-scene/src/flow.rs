//! From one scene to the next: who has the ball after it, where, and how long it takes to start again.
//! A match is a chain of scenes, so possession and the number of attacks come out of the play.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use rand::Rng;

use crate::discipline::in_the_area;
use crate::math::{chance, normal, Vec2};
use crate::model::{Opening, PITCH_LENGTH, PITCH_WIDTH};
use crate::set_piece::WITHIN_REACH;
use crate::shape::ENTRY;
use crate::sim::{Outcome, SceneResult};

/// How a scene began, in the words of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Began {
    KickOff,
    GoalKick,
    FromTheKeeper,
    Corner,
    FreeKick,
    Penalty,
    ThrowIn,
    CounterAttack,
    BallWon,
    BallKept,
}

/// How the next scene comes about. Places are as the side that has the ball sees the pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    KickOff,
    GoalKick,
    /// The goalkeeper has it in his hands.
    InHisHands,
    Corner {
        from_the_left: bool,
    },
    FreeKick {
        at: Vec2,
    },
    Penalty,
    ThrowIn {
        at: Vec2,
    },
    /// Taken off the others, who are still where they were attacking from.
    Won {
        at: Vec2,
    },
    /// Still theirs, after going back or dropping to them.
    Kept {
        at: Vec2,
    },
}

impl Start {
    /// How a scene that starts so, and is played as `opening`, began.
    pub fn began(self, opening: Opening) -> Began {
        match self {
            Start::KickOff => Began::KickOff,
            Start::GoalKick => Began::GoalKick,
            Start::InHisHands => Began::FromTheKeeper,
            Start::Corner { .. } => Began::Corner,
            Start::FreeKick { .. } => Began::FreeKick,
            Start::Penalty => Began::Penalty,
            Start::ThrowIn { .. } => Began::ThrowIn,
            Start::Won { .. } if matches!(opening, Opening::Turnover { .. }) => {
                Began::CounterAttack
            }
            Start::Won { .. } => Began::BallWon,
            Start::Kept { .. } => Began::BallKept,
        }
    }

    /// The scene it is played as with everybody back in place. A throw-in is an attack like another.
    pub fn in_place(self) -> Opening {
        match self {
            Start::KickOff => Opening::InMidfield {
                at: Vec2::new(PITCH_LENGTH / 2.0 - 4.0, PITCH_WIDTH / 2.0),
            },
            Start::GoalKick | Start::InHisHands => Opening::FromTheBack,
            Start::Corner { from_the_left } => Opening::Corner { from_the_left },
            Start::Penalty => Opening::Penalty,
            Start::FreeKick { at } if at.x >= WITHIN_REACH => Opening::FreeKick { at },
            Start::FreeKick { at } => Opening::InMidfield { at },
            // While the others get back, the ball goes back too.
            Start::Won { at } => Opening::InMidfield {
                at: Vec2::new((at.x - 6.0).clamp(8.0, ENTRY - 10.0), at.y),
            },
            // With everybody marked they have to go round again to find a way in.
            Start::ThrowIn { at } | Start::Kept { at } => Opening::InMidfield {
                at: Vec2::new(at.x.min(ENTRY - 12.0), at.y),
            },
        }
    }

    /// Seconds the ball is kept, safely and out of sight of any scene, while both sides get back in
    /// place. A break does not wait for them.
    pub fn settling(self) -> f64 {
        match self {
            Start::Won { .. } | Start::Kept { .. } => 6.0,
            Start::KickOff
            | Start::GoalKick
            | Start::InHisHands
            | Start::Corner { .. }
            | Start::FreeKick { .. }
            | Start::Penalty
            | Start::ThrowIn { .. } => 0.0,
        }
    }

    /// Seconds until the ball is in play again, set so that it is in play for a little under an hour.
    pub fn stoppage(self) -> f64 {
        match self {
            Start::KickOff => 55.0,
            Start::GoalKick => 27.0,
            Start::InHisHands => 9.0,
            Start::Corner { .. } => 32.0,
            Start::FreeKick { .. } => 25.0,
            Start::Penalty => 90.0,
            Start::ThrowIn { .. } => 16.0,
            Start::Won { .. } | Start::Kept { .. } => 0.0,
        }
    }
}

/// What comes after a scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Next {
    /// Whether the side that was attacking has the ball again.
    pub same_side: bool,
    pub start: Start,
}

/// The same place seen from the other side.
fn turned_round(at: Vec2) -> Vec2 {
    Vec2::new(PITCH_LENGTH - at.x, PITCH_WIDTH - at.y)
}

fn inside(at: Vec2) -> Vec2 {
    Vec2::new(at.x.clamp(4.0, 101.0), at.y.clamp(3.0, PITCH_WIDTH - 3.0))
}

pub fn what_follows(result: &SceneResult, rng: &mut impl Rng) -> Next {
    let at = inside(result.ended_at);
    let theirs = |start| Next {
        same_side: false,
        start,
    };
    let again = |start| Next {
        same_side: true,
        start,
    };
    let corner = Start::Corner {
        from_the_left: at.y < PITCH_WIDTH / 2.0,
    };
    let gave_it_away = matches!(
        result.outcome,
        Outcome::Tackled | Outcome::Intercepted | Outcome::Cleared
    );
    if gave_it_away {
        // A leg put in near the line sends it over as often as it keeps it in.
        if at.x > PITCH_LENGTH - 12.0 && chance(rng, 0.13) {
            return again(corner);
        }
        if (at.y - PITCH_WIDTH / 2.0).abs() > PITCH_WIDTH / 2.0 - 6.0 && chance(rng, 0.35) {
            return again(Start::ThrowIn { at });
        }
    }
    match result.outcome {
        Outcome::Goal => theirs(Start::KickOff),
        Outcome::Saved | Outcome::Claimed => theirs(Start::InHisHands),
        Outcome::OffTarget => theirs(Start::GoalKick),
        Outcome::Corner => again(corner),
        Outcome::Offside => theirs(Start::FreeKick {
            at: turned_round(at),
        }),
        Outcome::Foul => again(if in_the_area(at) {
            Start::Penalty
        } else {
            Start::FreeKick { at }
        }),
        Outcome::OutOfPlay if result.ended_at.x >= PITCH_LENGTH => theirs(Start::GoalKick),
        Outcome::OutOfPlay => theirs(Start::ThrowIn {
            at: turned_round(at),
        }),
        // Knocked away under pressure it drops for whoever is there, more often the side attacking:
        // the others are all back.
        Outcome::Cleared if at.x > ENTRY => {
            let lands = inside(Vec2::new(
                at.x - 24.0 + 7.0 * normal(rng),
                at.y + 9.0 * normal(rng),
            ));
            if chance(rng, 0.55) {
                again(Start::Kept { at: lands })
            } else {
                theirs(Start::Won {
                    at: turned_round(lands),
                })
            }
        }
        Outcome::Tackled | Outcome::Intercepted | Outcome::Cleared => theirs(Start::Won {
            at: turned_round(at),
        }),
        Outcome::Recycled => again(Start::Kept { at }),
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::sim::SceneStats;

    fn after(outcome: Outcome, x: f64, y: f64) -> Next {
        let result = SceneResult {
            outcome,
            foul: None,
            hurt: None,
            ended_at: Vec2::new(x, y),
            stats: SceneStats::default(),
        };
        what_follows(&result, &mut StdRng::seed_from_u64(1))
    }

    /// Given a ball lost near the other side's corner flag on the right,
    /// When the next scene is worked out,
    /// Then the others have it near their own goal, on what is their left.
    #[test]
    fn a_ball_won_is_where_it_was_lost_seen_from_the_other_side() {
        let next = after(Outcome::Tackled, 95.0, 60.0);
        let at = Vec2::new(10.0, 8.0);
        assert_eq!((next.same_side, next.start), (false, Start::Won { at }));
    }

    /// Given a foul inside the penalty area and one just outside it,
    /// When the next scene is worked out,
    /// Then the first is a penalty and the second a free kick, both for the side fouled.
    #[test]
    fn a_foul_in_the_box_is_a_penalty() {
        let (inside, outside) = (
            after(Outcome::Foul, 92.0, 30.0),
            after(Outcome::Foul, 92.0, 10.0),
        );
        assert!(inside.same_side && outside.same_side);
        assert_eq!(inside.start, Start::Penalty);
        assert!(matches!(outside.start, Start::FreeKick { .. }));
    }

    /// Given a pass that runs over the goal line and one over the touchline,
    /// When the next scene is worked out,
    /// Then the others have a goal kick after the first and a throw-in after the second.
    #[test]
    fn a_ball_out_of_play_goes_to_the_others() {
        let (behind, aside) = (
            after(Outcome::OutOfPlay, 105.3, 20.0),
            after(Outcome::OutOfPlay, 60.0, 68.4),
        );
        assert!(!behind.same_side && !aside.same_side);
        assert_eq!(behind.start, Start::GoalKick);
        assert!(matches!(aside.start, Start::ThrowIn { .. }));
    }
}
