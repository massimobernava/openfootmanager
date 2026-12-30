/**
 * What a player is picked at: his rating, less for how tired he is. A copy of the backend's rule
 * (`readiness` in `ofm_core/src/player_rating.rs`) for the pre-match screen, which sorts the
 * players of a match already set up; keep the two alike.
 */
export function ratingWhenPicked(player: { ovr: number; condition: number }): number {
  return player.ovr * (0.7 + (0.3 * player.condition) / 100);
}
