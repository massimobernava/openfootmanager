import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { GameStateData } from "../../../store/gameStore";
import type { FilmSummary } from "../../../store/generated/FilmSummary";
import { useSettingsStore } from "../../../store/settingsStore";
import { sceneClip } from "./sceneFixtures";
import { useRoundFilms } from "./useRoundFilms";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: "en" } }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

const FILM: FilmSummary = {
  fixture_id: "kept",
  home_team_id: "bari",
  away_team_id: "parma",
  scenes: [
    sceneClip({ index: 3, minute: 8, detail: "Promising", outcome: "Saved" }).scene,
    sceneClip({ index: 9, minute: 20 }).scene,
    sceneClip({ index: 40, minute: 71, at_home: false }).scene,
  ],
};
const GAME = {
  league: { id: "league" },
  clock: { current_date: "2026-08-20" },
  teams: [
    { id: "bari", name: "Bari" },
    { id: "parma", name: "Parma" },
  ],
  players: [],
} as unknown as GameStateData;

function Results() {
  const films = useRoundFilms(GAME);
  return (
    <>
      {films.watchButton("kept", "Bari – Parma")}
      {films.watchButton("older", "Bari – Genoa")}
      {films.dialog}
    </>
  );
}

const scenesAskedFor = () =>
  invokeMock.mock.calls.filter(([c]) => c === "get_film_scene").map(([, args]) => args.index);

async function settle() {
  await act(async () => {});
}

describe("useRoundFilms", () => {
  beforeEach(() => {
    useSettingsStore.setState((state) => ({
      settings: { ...state.settings, match_highlights: "chances" },
    }));
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command: string, args?: { index: number }) => {
      if (command === "get_round_films") return [FILM];
      if (command === "get_film_scene") return sceneClip({ index: args?.index });
      return null;
    });
  });

  /**
   * Given two results, one of a match that can still be watched
   * When they are listed
   * Then only that one has a button to watch it.
   */
  it("offers only the matches that are kept", async () => {
    render(<Results />);
    await settle();
    expect(screen.getAllByRole("button")).toHaveLength(1);
  });

  /**
   * Given a match with an attack below the level the player asks for
   * When it is opened, and another scene is chosen
   * Then the attack is left out, the first scene plays by itself and then the one chosen.
   */
  it("plays the first scene of the level asked for and then the one chosen", async () => {
    render(<Results />);
    await settle();
    fireEvent.click(screen.getByRole("button"));
    await settle();
    expect(scenesAskedFor()).toEqual([9]);
    expect(screen.queryByRole("button", { name: /^8'/ })).not.toBeInTheDocument();
    expect(screen.getByTestId("scene-ball")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /^71' Parma/ }));
    await settle();
    expect(scenesAskedFor()).toEqual([9, 40]);
  });

  /**
   * Given a match opened after its round is no longer kept
   * When its scene is asked for
   * Then the player is told so.
   */
  it("says when a scene is no longer there", async () => {
    invokeMock.mockImplementation(async (command: string) =>
      command === "get_round_films" ? [FILM] : null,
    );
    render(<Results />);
    await settle();
    fireEvent.click(screen.getByRole("button"));
    await settle();
    expect(screen.getByText("match.scene.notKept")).toBeInTheDocument();
  });
});
