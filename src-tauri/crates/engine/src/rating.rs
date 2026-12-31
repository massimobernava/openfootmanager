//! Marks out of ten for a finished match.

use std::collections::HashMap;

use crate::report::{MatchReport, PlayerMatchStats};
use crate::types::{PlayerData, Position};

/// Below this a player has not been on long enough to be judged, and keeps the
/// unrated mark of `0.0` that downstream consumers skip.
pub const MIN_RATED_MINUTES: u8 = 10;

const BASE_RATING: f32 = 6.0;
const MIN_RATING: f32 = 1.0;
const MAX_RATING: f32 = 10.0;
const GOAL_BONUS: f32 = 0.6;
const ASSIST_BONUS: f32 = 0.5;
const YELLOW_PENALTY: f32 = 0.35;
const RED_PENALTY: f32 = 1.5;
const GOALKEEPER_CLEAN_SHEET_BONUS: f32 = 0.6;
const DEFENDER_CLEAN_SHEET_BONUS: f32 = 0.4;
/// A clean sheet is only his if he was there for most of it.
const MIN_CLEAN_SHEET_MINUTES: u8 = 60;

/// What a chance is worth to the man who made it, and what one not taken costs, for each goal it was
/// expected to bring.
const CHANCE_MADE: f32 = 1.0;
const CHANCE_WASTED: f32 = 0.8;
/// What a save is worth for each goal it kept out: a shot straight at him next to nothing.
const CHANCE_SAVED: f32 = 0.8;

/// How hard what a player tried was, which counting does not say: a pass few would have got through
/// and a missed open goal are not a stray pass and a hopeful shot. Only an engine that knows where
/// everybody stood can tell it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Craft {
    /// How many of his passes were to arrive, by how hard each was.
    pub passes_expected: f32,
    /// The goals to be expected of the shots he set up, whether they went in or not.
    pub chances_made: f32,
    /// The goals to be expected of his own shots that were saved or went wide.
    pub chances_wasted: f32,
    /// The goals to be expected of the shots he saved, for whoever stood in goal.
    pub chances_saved: f32,
}

impl Craft {
    pub fn add(&mut self, other: Self) {
        self.passes_expected += other.passes_expected;
        self.chances_made += other.chances_made;
        self.chances_wasted += other.chances_wasted;
        self.chances_saved += other.chances_saved;
    }
}

/// What a player's team did while he was on, which his own stats cannot say.
struct Appearance {
    result_bonus: f32,
    kept_clean_sheet: bool,
    position: Position,
    /// None in a match nobody could tell it of.
    craft: Option<Craft>,
}

impl MatchReport {
    /// Rates everyone who played. `home` and `away` must list every player of
    /// that side, including those substituted off, so each is judged by his
    /// own position and side.
    pub fn assign_ratings(&mut self, home: &[&PlayerData], away: &[&PlayerData]) {
        self.assign_ratings_by_craft(home, away, &HashMap::new());
    }

    /// The same, with how hard what the players tried was: `craft` is empty in a match nobody could
    /// tell it of, and otherwise has everybody who tried something.
    pub fn assign_ratings_by_craft(
        &mut self,
        home: &[&PlayerData],
        away: &[&PlayerData],
        craft: &HashMap<String, Craft>,
    ) {
        let craft_of =
            |id: &str| (!craft.is_empty()).then(|| craft.get(id).copied().unwrap_or_default());
        let home_result = match self.home_goals.cmp(&self.away_goals) {
            std::cmp::Ordering::Greater => 0.3,
            std::cmp::Ordering::Less => -0.3,
            std::cmp::Ordering::Equal => 0.0,
        };
        let sides = [
            (home, home_result, self.away_goals == 0),
            (away, -home_result, self.home_goals == 0),
        ];
        let appearances: HashMap<&str, Appearance> = sides
            .into_iter()
            .flat_map(|(players, result_bonus, kept_clean_sheet)| {
                let craft_of = &craft_of;
                players.iter().map(move |player| {
                    (
                        player.id.as_str(),
                        Appearance {
                            result_bonus,
                            kept_clean_sheet,
                            position: player.position,
                            craft: craft_of(&player.id),
                        },
                    )
                })
            })
            .collect();

        for (id, stats) in self.player_stats.iter_mut() {
            let appearance = appearances.get(id.as_str());
            stats.rating = appearance.map_or(0.0, |appearance| rate(stats, appearance));
            stats.clean_sheet = appearance.is_some_and(|appearance| {
                appearance.kept_clean_sheet && in_goal_for_most_of_it(stats, appearance)
            });
        }
    }
}

/// Built from rates rather than raw totals, so the mark does not drift when the
/// engine's event volume changes.
fn rate(stats: &PlayerMatchStats, appearance: &Appearance) -> f32 {
    if stats.minutes_played < MIN_RATED_MINUTES {
        return 0.0;
    }
    let share = (stats.minutes_played as f32 / 90.0).clamp(0.15, 1.2);

    // A goal or a card counts the same whenever it happened, so these are not
    // scaled by minutes the way accumulating work is.
    let decisive = stats.goals as f32 * GOAL_BONUS + stats.assists as f32 * ASSIST_BONUS
        - card_penalty(stats)
        + clean_sheet_bonus(stats, appearance);

    let saves = appearance.craft.map_or(0.0, |craft| craft.chances_saved);
    let defending = (stats.tackles_won + stats.interceptions) as f32 * 0.05 + saves * CHANCE_SAVED;
    let work = attacking_score(stats, appearance.craft)
        + defending
        + passing_score(stats, share, appearance)
        - stats.fouls_committed as f32 * 0.06
        - typical_work(appearance);

    (BASE_RATING + work * share.min(1.0) + decisive + appearance.result_bonus * share)
        .clamp(MIN_RATING, MAX_RATING)
}

/// What a player in this role does unprompted over a full match, measured with
/// the `rating_tests` distribution probe. The engine's actors are
/// position-specific (forwards take most shots, midfielders nearly every assist), so without
/// this a forward averages a point above a defender for doing his job.
/// Re-measure when the engine's event mix changes.
///
/// A match with `craft` has another mix, and its own figures: measured over two seasons of a league
/// played as scenes, so that each position averages the same there too.
fn typical_work(appearance: &Appearance) -> f32 {
    let with_craft = appearance.craft.is_some();
    match appearance.position {
        Position::Goalkeeper if with_craft => 0.70,
        Position::Defender if with_craft => 0.14,
        Position::Midfielder if with_craft => 0.07,
        Position::Forward if with_craft => 0.07,
        Position::Goalkeeper => 0.0,
        Position::Defender => 0.04,
        Position::Midfielder => 0.30,
        Position::Forward => 0.14,
    }
}

/// His shots and, where the match tells it, the chances he made and the ones he did not take.
fn attacking_score(stats: &PlayerMatchStats, craft: Option<Craft>) -> f32 {
    let on_target = stats.shots_on_target as f32 * 0.12;
    match craft {
        Some(craft) => {
            on_target + craft.chances_made * CHANCE_MADE - craft.chances_wasted * CHANCE_WASTED
        }
        None => on_target - stats.shots.saturating_sub(stats.shots_on_target) as f32 * 0.04,
    }
}

/// Accuracy against a competent baseline, weighted by how much he passed. Where the match tells how
/// hard his passes were, the baseline is what was to be expected of those; not for a goalkeeper, whose
/// kicks say more of how hard his side is pressed than of him.
fn passing_score(stats: &PlayerMatchStats, share: f32, appearance: &Appearance) -> f32 {
    if stats.passes_attempted == 0 {
        return 0.0;
    }
    let attempted = stats.passes_attempted as f32;
    let accuracy = stats.passes_completed as f32 / attempted;
    let craft = appearance
        .craft
        .filter(|_| appearance.position != Position::Goalkeeper);
    let expected = craft.map_or(0.78, |craft| craft.passes_expected / attempted);
    let involvement = (stats.passes_attempted as f32 / (18.0 * share)).clamp(0.0, 2.0);
    (accuracy - expected) * 3.0 * involvement
}

/// The report records a second yellow as two `yellow_cards` and a `red_cards`, and only a
/// dismissal can produce two yellows in one match. The sending-off is punished once, as a
/// straight red, and the yellow that caused it is not punished again.
fn card_penalty(stats: &PlayerMatchStats) -> f32 {
    let sent_off_on_a_second_yellow = stats.yellow_cards >= 2;
    if sent_off_on_a_second_yellow {
        RED_PENALTY
    } else {
        stats.yellow_cards as f32 * YELLOW_PENALTY + stats.red_cards as f32 * RED_PENALTY
    }
}

/// Whether this player shared in a clean sheet: his side conceded none, and he was on for most
/// of the match. The bonus a defender's mark gets for one; the keeper's own is
/// `in_goal_for_most_of_it`.
fn shared_clean_sheet(stats: &PlayerMatchStats, appearance: &Appearance) -> bool {
    appearance.kept_clean_sheet && stats.minutes_played >= MIN_CLEAN_SHEET_MINUTES
}

/// Whether he stood in goal for most of the match: by the minutes the match tracked, whoever
/// he is (an outfielder sent in goal after the keeper was sent off counts), and where it did
/// not track them, by a goalkeeper's minutes on the pitch.
fn in_goal_for_most_of_it(stats: &PlayerMatchStats, appearance: &Appearance) -> bool {
    match stats.minutes_in_goal {
        Some(minutes) => minutes >= MIN_CLEAN_SHEET_MINUTES,
        None => {
            appearance.position == Position::Goalkeeper
                && stats.minutes_played >= MIN_CLEAN_SHEET_MINUTES
        }
    }
}

fn clean_sheet_bonus(stats: &PlayerMatchStats, appearance: &Appearance) -> f32 {
    if !shared_clean_sheet(stats, appearance) {
        return 0.0;
    }
    if in_goal_for_most_of_it(stats, appearance) {
        return GOALKEEPER_CLEAN_SHEET_BONUS;
    }
    match appearance.position {
        Position::Defender => DEFENDER_CLEAN_SHEET_BONUS,
        Position::Goalkeeper | Position::Midfielder | Position::Forward => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(minutes: u8) -> PlayerMatchStats {
        PlayerMatchStats {
            minutes_played: minutes,
            ..Default::default()
        }
    }

    fn appearance(position: Position) -> Appearance {
        Appearance {
            result_bonus: 0.0,
            kept_clean_sheet: false,
            position,
            craft: None,
        }
    }

    fn mid(stats: &PlayerMatchStats) -> f32 {
        rate(stats, &appearance(Position::Midfielder))
    }

    fn kept(position: Position) -> Appearance {
        Appearance {
            kept_clean_sheet: true,
            ..appearance(position)
        }
    }

    /// Given a side that conceded none,
    /// When a player on for exactly the minimum, one minute less, or a player whose side
    /// conceded is judged,
    /// Then only the first shared in the clean sheet.
    #[test]
    fn a_clean_sheet_is_shared_only_by_a_player_on_for_most_of_it() {
        let keeper = kept(Position::Goalkeeper);
        assert!(shared_clean_sheet(&stats(MIN_CLEAN_SHEET_MINUTES), &keeper));
        assert!(!shared_clean_sheet(
            &stats(MIN_CLEAN_SHEET_MINUTES - 1),
            &keeper
        ));
        assert!(!shared_clean_sheet(
            &stats(90),
            &appearance(Position::Goalkeeper)
        ));
    }

    fn in_goal(minutes_in_goal: u8) -> PlayerMatchStats {
        PlayerMatchStats {
            minutes_played: 90,
            minutes_in_goal: Some(minutes_in_goal),
            ..Default::default()
        }
    }

    /// What a clean sheet adds to the mark of a player of `position` with these stats.
    fn clean_sheet_mark(stats: &PlayerMatchStats, position: Position) -> f32 {
        rate(stats, &kept(position)) - rate(stats, &appearance(position))
    }

    /// Given a clean sheet and an outfielder who stood in goal for 60 minutes, or for 59 (literal
    /// inputs: the boundary itself is what is pinned, not a constant read back),
    /// When both are rated,
    /// Then the first gets the goalkeeper's bonus and the second only what his position gets (a
    /// defender's, or nothing for a midfielder): the bonus follows the minutes in goal.
    #[test]
    fn the_clean_sheet_bonus_follows_the_minutes_in_goal() {
        let goalkeepers = clean_sheet_mark(&in_goal(60), Position::Defender);
        let defender = clean_sheet_mark(&in_goal(59), Position::Defender);
        let midfielder = clean_sheet_mark(&in_goal(59), Position::Midfielder);

        assert!((goalkeepers - GOALKEEPER_CLEAN_SHEET_BONUS).abs() < 1e-5);
        assert!((defender - DEFENDER_CLEAN_SHEET_BONUS).abs() < 1e-5);
        assert!(midfielder.abs() < 1e-5);
    }

    /// Given tracked minutes in goal at the threshold and one minute under it,
    /// When it is asked whether he stood in goal for most of the match,
    /// Then it is yes at the threshold and no under it, for an outfielder and for a keeper alike;
    /// the clean-sheet flag is that and his side's clean sheet (`assign_ratings`).
    #[test]
    fn standing_in_goal_for_most_of_it_starts_at_the_threshold() {
        for position in [Position::Defender, Position::Goalkeeper] {
            let there = appearance(position);
            assert!(in_goal_for_most_of_it(&in_goal(60), &there));
            assert!(!in_goal_for_most_of_it(&in_goal(59), &there));
        }
    }

    /// Given a clean sheet and a goalkeeper-listed player who never stood in goal,
    /// When he is rated,
    /// Then he gets no bonus: being listed as a keeper is not being in goal.
    #[test]
    fn a_listed_keeper_who_was_never_in_goal_gets_no_clean_sheet_bonus() {
        assert!(clean_sheet_mark(&in_goal(0), Position::Goalkeeper).abs() < 1e-5);
    }

    /// Given a full match with nothing notable, When rated, Then it sits at the base.
    #[test]
    fn an_anonymous_full_match_rates_around_the_base() {
        let quiet_keeper = rate(&stats(90), &appearance(Position::Goalkeeper));
        assert!((5.9..=6.1).contains(&quiet_keeper));
    }

    /// Given a player below the minutes threshold, When rated, Then he stays unrated.
    #[test]
    fn a_player_below_the_minutes_threshold_is_unrated() {
        let mut cameo = stats(MIN_RATED_MINUTES - 1);
        cameo.goals = 1;
        assert_eq!(mid(&stats(0)), 0.0);
        assert_eq!(mid(&cameo), 0.0);
        assert!(mid(&stats(MIN_RATED_MINUTES)) > 0.0);
    }

    /// Given two goals, When rated, Then the mark is clearly above a quiet game.
    #[test]
    fn scoring_raises_the_mark() {
        let mut scorer = stats(90);
        scorer.goals = 2;
        assert!(mid(&scorer) > mid(&stats(90)) + 1.0);
    }

    /// Given an assist, When rated, Then it is worth less than a goal but more than nothing.
    #[test]
    fn an_assist_raises_the_mark_less_than_a_goal() {
        let mut assister = stats(90);
        assister.assists = 1;
        let mut scorer = stats(90);
        scorer.goals = 1;
        assert!(mid(&assister) > mid(&stats(90)));
        assert!(mid(&scorer) > mid(&assister));
    }

    /// Given a red card, When rated, Then the mark falls below five.
    #[test]
    fn a_sending_off_ruins_it() {
        let mut sent_off = stats(60);
        sent_off.red_cards = 1;
        sent_off.fouls_committed = 3;
        assert!(mid(&sent_off) < 5.0);
    }

    /// Given tidy and sloppy passers, When rated, Then accuracy decides.
    #[test]
    fn accurate_passing_beats_sloppy_passing() {
        let mut tidy = stats(90);
        tidy.passes_attempted = 60;
        tidy.passes_completed = 56;
        let mut wasteful = stats(90);
        wasteful.passes_attempted = 60;
        wasteful.passes_completed = 38;
        assert!(mid(&tidy) > mid(&wasteful));
    }

    /// Given the real events of a second-yellow dismissal and of a straight red, When both
    /// players are rated from the report, Then neither is rated above five.
    #[test]
    fn a_second_yellow_dismissal_costs_as_much_as_a_straight_red() {
        use crate::event::{EventType, MatchEvent};
        use crate::types::{Side, Zone};

        let event = |minute, event_type, player: &str| {
            MatchEvent::new(minute, event_type, Side::Home, Zone::Midfield).with_player(player)
        };
        let report = MatchReport::from_events(
            vec![
                event(20, EventType::YellowCard, "second-yellow"),
                event(55, EventType::SecondYellow, "second-yellow"),
                event(60, EventType::RedCard, "straight-red"),
            ],
            0,
            0,
            90,
        );
        let rate_player = |id: &str| {
            let mut stats = report.player_stats[id].clone();
            stats.minutes_played = 60;
            rate(&stats, &appearance(Position::Midfielder))
        };

        assert!(
            rate_player("second-yellow") < 5.0,
            "{}",
            rate_player("second-yellow")
        );
        assert!(rate_player("straight-red") < 5.0);
        assert!((rate_player("second-yellow") - rate_player("straight-red")).abs() < 0.4);
    }

    /// Given a single yellow card, When rated, Then it costs the yellow penalty only.
    #[test]
    fn one_yellow_costs_only_the_yellow_penalty() {
        let mut booked = stats(90);
        booked.yellow_cards = 1;
        let quiet = stats(90);
        assert!((mid(&quiet) - mid(&booked) - YELLOW_PENALTY).abs() < 1e-4);
    }

    /// The mark of a midfielder whose match told `craft` of him.
    fn mid_with(stats: &PlayerMatchStats, craft: Craft) -> f32 {
        let told = Appearance {
            craft: Some(craft),
            ..appearance(Position::Midfielder)
        };
        rate(stats, &told)
    }

    /// Given a midfielder whose passes set up good chances nobody took, and one who set up none,
    /// When both are rated,
    /// Then the first has clearly the better mark, though neither has an assist.
    #[test]
    fn making_chances_raises_the_mark_without_an_assist() {
        let maker = Craft {
            chances_made: 0.6,
            ..Craft::default()
        };
        let gain = mid_with(&stats(90), maker) - mid_with(&stats(90), Craft::default());
        assert!((0.4..0.8).contains(&gain), "{gain}");
    }

    /// Given two players who each missed the target once, one with the goal open and one from afar,
    /// When both are rated,
    /// Then the first pays for it and the second hardly does.
    #[test]
    fn missing_a_good_chance_costs_more_than_a_hopeful_shot() {
        let mut missed = stats(90);
        missed.shots = 1;
        let after = |chances_wasted| {
            let craft = Craft {
                chances_wasted,
                ..Craft::default()
            };
            mid_with(&stats(90), Craft::default()) - mid_with(&missed, craft)
        };
        assert!(after(0.5) > 0.3, "{}", after(0.5));
        assert!((0.0..0.05).contains(&after(0.02)), "{}", after(0.02));
    }

    /// Given a goalkeeper who kept out shots that should have been a goal and more, and one who only
    /// had easy ones to save,
    /// When both are rated,
    /// Then the first has clearly the better mark.
    #[test]
    fn hard_saves_raise_a_goalkeepers_mark() {
        let after = |chances_saved| {
            let told = Appearance {
                craft: Some(Craft {
                    chances_saved,
                    ..Craft::default()
                }),
                ..appearance(Position::Goalkeeper)
            };
            rate(&stats(90), &told)
        };
        let gain = after(1.2) - after(0.1);
        assert!((0.6..1.2).contains(&gain), "{gain}");
    }

    /// Given two midfielders with 24 of 36 passes completed, one of whom tried the difficult ones,
    /// When both are rated,
    /// Then he is marked above the one who gave away easy balls.
    #[test]
    fn failing_a_hard_pass_costs_less_than_failing_an_easy_one() {
        let mut passer = stats(90);
        (passer.passes_attempted, passer.passes_completed) = (36, 24);
        let expecting = |passes_expected| {
            let craft = Craft {
                passes_expected,
                ..Craft::default()
            };
            mid_with(&passer, craft)
        };
        let (daring, careless) = (expecting(23.0), expecting(32.0));
        assert!(daring > careless + 1.0, "{daring}, {careless}");
    }

    /// The threshold is a game rule, so its value is pinned once here.
    #[test]
    fn a_player_needs_ten_minutes_to_be_rated() {
        assert_eq!(MIN_RATED_MINUTES, 10);
        assert_eq!(mid(&stats(9)), 0.0);
        assert!(mid(&stats(10)) > 0.0);
    }

    /// Given a short appearance, When rated, Then it stays near the base.
    #[test]
    fn a_short_appearance_stays_close_to_the_base() {
        let mut cameo = stats(MIN_RATED_MINUTES);
        cameo.passes_attempted = 4;
        cameo.passes_completed = 4;
        let rating = rate(
            &cameo,
            &Appearance {
                result_bonus: 0.3,
                ..appearance(Position::Midfielder)
            },
        );
        assert!((5.0..=7.5).contains(&rating), "{rating}");
    }

    /// Given a substitute and a starter scoring one goal each, When rated, Then the goal is worth the same.
    #[test]
    fn a_goal_is_worth_the_same_late_as_early() {
        let mut early = stats(90);
        early.goals = 1;
        let mut late = stats(MIN_RATED_MINUTES);
        late.goals = 1;
        let full_gap = mid(&early) - mid(&stats(90));
        let cameo_gap = mid(&late) - mid(&stats(MIN_RATED_MINUTES));
        assert!(
            (full_gap - cameo_gap).abs() < 0.01,
            "{full_gap} vs {cameo_gap}"
        );
    }

    /// Given a substitute sent off, When rated, Then he is punished as a starter would be.
    #[test]
    fn a_substitute_sent_off_is_punished_for_it() {
        let mut disgrace = stats(MIN_RATED_MINUTES);
        disgrace.red_cards = 1;
        assert!(mid(&disgrace) < mid(&stats(MIN_RATED_MINUTES)) - 1.0);
    }

    /// Given absurd extremes, When rated, Then the mark stays on the 1-10 scale.
    ///
    /// The dreadful one is sent off on a second yellow (two yellows and a red, punished once as
    /// a red) after thirty fouls.
    #[test]
    fn ratings_stay_inside_the_scale() {
        let mut heroic = stats(90);
        heroic.goals = 5;
        heroic.assists = 4;
        let mut dreadful = stats(90);
        dreadful.red_cards = 1;
        dreadful.yellow_cards = 2;
        dreadful.fouls_committed = 30;
        let won = Appearance {
            result_bonus: 0.3,
            ..appearance(Position::Forward)
        };
        let lost = Appearance {
            result_bonus: -0.3,
            ..appearance(Position::Defender)
        };
        assert_eq!(rate(&heroic, &won), MAX_RATING);
        let dreadful_rating = rate(&dreadful, &lost);
        assert!(
            (MIN_RATING..3.0).contains(&dreadful_rating),
            "{dreadful_rating}"
        );
    }

    /// Given a clean sheet, When rated, Then keepers and defenders gain, forwards do not.
    #[test]
    fn a_clean_sheet_lifts_keepers_and_defenders_only() {
        let kept = |position| {
            rate(
                &stats(90),
                &Appearance {
                    kept_clean_sheet: true,
                    ..appearance(position)
                },
            )
        };
        let open = |position| rate(&stats(90), &appearance(position));
        assert!(kept(Position::Goalkeeper) > open(Position::Goalkeeper) + 0.3);
        assert!(kept(Position::Defender) > open(Position::Defender) + 0.2);
        assert_eq!(kept(Position::Midfielder), open(Position::Midfielder));
        assert_eq!(kept(Position::Forward), open(Position::Forward));
    }

    /// Given a clean sheet shared for a few minutes, When rated, Then it is not credited.
    #[test]
    fn a_clean_sheet_needs_a_real_shift() {
        let rated = |minutes| {
            rate(
                &stats(minutes),
                &Appearance {
                    kept_clean_sheet: true,
                    ..appearance(Position::Goalkeeper)
                },
            ) - rate(&stats(minutes), &appearance(Position::Goalkeeper))
        };
        assert_eq!(rated(MIN_RATED_MINUTES), 0.0);
        assert!(rated(90) > 0.0);
    }

    /// Given a player sent off on a second yellow, recorded as two yellows and a red,
    /// When rated,
    /// Then his mark is a straight red's: the sending-off is punished once, and the yellow that
    /// caused it is not punished again.
    #[test]
    fn a_second_yellow_dismissal_is_rated_as_a_straight_red() {
        let mut straight_red = stats(60);
        straight_red.red_cards = 1;
        let mut second_yellow = stats(60);
        second_yellow.yellow_cards = 2;
        second_yellow.red_cards = 1;
        assert_eq!(mid(&second_yellow), mid(&straight_red));
    }
}
