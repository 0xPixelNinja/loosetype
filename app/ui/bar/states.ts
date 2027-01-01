import type { DictationId, BarState as Now } from "../generated/bindings";

type Hint = { kind: "no_sound"; microphone: string } | { kind: "time_almost_up" };
export type BarState =
  | Exclude<Now, { kind: "listening" }>
  | (Extract<Now, { kind: "listening" }> & { hint?: Hint | null })
  | { kind: "cancelled"; id: DictationId }
  | { kind: "busy" };
