import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { afterEach, expect, test, vi } from "vitest";
import { ApiProvider } from "../api";
import { createFake } from "../api/fake";
import type { Platform } from "../generated/bindings";
import { createI18n } from "../i18n";
import { Settings } from "./index";

afterEach(cleanup);

async function open(platform: Platform = "windows") {
  const api = createFake({ pace: 0, platform });
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n("en")}>
        <Settings />
      </I18nextProvider>
    </ApiProvider>,
  );
  const change = await screen.findByRole("button", { name: /^Change: Shortcut, now / });
  await userEvent.click(change);
  const dialog = await screen.findByRole("dialog", { name: "Shortcut" });
  const saved = async () => {
    const answer = await api.settings();
    return answer.status === "ok" ? answer.data : undefined;
  };
  return { api, change, dialog, saved };
}

const save = () => userEvent.click(screen.getByRole("button", { name: "Save" }));
const record = () => userEvent.click(screen.getByRole("button", { name: "Record a key" }));
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

test.each([
  ["windows", ["Ctrl + Win", "Right Ctrl", "F9"]],
  ["mac", ["Option+Space", "Right Command", "F5"]],
] satisfies [Platform, string[]][])("offers what %s suggests", async (platform, names) => {
  const { dialog } = await open(platform);
  const suggested = within(dialog).getByRole("radiogroup", { name: "Suggested keys" });
  expect(
    within(suggested)
      .getAllByRole("radio")
      .map((r) => r.textContent),
  ).toEqual(names);
});

test("says that two quick presses keep the recording going", async () => {
  await open();
  const hold = screen.getByRole("radio", { name: "Hold while you talk" });
  const more = screen.getByText("Tap twice to keep talking without holding.");
  expect(hold.getAttribute("aria-describedby")?.split(" ")).toContain(more.id);
});

test("saves a suggested key and how it is pressed, and gives the focus back", async () => {
  const { change, saved } = await open();
  await userEvent.click(screen.getByRole("radio", { name: "F9" }));
  await userEvent.click(screen.getByRole("radio", { name: "Press on, press off" }));
  await save();
  await closed();
  expect(await saved()).toMatchObject({
    shortcut: { modifiers: [], key: "F9" },
    press_mode: "toggle",
  });
  expect(document.activeElement).toBe(change);
});

test.each([
  ["a modifier alone", "[ShiftRight]", { modifiers: [], key: "ShiftRight" }],
  ["a key alone", "[F8]", { modifiers: [], key: "F8" }],
  [
    "a key with modifiers",
    "{Control>}{Shift>}[KeyD]{/Shift}{/Control}",
    { modifiers: ["ctrl", "shift"], key: "KeyD" },
  ],
])("records %s", async (_, keys, shortcut) => {
  const named = { ShiftRight: "Right Shift", F8: "F8", KeyD: "Ctrl+Shift+D" }[shortcut.key];
  const { saved } = await open();
  await record();
  screen.getByText("Modifiers alone work too. Escape stops.");
  await userEvent.keyboard(keys);
  screen.getByRole("button", { name: "Record a key" });
  expect(screen.getByRole("status").textContent).toBe(`New key: ${named}`);
  await save();
  await closed();
  expect((await saved())?.shortcut).toEqual(shortcut);
  screen.getByRole("button", { name: `Change: Shortcut, now ${named}` });
});

test("the shortcuts pause while a key is recorded", async () => {
  const { api } = await open();
  const pause = vi.spyOn(api, "pauseShortcuts");
  await record();
  expect(pause.mock.calls).toEqual([[true]]);
  await userEvent.keyboard("[F8]");
  expect(pause.mock.calls).toEqual([[true], [false]]);
  await record();
  await userEvent.keyboard("{Escape}{Escape}");
  await closed();
  expect(pause).toHaveBeenLastCalledWith(false);
});

test.each([
  ["Ctrl then Win", "[ControlLeft>][MetaLeft>][/MetaLeft][/ControlLeft]", ["ctrl", "meta"]],
  ["Win then Ctrl", "[MetaRight>][ControlRight>][/MetaRight][/ControlRight]", ["ctrl", "meta"]],
  ["Alt and Shift", "[ShiftLeft>][AltLeft][/ShiftLeft]", ["alt", "shift"]],
])("records two modifiers, %s", async (_, keys, modifiers) => {
  const { saved } = await open();
  await record();
  await userEvent.keyboard(keys);
  screen.getByRole("button", { name: "Record a key" });
  await save();
  await closed();
  expect((await saved())?.shortcut).toEqual({ modifiers, key: "" });
});

test.each([
  ["windows", "[ControlLeft>][ControlRight][/ControlLeft]"],
  ["windows", "[ControlLeft>][ShiftLeft>][AltLeft][/ShiftLeft][/ControlLeft]"],
  ["mac", "[ControlLeft>][ShiftLeft][/ControlLeft]"],
] satisfies [Platform, string][])("takes nothing on %s from %s", async (platform, keys) => {
  await open(platform);
  await record();
  await userEvent.keyboard(keys);
  screen.getByRole("button", { name: "Press your keys" });
});

test("Escape stops the recording and leaves the dialog open", async () => {
  const { saved } = await open();
  await record();
  await userEvent.keyboard("{Escape}");
  screen.getByRole("button", { name: "Record a key" });
  screen.getByRole("dialog");
  await userEvent.keyboard("{Escape}");
  await closed();
  expect((await saved())?.shortcut).toEqual({ modifiers: ["ctrl", "meta"], key: "" });
});

test.each([
  ["shortcut_taken", "Another program uses this key."],
  ["shortcut_unsupported", "This key is not supported."],
  ["permission_denied", "Needs full access."],
] as const)("keeps the dialog open on %s", async (code, text) => {
  const { api, saved } = await open();
  const change = vi
    .spyOn(api, "changeSetting")
    .mockImplementation(() => Promise.resolve({ status: "error", error: { code } }));
  await userEvent.click(screen.getByRole("radio", { name: "F9" }));
  await userEvent.click(screen.getByRole("radio", { name: "Press on, press off" }));
  await save();
  await screen.findByText(text);
  expect(change).toHaveBeenCalledOnce();
  expect((await saved())?.press_mode).toBe("hold");
});

const pressOutside = () => userEvent.click(document.querySelector(".k-dialog-back") as Element);

test("a press outside closes an untouched dialog", async () => {
  await open();
  await pressOutside();
  await closed();
});

test("a recorded key is not lost to a press outside", async () => {
  await open();
  await record();
  await userEvent.keyboard("[F8]");
  await pressOutside();
  screen.getByRole("dialog");
});

test.each([
  ["shortcut_taken", "Another program uses this key."],
  ["shortcut_unsupported", "This key is not supported."],
  ["internal", "The shortcut does not work."],
] as const)("the row says that the key does not work on %s, until it does", async (code, text) => {
  const api = createFake({ pace: 0 });
  api.shortcutProblem = () => Promise.resolve({ status: "ok", data: code });
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n("en")}>
        <Settings />
      </I18nextProvider>
    </ApiProvider>,
  );
  await screen.findByText(text);
  api.shortcutProblem = () => Promise.resolve({ status: "ok", data: null });
  await act(() => api.changeSetting({ name: "sounds", value: false }));
  await waitFor(() => expect(screen.queryByText(text)).toBeNull());
});

const mouse = (button: number, held: MouseEventInit = {}) => {
  const target = screen.getByRole("dialog");
  const pressed = fireEvent.mouseDown(target, { button, ...held });
  const released = fireEvent.mouseUp(target, { button, ...held });
  /* False when the webview was told to do nothing of its own, such as going back. */
  return [pressed, released];
};

test.each([
  ["the middle button", 1, {}, { modifiers: [], key: "MouseMiddle" }],
  ["the back button", 3, {}, { modifiers: [], key: "MouseBack" }],
  [
    "the forward button with modifiers",
    4,
    { ctrlKey: true, altKey: true, shiftKey: true, metaKey: true },
    { modifiers: ["ctrl", "alt", "shift", "meta"], key: "MouseForward" },
  ],
])("records %s and keeps the page where it is", async (_, button, held, shortcut) => {
  const { saved } = await open();
  await record();
  expect(mouse(button, held)).toEqual([false, false]);
  screen.getByRole("button", { name: "Record a key" });
  await save();
  await closed();
  expect((await saved())?.shortcut).toEqual(shortcut);
});

test("a held Windows key counts although the mouse event leaves it out", async () => {
  const { saved } = await open();
  await record();
  await userEvent.keyboard("[MetaLeft>]");
  mouse(3);
  await userEvent.keyboard("[/MetaLeft]");
  await save();
  await closed();
  expect((await saved())?.shortcut).toEqual({ modifiers: ["meta"], key: "MouseBack" });
});

test("the left and right buttons go on clicking while recording", async () => {
  await open();
  await record();
  expect(mouse(0)).toEqual([true, true]);
  expect(mouse(2)).toEqual([true, true]);
  screen.getByRole("button", { name: "Press your keys" });
  await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await closed();
});

test("records a mouse button on the Mac", async () => {
  const { saved } = await open("mac");
  await record();
  expect(mouse(3)).toEqual([false, false]);
  await save();
  await closed();
  expect((await saved())?.shortcut).toEqual({ modifiers: [], key: "MouseBack" });
});

test("records no mouse button on linux", async () => {
  await open("linux");
  await record();
  expect(mouse(3)).toEqual([true, true]);
  screen.getByRole("button", { name: "Press your keys" });
});

test("records the Copilot key", async () => {
  const { dialog, saved } = await open();
  await record();
  await userEvent.keyboard("[MetaLeft>][ShiftLeft>][F23][/ShiftLeft][/MetaLeft]");
  within(dialog).getByText("Copilot key");
  await save();
  await closed();
  expect((await saved())?.shortcut).toEqual({ modifiers: ["shift", "meta"], key: "F23" });
});

test("the row says when access for a single key is gone", async () => {
  const api = createFake({ pace: 0, platform: "mac", scene: "no_access" });
  await api.changeSetting({ name: "shortcut", value: { modifiers: [], key: "MetaRight" } });
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n("en")}>
        <Settings />
      </I18nextProvider>
    </ApiProvider>,
  );
  await screen.findByText("Needs full access.");
  await act(() => api.requestPermission("send_paste"));
  await waitFor(() => expect(screen.queryByText("Needs full access.")).toBeNull());
});
