import { invoke } from "@tauri-apps/api/core";

import type { FilmSummary } from "../store/generated/FilmSummary";
import type { SceneClip } from "../store/generated/SceneClip";
import type { SceneDetail } from "../store/generated/SceneDetail";

/**
 * The scenes of the live match's last step, for a player who asks for this much; `null` when the
 * match is not played by the experimental engine.
 */
export async function getLiveScenes(detail: SceneDetail): Promise<SceneClip[] | null> {
  return invoke<SceneClip[] | null>("get_live_scenes", { detail });
}

/** The matches of the last league round that can still be watched, each with its scenes in a line. */
export async function getRoundFilms(): Promise<FilmSummary[]> {
  return invoke<FilmSummary[]>("get_round_films");
}

/** One scene of one of those matches; `null` when it is no longer kept. */
export async function getFilmScene(fixtureId: string, index: number): Promise<SceneClip | null> {
  return invoke<SceneClip | null>("get_film_scene", { fixtureId, index });
}
