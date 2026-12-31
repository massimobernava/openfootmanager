//! The day's matches played before the day asks for them, all at once.
//!
//! A match played as scenes takes a good fraction of a second, and the world plays two hundred of them
//! on a Saturday. They are kicked off on a copy of the game and played by several threads: while the user
//! watches their own match, or as soon as the day needs them.
//!
//! The day still kicks every match off itself. A match played here only stands for one that kicks off
//! exactly alike ([`LiveMatchSession::kicks_off_like`]), so a day gives the same football with these
//! matches and without them, and whatever changed in between has that match played again.

use std::collections::HashMap;
use std::num::NonZero;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use super::matchday_lookups::MatchdayLookups;
use crate::game::Game;
use crate::live_match_manager::{LiveMatchSession, UnwatchedFixture, kick_off_unwatched_fixture};

struct Played {
    as_it_kicked_off: LiveMatchSession,
    fixture: UnwatchedFixture,
}

#[derive(Default)]
struct Pitches {
    to_play: Mutex<Vec<LiveMatchSession>>,
    played: Mutex<HashMap<String, Played>>,
}

/// A thread that panicked leaves its match unplayed, and the day plays it.
fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pitches {
    /// Plays the matches nobody has taken yet, one after the other.
    fn play(&self) {
        loop {
            let Some(mut session) = held(&self.to_play).pop() else {
                return;
            };
            let as_it_kicked_off = session.clone();
            session.run_to_completion();
            let played = Played {
                as_it_kicked_off,
                fixture: UnwatchedFixture::of(session),
            };
            let fixture_id = played.as_it_kicked_off.fixture_id.clone();
            held(&self.played).insert(fixture_id, played);
        }
    }
}

/// Matches being played, or played, ahead of the day they belong to. Dropped, it plays no more of
/// them.
pub struct MatchesAhead {
    pitches: Arc<Pitches>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl std::fmt::Debug for MatchesAhead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MatchesAhead").finish_non_exhaustive()
    }
}

impl MatchesAhead {
    /// Kicks off, on a copy of `game`, today's matches played as scenes, but for `skip_fixture`, and
    /// leaves them to be played.
    fn kick_off(game: &Game, today: &str, skip_fixture: Option<&str>) -> Self {
        let is_due = |fixture: &domain::league::Fixture| {
            fixture.date == today
                && fixture.status == domain::league::FixtureStatus::Scheduled
                && Some(fixture.id.as_str()) != skip_fixture
        };
        let due: Vec<(usize, Vec<usize>)> = super::competition_indices_due_today(game, today)
            .into_iter()
            .filter_map(|index| Some((index, game.competitions.get(index)?)))
            .filter(|(_, competition)| game.plays_as_scenes(competition))
            .map(|(index, competition)| {
                let fixtures = competition.fixtures.iter().enumerate();
                let of_today = fixtures.filter(|(_, fixture)| is_due(fixture));
                (index, of_today.map(|(at, _)| at).collect())
            })
            .filter(|(_, fixtures): &(usize, Vec<usize>)| !fixtures.is_empty())
            .collect();
        let mut sessions = Vec::new();
        if !due.is_empty() {
            let mut game = game.clone();
            game.league = None;
            let mut lookups = MatchdayLookups::of(&game);
            for (index, fixtures) in due {
                // Where a kick-off reads its competition: see `simulate_competition_day_with_capture`.
                game.league = Some(std::mem::take(&mut game.competitions[index]));
                sessions.extend(fixtures.into_iter().filter_map(|fixture| {
                    kick_off_unwatched_fixture(&mut game, fixture, Some(&mut lookups)).ok()
                }));
                game.competitions[index] = game.league.take().unwrap_or_default();
            }
        }
        Self {
            pitches: Arc::new(Pitches {
                to_play: Mutex::new(sessions),
                played: Mutex::default(),
            }),
            workers: Mutex::default(),
        }
    }

    /// Plays them behind the user's back, on half the processor: the user's own match needs the rest.
    fn play_in_the_background(&self) {
        let threads = (processors() / 2).max(1);
        for _ in 0..threads {
            let pitches = Arc::clone(&self.pitches);
            // With no thread to spare the day plays them when it comes to them.
            if let Ok(worker) = std::thread::Builder::new().spawn(move || pitches.play()) {
                held(&self.workers).push(worker);
            }
        }
    }

    /// Plays what is left with the whole processor, and waits for all of it.
    fn finish(&self) {
        std::thread::scope(|scope| {
            for _ in 0..processors() {
                scope.spawn(|| self.pitches.play());
            }
        });
        for worker in held(&self.workers).drain(..) {
            if worker.join().is_err() {
                log::error!("[turn] a match played ahead of the day broke off");
            }
        }
    }

    /// The match that kicks off as `session` does, if it was played here.
    pub(super) fn take(&self, session: &LiveMatchSession) -> Option<UnwatchedFixture> {
        let played = held(&self.pitches.played).remove(&session.fixture_id)?;
        if !played.as_it_kicked_off.kicks_off_like(session) {
            log::info!(
                "[turn] {} is played again: something changed",
                session.fixture_id
            );
            return None;
        }
        Some(UnwatchedFixture {
            // What the day knows by now of the table and of what was expected.
            league_round_context: session.league_round_context.clone(),
            expected_points: session.expected_points.clone(),
            ..played.fixture
        })
    }
}

impl Drop for MatchesAhead {
    fn drop(&mut self) {
        held(&self.pitches.to_play).clear();
    }
}

fn processors() -> usize {
    std::thread::available_parallelism().map_or(1, NonZero::get)
}

/// Starts playing the rest of today's matches while the user is busy with `their_fixture`.
pub fn play_the_rest_meanwhile(game: &mut Game, their_fixture: &str) {
    if !game.scene_matches {
        return;
    }
    let today = game.clock.current_date.format("%Y-%m-%d").to_string();
    let ahead = MatchesAhead::kick_off(game, &today, Some(their_fixture));
    ahead.play_in_the_background();
    game.matches_ahead = Some(Arc::new(ahead));
}

/// Has today's matches ready for the day that is about to apply them.
pub(super) fn have_them_played(game: &mut Game, today: &str) {
    if !game.scene_matches {
        game.matches_ahead = None;
        return;
    }
    let ahead = game
        .matches_ahead
        .take()
        .unwrap_or_else(|| Arc::new(MatchesAhead::kick_off(game, today, None)));
    ahead.finish();
    game.matches_ahead = Some(ahead);
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2025-06-15";

    /// "home" against "away" today, in the one competition of the world.
    fn world() -> Game {
        let mut game = crate::scene_match::tests::game(&[]);
        let mut league = game.league.take().unwrap();
        league.fixtures[0].date = TODAY.into();
        game.competitions = vec![league];
        game.sync_legacy_league();
        game.scene_matches = true;
        game
    }

    fn played_ahead(game: &Game) -> MatchesAhead {
        let ahead = MatchesAhead::kick_off(game, TODAY, None);
        ahead.finish();
        ahead
    }

    fn kicked_off(mut game: Game) -> LiveMatchSession {
        kick_off_unwatched_fixture(&mut game, 0, None).unwrap()
    }

    /// Given a match played ahead of its day,
    /// When the day kicks it off with nothing changed,
    /// Then the match played ahead is taken, and it is the one the day would have played.
    #[test]
    fn a_match_that_kicks_off_alike_is_not_played_again() {
        let game = world();
        let ahead = played_ahead(&game);
        let mut session = kicked_off(game);

        let taken = ahead.take(&session).expect("the match played ahead");

        session.run_to_completion();
        let report = |fixture: UnwatchedFixture| serde_json::to_value(fixture.report).unwrap();
        assert_eq!(report(taken), report(UnwatchedFixture::of(session)));
    }

    /// Given a match played ahead of its day,
    /// When one of its players is tired by the time the day kicks it off,
    /// Then the match played ahead is not taken.
    #[test]
    fn a_match_whose_players_changed_is_played_again() {
        let mut game = world();
        let ahead = played_ahead(&game);
        game.players[3].condition = 41;

        assert!(ahead.take(&kicked_off(game)).is_none());
    }

    /// Given the user about to play today's match,
    /// When the others are kicked off ahead,
    /// Then the user's is not among them.
    #[test]
    fn the_users_own_match_is_left_to_them() {
        let ahead = MatchesAhead::kick_off(&world(), TODAY, Some("fixture"));

        assert!(held(&ahead.pitches.to_play).is_empty());
    }

    /// Given matches left to play ahead,
    /// When nobody wants them any more,
    /// Then none is left for the threads to take.
    #[test]
    fn matches_nobody_wants_are_not_played() {
        let ahead = MatchesAhead::kick_off(&world(), TODAY, None);
        let pitches = Arc::clone(&ahead.pitches);
        assert_eq!(held(&pitches.to_play).len(), 1);

        drop(ahead);

        assert!(held(&pitches.to_play).is_empty());
    }
}
