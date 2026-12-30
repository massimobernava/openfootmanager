import { useCallback, useEffect, useRef, useState } from "react";

import { getLiveScenes } from "../../../services/matchSceneService";
import type { SceneClip } from "../../../store/generated/SceneClip";
import type { MatchPace } from "../MatchSpeedControl";
import { DETAIL_OF, type MatchHighlights } from "./scenePlayback";

interface UseLiveScenesArgs {
  pace: MatchPace;
  highlights: MatchHighlights;
  /** Whether the pitch is the panel on show: nobody waits for a scene he does not see. */
  isWatching: boolean;
}

/**
 * The scenes of the live match, a step at a time. The match has been played on by the time they are
 * shown, so whoever steps it waits for `show` before telling what happened.
 */
export function useLiveScenes({ pace, highlights, isWatching }: UseLiveScenesArgs) {
  // `null` until the backend has said.
  const [isSceneMatch, setIsSceneMatch] = useState<boolean | null>(null);
  const [queue, setQueue] = useState<SceneClip[]>([]);
  // The last one played stays on the pitch until another comes.
  const [clip, setClip] = useState<SceneClip | null>(null);
  const over = useRef<(() => void) | null>(null);
  const isWanted = isWatching && pace !== "instant";
  const wanted = useRef({ isWanted, highlights });
  wanted.current = { isWanted, highlights };

  useEffect(() => {
    let isCancelled = false;
    getLiveScenes("Goals")
      .then((scenes) => {
        if (!isCancelled) setIsSceneMatch(Array.isArray(scenes));
      })
      .catch((error: unknown) => {
        console.warn("[MatchLive] could not ask for the match's scenes", error);
        if (!isCancelled) setIsSceneMatch(false);
      });
    return () => {
      isCancelled = true;
    };
  }, []);

  const finish = useCallback(() => {
    setQueue([]);
    over.current?.();
    over.current = null;
  }, []);

  /** Plays what the last step has to show; settles when it has all been seen, or is not wanted. */
  const show = useCallback(async () => {
    if (!isSceneMatch || !wanted.current.isWanted) return;
    let scenes: SceneClip[] | null = null;
    try {
      scenes = await getLiveScenes(DETAIL_OF[wanted.current.highlights]);
    } catch (error) {
      // The match goes on without its pictures.
      console.warn("[MatchLive] could not get the scenes of the last minute", error);
    }
    if (!Array.isArray(scenes) || scenes.length === 0 || !wanted.current.isWanted) return;
    const [first, ...others] = scenes;
    await new Promise<void>((resolve) => {
      over.current = resolve;
      setClip(first);
      setQueue([first, ...others]);
    });
  }, [isSceneMatch]);

  const next = useCallback(() => {
    if (queue.length <= 1) return finish();
    setClip(queue[1]);
    setQueue(queue.slice(1));
  }, [queue, finish]);

  // Another panel, or Max: what is left is not waited for.
  useEffect(() => {
    if (!isWanted) finish();
  }, [isWanted, finish]);

  return { isSceneMatch, clip, isShowing: queue.length > 0, show, next };
}
