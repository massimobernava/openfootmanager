import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ThemeProvider } from "../../context/ThemeContext";
import type { GameStateData } from "../../store/gameStore";
import { useSettingsStore } from "../../store/settingsStore";
import type { SceneClip } from "../../store/generated/SceneClip";
import MatchLive from "./MatchLive";
import { makeSnapshot } from "./matchScreenFixtures";
import { sceneClip } from "./scene/sceneFixtures";
import type { MatchEvent, MatchSnapshot } from "./types";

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

const GOAL_SCENE = { index: 7, minute: 30 };
const FILM = {
  fixture_id: "f",
  home_team_id: "h",
  away_team_id: "a",
  scenes: [sceneClip(GOAL_SCENE).scene],
};

/** The scenes of the last minute, as the backend holds them; null for a match without. */
let scenes: SceneClip[] | null;
let hasStepped: boolean;

async function pass(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function openMatch(importantEvents: MatchEvent[] = []) {
  const told = { onSnapshotUpdate: vi.fn(), onImportantEvent: vi.fn() };
  render(
    <ThemeProvider>
      <MatchLive
        snapshot={SNAPSHOT}
        gameState={{ teams: [], players: [] } as unknown as GameStateData}
        userSide="Home"
        isSpectator={false}
        importantEvents={importantEvents}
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
      if (command === "get_live_film") return FILM;
      if (command === "get_live_film_scene") return sceneClip(GOAL_SCENE);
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
   * Given a user who reads the events of a match played as scenes
   * When a scene comes, and when it is over
   * Then the pitch takes the place of the events before the goal is told, and gives it back after.
   */
  it("shows a scene to a user who is reading the events, and goes back to them", async () => {
    const told = await openMatch();
    fireEvent.click(screen.getByRole("button", { name: "match.events" }));
    expect(screen.queryByRole("img", { name: "match.scene.pitchLabel" })).not.toBeInTheDocument();
    await pass(1500);
    expect(screen.getByRole("img", { name: "match.scene.pitchLabel" })).toBeInTheDocument();
    expect(told.onImportantEvent).not.toHaveBeenCalled();
    await pass(4000);
    expect(told.onImportantEvent).toHaveBeenCalledWith(GOAL);
    expect(screen.queryByRole("img", { name: "match.scene.pitchLabel" })).not.toBeInTheDocument();
  });

  /**
   * Given a scene on the pitch
   * When the user turns to another panel
   * Then the scene is left and what it told is told.
   */
  it("leaves the scene when the user turns to another panel", async () => {
    const told = await openMatch();
    await pass(1000);
    expect(told.onSnapshotUpdate).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "match.stats" }));
    await pass(0);
    expect(told.onSnapshotUpdate).toHaveBeenCalledWith(AFTER);
    expect(screen.queryByRole("img", { name: "match.scene.pitchLabel" })).not.toBeInTheDocument();
  });

  /**
   * Given a goal in the events, told by a scene, and a card no scene tells of
   * When the goal is seen again
   * Then the match stops, the scene plays with a bar to go back and forth in it, and once it is
   *   closed the match is still stopped for the manager to act.
   */
  it("shows a goal again from the events and leaves the match on pause", async () => {
    const card = { minute: 12, event_type: "YellowCard", side: "Away", player_id: "Carlo" };
    await openMatch([card, GOAL] as MatchEvent[]);
    fireEvent.click(screen.getByRole("button", { name: "match.events" }));
    await pass(0);
    const buttons = screen.getAllByRole("button", { name: /match.scene.seeAgain/ });
    expect(buttons).toHaveLength(1);
    fireEvent.click(buttons[0]);
    await pass(0);
    expect(invokeMock).toHaveBeenCalledWith("get_live_film_scene", { index: 7 });

    const dialog = within(screen.getByRole("dialog"));
    const bar = dialog.getByRole("slider", { name: "match.scene.seek" });
    await pass(1000);
    expect(Number((bar as HTMLInputElement).value)).toBeGreaterThan(0.5);
    fireEvent.change(bar, { target: { value: "2" } });
    expect(dialog.getByTestId("scene-ball")).toHaveAttribute("transform", "translate(105 34)");

    fireEvent.click(dialog.getByRole("button", { name: "common.close" }));
    await pass(20_000);
    expect(invokeMock.mock.calls.some(([command]) => command === "step_live_match")).toBe(false);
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
