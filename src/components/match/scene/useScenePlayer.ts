import { type RefObject, useCallback, useEffect, useRef, useState } from "react";

import type { SceneClip } from "../../../store/generated/SceneClip";
import type { PitchHandle } from "./ScenePitch";
import { HOLD_SECONDS, lastTime, type Lead, leadInto, momentAt, pictureAt } from "./scenePlayback";

interface UseScenePlayerArgs {
  /** The scene to play. A new one starts from its beginning. */
  clip: SceneClip | null;
  isPlaying: boolean;
  /** Seconds of the scene that go by in one. */
  speed: number;
  pitch: RefObject<PitchHandle | null>;
  /** The bar that says how far the scene has gone; written to directly, as the pitch is. */
  bar?: RefObject<HTMLInputElement | null>;
  /** The scene is over, its last picture held long enough to be taken in. */
  onEnd: () => void;
}

/** The most one picture may take, so a window left in the background does not jump on. */
const LONGEST_STEP = 0.1;

/** Plays a scene on the pitch, says which of its moments has come, and goes to any other of them. */
export function useScenePlayer({ clip, isPlaying, speed, pitch, bar, onEnd }: UseScenePlayerArgs) {
  const [moment, setMoment] = useState<SceneClip["moments"][number] | null>(null);
  const time = useRef(0);
  const lead = useRef<Lead | null>(null);
  const shown = useRef<SceneClip | null>(null);
  const end = useRef(onEnd);
  end.current = onEnd;

  const draw = useCallback(
    (scene: SceneClip) => {
      pitch.current?.draw(pictureAt(scene, time.current, lead.current));
      if (bar?.current) bar.current.value = String(Math.max(0, time.current));
    },
    [pitch, bar],
  );

  useEffect(() => {
    if (!clip) return;
    // The same clip again (a second pass of StrictMode) goes on from where it is.
    if (shown.current !== clip) {
      lead.current = leadInto(shown.current, clip);
      time.current = lead.current ? -lead.current.seconds : 0;
      shown.current = clip;
      setMoment(null);
    }
    draw(clip);
  }, [clip, draw]);

  useEffect(() => {
    if (!clip || !isPlaying) return;
    let request = 0;
    let last: number | null = null;
    const step = (now: number) => {
      const passed = last === null ? 0 : Math.min(LONGEST_STEP, (now - last) / 1000);
      last = now;
      time.current += passed * speed;
      draw(clip);
      setMoment(momentAt(clip, time.current));
      if (time.current >= lastTime(clip) + HOLD_SECONDS) end.current();
      else request = requestAnimationFrame(step);
    };
    request = requestAnimationFrame(step);
    return () => cancelAnimationFrame(request);
  }, [clip, isPlaying, speed, draw]);

  const seek = useCallback(
    (seconds: number) => {
      if (!clip) return;
      time.current = seconds;
      draw(clip);
      setMoment(momentAt(clip, seconds));
    },
    [clip, draw],
  );

  return { moment, seek };
}
