import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ApiProvider } from "../api";
import { createFake } from "../api/fake";
import { createI18n, direction, languages } from "../i18n";
import { Setup } from "./setup";

beforeEach(() => {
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

afterEach(() => vi.useRealTimers());

type Options = Parameters<typeof createFake>[0];

/** Setup on the access step of a Mac where opening the settings gives nothing by itself. */
async function open(options: Options = {}, language = "en") {
  const api = createFake({
    scene: "no_access",
    platform: "mac",
    pace: 0,
    grantOnOpen: false,
    settings: { setup_done: false, dictation_languages: ["en"] },
    ...options,
  });
  await api.downloadPack("example-en-uk");
  const watch = vi.spyOn(api, "watchAccess");
  document.documentElement.lang = language;
  document.documentElement.dir = direction(language);
  render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Setup />
      </I18nextProvider>
    </ApiProvider>,
  );
  await screen.findByRole("heading", { level: 1 });
  const give = () => act(() => api.requestPermission("send_paste"));
  return { api, watch, give };
}

const heading = (name: string) => screen.findByRole("heading", { level: 1, name });
const press = async (name: string | RegExp) =>
  userEvent.click(await screen.findByRole("button", { name }));
const button = (name: string | RegExp) => screen.queryByRole("button", { name });
const pause = (ms: number) => act(() => new Promise<void>((done) => setTimeout(done, ms)));

const page = () => document.querySelector(".setup-text")?.textContent;

test("shows the guide, and goes on by itself once access is given", async () => {
  const { watch, give } = await open();
  await heading("Let it type for you");
  await press("Open Mac settings");
  expect(watch.mock.calls).toEqual([[true]]);
  await screen.findByText("This page goes on once it is on.");
  expect(button("I turned it on")).toBeNull();
  await give();
  await screen.findByText("Loosetype can type for you.");
  expect(watch).toHaveBeenLastCalledWith(false);
  await heading("Send crash reports?");
}, 10_000);

test("does not throw forward who comes back later", async () => {
  const { give } = await open();
  await press("Open Mac settings");
  await give();
  await heading("Send crash reports?");
  await press("Back");
  await heading("Let it type for you");
  await pause(1_700);
  await heading("Let it type for you");
  expect(button("Continue")).not.toBeNull();
}, 10_000);

test("stops waiting when the page is left, and does not resume by itself", async () => {
  const { watch, give } = await open();
  await press("Open Mac settings");
  await press("Paste with Cmd+V");
  await heading("Send crash reports?");
  expect(watch).toHaveBeenLastCalledWith(false);
  await press("Back");
  await give();
  await pause(1_700);
  await heading("Let it type for you");
}, 10_000);

test("stays as it was while the settings give nothing", async () => {
  await open();
  await press("Open Mac settings");
  await screen.findByText("This page goes on once it is on.");
  await pause(1_700);
  expect(button("Open Mac settings")).not.toBeNull();
  expect(button("Paste with Cmd+V")).not.toBeNull();
}, 10_000);

test("takes the user's word where macOS gives none, and claims nothing", async () => {
  const { watch } = await open({ unknownAccess: true });
  await heading("Let it type for you");
  expect(button("I turned it on")).toBeNull();
  await press("Open Mac settings");
  await screen.findByRole("button", { name: "I turned it on" });
  expect(page()).not.toContain("goes on once");
  expect(page()).not.toContain("can type");
  await press("I turned it on");
  await heading("Send crash reports?");
  expect(watch).toHaveBeenLastCalledWith(false);
  const step = screen.getByRole("button", { name: /Full access/ });
  expect(step.textContent).not.toMatch(/Cmd\+V|skipped/);
});

test.each([
  ["from macOS 27.3", false, "System & App Protection Override", true],
  ["before macOS 27.3", true, "Accessibility", false],
])("names the page of the settings %s", async (_, olderMac, name, warns) => {
  await open({ olderMac });
  await press("Open Mac settings");
  expect(await screen.findByText(name)).not.toBeNull();
  expect(screen.queryByText("Monitor Everything You Do") !== null).toBe(warns);
});

test.each(languages)("has no accessibility faults while it waits in %s", async (language) => {
  for (const unknownAccess of [false, true]) {
    const { api } = await open({ unknownAccess }, language);
    const opened = vi.spyOn(api, "openPermissionSettings");
    const buttons = [...document.querySelectorAll<HTMLButtonElement>(".setup-actions button")];
    await userEvent.click(buttons[0] as HTMLButtonElement);
    expect(opened).toHaveBeenCalled();
    const { violations } = await axe.run(document.body, {
      rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
    });
    expect(violations).toEqual([]);
    cleanup();
  }
});
