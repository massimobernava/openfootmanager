import { SkipForward } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { SceneClip } from "../../../store/generated/SceneClip";
import { Button } from "../../ui";
import type { MatchPace } from "../MatchSpeedControl";
import { HighlightsControl } from "./HighlightsControl";
import { SCENE_SPEED } from "./scenePlayback";
import { SceneScreen, type SceneTeam } from "./SceneScreen";

interface LiveScenesProps {
  clip: SceneClip | null;
  isShowing: boolean;
  isPlaying: boolean;
  pace: MatchPace;
  homeTeam: SceneTeam;
  awayTeam: SceneTeam;
  shirtNumbers: Map<string, number>;
  onNext: () => void;
}

/** The live match on the pitch: its scenes as they come, the quiet play between them left out. */
export function LiveScenes({
  clip,
  isShowing,
  isPlaying,
  pace,
  homeTeam,
  awayTeam,
  shirtNumbers,
  onNext,
}: LiveScenesProps) {
  const { t } = useTranslation();
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <HighlightsControl />
      <SceneScreen
        clip={clip}
        isShowing={isShowing}
        isPlaying={isPlaying}
        speed={pace === "instant" ? 1 : SCENE_SPEED[pace]}
        homeTeam={homeTeam}
        awayTeam={awayTeam}
        shirtNumbers={shirtNumbers}
        onEnd={onNext}
        idleText={t("match.scene.quietPlay")}
        action={
          <Button
            variant="outline"
            size="sm"
            icon={<SkipForward />}
            onClick={onNext}
            disabled={!isShowing}
          >
            {t("match.scene.skip")}
          </Button>
        }
      />
    </div>
  );
}
