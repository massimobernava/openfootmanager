import { useCallback, useEffect, useRef, useState } from "react";
import type { GameStateData } from "../../store/gameStore";
import type { MatchSnapshot, MatchEvent } from "./types";
import { makeTeamFallback } from "./helpers";
import { useSettingsStore } from "../../store/settingsStore";
import MatchScreenLayout from "./MatchScreenLayout";
import { LiveSubstitutionsDialog } from "./substitutions/LiveSubstitutionsDialog";
import { useMatchPace } from "./useMatchPace";
import type { MatchPace } from "./MatchSpeedControl";
import { useCommentaryFollowing } from "./useCommentaryFollowing";
import { useJerseyNumbers } from "./useJerseyNumbers";
import { useMatchCommands } from "./useMatchCommands";
import { MatchScoreboard } from "./MatchScoreboard";
import { MatchSidebar } from "./MatchSidebar";
import { type ActivePanel, MatchLivePanels } from "./MatchLivePanels";
import { useMatchStepping } from "./useMatchStepping";
import { LiveScenes } from "./scene/LiveScenes";
import { useLiveScenes } from "./scene/useLiveScenes";
import { useSceneReplay } from "./scene/useSceneReplay";

interface MatchLiveProps {
  snapshot: MatchSnapshot;
  gameState: GameStateData;
  userSide: "Home" | "Away" | null;
  isSpectator: boolean;
  importantEvents: MatchEvent[];
  preferredSpeed?: "slow" | "normal" | "fast";
  onPreferredSpeedChange?: (speed: "slow" | "normal" | "fast") => void;
  /** The panel the user chose in an earlier part of the match. */
  preferredPanel?: ActivePanel | null;
  onPreferredPanelChange?: (panel: ActivePanel) => void;
  onSnapshotUpdate: (snap: MatchSnapshot) => void;
  onImportantEvent: (evt: MatchEvent) => void;
  onHalfTime: (phase: "HalfTime" | "ExtraTimeHalfTime") => void;
  onFullTime: () => void;
  onPenaltyShootout?: () => void;
}

export default function MatchLive({
  snapshot,
  gameState,
  userSide,
  isSpectator,
  importantEvents,
  preferredSpeed,
  onPreferredSpeedChange,
  preferredPanel = null,
  onPreferredPanelChange,
  onSnapshotUpdate,
  onImportantEvent,
  onHalfTime,
  onFullTime,
  onPenaltyShootout,
}: MatchLiveProps) {
  const { settings } = useSettingsStore();
  const initialPace: MatchPace =
    preferredSpeed ??
    (settings.match_speed === "slow" || settings.match_speed === "fast"
      ? settings.match_speed
      : "normal");
  const [activePanel, setActivePanel] = useState<ActivePanel>(preferredPanel ?? "events");
  const { pace, isRunning, pause, togglePause, selectPace } = useMatchPace(
    initialPace,
    onPreferredSpeedChange,
  );
  const scenes = useLiveScenes({ pace, highlights: settings.match_highlights });
  const isShowingScenes = scenes.isShowing;
  // A match with scenes opens on them, unless the user has chosen otherwise.
  const hasChosenPanel = useRef(preferredPanel !== null);
  useEffect(() => {
    if (scenes.isSceneMatch && !hasChosenPanel.current) setActivePanel("pitch");
  }, [scenes.isSceneMatch]);
  const selectPanel = (panel: ActivePanel) => {
    hasChosenPanel.current = true;
    setActivePanel(panel);
    onPreferredPanelChange?.(panel);
    // Whoever turns away from a scene has seen enough of it.
    if (panel !== "pitch") scenes.leave();
  };
  const chosenPanel = activePanel === "pitch" && !scenes.isSceneMatch ? "events" : activePanel;
  // A scene is shown wherever the user is, who is back there when it is over.
  const shownPanel = isShowingScenes ? "pitch" : chosenPanel;
  const {
    panelRef: matchPanelRef,
    isFollowing: isFollowingCommentary,
    backToLive,
    onScroll: onMatchPanelScroll,
  } = useCommentaryFollowing(shownPanel, importantEvents.length);
  // The match is already past the scene on show. A command given meanwhile answers with the match as
  // it stands, which would give the scene away: what the manager has not seen yet stays as it was.
  const handleCommandSnapshot = useCallback(
    (snap: MatchSnapshot) => {
      const { home_score, away_score, current_minute, phase, events } = snapshot;
      onSnapshotUpdate(
        isShowingScenes ? { ...snap, home_score, away_score, current_minute, phase, events } : snap,
      );
    },
    [snapshot, isShowingScenes, onSnapshotUpdate],
  );
  const {
    showSubPanel,
    subPanelPlayerId,
    toggleSubPanel,
    openSubPanelOn,
    handleFormationChange,
    handlePlayStyleChange,
    swapPlaces,
    shapeFailure,
    formationPending,
  } = useMatchCommands({ userSide, isSpectator, onSnapshotUpdate: handleCommandSnapshot });

  const homeFullTeam = gameState.teams.find((t) => t.id === snapshot.home_team.id);
  const awayFullTeam = gameState.teams.find((t) => t.id === snapshot.away_team.id);
  const homeTeam = homeFullTeam ?? makeTeamFallback(snapshot.home_team.name);
  const awayTeam = awayFullTeam ?? makeTeamFallback(snapshot.away_team.name);
  const homeTeamColor = homeFullTeam?.colors?.primary || "#10b981";
  const awayTeamColor = awayFullTeam?.colors?.primary || "#6366f1";

  const playerJerseyMap = useJerseyNumbers(gameState.players);

  const sceneReplay = useSceneReplay({
    film: scenes.film,
    homeTeam,
    awayTeam,
    players: gameState.players,
    pause,
  });
  const isDialogOpen = showSubPanel || sceneReplay.isReplaying;

  const isFinished = snapshot.phase === "Finished";
  // The engine refuses substitutions from the final whistle of extra time on (#1043), so the control
  // closes with it rather than opening a panel whose every change comes back refused.
  const subsClosed = snapshot.phase === "ExtraTimeEnd" || snapshot.phase === "PenaltyShootout";

  const { stepMatch, transitioning } = useMatchStepping({
    isRunning,
    pace,
    currentMinute: snapshot.current_minute,
    phase: snapshot.phase,
    isFinished,
    showSubPanel: isDialogOpen,
    pause,
    showScenes: scenes.show,
    isShowingScenes,
    onSnapshotUpdate,
    onImportantEvent,
    onHalfTime,
    onFullTime,
    onPenaltyShootout,
  });

  // Stepped a minute at a time, a match on pause still plays what the minute has to show.
  const [isSteppedByHand, setIsSteppedByHand] = useState(false);
  const stepByHand = async () => {
    setIsSteppedByHand(true);
    await stepMatch(1);
    setIsSteppedByHand(false);
  };

  return (
    <MatchScreenLayout
      headerClassName="bg-linear-to-r from-gray-200 via-white to-gray-200 dark:from-navy-800 dark:via-navy-900 dark:to-navy-800"
      headerContentClassName="max-w-7xl py-3"
      contentClassName="overflow-hidden"
      header={
        <MatchScoreboard
          snapshot={snapshot}
          homeTeam={homeTeam}
          awayTeam={awayTeam}
          homeTeamColor={homeTeamColor}
          awayTeamColor={awayTeamColor}
          isRunning={isRunning}
        />
      }
    >
      <div className="min-h-0 flex-1 flex overflow-hidden">
        <MatchLivePanels
          activePanel={shownPanel}
          onSelectPanel={selectPanel}
          panelRef={matchPanelRef}
          onScroll={onMatchPanelScroll}
          snapshot={snapshot}
          importantEvents={importantEvents}
          playerJerseyMap={playerJerseyMap}
          isFollowingCommentary={isFollowingCommentary}
          onBackToLive={backToLive}
          ownSide={subsClosed || isFinished || isSpectator ? null : userSide}
          onOwnPlayer={openSubPanelOn}
          replayButton={sceneReplay.replayButton}
          pitch={
            scenes.isSceneMatch ? (
              <LiveScenes
                clip={scenes.clip}
                isShowing={isShowingScenes}
                isPlaying={(isRunning || isSteppedByHand) && !isDialogOpen}
                pace={pace}
                homeTeam={homeTeam}
                awayTeam={awayTeam}
                shirtNumbers={playerJerseyMap}
                onNext={scenes.next}
                onReplay={sceneReplay.replay}
              />
            ) : null
          }
        />
        <MatchSidebar
          snapshot={snapshot}
          userSide={userSide}
          isSpectator={isSpectator}
          importantEvents={importantEvents}
          homeTeam={homeTeam}
          awayTeam={awayTeam}
          pace={pace}
          isRunning={isRunning}
          transitioning={transitioning}
          isFinished={isFinished}
          showSubPanel={isDialogOpen}
          subsClosed={subsClosed}
          onTogglePause={togglePause}
          onSelectPace={selectPace}
          onStep={stepByHand}
          onToggleSubPanel={toggleSubPanel}
          onFormationChange={handleFormationChange}
          onPlayStyleChange={handlePlayStyleChange}
          shapeFailure={shapeFailure}
        />
      </div>

      {sceneReplay.dialog}

      {showSubPanel && userSide && !subsClosed && (
        <LiveSubstitutionsDialog
          snapshot={snapshot}
          side={userSide}
          jerseyNumbers={playerJerseyMap}
          initialPlayerId={subPanelPlayerId}
          onSwapPlaces={swapPlaces}
          onSnapshot={handleCommandSnapshot}
          onFormationChange={handleFormationChange}
          onPlayStyleChange={handlePlayStyleChange}
          shapeFailure={shapeFailure}
          formationPending={formationPending}
          onClose={toggleSubPanel}
        />
      )}
    </MatchScreenLayout>
  );
}
