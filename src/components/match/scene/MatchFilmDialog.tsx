import { Pause, Play } from "lucide-react";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { FilmSummary } from "../../../store/generated/FilmSummary";
import type { SceneClip } from "../../../store/generated/SceneClip";
import type { SceneHeadline } from "../../../store/generated/SceneHeadline";
import type { GameStateData } from "../../../store/gameStore";
import { useSettingsStore } from "../../../store/settingsStore";
import { Button, Dialog, DialogCloseButton, SegmentedControl } from "../../ui";
import { useJerseyNumbers } from "../useJerseyNumbers";
import { HighlightsControl } from "./HighlightsControl";
import { SaveSceneButton } from "./SaveSceneButton";
import { isShownAt, SCENE_SPEED, sceneInWords } from "./scenePlayback";
import { SceneScreen, type SceneTeam } from "./SceneScreen";

type FilmSpeed = keyof typeof SCENE_SPEED;

interface MatchFilmDialogProps {
  film: FilmSummary;
  homeTeam: SceneTeam;
  awayTeam: SceneTeam;
  players: GameStateData["players"];
  /** Asks for one of the scenes; null when it is no longer kept. */
  getScene: (index: number) => Promise<SceneClip | null>;
  /** The scene asked for: it alone plays, whatever level of detail it is of. */
  startAt?: number;
  /** The numbers worn, by player, when they are not those of today. */
  numbersWorn?: Map<string, number>;
  /** False for a scene that is kept already, which is let go from the list it is in. */
  canSave?: boolean;
  onClose: () => void;
}

/** A match, over or still being played, to be watched scene by scene, one after another. */
export function MatchFilmDialog({
  film,
  homeTeam,
  awayTeam,
  players,
  getScene,
  startAt,
  numbersWorn,
  canSave = true,
  onClose,
}: MatchFilmDialogProps) {
  const { t } = useTranslation();
  const titleId = useId();
  const speedId = useId();
  const { settings } = useSettingsStore();
  const numbersToday = useJerseyNumbers(players);
  const shirtNumbers = numbersWorn ?? numbersToday;
  const scenes = useMemo(
    () =>
      film.scenes.filter(
        (scene) => scene.index === startAt || isShownAt(settings.match_highlights, scene.detail),
      ),
    [film.scenes, settings.match_highlights, startAt],
  );
  const [chosen, setChosen] = useState<number | null>(startAt ?? scenes[0]?.index ?? null);
  const [clip, setClip] = useState<SceneClip | null>(null);
  const [hasFailed, setHasFailed] = useState(false);
  const [isPlaying, setIsPlaying] = useState(true);
  const [isOver, setIsOver] = useState(false);
  const [speed, setSpeed] = useState<FilmSpeed>("normal");
  const asked = useRef(0);

  const watch = useCallback(
    (index: number) => {
      asked.current += 1;
      const request = asked.current;
      setChosen(index);
      setHasFailed(false);
      getScene(index)
        .then((scene) => {
          // Another scene chosen in the meantime is the one to show.
          if (request !== asked.current) return;
          setClip(scene);
          setHasFailed(scene === null);
          setIsOver(false);
          setIsPlaying(true);
        })
        .catch((error: unknown) => {
          console.error("Failed to get a scene of the match:", error);
          if (request === asked.current) setHasFailed(true);
        });
    },
    [getScene],
  );

  // The first scene plays by itself.
  const first = startAt ?? scenes[0]?.index;
  const hasStarted = useRef(false);
  useEffect(() => {
    if (hasStarted.current || first === undefined) return;
    hasStarted.current = true;
    watch(first);
  }, [first, watch]);

  function goOn() {
    const next =
      startAt === undefined && scenes.find((scene) => chosen !== null && scene.index > chosen);
    if (next) return watch(next.index);
    setIsPlaying(false);
    setIsOver(true);
  }

  function togglePlay() {
    if (isOver && chosen !== null) watch(chosen);
    else setIsPlaying((playing) => !playing);
  }

  return (
    <Dialog
      labelledBy={titleId}
      onClose={onClose}
      className="flex h-[90vh] w-full max-w-7xl flex-col gap-3 rounded-2xl p-5"
    >
      <div className="flex items-center justify-between gap-4">
        <h2 id={titleId} className="font-heading text-lg font-bold text-fg">
          {t("match.scene.filmOf", { home: homeTeam.name, away: awayTeam.name })}
        </h2>
        <DialogCloseButton onClose={onClose} />
      </div>
      <div className="flex flex-wrap items-center gap-x-6 gap-y-2">
        {film.scenes.length > 1 && <HighlightsControl />}
        <div className="flex items-center gap-2">
          <span id={speedId} className="text-caption font-heading text-fg-muted">
            {t("match.scene.speed")}
          </span>
          <SegmentedControl
            labelledBy={speedId}
            options={[
              { value: "slow", label: t("match.slow") },
              { value: "normal", label: t("match.normal") },
              { value: "fast", label: t("match.fast") },
            ]}
            value={speed}
            onChange={setSpeed}
          />
        </div>
      </div>
      <div className="flex min-h-0 flex-1 gap-4">
        <SceneScreen
          clip={clip}
          isShowing={clip !== null}
          isPlaying={isPlaying}
          speed={SCENE_SPEED[speed]}
          homeTeam={homeTeam}
          awayTeam={awayTeam}
          shirtNumbers={shirtNumbers}
          onEnd={goOn}
          onSeek={() => setIsOver(false)}
          idleText={hasFailed ? t("match.scene.notKept") : ""}
          action={
            <div className="flex shrink-0 items-center gap-2">
              {canSave && clip && (
                <SaveSceneButton fixtureId={film.fixture_id} index={clip.scene.index} />
              )}
              <Button
                size="sm"
                icon={isPlaying ? <Pause /> : <Play />}
                onClick={togglePlay}
                disabled={clip === null}
              >
                {isPlaying ? t("match.pause") : t("match.scene.play")}
              </Button>
            </div>
          }
        />
        <SceneList
          scenes={scenes}
          chosen={chosen}
          homeTeam={homeTeam}
          awayTeam={awayTeam}
          onChoose={watch}
        />
      </div>
    </Dialog>
  );
}

interface SceneListProps {
  scenes: SceneHeadline[];
  chosen: number | null;
  homeTeam: SceneTeam;
  awayTeam: SceneTeam;
  onChoose: (index: number) => void;
}

function SceneList({ scenes, chosen, homeTeam, awayTeam, onChoose }: SceneListProps) {
  const { t } = useTranslation();
  if (scenes.length === 0) {
    return (
      <p className="w-72 shrink-0 text-sm text-fg-muted">{t("match.scene.noneAtThisLevel")}</p>
    );
  }
  return (
    <ol className="flex w-72 shrink-0 flex-col gap-1 overflow-y-auto">
      {scenes.map((scene) => {
        return (
          <li key={scene.index}>
            <button
              type="button"
              aria-current={scene.index === chosen}
              onClick={() => onChoose(scene.index)}
              className={`w-full rounded-lg px-3 py-2 text-left text-xs transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus ${
                scene.index === chosen
                  ? "bg-primary-700 text-on-brand"
                  : "text-fg hover:bg-gray-100 dark:hover:bg-navy-700"
              }`}
            >
              <span className="block font-heading font-bold">
                {scene.minute}' {(scene.at_home ? homeTeam : awayTeam).name}
                <span className="float-right tabular-nums">
                  {scene.home_goals}–{scene.away_goals}
                </span>
              </span>
              <span className="block">{sceneInWords(scene, t)}</span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}
