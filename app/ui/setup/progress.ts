import type {
  Capability,
  ErrorCode,
  PackId,
  PackView,
  PermissionStatus,
} from "../generated/bindings";
import type { Ready } from "./data";

export type StepId = "languages" | "microphone" | "access" | "try";

export const primary = (tag: string) => tag.split("-")[0] ?? tag;

export const speaks = ({ pack }: PackView, language: string) =>
  pack.kind === "speech" && pack.languages.map(primary).includes(primary(language));

/** An installed pack counts before one on its way, and that one before one not asked for. */
function rank({ status }: PackView) {
  if (status.kind === "installed") return 3;
  if (status.kind === "available") return 0;
  return status.kind === "stopped" ? 1 : 2;
}

function packFor(language: string, packs: readonly PackView[]) {
  return packs
    .filter((view) => speaks(view, language))
    .sort((a, b) => rank(b) - rank(a) || Number(b.recommended) - Number(a.recommended))[0];
}

function share({ status }: PackView) {
  if (status.kind === "downloading") return status.done_bytes / status.total_bytes;
  if (status.kind === "stopped") return status.percent / 100;
  return status.kind === "installed" || status.kind === "checking" ? 1 : 0;
}

export type Download = {
  /** Something of it was asked for, so the practice has a language to wait for. */
  isStarted: boolean;
  /** 0 to 100. */
  percent: number;
} & (
  | { kind: "none" | "running" | "done" }
  | { kind: "stopped"; code: ErrorCode; ids: PackId[]; retrying: boolean }
);

const needed = (languages: readonly string[], packs: readonly PackView[]) =>
  languages.flatMap((language) => packFor(language, packs) ?? []);

/** How much of the packs that these languages need is on this computer. */
export const downloadOf = (languages: readonly string[], packs: readonly PackView[]) =>
  progressOf(needed(languages, packs));

/** The same over everything that was asked for, a larger pack included. */
export const askedFor = (languages: readonly string[], packs: readonly PackView[]) =>
  progressOf([
    ...needed(languages, packs),
    ...packs.filter(
      (view) =>
        view.status.kind !== "available" && languages.some((language) => speaks(view, language)),
    ),
  ]);

function progressOf(views: readonly PackView[]): Download {
  const chosen = [...new Set(views)];
  const total = chosen.reduce((sum, view) => sum + view.download_bytes, 0);
  const here = chosen.reduce((sum, view) => sum + view.download_bytes * share(view), 0);
  const shared = {
    isStarted: chosen.some(({ status }) => status.kind !== "available"),
    percent: total > 0 ? Math.floor((100 * here) / total) : 0,
  };
  const stopped = chosen.flatMap(({ pack, status }) =>
    status.kind === "stopped"
      ? [{ id: pack.id, code: status.code, retrying: status.retrying }]
      : [],
  );
  /* One that needs the user says more than one that goes on by itself. */
  const first = stopped.find(({ retrying }) => !retrying) ?? stopped[0];
  if (first) {
    const ids = stopped.map(({ id }) => id);
    return { ...shared, kind: "stopped", code: first.code, ids, retrying: first.retrying };
  }
  if (chosen.some((view) => rank(view) === 2)) return { ...shared, kind: "running" };
  const isDone = chosen.length > 0 && chosen.every(({ status }) => status.kind === "installed");
  return { ...shared, kind: isDone ? "done" : "none" };
}

export const grantOf = (permissions: readonly PermissionStatus[], wanted: Capability) =>
  permissions.find(({ capability }) => capability === wanted)?.grant.kind ?? "unknown";

export function facts({ settings, platform, packs, permissions, microphones }: Ready) {
  return {
    languages: downloadOf(settings.dictation_languages, packs).isStarted,
    microphone: grantOf(permissions, "microphone") === "granted" && microphones.length > 0,
    access: platform !== "mac" || grantOf(permissions, "send_paste") === "granted",
  };
}

export const stepsOf = (platform: Ready["platform"]): StepId[] =>
  platform === "mac"
    ? ["languages", "microphone", "access", "try"]
    : ["languages", "microphone", "try"];

/**
 * Where to go on after the app was closed. Choosing to paste by hand is not stored, so without
 * access the Mac asks once more, where the same choice leads on.
 */
export function resume(ready: Ready): StepId {
  const met = facts(ready);
  if (!met.languages) return "languages";
  if (!met.microphone) return "microphone";
  return met.access ? "try" : "access";
}
