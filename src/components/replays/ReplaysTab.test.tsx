import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useGameStore } from "../../store/gameStore";
import type { GameStateData } from "../../store/gameStore";
import type { SavedSceneSummary } from "../../store/generated/SavedSceneSummary";
import { sceneClip } from "../match/scene/sceneFixtures";
import ReplaysTab from "./ReplaysTab";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));
Object.defineProperty(window, "matchMedia", {
  writable: true,
  value: () => ({ matches: false, addEventListener: () => {}, removeEventListener: () => {} }),
});

const GAME = {
  manager: { team_id: "bari" },
  teams: ["bari", "parma", "roma", "lecce"].map((id) => ({ id, name: id.toUpperCase() })),
  players: [],
  clock: { current_date: "2026-09-01" },
  league: { id: "league" },
} as unknown as GameStateData;
const GOAL = sceneClip({ index: 7, minute: 30 });
const film = (fixture_id: string, home_team_id: string, away_team_id: string) => ({
  fixture_id,
  home_team_id,
  away_team_id,
  scenes: [GOAL.scene],
});

/** What the career keeps, as the backend holds it. */
let kept: SavedSceneSummary[];

function summary(id: string): SavedSceneSummary {
  const saved = { id, saved_on: "2026-08-20", home_team_id: "bari", away_team_id: "roma" };
  return { ...saved, scene: GOAL.scene };
}

async function openReplays() {
  render(<ReplaysTab gameState={GAME} />);
  await act(async () => {});
}

describe("ReplaysTab", () => {
  beforeEach(() => {
    kept = [];
    useGameStore.setState({ isDirty: false });
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command: string, args: Record<string, unknown>) => {
      switch (command) {
        case "get_round_films":
          return [film("f1", "roma", "lecce"), film("f2", "parma", "bari")];
        case "get_film_scene":
          return GOAL;
        case "get_saved_scenes":
          return kept;
        case "get_saved_scene":
          return { ...summary(String(args.id)), shirt_numbers: [["Bruno", 9]], clip: GOAL };
        case "save_scene":
          kept = [summary(`${args.fixtureId}:${args.index}`), ...kept];
          return null;
        case "forget_saved_scene":
          kept = kept.filter(({ id }) => id !== args.id);
          return null;
        default:
          return null;
      }
    });
  });

  /**
   * Given a round of two matches, the user's own the second
   * When the replays are opened
   * Then the user's comes first.
   */
  it("lists the round's matches with the user's own first", async () => {
    await openReplays();
    const table = within(screen.getByRole("table", { name: "replays.lastRound" }));
    const [, first, second] = table.getAllByRole("row");
    expect(first).toHaveTextContent("PARMA – BARI");
    expect(second).toHaveTextContent("ROMA – LECCE");
  });

  /**
   * Given a scene of the last round being watched
   * When the user saves it
   * Then it is kept with the career, which has something to save, and the button says so.
   */
  it("keeps the scene on show", async () => {
    await openReplays();
    fireEvent.click(screen.getAllByRole("button", { name: "match.scene.watchMatch" })[0]);
    fireEvent.click(await screen.findByRole("button", { name: "replays.save" }));

    expect(await screen.findByRole("button", { name: "replays.saved" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(kept.map(({ id }) => id)).toEqual(["f2:7"]);
    expect(useGameStore.getState().isDirty).toBe(true);
  });

  /**
   * Given the replays open with no scene kept
   * When the user saves one of the last round and closes the match
   * Then it is in the list below at once.
   */
  it("lists a scene as soon as it is saved", async () => {
    await openReplays();
    expect(screen.getByText("replays.noneSaved")).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: "match.scene.watchMatch" })[0]);
    fireEvent.click(await screen.findByRole("button", { name: "replays.save" }));
    await screen.findByRole("button", { name: "replays.saved" });
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });

    await waitFor(() => expect(screen.queryByText("replays.noneSaved")).not.toBeInTheDocument());
    const kept = within(screen.getByRole("table", { name: "replays.savedTitle" }));
    expect(kept.getAllByRole("row")).toHaveLength(2);
  });

  /**
   * Given a scene kept from an earlier round
   * When it is watched
   * Then it plays with the numbers worn that day.
   */
  it("plays a scene kept from an earlier round", async () => {
    kept = [summary("old:7")];
    await openReplays();
    const table = within(screen.getByRole("table", { name: "replays.savedTitle" }));
    fireEvent.click(table.getByRole("button", { name: "match.scene.watchMatch" }));

    expect(await screen.findByTestId("scene-player-Bruno")).toHaveTextContent("9");
    expect(screen.queryByRole("button", { name: "replays.save" })).not.toBeInTheDocument();
  });

  /**
   * Given a kept scene
   * When it is removed
   * Then it is no longer in the list.
   */
  it("lets a kept scene go", async () => {
    kept = [summary("old:7")];
    await openReplays();
    fireEvent.click(screen.getByRole("button", { name: /^replays.remove/ }));
    await waitFor(() => expect(screen.getByText("replays.noneSaved")).toBeInTheDocument());
  });

  /**
   * Given a scene that is no longer there
   * When it is saved
   * Then the reason is shown and the button still offers to save.
   */
  it("says why a scene could not be kept", async () => {
    await openReplays();
    fireEvent.click(screen.getAllByRole("button", { name: "match.scene.watchMatch" })[0]);
    const save = await screen.findByRole("button", { name: "replays.save" });
    invokeMock.mockRejectedValueOnce("be.error.sceneNotKept");
    fireEvent.click(save);
    expect(await screen.findByRole("alert")).not.toBeEmptyDOMElement();
    expect(screen.getByRole("button", { name: "replays.save" })).toBeEnabled();
  });
});
