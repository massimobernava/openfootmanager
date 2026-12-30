//! The scenes of a match played by the experimental engine, for a screen to show. What is asked for
//! is taken out of the state first and played again after: making the pictures holds no lock.

use ofm_core::scene_match::film::{clips, Detail, FilmSummary, SceneClip};
use ofm_core::state::StateManager;

/// The scenes of the last step of the live match for somebody who asks for this much. `None` when
/// there is no live match, or it is not played as scenes.
pub fn live_scenes(state: &StateManager, detail: Detail) -> Option<Vec<SceneClip>> {
    let new = state
        .with_live_match(|session| Some(session.scenes()?.new_highlights().to_vec()))
        .flatten()?;
    Some(clips(&new, detail))
}

/// The matches of the last round that can still be watched.
pub fn round_films(state: &StateManager) -> Vec<FilmSummary> {
    let films = state.get_game(|game| game.round_films.clone());
    films
        .unwrap_or_default()
        .iter()
        .map(|film| film.summary())
        .collect()
}

/// One scene of a match of the last round; `None` once another round has taken its place.
pub fn film_scene(state: &StateManager, fixture_id: &str, index: u32) -> Option<SceneClip> {
    let film = state
        .get_game(|game| {
            let films = &game.round_films;
            films
                .iter()
                .find(|film| film.fixture_id == fixture_id)
                .cloned()
        })
        .flatten()?;
    film.clip(index)
}
