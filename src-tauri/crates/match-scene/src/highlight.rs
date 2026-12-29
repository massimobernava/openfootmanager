//! How much a scene is worth watching, 0 to 100, for whoever chooses which ones to be shown.
//!
//! It goes by what somebody in the stands would remember: how near it came to a goal, first, and then
//! how it got there. The state of the match is another matter (`drama`), kept apart so that a manager
//! who looks back at an old match sees the chances for what they were.

use serde::Serialize;

use crate::sim::{Outcome, SceneResult};

/// How much a viewer asks to see. Each takes in the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Detail {
    Goals,
    BigChances,
    Chances,
    Promising,
    Everything,
}

impl Detail {
    pub const ALL: [Detail; 5] = [
        Detail::Goals,
        Detail::BigChances,
        Detail::Chances,
        Detail::Promising,
        Detail::Everything,
    ];

    /// The least a scene has to be rated to be shown.
    pub fn from(self) -> u8 {
        match self {
            Detail::Goals => 100,
            Detail::BigChances => 75,
            Detail::Chances => 55,
            Detail::Promising => 25,
            Detail::Everything => 0,
        }
    }
}

/// The levels and the least rating of each, for the viewer.
pub fn levels() -> Vec<(Detail, u8)> {
    Detail::ALL
        .iter()
        .map(|detail| (*detail, detail.from()))
        .collect()
}

/// What a scene is worth on its own.
pub fn rating(result: &SceneResult) -> u8 {
    if result.outcome == Outcome::Goal {
        return 100;
    }
    let stats = &result.stats;
    // A half chance and a certain goal are further apart in the memory than on paper near nought.
    let chance = (stats.best_chance / 0.5).clamp(0.0, 1.0).sqrt();
    let nearly = match result.outcome {
        Outcome::Saved => 10.0,
        // Put behind by the goalkeeper or by a defender's leg.
        Outcome::Corner if stats.on_target > 0 => 12.0,
        _ => 0.0,
    };
    let danger = if stats.shots > 0 {
        28.0 + 46.0 * chance + nearly
    } else if stats.reached_the_box > 0 {
        30.0
    } else if stats.reached_final_third > 0 {
        14.0
    } else {
        3.0
    };
    let through = f64::from(stats.through_balls_received.min(2));
    let beaten = f64::from(stats.men_beaten.min(3));
    let made_of_it = if stats.reached_final_third > 0 {
        3.0 * through + 2.5 * beaten
    } else {
        0.0
    };
    // 100 is a goal and nothing else.
    (danger + made_of_it).round().clamp(0.0, 99.0) as u8
}

/// What the state of the match adds to it: a chance to level at the end is watched by everybody, one
/// at four nil by nobody. `ahead_by` is the attacking side's goals less the other's before the scene.
pub fn drama(minute: u8, ahead_by: i64) -> f64 {
    let late = ((f64::from(minute) - 70.0) / 20.0).clamp(0.0, 1.0);
    match ahead_by {
        0 | -1 => 1.0 + 0.25 * late,
        1 | -2 => 1.0,
        2 => 0.95,
        _ => 0.8,
    }
}

/// The rating with the match around it, a goal always at the top.
pub fn rating_in_a_match(result: &SceneResult, minute: u8, ahead_by: i64) -> u8 {
    let alone = rating(result);
    if alone == 100 {
        return alone;
    }
    (f64::from(alone) * drama(minute, ahead_by))
        .round()
        .min(99.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec2;
    use crate::sim::SceneStats;

    fn scene(outcome: Outcome, change: impl Fn(&mut SceneStats)) -> SceneResult {
        let mut stats = SceneStats::default();
        change(&mut stats);
        SceneResult {
            outcome,
            ended_at: Vec2::default(),
            stats,
        }
    }

    fn shot(outcome: Outcome, best_chance: f64) -> SceneResult {
        scene(outcome, |stats| {
            stats.shots = 1;
            stats.reached_final_third = 1;
            stats.best_chance = best_chance;
            stats.on_target = u32::from(outcome == Outcome::Saved);
        })
    }

    /// Given a goal, a save from close in, a wild shot from far out and a break cut out in midfield,
    /// When they are rated,
    /// Then they come in that order, and each at the level of detail it belongs to.
    #[test]
    fn scenes_are_rated_by_how_near_they_came() {
        let goal = rating(&shot(Outcome::Goal, 0.03));
        let great_save = rating(&shot(Outcome::Saved, 0.4));
        let wild = rating(&shot(Outcome::OffTarget, 0.02));
        let cut_out = rating(&scene(Outcome::Intercepted, |_| {}));
        assert_eq!(goal, 100);
        assert!((Detail::BigChances.from()..100).contains(&great_save));
        assert!((Detail::Promising.from()..Detail::Chances.from()).contains(&wild));
        assert!(cut_out < Detail::Promising.from());
    }

    /// Given the same chance,
    /// When it comes at one down near the end and at four up,
    /// Then the first is rated higher, though never as high as a goal.
    #[test]
    fn a_late_chance_to_level_is_worth_more() {
        let chance = shot(Outcome::Saved, 0.45);
        let (late, idle) = (
            rating_in_a_match(&chance, 90, -1),
            rating_in_a_match(&chance, 90, 4),
        );
        assert!(late > idle && late < 100, "{late} {idle}");
    }
}
