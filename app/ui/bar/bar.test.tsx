import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { type Api, ApiProvider } from "../api";
import { createFake } from "../api/fake";
import type { AppEvent, BarState, Settings } from "../generated/bindings";
import { createI18n, direction, LONG, languages } from "../i18n";
import { Bar } from "./bar";
import { states } from "./gallery/states";

const WIDE = 200.4;

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({ matches: false }));
  Element.prototype.animate = vi.fn(() => ({ cancel: vi.fn() }) as unknown as Animation);
  Element.prototype.setPointerCapture = vi.fn();
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const isLine = this.querySelector(".line") !== null || this.closest(".line") !== null;
    return new DOMRect(0, 0, isLine ? WIDE : 48, isLine ? 48 : 32);
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

async function open(settings: Partial<Settings> = {}, language = "en") {
  const fake = createFake({ pace: 0, settings });
  const listeners = new Set<(event: AppEvent) => void>();
  const calls: string[] = [];
  let letGo = () => {};
  const note =
    (name: string) =>
    (...args: unknown[]) => {
      calls.push([name, ...args.map((arg) => JSON.stringify(arg))].join(" "));
      return Promise.resolve({ status: "ok" as const, data: null });
    };
  const api: Api = {
    ...fake,
    listen(handler) {
      listeners.add(handler);
      const stop = fake.listen(handler);
      return () => {
        listeners.delete(handler);
        stop();
      };
    },
    placeBar: note("place"),
    startDictation: note("start"),
    keepListening: note("keep"),
    stopDictation: note("stop"),
    cancelDictation: note("cancel"),
    undoCancel: note("undo"),
    useOriginal: note("original"),
    openScreen: note("open"),
    openPermissionSettings: note("allow"),
    openBarMenu: note("menu"),
    dragBar() {
      calls.push("drag");
      return new Promise((resolve) => {
        letGo = () => resolve({ status: "ok", data: null });
      });
    },
    downloadPack: note("download"),
    changeSetting(change) {
      calls.push(`set ${change.name} ${JSON.stringify(change.value)}`);
      return fake.changeSetting(change);
    },
  };
  document.documentElement.lang = language;
  document.documentElement.dir = direction(language);
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Bar />
      </I18nextProvider>
    </ApiProvider>,
  );
  const talk = await vi.waitFor(() => {
    const button = document.querySelector<HTMLElement>(".talk");
    if (!button) throw new Error("not drawn yet");
    return button;
  });
  const show = (state: BarState) =>
    act(() => {
      for (const listener of listeners) listener({ kind: "bar", state });
    });
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  await wait(400);
  const drop = () => act(async () => letGo());
  return { calls, talk, show, wait, listeners, drop };
}

const listening: BarState = { kind: "listening", language: "en", press_to_stop: false };
const mouse = { pointerId: 1, button: 0, screenX: 500, screenY: 780 };

test.each([...languages, LONG])("every state is readable in %s", async (language) => {
  const { show, wait } = await open({ dictation_languages: ["en", "ar"] }, language);
  for (const state of states) {
    show(state);
    await wait(0);
    expect(screen.getByRole("status").textContent, state.kind).not.toBe("");
    const { violations } = await axe.run(document.body, {
      rules: { region: { enabled: false } },
    });
    expect(
      violations.map((v) => v.id),
      state.kind,
    ).toEqual([]);
  }
});

test("holding talks until the release", async () => {
  const { calls, talk, show, wait } = await open();
  calls.length = 0;
  fireEvent.pointerDown(talk, mouse);
  show(listening);
  await wait(500);
  fireEvent.pointerUp(talk, mouse);
  fireEvent.lostPointerCapture(talk, mouse);
  await wait(0);
  expect(calls.filter((call) => !call.startsWith("place"))).toEqual(["start false", "stop"]);
});

test("a short press goes on until the next press", async () => {
  const { calls, talk, show, wait } = await open();
  fireEvent.pointerDown(talk, mouse);
  fireEvent.pointerUp(talk, mouse);
  fireEvent.lostPointerCapture(talk, mouse);
  show({ ...listening, press_to_stop: true });
  await wait(1_000);
  fireEvent.pointerDown(talk, mouse);
  fireEvent.pointerUp(talk, mouse);
  await wait(0);
  expect(calls.filter((call) => !call.startsWith("place"))).toEqual([
    "start false",
    "keep",
    "stop",
  ]);
});

test("one that goes on without the key always says how to stop", async () => {
  const typed: BarState = { kind: "typed", id: "1", can_use_original: false };
  const goesOn: BarState = { ...listening, press_to_stop: true };
  const shown = () => document.querySelector(".line")?.textContent;
  const { show } = await open();
  show(typed);
  show(listening);
  expect(shown()).not.toContain("Let go to type");
  show(goesOn);
  expect(shown()).toContain("Press again to type");
  cleanup();

  const toggled = await open({ press_mode: "toggle" });
  toggled.show(typed);
  toggled.show(goesOn);
  expect(shown()).not.toContain("Press again to type");
});

test("with press to stop, a long press does not stop", async () => {
  const { calls, talk, wait } = await open({ press_mode: "toggle" });
  fireEvent.pointerDown(talk, mouse);
  await wait(900);
  fireEvent.pointerUp(talk, mouse);
  await wait(0);
  expect(calls.filter((call) => !call.startsWith("place"))).toEqual(["start true"]);
});

test("a new dictation can start while the last one is worked on", async () => {
  const { calls, talk, show, wait } = await open();
  show({ kind: "working" });
  fireEvent.pointerDown(talk, mouse);
  await wait(0);
  expect(calls).toContain("start false");
});

test("losing the pointer and pressing Escape cancel", async () => {
  const { calls, talk, show, wait } = await open();
  fireEvent.pointerDown(talk, mouse);
  show(listening);
  fireEvent.lostPointerCapture(talk, mouse);
  await wait(0);
  expect(calls.at(-1)).toBe("cancel");
  calls.length = 0;
  fireEvent.keyDown(document.body, { key: "Escape" });
  await wait(0);
  expect(calls).toEqual(["cancel"]);
  show({ kind: "idle" });
  calls.length = 0;
  fireEvent.keyDown(document.body, { key: "Escape" });
  await wait(0);
  expect(calls).not.toContain("cancel");
});

test("the keyboard holds and a lost focus cancels", async () => {
  const { calls, talk, wait } = await open();
  talk.focus();
  fireEvent.keyDown(talk, { key: " " });
  fireEvent.keyDown(talk, { key: " ", repeat: true });
  await wait(500);
  fireEvent.keyUp(talk, { key: " " });
  fireEvent.keyDown(talk, { key: "Enter" });
  act(() => talk.blur());
  await wait(0);
  expect(said(calls)).toEqual(["start false", "stop", "start false", "cancel"]);
});

const said = (calls: string[]) => calls.filter((call) => !call.startsWith("place"));
const pulled = () => document.querySelector(".host")?.classList.contains("pulled");

test("a press that moves a few pixels is still a click", async () => {
  const { calls, talk, wait } = await open();
  calls.length = 0;
  fireEvent.pointerDown(talk, mouse);
  fireEvent.pointerMove(talk, { ...mouse, screenX: 503, screenY: 784 });
  fireEvent.pointerUp(talk, { ...mouse, screenX: 503, screenY: 784 });
  await wait(0);
  expect(said(calls)).toEqual(["start false", "keep"]);
});

test("dragging picks the bar up and takes back what the press started", async () => {
  const { calls, talk, wait, drop } = await open();
  calls.length = 0;
  fireEvent.pointerDown(talk, mouse);
  fireEvent.pointerMove(talk, { ...mouse, screenX: 506 });
  fireEvent.pointerMove(talk, { ...mouse, screenX: 100, screenY: 50 });
  await wait(0);
  expect(said(calls)).toEqual(["drag", "start false", "cancel"]);
  expect(pulled()).toBe(true);
  fireEvent.pointerUp(talk, mouse);
  fireEvent.lostPointerCapture(talk, mouse);
  await drop();
  await wait(500);
  expect(said(calls)).toEqual(["drag", "start false", "cancel"]);
  expect(pulled()).toBe(false);
});

test("a running dictation goes on while the bar is dragged", async () => {
  const { calls, talk, show, wait, drop } = await open();
  show({ ...listening, press_to_stop: true });
  await wait(400);
  calls.length = 0;
  fireEvent.pointerDown(talk, mouse);
  fireEvent.pointerMove(talk, { ...mouse, screenX: 300 });
  fireEvent.pointerUp(talk, mouse);
  fireEvent.lostPointerCapture(talk, mouse);
  await drop();
  await wait(0);
  expect(said(calls)).toEqual(["drag"]);
});

test("a click on a running dictation stops it when the button goes up", async () => {
  const { calls, talk, show, wait } = await open();
  show({ ...listening, press_to_stop: true });
  await wait(400);
  calls.length = 0;
  fireEvent.pointerDown(talk, mouse);
  await wait(0);
  expect(said(calls)).toEqual([]);
  fireEvent.pointerUp(talk, mouse);
  await wait(0);
  expect(said(calls)).toEqual(["stop"]);
});

test("the next press works after the app put the bar back under a held pointer", async () => {
  const { calls, talk, wait, drop } = await open();
  fireEvent.pointerDown(talk, mouse);
  fireEvent.pointerMove(talk, { ...mouse, screenX: 100 });
  await wait(0);
  await drop();
  calls.length = 0;
  fireEvent.pointerUp(talk, mouse);
  await wait(0);
  expect(said(calls)).toEqual([]);
  fireEvent.pointerDown(talk, mouse);
  await wait(0);
  expect(said(calls)).toEqual(["start false"]);
});

test("the window grows before a movement and shrinks after it", async () => {
  const { calls, show, wait } = await open();
  const placed = () =>
    calls.filter((c) => c.startsWith("place")).map((c) => JSON.parse(c.slice(6)).width);
  expect(placed()).toEqual([48]);
  show(listening);
  expect(placed()).toEqual([48, 201]);
  show({ kind: "idle" });
  expect(placed()).toEqual([48, 201]);
  await wait(400);
  expect(placed()).toEqual([48, 201, 48]);
  await wait(5_000);
  expect(placed()).toHaveLength(3);
});

test("a hidden idle bar takes no room and comes back to talk", async () => {
  const { calls, show } = await open({ hide_idle_bar: true });
  expect(calls).toEqual(['place {"spot":"bottom_center","width":0,"height":0}']);
  show(listening);
  expect(calls.at(-1)).toContain('"width":201');
});

test("the letter follows the voice without drawing anything again", async () => {
  const { show, listeners } = await open();
  show(listening);
  const line = document.querySelector(".line");
  act(() => {
    for (const listener of listeners) listener({ kind: "level", percent: 80 });
  });
  const host = document.querySelector<HTMLElement>(".host");
  expect(host?.style.getPropertyValue("--w")).toBe("600");
  expect(document.querySelector(".line")).toBe(line);
});

test("lines are long until the first result and small after it", async () => {
  const { show } = await open();
  show(listening);
  expect(document.querySelector(".line.small")).toBeNull();
  show({ kind: "typed", id: "a", can_use_original: true });
  expect(screen.getByRole("button", { name: "Use original" })).toBeTruthy();
  show(listening);
  expect(document.querySelector(".line.small")).not.toBeNull();
  expect(screen.getByRole("status").textContent).toBe("Listening. English. Let go to type");
});

test.each([
  [{ kind: "typed", id: "a", can_use_original: true }, "Use original", 'original "a"'],
  [{ kind: "cancelled", id: "a" }, "Undo", 'undo "a"'],
  [
    { ...listening, hint: { kind: "no_sound", microphone: "USB headset" } },
    "Choose",
    'open "settings"',
  ],
  [{ kind: "hint", hint: "hold_to_talk" }, "Use one press", 'set press_mode "toggle"'],
  [
    { ...listening, press_to_stop: true, hint: { kind: "help", hint: "still_listening" } },
    "Hold instead",
    'set press_mode "hold"',
  ],
  [{ kind: "no_microphone" }, "Choose", 'open "settings"'],
  [{ kind: "failed", id: null, code: "microphone_denied" }, "Settings", 'allow "microphone"'],
  [{ kind: "failed", id: null, code: "microphone_busy" }, "Choose", 'open "settings"'],
  [{ kind: "language_missing", language: "ja" }, "Download", 'download "example-ja"'],
  [{ kind: "language_missing", language: "xx" }, "Download", 'open "packs"'],
  [{ kind: "failed", id: "a", code: "engine_crashed" }, "Open", 'open "history"'],
] as [BarState, string, string][])("%o offers %s", async (state, name, call) => {
  const { calls, show, wait } = await open();
  show(state);
  await userEvent.click(screen.getByRole("button", { name }), {
    advanceTimers: vi.advanceTimersByTime,
  });
  await wait(0);
  expect(calls).toContain(call);
  expect(calls).not.toContain("start false");
});

test("only a blocked microphone is called blocked", async () => {
  const { show } = await open();
  const said = () => screen.getByRole("status").textContent;
  show({ kind: "failed", id: null, code: "microphone_denied" });
  expect(said()).toBe("Microphone access is off");
  show({ kind: "failed", id: null, code: "no_speech" });
  expect(said()).toBe("No speech heard. Try again");
});

test("a line has at most five words and one button", async () => {
  const { show } = await open();
  for (const state of states) {
    show(state);
    const say = [...(document.querySelector(".say")?.children ?? [])];
    const words = say.flatMap((part) => (part.textContent ?? "").split(" "));
    expect(words.length, words.join(" ")).toBeLessThanOrEqual(5);
    expect(document.querySelectorAll(".do").length, state.kind).toBeLessThanOrEqual(1);
  }
});

test.each([
  ["a right click", { button: 2 }],
  ["Ctrl and a click", { button: 0, ctrlKey: true }],
])("%s opens the menu of the bar and not the one of the browser", async (_, how) => {
  const { calls, talk, wait } = await open();
  fireEvent.pointerDown(talk, { ...mouse, ...how });
  expect(fireEvent.contextMenu(talk, how)).toBe(false);
  await wait(0);
  expect(calls.filter((call) => !call.startsWith("place"))).toEqual(["menu"]);
});

test("a long touch talks and opens no menu", async () => {
  const { calls, talk, wait } = await open();
  fireEvent.pointerDown(talk, mouse);
  expect(fireEvent.contextMenu(talk)).toBe(false);
  await wait(0);
  expect(calls.filter((call) => !call.startsWith("place"))).toEqual(["start false"]);
});

test("one press goes on in the next language", async () => {
  const { calls, show, wait } = await open({ dictation_languages: ["en", "de", "ar"] });
  show(listening);
  fireEvent.click(screen.getByRole("button", { name: "Switch to German" }));
  await wait(0);
  expect(calls).toContain('set dictation_languages ["de","en","ar"]');
});

test("no language is offered to a person with one", async () => {
  const { show } = await open();
  show(listening);
  expect(screen.queryByRole("button", { name: /Switch/ })).toBeNull();
});

test("no language is offered under a pointer that holds the bar", async () => {
  const { talk, show, wait } = await open({ dictation_languages: ["en", "de"] });
  fireEvent.pointerDown(talk, mouse);
  show(listening);
  await wait(400);
  expect(screen.queryByRole("button", { name: /Switch/ })).toBeNull();
  fireEvent.pointerUp(talk, mouse);
  expect(screen.getByRole("button", { name: /Switch/ })).toBeTruthy();
});

test.each([
  ["window_changed", "Window changed", "Window changed. Copied. Paste with Ctrl+V"],
  ["no_access", "Copied", "Copied. Paste with Ctrl+V"],
  ["unconfirmed", "Copied", "Copied. Paste with Ctrl+V"],
] as const)("after %s the bar says %s", async (reason, title, heard) => {
  const { show } = await open();
  show({ kind: "copied", id: "a", reason });
  expect(document.querySelector(".say b")?.textContent).toBe(title);
  expect(screen.getByRole("status").textContent).toBe(heard);
});

test("no sound names the microphone that is open", async () => {
  const { show } = await open();
  show({ ...listening, hint: { kind: "no_sound", microphone: "USB headset" } });
  expect(screen.getByRole("status").textContent).toBe("No sound. English. USB headset");
});

test("the next language is shown in the recording that goes on", async () => {
  const api = createFake({ pace: 0, settings: { dictation_languages: ["en", "de"] } });
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n("en")}>
        <Bar />
      </I18nextProvider>
    </ApiProvider>,
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(10);
    await api.startDictation(true);
  });
  fireEvent.click(screen.getByRole("button", { name: "Switch to German" }));
  await act(() => vi.advanceTimersByTimeAsync(10));
  expect(screen.getByRole("button", { name: "Switch to English" })).toBeTruthy();
});

test("a hint names the key and is switched off once it is taken up", async () => {
  const shortcut: Settings["shortcut"] = { modifiers: [], key: "MouseBack" };
  const { calls, show, wait } = await open({ shortcut });
  const heard = () => screen.getByRole("status").textContent;
  show({ kind: "hint", hint: "hold_to_talk" });
  expect(heard()).toBe("Hold while you talk: Back mouse button");
  fireEvent.click(screen.getByRole("button", { name: "Use one press" }));
  await wait(0);
  expect(calls.slice(-2)).toEqual(['set press_mode "toggle"', "set key_hints false"]);
  show({ kind: "hint", hint: "now_press" });
  expect(heard()).toBe("Press, talk, press again: Back mouse button");
  expect(document.querySelector(".do")).toBeNull();
});
