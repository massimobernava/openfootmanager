import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ThemeProvider } from "../../context/ThemeContext";
import type { GameStateData } from "../../store/gameStore";
import { useSettingsStore } from "../../store/settingsStore";
import type { SceneClip } from "../../store/generated/SceneClip";
import MatchLive from "./MatchLive";
import { makeSnapshot } from "./matchScreenFixtures";
import { sceneClip } from "./scene/sceneFixtures";
import type { MatchSnapshot } from "./types";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
vi.mock("../../hooks/usePositionGroups", async () => {
  const { cannedPositionsModule } = await import("../../test-utils/positionTable");
  return cannedPositionsModule();
});
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));
Object.defineProperty(window, "matchMedia", {
  writable: true,
  value: () => ({ matches: false, addEventListener: () => {}, removeEventListener: () => {} }),
});

const SNAPSHOT: MatchSnapshot = {
  ...makeSnapshot(),
  phase: "FirstHalf",
  current_minute: 29,
  home_score: 0,
  away_score: 0,
  events: [],
};
const GOAL = { minute: 30, event_type: "Goal", side: "Home", player_id: "Bruno" };
const AFTER = { ...SNAPSHOT, current_minute: 30, home_score: 1 } as MatchSnapshot;
const STEPPED = [{ minute: 30, phase: "FirstHalf", events: [GOAL], is_finished: false }];

/** The scenes of the last minute, as the backend holds them; null for a match without. */
let scenes: SceneClip[] | null;
let hasStepped: boolean;

async function pass(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function openMatch() {
  const told = { onSnapshotUpdate: vi.fn(), onImportantEvent: vi.fn() };
  render(
    <ThemeProvider>
      <MatchLive
        snapshot={SNAPSHOT}
        gameState={{ teams: [], players: [] } as unknown as GameStateData}
        userSide="Home"
        isSpectator={false}
        importantEvents={[]}
        preferredSpeed="normal"
        onHalfTime={vi.fn()}
        onFullTime={vi.fn()}
        {...told}
      />
    </ThemeProvider>,
  );
  await pass(0);
  return told;
}

describe("MatchLive with scenes", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    scenes = [sceneClip()];
    hasStepped = false;
    useSettingsStore.setState((state) => ({
      settings: { ...state.settings, match_highlights: "chances" },
    }));
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "step_live_match") {
        hasStepped = true;
        return STEPPED;
      }
      if (command === "get_live_scenes") return scenes && (hasStepped ? scenes : []);
      return AFTER;
    });
  });
  afterEach(() => vi.useRealTimers());

  /**
   * Given a match played as scenes and a minute with a goal in it
   * When the minute is played
   * Then neither the goal nor the score is told before the scene has been seen to its end.
   */
  it("keeps the goal to itself until the scene is over", async () => {
    const told = await openMatch();
    expect(screen.getByRole("img", { name: "match.scene.pitchLabel" })).toBeInTheDocument();
    await pass(1500);
    expect(screen.getByTestId("scene-player-Bruno")).toBeInTheDocument();
    expect(told.onImportantEvent).not.toHaveBeenCalled();
    expect(told.onSnapshotUpdate).not.toHaveBeenCalled();
    await pass(4000);
    expect(told.onImportantEvent).toHaveBeenCalledWith(GOAL);
    expect(told.onSnapshotUpdate).toHaveBeenCalledWith(AFTER);
  });

  /**
   * Given a scene on the pitch
   * When the match is paused for a long time
   * Then the scene waits, no other minute is played, and Skip ends it.
   */
  it("waits on pause and goes on when the scene is skipped", async () => {
    const told = await openMatch();
    await pass(1000);
    fireEvent.keyDown(window, { code: "Space", key: " " });
    await pass(20_000);
    expect(told.onImportantEvent).not.toHaveBeenCalled();
    const steps = invokeMock.mock.calls.filter(([command]) => command === "step_live_match");
    expect(steps).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "match.scene.skip" }));
    await pass(0);
    expect(told.onImportantEvent).toHaveBeenCalledWith(GOAL);
  });

  /**
   * Given a scene on the pitch that ends in a goal
   * When the manager changes the formation meanwhile
   * Then the answer does not give away the score the match already has.
   */
  it("does not give the scene away when a command answers", async () => {
    const told = await openMatch();
    await pass(1000);
    fireEvent.click(screen.getByRole("button", { name: "4-3-3" }));
    await pass(0);
    expect(told.onSnapshotUpdate).toHaveBeenCalledTimes(1);
    expect(told.onSnapshotUpdate.mock.calls[0][0]).toMatchObject({
      home_score: SNAPSHOT.home_score,
      current_minute: SNAPSHOT.current_minute,
    });
  });

  /**
   * Given a match played as scenes
   * When the user follows the commentary instead of the pitch
   * Then the minutes go by without waiting for any scene.
   */
  it("does not wait for scenes nobody is watching", async () => {
    const told = await openMatch();
    fireEvent.click(screen.getByRole("button", { name: "match.events" }));
    await pass(1000);
    expect(told.onSnapshotUpdate).toHaveBeenCalledWith(AFTER);
  });

  /**
   * Given the player asks for the main attacks
   * When a minute is played
   * Then its scenes are asked for at that level, and the choice is saved.
   */
  it("asks for as much as the player wants to see", async () => {
    await openMatch();
    fireEvent.click(screen.getByRole("radio", { name: "match.scene.showAttacks" }));
    await pass(1000);
    expect(invokeMock).toHaveBeenCalledWith("get_live_scenes", { detail: "Promising" });
    expect(useSettingsStore.getState().settings.match_highlights).toBe("attacks");
  });

  /**
   * Given a match of the usual engine
   * When it is opened
   * Then there is no pitch panel and the minutes go by as before.
   */
  it("has no pitch for a match without scenes", async () => {
    scenes = null;
    const told = await openMatch();
    expect(screen.queryByRole("button", { name: "match.pitch" })).not.toBeInTheDocument();
    await pass(1000);
    expect(told.onSnapshotUpdate).toHaveBeenCalledWith(AFTER);
  });
});
