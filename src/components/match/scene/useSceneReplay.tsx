import { RotateCcw } from "lucide-react";
import { type ReactNode, useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

import { getLiveFilmScene } from "../../../services/matchSceneService";
import type { FilmSummary } from "../../../store/generated/FilmSummary";
import type { GameStateData } from "../../../store/gameStore";
import { Button } from "../../ui";
import type { MatchEvent } from "../types";
import { MatchFilmDialog } from "./MatchFilmDialog";
import { sceneOf } from "./scenePlayback";
import type { SceneTeam } from "./SceneScreen";

interface UseSceneReplayArgs {
  /** The scenes that can be seen again; null for a match without. */
  film: FilmSummary | null;
  homeTeam: SceneTeam;
  awayTeam: SceneTeam;
  players: GameStateData["players"];
  /** Stops the match: it stays stopped after the scene, for the manager to act on what he saw. */
  pause: () => void;
}

/** The scenes of the live match to be seen again, from the event each of them tells of. */
export function useSceneReplay({ film, homeTeam, awayTeam, players, pause }: UseSceneReplayArgs) {
  const { t } = useTranslation();
  const [index, setIndex] = useState<number | null>(null);

  const replay = useCallback(
    (scene: number) => {
      pause();
      setIndex(scene);
    },
    [pause],
  );

  /** The button that shows an event again, for one with a scene. */
  const replayButton = (event: MatchEvent): ReactNode => {
    const scene = film && sceneOf(event, film.scenes);
    if (!scene) return null;
    return (
      <Button
        variant="outline"
        size="sm"
        icon={<RotateCcw />}
        aria-label={`${t("match.scene.seeAgain")}: ${event.minute}'`}
        onClick={() => replay(scene.index)}
      >
        {t("match.scene.seeAgain")}
      </Button>
    );
  };

  return {
    isReplaying: index !== null,
    replay,
    replayButton,
    dialog:
      film && index !== null ? (
        <MatchFilmDialog
          film={film}
          homeTeam={homeTeam}
          awayTeam={awayTeam}
          players={players}
          getScene={getLiveFilmScene}
          startAt={index}
          onClose={() => setIndex(null)}
        />
      ) : null,
  };
}
