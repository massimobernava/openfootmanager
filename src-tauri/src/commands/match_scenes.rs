use std::sync::Arc;

use ofm_core::scene_match::film::{Detail, FilmSummary, SceneClip};
use ofm_core::state::StateManager;
use tauri::State;

use crate::application::match_scenes;

/// The scenes of the live match's last step, for a player who asks for this much; `null` when the
/// match is not played by the experimental engine.
#[tauri::command]
pub fn get_live_scenes(
    state: State<'_, Arc<StateManager>>,
    detail: Detail,
) -> Option<Vec<SceneClip>> {
    match_scenes::live_scenes(&state, detail)
}

/// The scenes of the live match so far, in a line each; `null` as for [`get_live_scenes`].
#[tauri::command]
pub fn get_live_film(state: State<'_, Arc<StateManager>>) -> Option<FilmSummary> {
    match_scenes::live_film(&state)
}

/// One of those scenes, to be seen again.
#[tauri::command]
pub fn get_live_film_scene(state: State<'_, Arc<StateManager>>, index: u32) -> Option<SceneClip> {
    match_scenes::live_film_scene(&state, index)
}

/// The matches of the last league round that can be watched, each with its scenes in a line.
#[tauri::command]
pub fn get_round_films(state: State<'_, Arc<StateManager>>) -> Vec<FilmSummary> {
    match_scenes::round_films(&state)
}

/// One scene of one of those matches; `null` when it is no longer kept.
#[tauri::command]
pub fn get_film_scene(
    state: State<'_, Arc<StateManager>>,
    fixture_id: String,
    index: u32,
) -> Option<SceneClip> {
    match_scenes::film_scene(&state, &fixture_id, index)
}
