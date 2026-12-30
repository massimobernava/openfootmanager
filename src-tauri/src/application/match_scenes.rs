//! The scenes of a match played by the experimental engine, for a screen to show. What is asked for
//! is taken out of the state first and played again after: making the pictures holds no lock.

use std::sync::Arc;

use ofm_core::scene_match::film::{
    clips, Detail, FilmSummary, MatchFilm, SavedScene, SavedSceneSummary, SceneClip,
};
use ofm_core::state::{Career, StateManager};

const SCENE_NOT_KEPT: &str = "be.error.sceneNotKept";

/// The scenes of the last step of the live match for somebody who asks for this much. `None` when
/// there is no live match, or it is not played as scenes.
pub fn live_scenes(state: &StateManager, detail: Detail) -> Option<Vec<SceneClip>> {
    let new = state
        .with_live_match(|session| Some(session.scenes()?.new_highlights().to_vec()))
        .flatten()?;
    Some(clips(&new, detail))
}

/// The live match so far, for somebody who wants to see something of it again. `None` as for
/// [`live_scenes`].
pub fn live_film(state: &StateManager) -> Option<FilmSummary> {
    let film = state.with_live_match(|session| MatchFilm::of(session))??;
    Some(film.summary())
}

/// One scene of the live match so far.
pub fn live_film_scene(state: &StateManager, index: u32) -> Option<SceneClip> {
    let film = state.with_live_match(|session| MatchFilm::of(session))??;
    film.clip(index)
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

fn round_film(state: &StateManager, fixture_id: &str) -> Option<Arc<MatchFilm>> {
    state
        .get_game(|game| {
            let films = &game.round_films;
            films
                .iter()
                .find(|film| film.fixture_id == fixture_id)
                .cloned()
        })
        .flatten()
}

/// One scene of a match of the last round; `None` once another round has taken its place.
pub fn film_scene(state: &StateManager, fixture_id: &str, index: u32) -> Option<SceneClip> {
    round_film(state, fixture_id)?.clip(index)
}

/// Keeps a scene of the live match, or of one of the last round, with the career. One kept already
/// stays as it is.
pub fn save_scene(
    state: &StateManager,
    career: Career,
    fixture_id: &str,
    index: u32,
) -> Result<(), String> {
    let live = state
        .with_live_match(|session| MatchFilm::of(session))
        .flatten()
        .filter(|film| film.fixture_id == fixture_id);
    let film = live
        .or_else(|| round_film(state, fixture_id))
        .ok_or(SCENE_NOT_KEPT)?;
    let saved = state
        .get_game(|game| SavedScene::of(game, &film, index))
        .flatten()
        .ok_or(SCENE_NOT_KEPT)?;
    state.update_game_for(career, |game| {
        if game.saved_scenes.iter().all(|kept| kept.id != saved.id) {
            game.saved_scenes.push(Arc::new(saved));
        }
    })
}

pub fn forget_saved_scene(state: &StateManager, career: Career, id: &str) -> Result<(), String> {
    state.update_game_for(career, |game| {
        game.saved_scenes.retain(|kept| kept.id != id);
    })
}

/// The scenes kept with the career, the last one kept first.
pub fn saved_scenes(state: &StateManager) -> Vec<SavedSceneSummary> {
    let saved = state.get_game(|game| game.saved_scenes.clone());
    saved
        .unwrap_or_default()
        .iter()
        .rev()
        .map(|scene| scene.summary())
        .collect()
}

pub fn saved_scene(state: &StateManager, id: &str) -> Option<SavedScene> {
    let saved = state
        .get_game(|game| game.saved_scenes.iter().find(|kept| kept.id == id).cloned())
        .flatten()?;
    Some(Arc::unwrap_or_clone(saved))
}
