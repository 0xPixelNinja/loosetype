import type { Dictation, ErrorCode } from "../generated/bindings";

const DAY = 86_400_000;
/** Days left are on the page only this close to the end. */
const LAST_DAYS = 3;

/** What was typed, or nothing when there are no words. */
export function textOf({ cleaned, original }: Dictation): string | undefined {
  return (cleaned ?? original)?.trim() || undefined;
}

export function daysLeft({ expires_at }: Dictation, now = Date.now()) {
  const days = Math.max(1, Math.ceil((expires_at - now) / DAY));
  return { days, isSoon: days <= LAST_DAYS };
}

/** Why there are no words. */
export function noTextTitle({ state, error }: Dictation) {
  if (state === "recorded" || state === "transcribed") return "title_waiting" as const;
  return error ? errorTitle(error) : ("title_no_words" as const);
}

function errorTitle(code: ErrorCode) {
  if (code === "no_speech") return "title_no_words" as const;
  if (code === "microphone_lost") return "title_microphone" as const;
  if (code === "disk_full") return "title_disk" as const;
  return "title_not_heard" as const;
}

/** What is wrong with a dictation that has words. */
export function problemOf({ error, delivery }: Dictation) {
  const stopped = error === "microphone_lost" || error === "disk_full";
  if (stopped)
    return { title: errorTitle(error), stopped, microphone: error === "microphone_lost" };
  if (error || delivery?.kind === "failed") {
    return { title: "title_not_typed" as const, stopped, microphone: false };
  }
  return undefined;
}
