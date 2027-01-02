import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { beforeEach, expect, test, vi } from "vitest";
import { ApiProvider } from "../api";
import { createFake, type Scene } from "../api/fake";
import type { ErrorCode, Settings } from "../generated/bindings";
import { createI18n, LONG, languages } from "../i18n";
import { Button, SettingRow } from "../kit";
import { Main } from "./main";

vi.mock("../settings", () => ({
  Settings: () => (
    <>
      <h1>Settings</h1>
      {["shortcut", "microphone"].map((name) => (
        <SettingRow key={name} name={name} title={name}>
          <Button>{`Change ${name}`}</Button>
        </SettingRow>
      ))}
    </>
  ),
}));

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  /* Setup resumes on the practice, which measures its bar. */
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({ matches: false }));
  Element.prototype.animate = vi.fn(() => ({ cancel: vi.fn() }) as unknown as Animation);
});

function open(
  language: string,
  setup_done = true,
  settings: Partial<Settings> = {},
  problem: ErrorCode | null = null,
  scene: Scene = "normal",
) {
  const api = createFake({ pace: 0, scene, settings: { setup_done, ...settings } });
  api.shortcutProblem = () => Promise.resolve({ status: "ok", data: problem });
  const view = render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Main />
      </I18nextProvider>
    </ApiProvider>,
  );
  return { api, view };
}

test.each([...languages, LONG])("opens without accessibility faults in %s", async (language) => {
  const { view } = open(language);
  await screen.findByRole("main");
  const { violations } = await axe.run(view.container);
  expect(violations.map((v) => v.id)).toEqual([]);
});

test("moves between screens with the keyboard and by event", async () => {
  const { api } = open("en");
  await screen.findByRole("heading", { name: "History" });
  await userEvent.tab();
  await userEvent.tab();
  await userEvent.keyboard("{Enter}");
  await screen.findByRole("heading", { name: "Dictionary" });
  const menu = screen.getByRole("navigation", { name: "Screens" });
  expect(
    within(menu)
      .getAllByRole("button")
      .map((button) => button.textContent),
  ).toEqual(["History", "Dictionary", "Languages", "Settings", "Help"]);
  await api.openScreen("settings");
  await screen.findByRole("heading", { name: "Settings" });
});

test("shows setup until it is done", async () => {
  const { api } = open("en", false);
  await screen.findByRole("heading", { name: "Setup" });
  await api.changeSetting({ name: "setup_done", value: true });
  await screen.findByRole("heading", { name: "History" });
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "History" }));
});

test("the menu names the key, as it is pressed", async () => {
  const { api } = open("en");
  const menu = await screen.findByRole("banner");
  await waitFor(() => expect(menu.textContent).toContain("Hold Ctrl + Win to talk"));
  await api.changeSetting({ name: "press_mode", value: "toggle" });
  await waitFor(() => expect(menu.textContent).toContain("Press Ctrl + Win to talk"));
});

test.each([
  ["shortcut_taken", "Another program uses F9"],
  ["internal", "F9 does not work"],
] as const)("says that the key does not work on %s, until it does", async (code, text) => {
  const { api } = open("en", true, { shortcut: { modifiers: [], key: "F9" } }, code);
  await userEvent.click(await screen.findByRole("button", { name: "Change shortcut" }));
  const menu = screen.getByRole("banner");
  expect(menu.textContent).toContain(text);
  expect(menu.textContent).not.toContain("to talk");
  const row = () => document.activeElement?.closest(".k-setting")?.textContent;
  await waitFor(() => expect(row()).toContain("shortcut"));
  api.shortcutProblem = () => Promise.resolve({ status: "ok", data: null });
  await api.changeSetting({ name: "shortcut", value: { modifiers: [], key: "F8" } });
  await waitFor(() => expect(menu.textContent).toContain("Hold F8 to talk"));
});

test("without a microphone the menu says so and leads to it", async () => {
  open("en", true, {}, null, "no_microphone");
  await screen.findByText("No microphone found");
  await userEvent.click(screen.getByRole("button", { name: "Check microphone" }));
  await waitFor(() =>
    expect(document.activeElement?.closest(".k-setting")?.textContent).toContain("microphone"),
  );
});

test("without a language the menu says so and leads to it", async () => {
  open("en", true, { dictation_languages: ["ja"] });
  await screen.findByText("No language yet");
  await userEvent.click(screen.getByRole("button", { name: "Add a language" }));
  await screen.findByRole("heading", { name: "Languages" });
});

test("the help menu leads to one setting and names the version", async () => {
  const { api } = open("en");
  await userEvent.click(await screen.findByRole("button", { name: "Help" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Microphone" }));
  const change = (name: string) => screen.getByRole("button", { name: `Change ${name}` });
  await waitFor(() => expect(document.activeElement).toBe(change("microphone")));
  await userEvent.click(screen.getByRole("button", { name: "Help" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Shortcut" }));
  await waitFor(() => expect(document.activeElement).toBe(change("shortcut")));
  await userEvent.click(screen.getByRole("button", { name: "Help" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "About" }));
  const info = await api.appInfo();
  const version = info.status === "ok" ? info.data.version : "";
  expect(screen.getByRole("dialog", { name: "About Loosetype" }).textContent).toContain(
    `Version ${version}`,
  );
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("the help menu leads to the place for problems", async () => {
  const { api } = open("en");
  const report = vi.spyOn(api, "reportProblem");
  await userEvent.click(await screen.findByRole("button", { name: "Help" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Report a problem" }));
  expect(report).toHaveBeenCalledOnce();
});
