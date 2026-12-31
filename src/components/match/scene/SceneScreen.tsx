import { type ReactNode, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";

import type { SceneClip } from "../../../store/generated/SceneClip";
import { type PitchHandle, ScenePitch } from "./ScenePitch";
import { kitsFor, lastTime } from "./scenePlayback";
import { PANEL_FOCUS_RING } from "../../ui/focusRing";
import { useScenePlayer } from "./useScenePlayer";

export interface SceneTeam {
  name: string;
  colors?: { primary?: string; secondary?: string };
}

interface SceneScreenProps {
  clip: SceneClip | null;
  isPlaying: boolean;
  speed: number;
  homeTeam: SceneTeam;
  awayTeam: SceneTeam;
  shirtNumbers: Map<string, number>;
  onEnd: () => void;
  /** Shows the bar to go back and forth in the scene, and is told each time it is moved. */
  onSeek?: () => void;
  /** Said under the pitch while no scene plays. */
  idleText: string;
  /** Whether a scene is on; without one the pitch waits, dimmed. */
  isShowing: boolean;
  /** At the end of the line under the pitch. */
  action?: ReactNode;
}

/** A scene on the pitch, with what is happening in words under it. */
export function SceneScreen({
  clip,
  isPlaying,
  speed,
  homeTeam,
  awayTeam,
  shirtNumbers,
  onEnd,
  onSeek,
  idleText,
  isShowing,
  action,
}: SceneScreenProps) {
  const { t } = useTranslation();
  const pitch = useRef<PitchHandle | null>(null);
  const bar = useRef<HTMLInputElement | null>(null);
  const { moment, seek } = useScenePlayer({
    clip,
    isPlaying: isPlaying && isShowing,
    speed,
    pitch,
    bar,
    onEnd,
  });
  const kits = useMemo(() => kitsFor(homeTeam.colors, awayTeam.colors), [homeTeam, awayTeam]);
  const scene = clip?.scene;
  const how = scene
    ? `${scene.minute}' ${(scene.at_home ? homeTeam : awayTeam).name} · ${t(`match.scene.began.${scene.began}`)}`
    : "";
  const what =
    clip && moment
      ? t(`match.scene.moment.${moment.kind}`, { player: clip.players[moment.player]?.name })
      : "";

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <div className="flex justify-between gap-4 text-caption font-heading font-bold text-fg">
        <span className="flex items-center gap-1.5">
          <span className="h-3 w-3 rounded-full" style={{ backgroundColor: kits.home }} />
          {homeTeam.name} <span aria-hidden="true">→</span>
        </span>
        <span className="flex items-center gap-1.5">
          <span aria-hidden="true">←</span> {awayTeam.name}
          <span className="h-3 w-3 rounded-sm" style={{ backgroundColor: kits.away }} />
        </span>
      </div>
      <div
        className={`min-h-0 flex-1 overflow-hidden rounded-lg transition-opacity ${isShowing ? "" : "opacity-60"}`}
      >
        <ScenePitch
          clip={clip}
          kits={kits}
          shirtNumbers={shirtNumbers}
          label={t("match.scene.pitchLabel", { home: homeTeam.name, away: awayTeam.name })}
          handle={pitch}
        />
      </div>
      {onSeek && clip && (
        <input
          ref={bar}
          type="range"
          min={0}
          max={lastTime(clip)}
          step={0.1}
          defaultValue={0}
          aria-label={t("match.scene.seek")}
          onChange={(event) => {
            seek(event.target.valueAsNumber);
            onSeek();
          }}
          className={`w-full shrink-0 accent-primary-500 ${PANEL_FOCUS_RING}`}
        />
      )}
      <div className="flex h-row shrink-0 items-center justify-between gap-3">
        <p className="min-w-0 truncate text-sm text-fg">
          {isShowing ? (
            <>
              <span className="font-heading font-bold">{how}</span>
              {what && <span className="text-fg-muted"> · {what}</span>}
            </>
          ) : (
            <span className="text-fg-muted">{idleText}</span>
          )}
        </p>
        {action}
      </div>
    </div>
  );
}
