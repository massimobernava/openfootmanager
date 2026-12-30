import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createInstance } from "i18next";
import { beforeEach, describe, expect, it, vi } from "vitest";

import en from "../../i18n/locales/en.json";
import type { GameStateData, MessageData } from "../../store/gameStore";
import type { PotentialOpinion } from "../../store/generated/PotentialOpinion";
import { createPlayer } from "../../test-utils/factories";
import ScoutedYouths from "./ScoutedYouths";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));
vi.mock("../../hooks/usePositionGroups", async () => {
  const { cannedPositionsModule } = await import("../../test-utils/positionTable");
  return cannedPositionsModule();
});
const translations = createInstance();
await translations.init({
  lng: "en",
  resources: { en: { translation: en } },
  interpolation: { escapeValue: false },
});
const t = translations.t.bind(translations);
vi.mock("react-i18next", async (importOriginal) => ({
  ...(await importOriginal<typeof import("react-i18next")>()),
  useTranslation: () => ({ t, i18n: translations }),
}));

/** A scout's message about these youngsters; those in `decided` have been answered for. */
function report(id: string, date: string, names: string[], decided: string[] = []): MessageData {
  return {
    id,
    sender: "Ann Scout",
    date,
    actions: names.map((name) => ({
      id: `prospect:${name}`,
      label: name,
      action_type: { ChooseOption: { options: [] } },
      resolved: decided.includes(name),
    })),
    context: {
      youth_prospects: names.map((name) =>
        createPlayer({ id: name, full_name: name, team_id: null, ovr: 63, potential: 91 }),
      ),
    },
  } as unknown as MessageData;
}

const OPINION: PotentialOpinion = {
  low: 76,
  high: 84,
  band: "A",
  certainty: "fairly_sure",
  source: { kind: "scout", scout_name: "Ann Scout", scouted_on: "2026-09-01", current: true },
  wonderkid: false,
};

const after = { messages: [] } as unknown as GameStateData;

function renderList(messages: MessageData[]) {
  const onGameUpdate = vi.fn();
  const gameState = {
    messages,
    manager: { team_id: "bari" },
    clock: { current_date: "2026-09-10" },
  } as unknown as GameStateData;
  render(<ScoutedYouths gameState={gameState} onGameUpdate={onGameUpdate} />);
  return onGameUpdate;
}

describe("ScoutedYouths", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command: string) =>
      command === "get_youth_prospect_opinions" ? { Rossi: OPINION } : { game: after },
    );
  });

  /**
   * Given an old shortlist message, a newer report, and in it a youngster already signed
   * When the academy lists the scouted youngsters
   * Then it shows the two still to decide about, the latest first, with the scout's opinion.
   */
  it("lists those still to be decided about, the latest report first", async () => {
    renderList([
      report("youth-shortlist-1", "2026-07-01", ["Bianchi"]),
      report("youth-scout-2", "2026-09-01", ["Rossi", "Verdi"], ["Verdi"]),
    ]);

    const rows = screen.getAllByRole("row").slice(1);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("Rossi");
    expect(rows[1]).toHaveTextContent("Bianchi");
    expect(await within(rows[0]).findByText("Potential 76–84")).toBeInTheDocument();
    expect(rows[0]).toHaveTextContent(/Ann Scout/);
    expect(rows[0]).not.toHaveTextContent("91");
  });

  /**
   * Given a youngster in the list
   * When the manager signs him, or discards him
   * Then the message that brought him is answered so, and the screen gets the new game.
   */
  it.each([
    ["Sign to academy", "sign"],
    ["Discard", "discard"],
  ])("answers his message when %s is pressed", async (label, optionId) => {
    const onGameUpdate = renderList([report("youth-scout-2", "2026-09-01", ["Rossi"])]);
    fireEvent.click(screen.getByRole("button", { name: `${label}: Rossi` }));

    await waitFor(() => expect(onGameUpdate).toHaveBeenCalledWith(after));
    expect(invokeMock).toHaveBeenCalledWith(
      "resolve_message_action",
      expect.objectContaining({
        messageId: "youth-scout-2",
        actionId: "prospect:Rossi",
        optionId,
      }),
    );
  });

  /**
   * Given a refusal from the backend
   * When the manager signs a youngster
   * Then the reason is shown and he stays in the list.
   */
  it("says why a youngster could not be signed", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "resolve_message_action") throw "be.error.noActiveGameSession";
      return {};
    });
    const onGameUpdate = renderList([report("youth-scout-2", "2026-09-01", ["Rossi"])]);
    fireEvent.click(screen.getByRole("button", { name: "Sign to academy: Rossi" }));

    expect(await screen.findByRole("alert")).not.toBeEmptyDOMElement();
    expect(onGameUpdate).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Sign to academy: Rossi" })).toBeEnabled();
  });

  /**
   * Given no report waiting for an answer
   * When the academy is opened
   * Then the list says so.
   */
  it("says when there is nobody to decide about", () => {
    renderList([]);
    expect(screen.getByText("No youngsters are waiting for a decision.")).toBeInTheDocument();
  });
});
