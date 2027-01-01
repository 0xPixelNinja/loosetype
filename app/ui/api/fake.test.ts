import { expect, test, vi } from "vitest";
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
  ["busy", ["busy", "idle"]],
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

test("a long recording can be brought back after a cancel", async () => {
  vi.useFakeTimers();
  const api = createFake({ scene: "empty" });
  const count = async () => {
    const page = await api.history({ search: "", before: null, limit: 10 });
    return page.status === "ok" ? page.data.items.length : undefined;
  };
  await api.startDictation(false);
  vi.advanceTimersByTime(1_000);
  await api.cancelDictation();
  const bar = await api.barState();
  if (bar.status !== "ok" || bar.data.kind !== "cancelled") throw new Error("not cancelled");
  expect(await count()).toBe(0);
  await api.undoCancel(bar.data.id);
  expect(await api.barState()).toMatchObject({ data: { kind: "copied", reason: "requested" } });
  expect(await count()).toBe(1);
  vi.useRealTimers();
});

test("a fourth recording is refused while three wait", async () => {
  const api = createFake();
  for (let i = 0; i < 3; i += 1) {
    await api.startDictation(false);
    await api.stopDictation();
  }
  expect(await api.startDictation(false)).toMatchObject({ error: { code: "busy" } });
  expect(await api.barState()).toMatchObject({ data: { kind: "busy" } });
  await api.cancelDictation();
});

test("the language when the recording ends is the one used", async () => {
  vi.useFakeTimers();
  const api = createFake({ scene: "empty" });
  await api.startDictation(false);
  await api.changeSetting({ name: "dictation_languages", value: ["de"] });
  expect(await api.barState()).toMatchObject({ data: { kind: "listening", language: "de" } });
  await api.stopDictation();
  await api.changeSetting({ name: "dictation_languages", value: ["en"] });
  vi.advanceTimersByTime(950);
  const page = await api.history({ search: "", before: null, limit: 10 });
  expect(page).toMatchObject({ data: { items: [{ language: "de" }] } });
  vi.useRealTimers();
});

test("the last text can be copied even when nothing is kept", async () => {
  vi.useFakeTimers();
  const api = createFake({ scene: "empty", settings: { retention_days: 0 } });
  expect(await api.copyLast()).toMatchObject({ error: { code: "not_found" } });
  await api.startDictation(false);
  await api.stopDictation();
  vi.advanceTimersByTime(950);
  expect(await api.history({ search: "", before: null, limit: 1 })).toMatchObject({
    data: { items: [] },
  });
  expect(await api.copyLast()).toMatchObject({ status: "ok" });
  expect(await api.barState()).toMatchObject({ data: { kind: "copied", reason: "requested" } });
  await api.deleteHistory();
  expect(await api.copyLast()).toMatchObject({ error: { code: "not_found" } });
  vi.useRealTimers();
});

test("an update is downloaded, and installed only when no dictation runs", async () => {
  vi.useFakeTimers();
  const api = createFake({ scene: "update" });
  expect(await api.checkForUpdate()).toMatchObject({ data: { kind: "downloading" } });
  vi.advanceTimersByTime(2_000);
  expect(await api.updateState()).toMatchObject({ data: { kind: "ready" } });
  await api.startDictation(false);
  expect(await api.restartToUpdate()).toMatchObject({ error: { code: "busy" } });
  await api.cancelDictation();
  expect(await api.restartToUpdate()).toMatchObject({ status: "ok" });
  vi.useRealTimers();
});
