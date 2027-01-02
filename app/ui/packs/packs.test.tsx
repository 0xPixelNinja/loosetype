import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { afterEach, expect, test, vi } from "vitest";
import { ApiProvider } from "../api";
import { createFake, type Scene } from "../api/fake";
import type { PackStatus } from "../generated/bindings";
import { createI18n, LONG, languages } from "../i18n";
import { Messages } from "../kit";
import { Packs } from ".";

type Fake = ReturnType<typeof createFake>;

function open(options: { scene?: Scene; pace?: number; language?: string; api?: Fake } = {}) {
  const { scene = "normal", pace = 0, language = "en" } = options;
  const api = options.api ?? createFake({ scene, pace });
  const view = render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Packs />
        <Messages />
      </I18nextProvider>
    </ApiProvider>,
  );
  return { api, view };
}

afterEach(() => {
  vi.useRealTimers();
});

const chosen = async (api: Fake) => {
  const settings = await api.settings();
  return settings.status === "ok" ? settings.data.dictation_languages : [];
};
const statusOf = async (api: Fake, id: string) => {
  const packs = await api.packs();
  return packs.status === "ok" ? packs.data.find((v) => v.pack.id === id)?.status.kind : undefined;
};
/** The same fake, with one pack in a state of the test's choosing. */
function withStatus(id: string, status: PackStatus, languagesInUse = ["en"]) {
  const api = createFake({ pace: 0, settings: { dictation_languages: languagesInUse } });
  const packs = api.packs;
  api.packs = async () => {
    const answer = await packs();
    if (answer.status !== "ok") return answer;
    return {
      status: "ok",
      data: answer.data.map((v) => (v.pack.id === id ? { ...v, status } : v)),
    };
  };
  return api;
}
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const rows = () => within(screen.getByRole("list", { name: "Languages" })).getAllByRole("listitem");
const add = async (...names: RegExp[]) => {
  await userEvent.click(await screen.findByRole("button", { name: "Add language" }));
  for (const name of names) await userEvent.click(screen.getByRole("checkbox", { name }));
};
const openMenu = async (name: string) =>
  userEvent.click(await screen.findByRole("button", { name: `More for ${name}` }));

test.each([...languages, LONG])("has no accessibility faults in %s", async (language) => {
  const { view } = open({ language });
  await screen.findByRole("list");
  expect((await axe.run(view.container)).violations.map((v) => v.id)).toEqual([]);
});

test("names a download once when languages share it, and shows it run", async () => {
  const { api } = open({ pace: 1 });
  await add(/Español/);
  await screen.findByRole("button", { name: "Download 32 MB" });
  await userEvent.click(screen.getByRole("checkbox", { name: /italiano/i }));
  await screen.findByRole("button", { name: "Download 32 MB" });
  await userEvent.click(screen.getByRole("checkbox", { name: /Deutsch/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Download 64 MB" }));
  await screen.findAllByText(/^\d+%$/);
  expect(await chosen(api)).toEqual(["en", "es", "it", "de"]);
  await waitFor(() => expect(screen.queryByText(/%/)).toBeNull(), { timeout: 5_000 });
  expect(screen.queryByRole("button", { name: /^Stop/ })).toBeNull();
  button("More for German");
});

test("adds a language that an installed pack already has", async () => {
  const { api } = open();
  await add(/Українська/);
  await userEvent.click(await screen.findByRole("button", { name: "Add language" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(await chosen(api)).toEqual(["en", "uk"]);
});

test("searches by either name and says why nothing can be downloaded yet", async () => {
  open();
  await add();
  const download = button("Download");
  expect(download.getAttribute("aria-disabled")).toBe("true");
  screen.getByText("Choose a language");
  await userEvent.keyboard("german");
  expect(screen.getAllByRole("checkbox")).toHaveLength(1);
  await userEvent.keyboard("zz");
  screen.getByText("No language found");
});

test("says that a cut off download goes on by itself, and can stop it", async () => {
  const { api } = open({ scene: "offline" });
  const stop = vi.spyOn(api, "cancelDownload");
  await add(/Deutsch/);
  await userEvent.click(await screen.findByRole("button", { name: /^Download \d/ }));
  const alert = await screen.findByRole("alert");
  expect(alert.textContent).toBe(
    "Stopped at 48%. Check your connection. The download goes on by itself.",
  );
  expect(screen.queryByRole("button", { name: "More for German" })).toBeNull();
  await userEvent.click(button("Stop: German"));
  expect(stop).toHaveBeenCalledTimes(1);
});

test("says why a download did not start", async () => {
  const api = createFake({ scene: "language_missing" });
  api.downloadPack = () => Promise.resolve({ status: "error", error: { code: "disk_full" } });
  open({ api });
  await userEvent.click(await screen.findByRole("button", { name: "Download: English" }));
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Not downloaded. Free up disk space.",
  );
  button("Try again: English");
});

test("stopping a first download takes the language away again", async () => {
  const { api } = open({ pace: 1_000_000 });
  await add(/Deutsch/);
  await userEvent.click(await screen.findByRole("button", { name: /^Download \d/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Stop: German" }));
  await waitFor(() => expect(rows()).toHaveLength(1));
  expect(await chosen(api)).toEqual(["en"]);
  expect(await statusOf(api, "example-fr-de")).toBe("available");
  await waitFor(() => expect(document.activeElement).toBe(button("More for English")));
});

test("updates a pack on its row", async () => {
  const api = withStatus("example-en-uk", { kind: "installed", update_available: true });
  const start = vi.spyOn(api, "downloadPack");
  open({ api });
  await userEvent.click(await screen.findByRole("button", { name: "Update: English" }));
  expect(start).toHaveBeenCalledWith("example-en-uk");
});

test("uses another language first", async () => {
  const api = createFake({ pace: 0, settings: { dictation_languages: ["en", "uk"] } });
  open({ api });
  await openMenu("Ukrainian");
  await userEvent.click(screen.getByRole("menuitem", { name: "Use first" }));
  await waitFor(async () => expect(await chosen(api)).toEqual(["uk", "en"]));
  await waitFor(() => expect(rows()[0]?.textContent).toContain("Used first"));
  await waitFor(() => expect(document.activeElement).toBe(button("More for Ukrainian")));
});

async function twoLanguages() {
  const api = createFake({ pace: 0, settings: { dictation_languages: ["en", "de"] } });
  await api.downloadPack("example-fr-de");
  await waitFor(async () => expect(await statusOf(api, "example-fr-de")).toBe("installed"));
  return open({ api }).api;
}

test("removes a language, and its files once Undo has passed", async () => {
  const api = await twoLanguages();
  await openMenu("German");
  vi.useFakeTimers({ shouldAdvanceTime: true });
  await userEvent.click(screen.getByRole("menuitem", { name: "Remove" }));
  await screen.findByText("German removed");
  expect(await chosen(api)).toEqual(["en"]);
  expect(await statusOf(api, "example-fr-de")).toBe("installed");
  await act(() => vi.advanceTimersByTimeAsync(8_000));
  expect(await statusOf(api, "example-fr-de")).toBe("available");
});

test("Undo brings a removed language back with its files", async () => {
  const api = await twoLanguages();
  await openMenu("German");
  vi.useFakeTimers({ shouldAdvanceTime: true });
  await userEvent.click(screen.getByRole("menuitem", { name: "Remove" }));
  await userEvent.click(await screen.findByRole("button", { name: "Undo" }));
  await waitFor(async () => expect(await chosen(api)).toEqual(["en", "de"]));
  await act(() => vi.advanceTimersByTimeAsync(8_000));
  expect(await statusOf(api, "example-fr-de")).toBe("installed");
});

test("asks before the only language goes", async () => {
  const { api } = open();
  await openMenu("English");
  await userEvent.click(screen.getByRole("menuitem", { name: "Remove" }));
  screen.getByRole("alertdialog", { name: "Remove your only language?" });
  await userEvent.keyboard("{Escape}");
  expect(await chosen(api)).toEqual(["en"]);
  await openMenu("English");
  await userEvent.click(screen.getByRole("menuitem", { name: "Remove" }));
  await userEvent.click(button("Remove"));
  await screen.findByRole("heading", { name: "No language yet" });
  await waitFor(async () => expect(await statusOf(api, "example-en-uk")).toBe("available"));
});

test("follows a change made elsewhere", async () => {
  const { api } = open();
  await screen.findByRole("list");
  await act(() =>
    api.changeSetting({ name: "dictation_languages", value: ["en", "ja"] }).then(() => {}),
  );
  await screen.findByRole("button", { name: "Download: Japanese" });
});

test("offers to load again when loading fails", async () => {
  const api = createFake();
  const load = vi.spyOn(api, "packs");
  load.mockResolvedValueOnce({ status: "error", error: { code: "storage_failed" } });
  open({ api });
  await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await screen.findByRole("list");
});

test("fetches a larger pack from the Add dialog only when it is ticked", async () => {
  const { api } = open({ scene: "first_run" });
  const download = vi.spyOn(api, "downloadPack");
  await add(/Français/);
  const more = await screen.findByRole("checkbox", {
    name: "Fewer mistakes in French, 672 MB more",
  });
  expect((more as HTMLInputElement).checked).toBe(false);
  await screen.findByRole("button", { name: "Download 32 MB" });
  await userEvent.click(more);
  await userEvent.click(await screen.findByRole("button", { name: "Download 704 MB" }));
  await waitFor(() => expect(download.mock.calls).toEqual([["example-fr-de"], ["example-large"]]));
});
