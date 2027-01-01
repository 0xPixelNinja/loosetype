import "./logo.css";
import { sortPath } from "./sort";

/** The mark with the name. */
export function Logo() {
  return (
    <span className="k-logo" dir="ltr">
      <svg viewBox="0 0 38 28" aria-hidden="true">
        <path className="k-logo-loose" d={sortPath(3, 4, 19, 20)} />
        <path className="k-logo-set" d={sortPath(17, 4, 19, 22)} />
      </svg>
      Loosetype
    </span>
  );
}
