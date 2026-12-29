//! Whole seasons of a saved career's league, played with scenes by today's squads: how far apart the
//! clubs end up, against the same matches on the zone engine and the career's own table.

use std::cmp::Ordering;
use std::path::Path;

use domain::league::FixtureStatus;
use domain::team::PlayStyle;
use engine::Side;
use ofm_core::ai_tactics::blueprint_for;

use crate::played_match::{
    describe, next_fixture, open_a_copy, play_fixture, Fixture, Starts, Totals,
};
use crate::scene_ab::in_parallel;

/// A club's matches in one table.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Row {
    played: f64,
    points: f64,
    scored: f64,
    conceded: f64,
}

impl Row {
    fn add(&mut self, scored: u32, conceded: u32) {
        self.played += 1.0;
        self.points += match scored.cmp(&conceded) {
            Ordering::Greater => 3.0,
            Ordering::Equal => 1.0,
            Ordering::Less => 0.0,
        };
        self.scored += f64::from(scored);
        self.conceded += f64::from(conceded);
    }

    fn merge(&mut self, other: &Self) {
        self.played += other.played;
        self.points += other.points;
        self.scored += other.scored;
        self.conceded += other.conceded;
    }

    fn a_match(&self, total: f64) -> f64 {
        total / self.played.max(1.0)
    }

    fn points_a_match(&self) -> f64 {
        self.a_match(self.points)
    }
}

/// One way of playing the league: its table, and what the home sides made of it.
#[derive(Debug, Clone, Default)]
struct Table {
    rows: Vec<Row>,
    /// Won, drawn and lost by the home side.
    home: [f64; 3],
    goals: [f64; 2],
}

impl Table {
    fn of(clubs: usize) -> Self {
        Self {
            rows: vec![Row::default(); clubs],
            ..Self::default()
        }
    }

    fn add(&mut self, home: usize, away: usize, score: [u32; 2]) {
        self.rows[home].add(score[0], score[1]);
        self.rows[away].add(score[1], score[0]);
        let result = match score[0].cmp(&score[1]) {
            Ordering::Greater => 0,
            Ordering::Equal => 1,
            Ordering::Less => 2,
        };
        self.home[result] += 1.0;
        self.goals[0] += f64::from(score[0]);
        self.goals[1] += f64::from(score[1]);
    }

    fn describe(&self, name: &str) {
        let matches = self.home.iter().sum::<f64>().max(1.0);
        let [won, drawn, lost] = self.home.map(|count| 100.0 * count / matches);
        let points: Vec<f64> = self.rows.iter().map(Row::points_a_match).collect();
        println!(
            "  {name:<12} home {won:>4.1}% / {drawn:>4.1} / {lost:>4.1}   goals {:.2} - {:.2}   \
             points a match apart {:.2}",
            self.goals[0] / matches,
            self.goals[1] / matches,
            spread(&points),
        );
    }
}

/// The standard deviation.
fn spread(values: &[f64]) -> f64 {
    let n = values.len().max(1) as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt()
}

/// A match to play: its place in the league's fixtures and the two clubs in the table.
#[derive(Clone, Copy)]
struct Meeting {
    index: usize,
    home: usize,
    away: usize,
}

/// The league as it can be played over again: everybody rested and every match still to come.
struct League {
    fixture: Fixture,
    /// By id, with their names, in the order of the table's rows.
    clubs: Vec<(String, String)>,
    meetings: Vec<Meeting>,
    /// What the career has made of it so far.
    career: Table,
}

fn league(save: &Path) -> Result<League, String> {
    let mut fixture = next_fixture(open_a_copy(save)?)?;
    let clubs = clubs(&fixture)?;
    let place = |id: &str| clubs.iter().position(|(club, _)| club == id);
    let league = fixture.game.league.as_mut().ok_or("no league")?;
    let mut career = Table::of(clubs.len());
    let mut meetings = Vec::new();
    for (index, match_) in league.fixtures.iter_mut().enumerate() {
        let (home, away) = (place(&match_.home_team_id), place(&match_.away_team_id));
        let (Some(home), Some(away), true) = (home, away, match_.counts_for_league_standings())
        else {
            continue;
        };
        if let Some(result) = &match_.result {
            let score = [result.home_goals, result.away_goals].map(u32::from);
            career.add(home, away, score);
        }
        match_.status = FixtureStatus::Scheduled;
        meetings.push(Meeting { index, home, away });
    }
    for player in &mut fixture.game.players {
        player.condition = 100;
    }
    Ok(League {
        fixture,
        clubs,
        meetings,
        career,
    })
}

const STYLES: [PlayStyle; 6] = [
    PlayStyle::Balanced,
    PlayStyle::Attacking,
    PlayStyle::Defensive,
    PlayStyle::Possession,
    PlayStyle::Counter,
    PlayStyle::HighPress,
];

/// Every club plays every style in turn, with the dials the game gives it, so that what is left
/// between the styles is the styles. `seasons` for each turn.
pub fn styles(save: &Path, seasons: u32, seed: u64) -> Result<(), String> {
    let mut league = league(save)?;
    let count = STYLES.len();
    let mut sums = vec![[Row::default(); 2]; count];
    let mut breaks = vec![0.0; count];
    for turn in 0..count {
        for (club, (id, _)) in league.clubs.iter().enumerate() {
            let style = STYLES[(club + turn) % count].clone();
            let teams = &mut league.fixture.game.teams;
            if let Some(team) = teams.iter_mut().find(|team| team.id == *id) {
                team.tactics_phase = blueprint_for(&style);
                team.play_style = style;
            }
        }
        let seed = seed.wrapping_add(turn as u64 * 1_000_000);
        let clubs = league.clubs.len();
        let Season {
            scenes,
            zone,
            counters,
            ..
        } = play_seasons(&league.fixture, &league.meetings, clubs, seasons, seed)?;
        for (club, breaks_of_club) in counters.iter().enumerate() {
            let style = (club + turn) % count;
            sums[style][0].merge(&scenes.rows[club]);
            sums[style][1].merge(&zone.rows[club]);
            breaks[style] += breaks_of_club;
        }
    }
    println!("Every club in every style, points and goals a match");
    println!(
        "  {:<12}{:>8}{:>16}{:>12}{:>10}{:>16}",
        "", "scenes", "goals", "counters", "zone", "goals"
    );
    for (style, ([scenes, zone], counters)) in STYLES.iter().zip(sums.iter().zip(&breaks)) {
        println!(
            "  {:<12}{:>8.2}{:>9.2} - {:.2}{:>12.1}{:>10.2}{:>9.2} - {:.2}",
            format!("{style:?}"),
            scenes.points_a_match(),
            scenes.a_match(scenes.scored),
            scenes.a_match(scenes.conceded),
            counters / scenes.played.max(1.0),
            zone.points_a_match(),
            zone.a_match(zone.scored),
            zone.a_match(zone.conceded),
        );
    }
    Ok(())
}

pub fn run(save: &Path, seasons: u32, seed: u64) -> Result<(), String> {
    let League {
        fixture,
        clubs,
        meetings,
        career,
    } = league(save)?;
    let Season {
        scenes,
        zone,
        counters,
        both,
        starts,
    } = play_seasons(&fixture, &meetings, clubs.len(), seasons, seed)?;

    println!(
        "{} clubs, {} matches a season, {seasons} seasons",
        clubs.len(),
        meetings.len()
    );
    scenes.describe("scenes");
    zone.describe("zone engine");
    career.describe("the career");
    describe(&both);
    starts.describe(both[0].matches);
    println!(
        "\n  {:<20}{:>8}{:>8}{:>8}{:>18}{:>12}",
        "points a match", "career", "scenes", "zone", "scenes, goals", "counters"
    );
    let mut order: Vec<usize> = (0..clubs.len()).collect();
    order.sort_by(|a, b| {
        let points = |club: usize| career.rows[club].points_a_match();
        points(*b).total_cmp(&points(*a))
    });
    for club in order {
        let row = &scenes.rows[club];
        println!(
            "  {:<20}{:>8.2}{:>8.2}{:>8.2}{:>11.2} - {:.2}{:>12.1}",
            clubs[club].1,
            career.rows[club].points_a_match(),
            row.points_a_match(),
            zone.rows[club].points_a_match(),
            row.a_match(row.scored),
            row.a_match(row.conceded),
            counters[club] / row.played.max(1.0),
        );
    }
    Ok(())
}

/// The clubs in the league's table, by id, with their name and how they play.
fn clubs(fixture: &Fixture) -> Result<Vec<(String, String)>, String> {
    let league = fixture.game.league.as_ref().ok_or("no league")?;
    let name = |id: &str| {
        let team = fixture.game.teams.iter().find(|team| team.id == id);
        team.map_or_else(String::new, |team| team.name.clone())
    };
    let ids = league.standings.iter().map(|entry| entry.team_id.clone());
    Ok(ids.map(|id| (id.clone(), name(&id))).collect())
}

/// Seasons played both ways.
struct Season {
    scenes: Table,
    zone: Table,
    /// Each club's counter-attacks.
    counters: Vec<f64>,
    /// What the home sides did, and the visitors.
    both: [Totals; 2],
    starts: Starts,
}

fn play_seasons(
    fixture: &Fixture,
    meetings: &[Meeting],
    clubs: usize,
    seasons: u32,
    seed: u64,
) -> Result<Season, String> {
    let count = seasons * meetings.len() as u32;
    let played = in_parallel(count, |nth| {
        let meeting = meetings[nth as usize % meetings.len()];
        let played = play_fixture(fixture, meeting.index, seed.wrapping_add(u64::from(nth)))?;
        let both = [Side::Home, Side::Away].map(|side| played.totals(side));
        let mut starts = Starts::default();
        starts.count(&played);
        Ok::<_, String>((meeting, both, played.zone, starts))
    });
    let (mut scenes, mut zone) = (Table::of(clubs), Table::of(clubs));
    let mut counters = vec![0.0; clubs];
    let mut sum = [Totals::default(); 2];
    let mut starts = Starts::default();
    for one in played {
        let (meeting, both, by_zone, how) = one?;
        starts.add(&how);
        scenes.add(
            meeting.home,
            meeting.away,
            both.map(|side| side.goals as u32),
        );
        zone.add(meeting.home, meeting.away, by_zone);
        counters[meeting.home] += both[0].counters;
        counters[meeting.away] += both[1].counters;
        for (sum, one) in sum.iter_mut().zip(&both) {
            sum.add(one);
        }
    }
    Ok(Season {
        scenes,
        zone,
        counters,
        both: sum,
        starts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Given an away win and a draw between two clubs,
    /// When they go into the table,
    /// Then each club has its own points and goals, and the home side's results are counted once.
    #[test]
    fn a_table_gives_each_club_its_own_result() {
        let mut table = Table::of(2);
        table.add(0, 1, [1, 3]);
        table.add(1, 0, [2, 2]);
        let row = |points, scored, conceded| Row {
            played: 2.0,
            points,
            scored,
            conceded,
        };
        assert_eq!(table.rows, [row(1.0, 3.0, 5.0), row(4.0, 5.0, 3.0)]);
        assert_eq!(table.home, [0.0, 1.0, 1.0]);
        assert_eq!(table.goals, [3.0, 5.0]);
    }
}
