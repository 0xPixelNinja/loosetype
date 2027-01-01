import "./progress.css";
import type { CSSProperties } from "react";
import { ProgressBar as AriaProgressBar } from "react-aria-components/ProgressBar";

export type ProgressProps = {
  label: string;
  /** 0 to 100, or `null` while nobody knows. */
  value: number | null;
  /** Shown under the line and read aloud. */
  text?: string;
};

export function Progress({ label, value, text }: ProgressProps) {
  return (
    <AriaProgressBar
      className="k-progress"
      aria-label={label}
      value={value ?? 0}
      isIndeterminate={value === null}
      {...(text ? { valueLabel: text } : {})}
    >
      <span className="k-progress-line">
        <i style={{ "--done": `${value ?? 0}%` } as CSSProperties} />
      </span>
      {text && <span className="k-progress-text">{text}</span>}
    </AriaProgressBar>
  );
}
