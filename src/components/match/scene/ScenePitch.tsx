import { memo, type RefObject, useImperativeHandle, useMemo, useRef } from "react";

import type { SceneClip } from "../../../store/generated/SceneClip";
import { readableInk } from "../../../lib/colorContrast";
import { NAME, nameOnPitch, readableNames } from "./sceneNames";
import type { Picture } from "./scenePlayback";

/** What the player of a scene asks of the pitch: to draw one picture. */
export interface PitchHandle {
  draw: (picture: Picture) => void;
}

interface ScenePitchProps {
  clip: SceneClip | null;
  kits: { home: string; away: string };
  shirtNumbers: Map<string, number>;
  label: string;
  handle: RefObject<PitchHandle | null>;
}

const move = (node: Element | null | undefined, [x, y]: readonly [number, number]) =>
  node?.setAttribute("transform", `translate(${x} ${y})`);

/** How much is seen of a name that lies on another. */
const DIMMED = "0.2";

/** A goalkeeper has the kit of his side and a line of his own round it. */
const outline = (keeper: boolean) =>
  keeper
    ? { className: "stroke-pitch-press", strokeWidth: 0.45 }
    : { className: "stroke-white", strokeWidth: 0.2 };

/**
 * The pitch from above, in metres, the home side attacking to the right. The people on it are
 * React's to make, once a scene; where they are is written straight to the page, sixty times a
 * second, so that a scene costs no renders.
 */
function ScenePitchView({ clip, kits, shirtNumbers, label, handle }: ScenePitchProps) {
  const ball = useRef<SVGCircleElement>(null);
  const ring = useRef<SVGCircleElement>(null);
  const men = useRef<(SVGGElement | null)[]>([]);
  const labels = useRef<(SVGTextElement | null)[]>([]);
  const names = useMemo(() => clip?.players.map(({ name }) => nameOnPitch(name)) ?? [], [clip]);
  const players = clip?.players ?? [];

  useImperativeHandle(
    handle,
    () => ({
      draw: (picture) => {
        picture.players.forEach((place, i) => {
          move(men.current[i], place);
        });
        move(ball.current, picture.ball);
        const { carrier } = picture;
        ring.current?.setAttribute("visibility", carrier === null ? "hidden" : "visible");
        if (carrier !== null) move(ring.current, picture.players[carrier]);
        readableNames(picture, names).forEach((isReadable, i) => {
          const label = labels.current[i];
          if (!label) return;
          move(label, picture.players[i]);
          label.style.opacity = isReadable ? "1" : DIMMED;
          label.style.fill = i === carrier ? "var(--color-pitch-press)" : "";
        });
      },
    }),
    [names],
  );

  return (
    <svg
      viewBox="-3 -2 111 72"
      role="img"
      aria-label={label}
      className="block h-full w-full select-none"
    >
      <Markings />
      <circle
        ref={ring}
        r={1.75}
        visibility="hidden"
        className="fill-none stroke-pitch-press"
        strokeWidth={0.35}
      />
      {players.map((player, i) => {
        const kit = player.at_home ? kits.home : kits.away;
        return (
          <g
            key={player.id}
            ref={(node) => {
              men.current[i] = node;
            }}
            data-testid={`scene-player-${player.id}`}
          >
            {/* The two sides differ in shape too, for whoever does not tell the colours apart. */}
            {player.at_home ? (
              <circle r={1.3} fill={kit} {...outline(player.keeper)} />
            ) : (
              <rect
                x={-1.2}
                y={-1.2}
                width={2.4}
                height={2.4}
                rx={0.35}
                fill={kit}
                {...outline(player.keeper)}
              />
            )}
            <text
              textAnchor="middle"
              dominantBaseline="central"
              fontSize={1.35}
              fontWeight={700}
              fill={readableInk([kit])}
            >
              {shirtNumbers.get(player.id) ?? ""}
            </text>
            {player.booked && (
              <rect x={1} y={-2} width={0.7} height={1} className="fill-yellow-400" />
            )}
          </g>
        );
      })}
      {/* Over everybody, so that no shirt hides whose name it is. */}
      {players.map((player, i) => (
        <text
          key={player.id}
          ref={(node) => {
            labels.current[i] = node;
          }}
          dy={NAME.below}
          textAnchor="middle"
          dominantBaseline="central"
          fontSize={NAME.size}
          fontWeight={600}
          strokeWidth={0.35}
          style={{ paintOrder: "stroke" }}
          className="fill-white stroke-navy-900 transition-opacity"
        >
          {names[i]}
        </text>
      ))}
      {clip && (
        <circle
          ref={ball}
          r={0.7}
          data-testid="scene-ball"
          className="fill-white stroke-navy-900"
          strokeWidth={0.2}
        />
      )}
    </svg>
  );
}

export const ScenePitch = memo(ScenePitchView);

function Markings() {
  return (
    <>
      <rect x={-3} y={-2} width={111} height={72} className="fill-turf-far" />
      {[0, 2, 4, 6, 8].map((stripe) => (
        <rect key={stripe} x={stripe * 10.5} width={10.5} height={68} className="fill-turf-near" />
      ))}
      <g className="fill-none stroke-pitch-line" strokeWidth={0.2}>
        <rect width={105} height={68} />
        <path d="M52.5 0V68" />
        <circle cx={52.5} cy={34} r={9.15} />
        <rect y={13.84} width={16.5} height={40.32} />
        <rect y={24.84} width={5.5} height={18.32} />
        <rect x={-1.8} y={30.34} width={1.8} height={7.32} />
        <path d="M16.5 26.7A9.15 9.15 0 0 1 16.5 41.3" />
        <rect x={88.5} y={13.84} width={16.5} height={40.32} />
        <rect x={99.5} y={24.84} width={5.5} height={18.32} />
        <rect x={105} y={30.34} width={1.8} height={7.32} />
        <path d="M88.5 26.7A9.15 9.15 0 0 0 88.5 41.3" />
      </g>
    </>
  );
}
