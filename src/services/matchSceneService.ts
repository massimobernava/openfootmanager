import { invoke } from "@tauri-apps/api/core";

import type { FilmSummary } from "../store/generated/FilmSummary";
import type { SavedScene } from "../store/generated/SavedScene";
import type { SavedSceneSummary } from "../store/generated/SavedSceneSummary";
import type { SceneClip } from "../store/generated/SceneClip";
import type { SceneDetail } from "../store/generated/SceneDetail";
import { useGameStore } from "../store/gameStore";
import { invokeForCareer } from "./careerInvoke";

/**
 * The scenes of the live match's last step, for a player who asks for this much; `null` when the
 * match is not played by the experimental engine.
 */
export async function getLiveScenes(detail: SceneDetail): Promise<SceneClip[] | null> {
  return invoke<SceneClip[] | null>("get_live_scenes", { detail });
}

/** The scenes of the live match so far, in a line each; `null` as for `getLiveScenes`. */
export async function getLiveFilm(): Promise<FilmSummary | null> {
  return invoke<FilmSummary | null>("get_live_film");
}

/** One of those scenes, to be seen again. */
export async function getLiveFilmScene(index: number): Promise<SceneClip | null> {
  return invoke<SceneClip | null>("get_live_film_scene", { index });
}

/** The matches of the last league round that can still be watched, each with its scenes in a line. */
export async function getRoundFilms(): Promise<FilmSummary[]> {
  return invoke<FilmSummary[]>("get_round_films");
}

/** One scene of one of those matches; `null` when it is no longer kept. */
export async function getFilmScene(fixtureId: string, index: number): Promise<SceneClip | null> {
  return invoke<SceneClip | null>("get_film_scene", { fixtureId, index });
}

/** Keeps a scene of the live match or of the last round with the career. */
export async function saveScene(fixtureId: string, index: number): Promise<void> {
  await invokeForCareer<void>("save_scene", { fixtureId, index });
  useGameStore.getState().markDirty();
}

/** Lets one of the scenes kept go. */
export async function forgetSavedScene(id: string): Promise<void> {
  await invokeForCareer<void>("forget_saved_scene", { id });
  useGameStore.getState().markDirty();
}

/** The scenes kept with the career, in a line each, the last one kept first. */
export async function getSavedScenes(): Promise<SavedSceneSummary[]> {
  return invoke<SavedSceneSummary[]>("get_saved_scenes");
}

/** One of the scenes kept, to be watched. */
export async function getSavedScene(id: string): Promise<SavedScene | null> {
  return invoke<SavedScene | null>("get_saved_scene", { id });
}

/** What a scene is kept as: one of a match is kept once. */
export function savedSceneId(fixtureId: string, index: number): string {
  return `${fixtureId}:${index}`;
}
