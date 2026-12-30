import { Play } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { getFilmScene, getRoundFilms } from "../../../services/matchSceneService";
import type { GameStateData } from "../../../store/gameStore";
import type { FilmSummary } from "../../../store/generated/FilmSummary";
import { Button } from "../../ui";
import { MatchFilmDialog } from "./MatchFilmDialog";

interface RoundFilms {
  /** The matches there are to watch. */
  films: readonly FilmSummary[];
  /** The button that opens a match, for one that can be watched; nothing for another. */
  watchButton: (fixtureId: string, matchName: string) => ReactNode;
  /** The match being watched, if one is. */
  dialog: ReactNode;
}

/** The matches of the last league round, for a screen that lists results, to be watched from it. */
export function useRoundFilms(gameState: GameStateData): RoundFilms {
  const { t } = useTranslation();
  const [films, setFilms] = useState<FilmSummary[]>([]);
  const [watchedId, setWatchedId] = useState<string | null>(null);
  const today = gameState.clock?.current_date;
  const hasLeague = Boolean(gameState.league || gameState.competitions?.length);

  useEffect(() => {
    if (!hasLeague) return;
    let isCancelled = false;
    getRoundFilms()
      .then((found) => {
        if (!isCancelled) setFilms(Array.isArray(found) ? found : []);
      })
      .catch((error: unknown) => {
        console.warn("Could not ask for the round's matches to watch:", error);
      });
    return () => {
      isCancelled = true;
    };
  }, [today, hasLeague]);

  const byFixture = useMemo(() => new Map(films.map((film) => [film.fixture_id, film])), [films]);
  const watched = watchedId ? byFixture.get(watchedId) : undefined;
  const getScene = useCallback(
    (index: number) => (watchedId ? getFilmScene(watchedId, index) : Promise.resolve(null)),
    [watchedId],
  );
  const teamOf = (id: string) => gameState.teams.find((team) => team.id === id) ?? { name: id };

  return {
    films,
    watchButton: (fixtureId, matchName) =>
      byFixture.has(fixtureId) ? (
        <Button
          variant="outline"
          size="sm"
          icon={<Play />}
          className="shrink-0"
          aria-label={t("match.scene.watchMatch", { match: matchName })}
          onClick={() => setWatchedId(fixtureId)}
        >
          {t("match.scene.watch")}
        </Button>
      ) : null,
    dialog: watched ? (
      <MatchFilmDialog
        film={watched}
        homeTeam={teamOf(watched.home_team_id)}
        awayTeam={teamOf(watched.away_team_id)}
        players={gameState.players}
        getScene={getScene}
        onClose={() => setWatchedId(null)}
      />
    ) : null,
  };
}
