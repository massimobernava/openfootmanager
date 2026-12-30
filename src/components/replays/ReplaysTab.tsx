// The scenes to watch again: those of the last round's matches, and those the user has kept.
import { useTranslation } from "react-i18next";

import { useRoundFilms } from "../match/scene/useRoundFilms";
import { Card, CardBody, CardHeader, DataTable } from "../ui";
import type { GameStateData } from "../../store/gameStore";
import { ownMatchFirst, teamNameFrom } from "./replays.model";
import { SavedScenes } from "./SavedScenes";

interface ReplaysTabProps {
  gameState: GameStateData;
}

export default function ReplaysTab({ gameState }: ReplaysTabProps) {
  const { t } = useTranslation();
  const { films, watchButton, dialog } = useRoundFilms(gameState);
  const nameOf = teamNameFrom(gameState.teams);

  return (
    <div className="flex flex-col gap-4">
      <Card>
        <CardHeader>{t("replays.lastRound")}</CardHeader>
        <CardBody>
          <DataTable
            label={t("replays.lastRound")}
            rows={ownMatchFirst(films, gameState.manager.team_id)}
            rowKey={(film) => film.fixture_id}
            rowName={(film) => `${nameOf(film.home_team_id)} – ${nameOf(film.away_team_id)}`}
            empty={t("replays.noRound")}
            columns={[
              {
                key: "match",
                header: t("replays.match"),
                primary: true,
                cell: (film) => `${nameOf(film.home_team_id)} – ${nameOf(film.away_team_id)}`,
              },
              {
                key: "score",
                header: t("replays.score"),
                cell: ({ scenes }) => {
                  // Every goal is a scene, so the last scene has the final score.
                  const last = scenes[scenes.length - 1];
                  return `${last?.home_goals ?? 0}–${last?.away_goals ?? 0}`;
                },
              },
              {
                key: "scenes",
                header: t("replays.scenes"),
                numeric: true,
                cell: ({ scenes }) => scenes.length,
              },
            ]}
            rowAction={{
              header: t("common.actions"),
              cell: (film) =>
                watchButton(
                  film.fixture_id,
                  `${nameOf(film.home_team_id)} – ${nameOf(film.away_team_id)}`,
                ),
            }}
          />
        </CardBody>
      </Card>
      <SavedScenes gameState={gameState} isMatchOpen={dialog !== null} />
      {dialog}
    </div>
  );
}
