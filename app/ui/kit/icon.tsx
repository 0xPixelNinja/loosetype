import "./icon.css";

const PATHS = {
  history: "M3.5 4v4h4M4 8a7 7 0 1 1-1 4M10 6.5v4l3 2",
  dictionary: "M4 3h12v14H4zM7.5 3v14M10.5 7h3M10.5 10h3",
  languages:
    "M2.5 5h8M6.5 3v2M9 5c-.6 3.2-3 5.6-6 7M4.5 7.5c1 2 2.6 3.4 4.5 4.3M10 17l3.8-9 3.8 9M11.3 14h5",
  settings: "M3 6h6M14 6h3M3 14h3M11 14h6M9.5 3.5h4v5h-4zM6.5 11.5h4v5h-4z",
  help: "M5.5 7V3.5h9V9H10v2.5M10 16v.5",
  search: "M9 3.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM13 13l4 4",
  play: "M6 3.5v13l10-6.5z",
  pause: "M5 4h3.5v12H5zM11.5 4H15v12h-3.5z",
  copy: "M7 7h10v10H7zM13 4V3H3v10h1",
  trash: "M3.5 5.5h13M7.5 5V3h5v2M5 5.5l1 11.5h8l1-11.5",
  plus: "M10 4v12M4 10h12",
  minus: "M4 10h12",
  check: "M4 10.5l4 4 8-9",
  close: "M5 5l10 10M15 5L5 15",
  minimize: "M4 10h12",
  maximize: "M4.5 4.5h11v11h-11z",
  restore: "M4 7h9v9H4zM7 7V4h9v9h-3",
  download: "M10 3v9M6 8.5l4 4 4-4M4 16.5h12",
  screen: "M2.5 3.5h15v10h-15zM7 17h6M10 13.5V17",
  back: "M12.5 4.5L7 10l5.5 5.5",
  next: "M7.5 4.5L13 10l-5.5 5.5",
  down: "M4.5 7.5L10 13l5.5-5.5",
  more: "M2.5 8.5h3v3h-3zM8.5 8.5h3v3h-3zM14.5 8.5h3v3h-3z",
  edit: "M4 16l.8-3.8L13.5 3.5l3 3-8.7 8.7z",
} as const;

export type IconName = keyof typeof PATHS;

export const iconNames = Object.keys(PATHS) as IconName[];

const SOLID = new Set<IconName>(["play", "pause", "more"]);
const MIRRORED = new Set<IconName>(["back", "next"]);

/** Decoration only. The control around it carries the name. */
export function Icon({ name }: { name: IconName }) {
  return (
    <svg
      className={`k-icon${MIRRORED.has(name) ? " k-mirror" : ""}`}
      viewBox="0 0 20 20"
      aria-hidden="true"
      data-solid={SOLID.has(name) || undefined}
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
