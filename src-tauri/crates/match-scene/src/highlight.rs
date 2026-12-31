//! How much a scene is worth watching, 0 to 100, for whoever chooses which ones to be shown.
//!
//! It goes by what somebody in the stands would remember: how near it came to a goal, first, and then
//! how it got there. The state of the match is another matter (`drama`), kept apart so that a manager
//! who looks back at an old match sees the chances for what they were.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::discipline::{in_the_area, Card};
use crate::sim::{Outcome, SceneResult};

/// How much a viewer asks to see. Each takes in the ones before it. There is no level for everything:
/// a match is a chain of scenes with the quiet play between them left out, not one film.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(rename = "SceneDetail")]
pub enum Detail {
    Goals,
    BigChances,
    Chances,
    Promising,
}

impl Detail {
    pub const ALL: [Detail; 4] = [
        Detail::Goals,
        Detail::BigChances,
        Detail::Chances,
        Detail::Promising,
    ];

    /// The level a scene of this rating comes in at; none for one nobody would ask for.
    pub fn of(rating: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|detail| rating >= detail.from())
    }

    /// The least a scene has to be rated to be shown.
    pub fn from(self) -> u8 {
        match self {
            Detail::Goals => 100,
            Detail::BigChances => 75,
            Detail::Chances => 55,
            Detail::Promising => 25,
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

/// What a match is remembered by is worth this much however it ends and whatever the score: a penalty
/// or a sending-off nearly as much as a goal, a man carried off as much as a chance. The foul that gives
/// a penalty goes with it: whoever sees the kick asks what it was for.
fn at_least(result: &SceneResult) -> u8 {
    let card = result.foul.and_then(|foul| foul.card);
    let gives_a_penalty = result.outcome == Outcome::Foul && in_the_area(result.ended_at);
    if result.stats.penalties > 0 || gives_a_penalty || card.is_some_and(Card::sends_off) {
        88
    } else if result.hurt.is_some() {
        Detail::Chances.from()
    } else {
        0
    }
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
    ((danger + made_of_it).round().clamp(0.0, 99.0) as u8).max(at_least(result))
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
    let in_the_match = (f64::from(alone) * drama(minute, ahead_by)).round();
    (in_the_match.min(99.0) as u8).max(at_least(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discipline::Foul;
    use crate::math::Vec2;
    use crate::sim::SceneStats;

    fn scene(outcome: Outcome, change: impl Fn(&mut SceneStats)) -> SceneResult {
        let mut stats = SceneStats::default();
        change(&mut stats);
        SceneResult {
            outcome,
            foul: None,
            hurt: None,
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

    /// Given a penalty saved, a sending-off in midfield and a man hurt there,
    /// When each is rated,
    /// Then the first two are for everybody who asks for more than the goals, the third for whoever
    /// wants the chances.
    #[test]
    fn a_penalty_and_a_sending_off_are_never_left_out() {
        let penalty = scene(Outcome::Saved, |stats| stats.penalties = 1);
        let mut red = scene(Outcome::Foul, |_| {});
        red.foul = Some(Foul {
            by: 12,
            on: 3,
            card: Some(Card::Red),
        });
        let mut hurt = scene(Outcome::Tackled, |_| {});
        hurt.hurt = Some(3);
        assert!(rating_in_a_match(&penalty, 20, 4) >= Detail::BigChances.from());
        assert!(rating_in_a_match(&red, 20, 4) >= Detail::BigChances.from());
        assert_eq!(rating(&hurt), Detail::Chances.from());
    }

    /// Given a man brought down in the area and another just outside it, neither with a card,
    /// When each is rated,
    /// Then the first is worth as much as the penalty it gives, and the second is not.
    #[test]
    fn the_foul_that_gives_a_penalty_is_shown_with_it() {
        let foul_at = |x: f64| SceneResult {
            ended_at: Vec2 { x, y: 34.0 },
            ..scene(Outcome::Foul, |stats| stats.reached_the_box = 1)
        };
        let penalty = rating(&scene(Outcome::Saved, |stats| stats.penalties = 1));
        assert_eq!(rating_in_a_match(&foul_at(95.0), 20, 4), penalty);
        assert!(rating(&foul_at(85.0)) < Detail::Chances.from());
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
