//! What a pairing should give, from outside both engines: goals to expect from how strong the two
//! elevens are, measured on real football.
//!
//! The figures are a Poisson regression on 15,362 matches of eleven European first divisions, 2008 to
//! 2014, of a side's goals on the ratings EA gave the men who started (European Soccer Database, Hugo
//! Mathien, ODbL). On the 5,349 matches of the two seasons after, bookmakers' prices for them at hand,
//! it is nearly as good a forecast as theirs: log loss 0.990 against 0.973, and 1.070 for knowing
//! nothing but how often home sides win. Splitting the eleven by line did not forecast any better.

use engine::TeamData;

/// How many goals more, as a logarithm, for each point its eleven is better than the other on average.
/// Between 0.040 and 0.064 in every division.
const MEASURED: f64 = 0.052;
/// The clubs of one of the game's leagues are about half as far apart as those of a real one, six points
/// between the best and the worst where Serie A has thirteen. Each point counts for more here, so that
/// the table is as spread as a real one and a better squad is felt. To bring down again should the game
/// come to make clubs that differ more.
const A_POINT_OF_STRENGTH: f64 = 2.0 * MEASURED;
/// Goals a match between two sides alike, home and away, as they are nowadays. The matches above are
/// older, and home sides won more of them.
const BETWEEN_EQUALS: [f64; 2] = [1.48, 1.19];
/// Beyond this many goals there is nothing left to count.
const MOST_GOALS: usize = 12;

/// How strong an eleven is: its men's average rating, each less for a line he is not at home in, and
/// for his mood.
pub fn strength(team: &TeamData) -> f64 {
    let his = team.players.iter();
    let sum: f64 = his
        .map(|player| f64::from(player.ovr) * player.familiarity_factor() * player.morale_factor)
        .sum();
    sum / team.players.len().max(1) as f64
}

/// The goals to expect of the home side and of the visitors, by the strength of each.
pub fn goals([home, away]: [f64; 2]) -> [f64; 2] {
    let better = A_POINT_OF_STRENGTH * (home - away);
    [
        BETWEEN_EQUALS[0] * better.exp(),
        BETWEEN_EQUALS[1] * (-better).exp(),
    ]
}

/// The chance of every score, `[home][away]`, when these many goals are to be expected.
pub fn scores(expected: [f64; 2]) -> Vec<Vec<f64>> {
    let [home, away] = expected.map(|mean| {
        let first = (-mean).exp();
        let mut chances = vec![first];
        for goals in 1..=MOST_GOALS {
            let last = chances[goals - 1];
            chances.push(last * mean / goals as f64);
        }
        chances
    });
    let row = |h: &f64| away.iter().map(|a| h * a).collect();
    home.iter().map(row).collect()
}

/// The chance that the home side wins, draws and loses.
pub fn results(expected: [f64; 2]) -> [f64; 3] {
    let mut chances = [0.0; 3];
    for (home, row) in scores(expected).iter().enumerate() {
        for (away, chance) in row.iter().enumerate() {
            let result = match home.cmp(&away) {
                std::cmp::Ordering::Greater => 0,
                std::cmp::Ordering::Equal => 1,
                std::cmp::Ordering::Less => 2,
            };
            chances[result] += chance;
        }
    }
    chances
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Given two elevens alike,
    /// When they meet,
    /// Then the home side wins a little over two in five and one in four is drawn, as in real leagues.
    #[test]
    fn a_home_side_wins_a_little_more_than_its_share() {
        let [won, drawn, lost] = results(goals([72.0, 72.0]));
        assert!((0.40..0.46).contains(&won), "{won:.3}");
        assert!((0.23..0.29).contains(&drawn), "{drawn:.3}");
        assert!((won + drawn + lost - 1.0).abs() < 1e-6);
    }

    /// Given a side four points better than another, near the top against near the foot,
    /// When they meet on either ground,
    /// Then the better one is to score about twice as many or more, wherever it plays.
    #[test]
    fn strength_outweighs_the_ground() {
        let [home, away] = goals([74.0, 70.0]);
        assert!(home > 2.0 * away);
        let [home, away] = goals([70.0, 74.0]);
        assert!(away > 1.5 * home);
    }

    /// Given goals to be expected on each side,
    /// When the chance of every score is worked out,
    /// Then they add up to one and their average is the goals expected.
    #[test]
    fn the_scores_add_up_to_the_goals_expected() {
        let scores = scores([1.7, 0.9]);
        let sum: f64 = scores.iter().flatten().sum();
        let rows = scores.iter().enumerate();
        let home: f64 = rows
            .map(|(h, row)| h as f64 * row.iter().sum::<f64>())
            .sum();
        assert!((sum - 1.0).abs() < 1e-5 && (home - 1.7).abs() < 1e-3);
    }
}
