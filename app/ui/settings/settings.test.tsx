import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { type Api, ApiProvider } from "../api";
import { createFake } from "../api/fake";
import type { AppEvent, Platform, Settings as Saved } from "../generated/bindings";
import { createI18n, LONG, languages } from "../i18n";
import { WantedRow } from "../kit";
import { Settings } from "./index";

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(cleanup);

type Options = Parameters<typeof createFake>[0];

function show(api: Api, language = "en", wanted?: string) {
  return render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <WantedRow value={wanted ? { name: wanted, onLeave: () => {} } : undefined}>
          <Settings />
        </WantedRow>
      </I18nextProvider>
    </ApiProvider>,
  );
}

async function open(options: Options = {}) {
  const api = createFake({ pace: 0, ...options });
  const view = show(api);
  await screen.findByRole("heading", { name: "Dictating" });
  return { api, view };
}

async function saved(api: Api): Promise<Saved> {
  const answer = await api.settings();
  if (answer.status === "error") throw new Error("no settings");
  return answer.data;
}

const refused = (code: "storage_failed" | "shortcut_taken" | "shortcut_unsupported") =>
  Promise.resolve({ status: "error" as const, error: { code } });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const toggle = (name: string) => screen.getByRole("switch", { name }) as HTMLInputElement;
const select = (name: string) => button(new RegExp(`^${name}`));

async function pick(row: string, option: string) {
  await userEvent.click(select(row));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

test.each([...languages, LONG])("has no accessibility faults in %s", async (language) => {
  const view = show(createFake({ pace: 0, platform: "mac", scene: "no_access" }), language);
  await waitFor(() => expect(view.container.querySelectorAll(".k-setting")).toHaveLength(14));
  const { violations } = await axe.run(view.container);
  expect(violations.map((v) => v.id)).toEqual([]);
});

test.each(["shortcut", "microphone"])("the Help menu can lead to %s", async (name) => {
  show(createFake({ pace: 0 }), "en", name);
  await screen.findByRole("heading", { name: "Dictating" });
  await waitFor(() =>
    expect(document.activeElement?.closest(".k-setting")?.textContent?.toLowerCase()).toContain(
      name,
    ),
  );
  expect(document.activeElement?.tagName).toBe("BUTTON");
});

test("says that it did not load and tries again", async () => {
  const api = createFake({ pace: 0 });
  vi.spyOn(api, "settings").mockImplementationOnce(() => refused("storage_failed"));
  show(api);
  await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await screen.findByRole("heading", { name: "Dictating" });
});

test("switches save their setting", async () => {
  const { api } = await open();
  for (const name of [
    "Clean up the text",
    "Say “press enter”",
    "Use text near cursor",
    "Crash reports",
    "Sounds",
    "Automatic updates",
    "Start with the computer",
  ]) {
    await userEvent.click(toggle(name));
  }
  expect(await saved(api)).toMatchObject({
    cleanup: "off",
    press_enter: true,
    read_nearby_text: false,
    crash_reports: "yes",
    sounds: false,
    auto_update: false,
    start_at_login: false,
  });
});

test("a setting that cannot be saved goes back and says so", async () => {
  const { api } = await open();
  const change = vi.spyOn(api, "changeSetting").mockImplementation(() => refused("storage_failed"));
  await userEvent.click(toggle("Sounds"));
  expect((await screen.findByRole("alert")).textContent).toBe("Could not save that.");
  expect(toggle("Sounds").checked).toBe(true);
  change.mockRestore();
  await userEvent.click(toggle("Sounds"));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  expect(toggle("Sounds").checked).toBe(false);
});

test("language and appearance are chosen on the row", async () => {
  const { api } = await open();
  await pick("Language", "Deutsch");
  await userEvent.click(screen.getByRole("radio", { name: "Dark" }));
  expect(await saved(api)).toMatchObject({ interface_language: "de", theme: "dark" });
  await pick("Language", "Same as system");
  expect((await saved(api)).interface_language).toBeNull();
});

test("keeping history for less time says how many go, and starts on Cancel", async () => {
  const { api } = await open();
  await pick("Keep history", "7 days");
  const question = await screen.findByRole("alertdialog", { name: "Delete 1 older dictation?" });
  expect(document.activeElement).toBe(within(question).getByRole("button", { name: "Cancel" }));
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(document.activeElement).toBe(select("Keep history")));
  expect((await saved(api)).retention_days).toBe(14);
  await pick("Keep history", "Nothing");
  await screen.findByRole("alertdialog", { name: "Delete all 4 dictations?" });
  await userEvent.click(button("Delete"));
  expect((await saved(api)).retention_days).toBe(0);
});

test("a time that deletes nothing is saved at once", async () => {
  const { api } = await open();
  await pick("Keep history", "30 days");
  expect((await saved(api)).retention_days).toBe(30);
  await pick("Keep history", "14 days");
  expect((await saved(api)).retention_days).toBe(14);
  expect(screen.queryByRole("alertdialog")).toBeNull();
});

test("nothing is deleted when the dictations cannot be counted", async () => {
  const { api } = await open();
  vi.spyOn(api, "countExpired").mockImplementation(() => refused("storage_failed"));
  await pick("Keep history", "1 day");
  await screen.findByText("Could not save that.");
  expect((await saved(api)).retention_days).toBe(14);
});

const device = (id: string, name: string) => ({
  id,
  name,
  is_default: false,
  is_bluetooth: false,
  is_built_in: false,
});

test("lists the microphones as they come and go", async () => {
  const api = createFake({ pace: 0 });
  let devices = [device("a", "Desk microphone")];
  const listeners: ((event: AppEvent) => void)[] = [];
  const listen = api.listen;
  api.listen = (handler) => {
    listeners.push(handler);
    return listen(handler);
  };
  api.microphones = () => Promise.resolve({ status: "ok", data: devices });
  const change = () =>
    act(async () => {
      for (const handler of listeners) handler({ kind: "microphones_changed" });
    });
  show(api);
  await screen.findByRole("heading", { name: "Dictating" });
  await pick("Microphone", "Desk microphone");
  expect((await saved(api)).microphone).toBe("a");

  devices = [device("b", "Webcam")];
  await change();
  await screen.findByText("Not plugged in. Choose another one.");
  expect(select("Microphone").textContent).toContain("Unplugged microphone");
  await userEvent.click(select("Microphone"));
  expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
    "Automatic",
    "Webcam",
    "Unplugged microphone",
  ]);
  await userEvent.click(screen.getByRole("option", { name: "Automatic" }));
  expect((await saved(api)).microphone).toBeNull();
  await waitFor(() => expect(screen.queryByText(/Not plugged in/)).toBeNull());

  devices = [];
  await change();
  await screen.findByText("No microphone found.");
});

const openModel = async () => {
  await userEvent.click(button("Change: Speech model, now Automatic"));
  return screen.findByRole("dialog", { name: "Speech model" });
};

test("offers the models that understand every language, with their size", async () => {
  await open();
  const dialog = await openModel();
  const cards = within(dialog).getAllByRole("radio");
  expect(cards).toHaveLength(2);
  expect(dialog.textContent).toContain("English and Ukrainian");
  expect(dialog.textContent).toContain("32 MB. Needs 145 MB memory.");
});

test("downloads a model and then uses it", async () => {
  const { api } = await open({ settings: { dictation_languages: ["es"] } });
  await openModel();
  await userEvent.click(screen.getByRole("radio", { name: /Spanish/ }));
  await userEvent.click(button("Download"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect((await saved(api)).model).toEqual({ kind: "pack", id: "example-es-it-pt" });
  expect(screen.getByText(/Spanish, Italian, and Portuguese/)).toBeTruthy();
});

test("a download that stops can be tried again, and Cancel ends it", async () => {
  const { api } = await open({ scene: "offline", settings: { dictation_languages: ["es"] } });
  const cancel = vi.spyOn(api, "cancelDownload");
  await openModel();
  await userEvent.click(screen.getByRole("radio", { name: /Spanish/ }));
  await userEvent.click(button("Download"));
  await screen.findByText("You are offline. The download goes on by itself.");
  expect(button("Try again")).toBeTruthy();
  await userEvent.click(button("Cancel"));
  expect(cancel).toHaveBeenCalledWith("example-es-it-pt");
  expect((await saved(api)).model).toEqual({ kind: "automatic" });
});

test("says when the chosen model is not there", async () => {
  await open({ settings: { model: { kind: "pack", id: "example-ja" } } });
  await screen.findByText("Not downloaded. Choose another one.");
});

test.each([
  ["windows", "Off in Windows: Settings, Apps, Startup."],
  ["mac", "Off in macOS: System Settings, Login Items."],
] satisfies [Platform, string][])(
  "says where to turn it on when %s has it off",
  async (platform, text) => {
    const api = createFake({ pace: 0, platform, settings: { start_at_login: false } });
    api.loginBlocked = () => Promise.resolve({ status: "ok", data: true });
    show(api);
    await screen.findByText(text);
    expect(toggle("Start with the computer").checked).toBe(false);
  },
);

test("checks for an update, and says when there is none", async () => {
  await open();
  await userEvent.click(button("Check for updates"));
  await screen.findByText("Up to date");
});

test("says when it cannot check", async () => {
  const { api } = await open();
  vi.spyOn(api, "checkForUpdate").mockImplementation(() =>
    Promise.resolve({ status: "error", error: { code: "offline" } }),
  );
  await userEvent.click(button("Check for updates"));
  await screen.findByText("You are offline.");
});

test("downloads an update and restarts for it", async () => {
  const { api } = await open({ scene: "update" });
  const restart = vi.spyOn(api, "restartToUpdate");
  restart.mockImplementationOnce(() =>
    Promise.resolve({ status: "error", error: { code: "busy" } }),
  );
  await userEvent.click(button("Check for updates"));
  await screen.findByText("Version 0.2.0 installs when you close.");
  await userEvent.click(button("Restart now"));
  await screen.findByText("Finish dictating first.");
  await userEvent.click(button("Restart now"));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Restart now" })).toBeNull());
  expect(restart).toHaveBeenCalledTimes(2);
});

test("shows the progress of an update", async () => {
  const api = createFake({ scene: "update", pace: 1000 });
  show(api);
  await userEvent.click(await screen.findByRole("button", { name: "Check for updates" }));
  expect(await screen.findByRole("progressbar", { name: "Downloading update" })).toBeTruthy();
});

test("says that an update failed and tries again", async () => {
  const { api } = await open({ scene: "update_failed" });
  const check = vi.spyOn(api, "checkForUpdate");
  await userEvent.click(button("Check for updates"));
  await screen.findByText("The update failed.");
  await userEvent.click(button("Try again"));
  expect(check).toHaveBeenCalledTimes(2);
});

test("full access is offered on the Mac only while it is missing", async () => {
  const { api } = await open({ platform: "mac", scene: "no_access" });
  await screen.findByText("Until then you paste with Cmd+V.");
  const settings = vi.spyOn(api, "openPermissionSettings");
  await userEvent.click(button("Grant access"));
  expect(settings).toHaveBeenCalledWith("send_paste");
  await waitFor(() => expect(screen.queryByText("Full access")).toBeNull());
  cleanup();
  await open({ platform: "windows", scene: "no_access" });
  expect(screen.queryByText("Full access")).toBeNull();
});

test("the bar's place and hiding are chosen in a popover", async () => {
  const { api } = await open();
  await userEvent.click(button("Bar: Bottom centre"));
  await userEvent.click(await screen.findByRole("radio", { name: "Top left" }));
  await userEvent.click(toggle("Hide until I talk"));
  expect(await saved(api)).toMatchObject({ bar_spot: "top_left", hide_idle_bar: true });
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(document.activeElement).toBe(button("Bar: Top left")));
});

test("offers a larger model that covers only some languages, for automatic", async () => {
  const api = createFake({
    scene: "first_run",
    pace: 0,
    settings: { setup_done: true, dictation_languages: ["en", "uk"] },
  });
  const download = vi.spyOn(api, "downloadPack");
  const change = vi.spyOn(api, "changeSetting");
  show(api);
  await screen.findByRole("switch", { name: "Sounds" });
  const dialog = await openModel();
  const more = await screen.findByRole("checkbox", {
    name: "Fewer mistakes in English, 672 MB more",
  });
  expect(dialog.textContent).not.toContain("Download 672 MB");
  await userEvent.click(more);
  await userEvent.click(button("Download 672 MB"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(download.mock.calls).toEqual([["example-large"]]);
  expect(change).toHaveBeenCalledWith({ name: "model", value: { kind: "automatic" } });
});
