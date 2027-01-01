import type { ReactNode } from "react";
import { fitLetter, sortPath } from "../kit/sort";

const FULL = "M0 0h44v44H19v-6H9v6H0z";
const PIECES = [
  [10, 0, 0],
  [26, 0, 0],
  [43, 1, 13],
  [62, -2, -15],
] as const;

export type MarkKind =
  | "listening"
  | "working"
  | "busy"
  | "cancelled"
  | "copied"
  | "silent"
  | "missing"
  | "offline"
  | "paused";

const WIDTH: Record<MarkKind, number> = {
  listening: 44,
  working: 84,
  busy: 66,
  cancelled: 46,
  copied: 66,
  silent: 46,
  missing: 46,
  offline: 74,
  paused: 56,
};

/** Each state has its own drawing, so it can be read without colour and without movement. */
export function BarMark({ kind, letter, rtl }: { kind: MarkKind; letter: string; rtl: boolean }) {
  const width = WIDTH[kind];
  const { size, drop } = fitLetter(letter);
  const x = (at: number) => (rtl ? width - at : at);
  const write = (at: number, font: number, className: string) => (
    <text
      className={className}
      x={x(at)}
      y={21.5 + font * size * (drop + 0.03)}
      fontSize={font * size}
      textAnchor="middle"
    >
      {letter}
    </text>
  );
  const shapes: Record<MarkKind, ReactNode> = {
    listening: <path className="green" d={FULL} />,
    working: PIECES.map(([at, y, turn]) => (
      <path
        key={at}
        className="green piece"
        style={{ transform: `translateY(${y}px) rotate(${turn}deg)` }}
        d={sortPath(at, 11, 16, 22)}
      />
    )),
    busy: (
      <>
        <path className="blue" transform="rotate(-9 18 22)" d={sortPath(11, 12, 14, 19)} />
        <path className="blue" transform="rotate(8 36 22)" d={sortPath(29, 12, 14, 19)} />
        <path className="blue" transform="rotate(-14 54 22)" d={sortPath(47, 12, 14, 19)} />
      </>
    ),
    cancelled: <path className="slot gap" transform="rotate(-14 25 22)" d="M14 11h23v23H14z" />,
    copied: (
      <>
        <path className="slot" d={sortPath(11, 11, 19, 22)} />
        <path className="blue" transform="rotate(14 47 21)" d={sortPath(38, 10, 19, 22)} />
      </>
    ),
    silent: <path className="blue" transform="rotate(180 25 22)" d={sortPath(11, 8, 28, 28)} />,
    missing: <path className="slot" d={sortPath(12, 9, 26, 26)} />,
    offline: (
      <>
        <path className="green" d={FULL} />
        <path className="gone" d="M52 11h16v22H52z" />
      </>
    ),
    paused: (
      <>
        <path className="blue" d={sortPath(11, 8, 38, 28)} />
        <path className="white" d="M17.5 17h5v5h-5zM27.5 17h5v5h-5zM37.5 17h5v5h-5z" />
      </>
    ),
  };
  return (
    <svg className="mark" width={width} height="44" viewBox={`0 0 ${width} 44`} aria-hidden="true">
      <g className="k-mirror">{shapes[kind]}</g>
      {kind === "listening" && write(22, 34, "over level")}
      {kind === "offline" && write(22, 34, "over")}
      {kind === "silent" && <g transform={`rotate(180 ${x(25)} 22)`}>{write(25, 23, "white")}</g>}
    </svg>
  );
}

/** The next language waits beside the letter as a loose block. */
export function NextMark({ letter }: { letter: string }) {
  const { size, drop } = fitLetter(letter);
  return (
    <svg className="mark" width="30" height="44" viewBox="0 0 30 44" aria-hidden="true">
      <path className="k-mirror next-slot" d={sortPath(5, 9.5, 20, 25)} />
      <text x="15" y={20.5 + 18 * size * drop} fontSize={18 * size} textAnchor="middle">
        {letter}
      </text>
    </svg>
  );
}
