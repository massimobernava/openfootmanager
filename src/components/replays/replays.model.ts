import type { TeamData } from "../../store/gameStore";
import type { FilmSummary } from "../../store/generated/FilmSummary";

/** The name of a club, or its id for one the game no longer has. */
export function teamNameFrom(teams: readonly TeamData[]): (id: string) => string {
  const names = new Map(teams.map(({ id, name }) => [id, name]));
  return (id) => names.get(id) ?? id;
}

/** The round's matches with the user's own at the top. */
export function ownMatchFirst(
  films: readonly FilmSummary[],
  teamId: string | null | undefined,
): FilmSummary[] {
  const isOwn = (film: FilmSummary) => film.home_team_id === teamId || film.away_team_id === teamId;
  return [...films].sort((a, b) => Number(isOwn(b)) - Number(isOwn(a)));
}
