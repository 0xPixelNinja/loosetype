import { expect, test } from "vitest";
import type { AppEvent, BarState } from "../generated/bindings";
import { createFake, type Scene } from "./fake";

async function dictate(scene: Scene): Promise<BarState[]> {
  const api = createFake({ scene, pace: 0 });
  const seen: BarState[] = [];
  const idle = new Promise<void>((resolve) => {
    api.listen((event: AppEvent) => {
      if (event.kind !== "bar") return;
      seen.push(event.state);
      if (event.state.kind === "idle") resolve();
    });
  });
  await api.startDictation(false);
  await api.stopDictation();
  await idle;
  return seen;
}

test.each([
  ["normal", ["listening", "working", "typed", "idle"]],
  ["window_changed", ["listening", "working", "copied", "idle"]],
  ["engine_crash", ["listening", "working", "failed", "idle"]],
  ["password_field", ["password_field", "idle"]],
] as const)("%s", async (scene, kinds) => {
  expect((await dictate(scene)).map((state) => state.kind)).toEqual(kinds);
});

test("a cancelled dictation leaves nothing", async () => {
  const api = createFake({ scene: "empty", pace: 0 });
  await api.startDictation(false);
  await api.cancelDictation();
  await api.stopDictation();
  await new Promise((resolve) => setTimeout(resolve, 20));
  const page = await api.history({ search: "", before: null, limit: 10 });
  expect(page).toEqual({ status: "ok", data: { items: [], has_more: false } });
});
