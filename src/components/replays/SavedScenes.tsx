import { Play, Trash2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { formatDate } from "../../lib/dateFormatting";
import { forgetSavedScene, getSavedScene, getSavedScenes } from "../../services/matchSceneService";
import type { GameStateData } from "../../store/gameStore";
import type { SavedScene } from "../../store/generated/SavedScene";
import type { SavedSceneSummary } from "../../store/generated/SavedSceneSummary";
import { resolveTranslatedErrorMessage } from "../../utils/errorMessage";
import { MatchFilmDialog } from "../match/scene/MatchFilmDialog";
import { sceneInWords } from "../match/scene/scenePlayback";
import { Button, Card, CardBody, CardHeader, DataTable } from "../ui";
import { teamNameFrom } from "./replays.model";

interface SavedScenesProps {
  gameState: GameStateData;
  /** Whether a match is being watched over the list: its scenes can be saved, or let go, there. */
  isMatchOpen: boolean;
}

/** The scenes the user has kept, whatever round they are of. */
export function SavedScenes({ gameState, isMatchOpen }: SavedScenesProps) {
  const { t, i18n } = useTranslation();
  const [scenes, setScenes] = useState<SavedSceneSummary[]>([]);
  const [watched, setWatched] = useState<SavedScene | null>(null);
  const [error, setError] = useState<string | null>(null);
  const nameOf = teamNameFrom(gameState.teams);
  const career = gameState.career_token;

  // Asked again for another career, which has other scenes.
  const refresh = useCallback(async () => {
    try {
      const found = await getSavedScenes();
      setScenes(Array.isArray(found) ? found : []);
    } catch (failure) {
      setError(resolveTranslatedErrorMessage(failure));
    }
  }, [career]);
  useEffect(() => {
    if (!isMatchOpen) void refresh();
  }, [refresh, isMatchOpen]);

  async function watch(id: string) {
    setError(null);
    try {
      setWatched(await getSavedScene(id));
    } catch (failure) {
      setError(resolveTranslatedErrorMessage(failure));
    }
  }

  async function forget(id: string) {
    setError(null);
    try {
      await forgetSavedScene(id);
      await refresh();
    } catch (failure) {
      setError(resolveTranslatedErrorMessage(failure));
    }
  }

  const title = ({ scene, home_team_id, away_team_id }: SavedSceneSummary) =>
    `${nameOf(home_team_id)} – ${nameOf(away_team_id)}, ${scene.minute}'`;

  return (
    <Card>
      <CardHeader>{t("replays.savedTitle")}</CardHeader>
      <CardBody>
        {error && (
          <p role="alert" className="pb-2 text-body text-danger">
            {error}
          </p>
        )}
        <DataTable
          label={t("replays.savedTitle")}
          rows={scenes}
          rowKey={({ id }) => id}
          rowName={title}
          empty={t("replays.noneSaved")}
          columns={[
            { key: "match", header: t("replays.match"), primary: true, cell: title },
            {
              key: "scene",
              header: t("replays.scene"),
              wrap: true,
              cell: ({ scene, home_team_id, away_team_id }) =>
                `${nameOf(scene.at_home ? home_team_id : away_team_id)}: ${sceneInWords(scene, t)}`,
            },
            {
              key: "score",
              header: t("replays.score"),
              cell: ({ scene }) => `${scene.home_goals}–${scene.away_goals}`,
            },
            {
              key: "savedOn",
              header: t("replays.savedOn"),
              drawer: true,
              cell: ({ saved_on }) => formatDate(saved_on, i18n.language),
            },
          ]}
          rowAction={{
            header: t("common.actions"),
            cell: (scene) => (
              <div className="flex justify-end gap-2">
                <Button
                  size="sm"
                  variant="outline"
                  icon={<Play />}
                  aria-label={t("match.scene.watchMatch", { match: title(scene) })}
                  onClick={() => void watch(scene.id)}
                >
                  {t("match.scene.watch")}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  icon={<Trash2 />}
                  aria-label={`${t("replays.remove")}: ${title(scene)}`}
                  onClick={() => void forget(scene.id)}
                >
                  {t("replays.remove")}
                </Button>
              </div>
            ),
          }}
        />
      </CardBody>
      {watched && (
        <SavedSceneDialog saved={watched} gameState={gameState} onClose={() => setWatched(null)} />
      )}
    </Card>
  );
}

interface SavedSceneDialogProps {
  saved: SavedScene;
  gameState: GameStateData;
  onClose: () => void;
}

function SavedSceneDialog({ saved, gameState, onClose }: SavedSceneDialogProps) {
  const { home_team_id, away_team_id, clip } = saved;
  const film = useMemo(
    () => ({ fixture_id: saved.id, home_team_id, away_team_id, scenes: [clip.scene] }),
    [saved.id, home_team_id, away_team_id, clip],
  );
  const numbersWorn = useMemo(() => new Map(saved.shirt_numbers), [saved.shirt_numbers]);
  const getScene = useCallback(async () => clip, [clip]);
  const teamOf = (id: string) => gameState.teams.find((team) => team.id === id) ?? { name: id };
  return (
    <MatchFilmDialog
      film={film}
      homeTeam={teamOf(home_team_id)}
      awayTeam={teamOf(away_team_id)}
      players={gameState.players}
      getScene={getScene}
      startAt={clip.scene.index}
      numbersWorn={numbersWorn}
      canSave={false}
      onClose={onClose}
    />
  );
}
