import "./block.css";
import { type CSSProperties, useId } from "react";
import { fitLetter, letterOf, sortPath } from "./sort";

export type LetterBlockProps = {
  letter: string;
  /** Upside down: nothing can be heard. */
  isDown?: boolean;
  /** 0 to 100. The letter gets bolder as it grows. */
  level?: number;
};

/** One large letter. Decoration only: say the same in words. */
export function LetterBlock({ letter, isDown, level = 40 }: LetterBlockProps) {
  const { size } = fitLetter(letter);
  return (
    <div
      className="k-letter k-nick"
      data-down={isDown || undefined}
      data-tall={size < 0.9 || undefined}
      style={{ "--w": 200 + 5 * level } as CSSProperties}
      aria-hidden="true"
    >
      {letter}
    </div>
  );
}

/** How much of a language is on this computer. */
export type LanguageFill = "empty" | "stopped" | "full" | number;

export type LanguageBlockProps = {
  /** `null` draws the empty slot. */
  language: string | null;
  fill: LanguageFill;
  large?: boolean;
};

const SMALL = { frame: sortPath(2, 2, 38, 38), body: sortPath(1, 1, 40, 40), letter: 28, line: 2 };
const LARGE = {
  frame: "M.2 .2h41.6v41.6h-31.3v-3.2h-5.04v3.2h-5.26z",
  body: "M0 0h42v42h-31.5v-3.15h-5.04v3.15h-5.46z",
  letter: 35,
  line: 0.4,
};

/** A language as a block that fills while it downloads. Decoration only. */
export function LanguageBlock({ language, fill, large }: LanguageBlockProps) {
  const id = useId();
  const { frame, body, letter, line } = large ? LARGE : SMALL;
  const percent = fill === "full" ? 100 : typeof fill === "number" ? fill : 0;
  const mark = language && (large || fill === "full" || fill === "empty") ? letterOf(language) : "";
  const { size, drop } = fitLetter(mark);
  const font = letter * size;
  const text = (className: string, clip?: string) => (
    <text
      className={className}
      x="21"
      y={(large ? 21.6 : 20.5) + font * drop}
      fontSize={font}
      textAnchor="middle"
      clipPath={clip}
    >
      {mark}
    </text>
  );
  const top = 42 - (42 * percent) / 100;
  return (
    <svg
      className={`k-language${large ? " k-language-large" : ""}`}
      viewBox="0 0 42 42"
      aria-hidden="true"
    >
      <clipPath id={id}>
        <rect y={top} width="42" height={42 - top} />
      </clipPath>
      {percent < 100 && <path className="k-mirror k-language-frame" strokeWidth={line} d={frame} />}
      {percent < 100 && text("k-language-letter")}
      <g clipPath={`url(#${id})`}>
        <path className="k-mirror k-language-body" d={body} />
        {text("k-language-letter k-language-on")}
      </g>
    </svg>
  );
}

/** The empty slot, or a block that fell upside down. */
export function Mark({ kind }: { kind: "slot" | "down" }) {
  return (
    <svg className="k-mark" viewBox="0 0 34 34" aria-hidden="true">
      {kind === "slot" ? (
        <path className="k-mirror k-mark-slot" d={sortPath(3, 3, 28, 28)} />
      ) : (
        <g transform="rotate(180 17 17)">
          <path className="k-mirror k-mark-body" d={sortPath(2, 2, 30, 30)} />
          <text x="17" y="26" fontSize="25" textAnchor="middle">
            a
          </text>
        </g>
      )}
    </svg>
  );
}
