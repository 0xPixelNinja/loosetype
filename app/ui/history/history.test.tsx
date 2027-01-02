import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { type Api, ApiProvider } from "../api";
import { createFake } from "../api/fake";
import { createI18n, LONG, languages } from "../i18n";
import { Messages } from "../kit";
import { History } from ".";
import { createRig, row } from "./rig";

const DAY = 86_400_000;
let reachEnd = () => {};

beforeEach(() => {
  /* jsdom has no layout: the end of the list comes into view when a test says so. */
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      seen: IntersectionObserverCallback;
      constructor(seen: IntersectionObserverCallback) {
        this.seen = seen;
      }
      observe() {
        reachEnd = () =>
          this.seen(
            [{ isIntersecting: true } as IntersectionObserverEntry],
            this as unknown as IntersectionObserver,
          );
      }
      unobserve() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(function (this: Element) {
    this.dispatchEvent(new Event("play"));
    return Promise.resolve();
  });
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(function (this: Element) {
    this.dispatchEvent(new Event("pause"));
  });
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function open(api: Api, language = "en") {
  return render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <main>
          <History />
        </main>
        <Messages />
      </I18nextProvider>
    </ApiProvider>,
  );
}

const rows = () => [
  row("3", "um the train is late", { cleaned: "The train is late." }),
  row("2", "See you at the station.", { started_at: Date.now() - DAY }),
  row("1", "قطار متأخر", { language: "ar", started_at: Date.now() - 12 * DAY }),
];
const options = () => screen.getAllByRole("option").map((option) => option.textContent);
const option = (name: RegExp) => screen.getByRole("option", { name });
const shown = () => document.querySelector(".history-text")?.textContent;
const button = (name: string) => screen.getByRole("button", { name });
const press = (name: string) => userEvent.click(button(name));
const choose = async (item: string) => {
  await press("More actions");
  await userEvent.click(screen.getByRole("menuitem", { name: item }));
};

async function start(list = rows(), settings = {}) {
  const rig = createRig(list, settings);
  const view = open(rig.api);
  await screen.findByRole("listbox");
  return { ...rig, view };
}

test("lists by day beside the chosen text", async () => {
  await start();
  expect(screen.getByText("Today")).toBeTruthy();
  expect(screen.getByText("Yesterday")).toBeTruthy();
  expect(options()).toHaveLength(3);
  expect(shown()).toBe("The train is late.");
  await userEvent.click(option(/قطار/));
  expect(shown()).toBe("قطار متأخر");
  expect(document.querySelector(".history-text")?.getAttribute("dir")).toBe("auto");
});

test("searches while typing, and says when nothing matches", async () => {
  await start();
  const search = screen.getByRole("searchbox", { name: "Search" });
  await userEvent.type(search, "station");
  await waitFor(() => expect(options()).toHaveLength(1));
  expect(shown()).toBe("See you at the station.");
  await userEvent.type(search, "zz");
  await screen.findByRole("heading", { name: "Nothing for “stationzz”" });
  await userEvent.click(screen.getAllByRole("button", { name: "Clear search" }).at(-1) as Element);
  await waitFor(() => expect(options()).toHaveLength(3));
});

test("drops the answer to an older search", async () => {
  const rig = createRig(rows());
  const answer = rig.api.history;
  let late = () => {};
  rig.api.history = async (query) => {
    const found = await answer(query);
    if (query.search === "t") {
      await new Promise<void>((resolve) => {
        late = resolve;
      });
    }
    return found;
  };
  open(rig.api);
  await screen.findByRole("listbox");
  await userEvent.type(screen.getByRole("searchbox"), "tr");
  await waitFor(() => expect(options()).toHaveLength(1));
  await act(async () => late());
  expect(options()).toHaveLength(1);
});

test("loads the next page when the end comes into view", async () => {
  await start(Array.from({ length: 150 }, (_, i) => row(`${i}`, `Entry number ${i}`)));
  expect(options()).toHaveLength(100);
  await act(async () => reachEnd());
  expect(options()).toHaveLength(150);
});

test("keeps the chosen one when a new dictation arrives", async () => {
  const { add } = await start();
  await userEvent.click(option(/station/));
  act(() => add(row("4", "Brand new")));
  await waitFor(() => expect(options()).toHaveLength(4));
  expect(shown()).toBe("See you at the station.");
});

test("shows what was said, and copies what is shown", async () => {
  const { api } = await start();
  const copy = vi.spyOn(api, "copyText");
  await press("Copy");
  expect(copy).toHaveBeenLastCalledWith("3", "cleaned");
  await userEvent.click(screen.getByRole("radio", { name: "Said" }));
  expect(shown()).toBe("um the train is late");
  expect(document.querySelector(".history-left-out")?.textContent).toBe("um");
  await press("Copy");
  expect(copy).toHaveBeenLastCalledWith("3", "original");
  await screen.findByText("Copied");
});

test("shows the place and length once it plays", async () => {
  await start();
  expect(screen.queryByRole("slider")).toBeNull();
  await press("Play");
  expect(screen.getByRole("slider", { name: "Position in the recording" })).toBeTruthy();
  expect(screen.getByText("0:00 / 0:06")).toBeTruthy();
  await press("Pause");
  expect(button("Play")).toBeTruthy();
});

test("says when the recording cannot be played", async () => {
  vi.mocked(HTMLMediaElement.prototype.play).mockRejectedValue(new Error("gone"));
  await start();
  await press("Play");
  await screen.findByText("No recording");
});

test("opens what was read beside the text, and closes it with Escape", async () => {
  await start();
  await choose("What was read");
  const panel = await screen.findByRole("complementary", { name: "What was read" });
  await waitFor(() => expect(panel.textContent).toContain("Hi Priya Raman,"));
  expect(panel.textContent).toContain("Deleted with this dictation.");
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("complementary")).toBeNull();
  expect(document.activeElement).toBe(button("More actions"));
});

test("closes what was read when another one is chosen", async () => {
  await start();
  await choose("What was read");
  await screen.findByRole("complementary");
  await userEvent.click(option(/station/));
  expect(screen.queryByRole("complementary")).toBeNull();
});

test("says that nothing was read, and that reading is off", async () => {
  const rig = createRig(rows(), { read_nearby_text: false });
  rig.api.contextRead = () => Promise.resolve({ status: "ok", data: null });
  open(rig.api);
  await screen.findByRole("listbox");
  await choose("What was read");
  const panel = await screen.findByRole("complementary");
  await waitFor(() => expect(panel.textContent).toContain("Nothing was read."));
  expect(panel.textContent).toContain("Off for new dictations.");
});

test("deletes one, moves to the next, and brings it back", async () => {
  await start();
  await choose("Delete");
  await waitFor(() => expect(options()).toHaveLength(2));
  expect(shown()).toBe("See you at the station.");
  await waitFor(() => expect(document.activeElement).toBe(button("More actions")));
  await press("Undo");
  await waitFor(() => expect(options()).toHaveLength(3));
  expect(shown()).toBe("The train is late.");
  await waitFor(() => expect(screen.getByRole("alert").textContent).toBe("Restored"));
});

test("counts the rows without the titles of the days", async () => {
  await start();
  const places = screen
    .getAllByRole("option")
    .map((option) => option.getAttribute("aria-posinset"));
  expect(places).toEqual(["1", "2", "3"]);
});

test("keeps the focus on the page when the last one is deleted", async () => {
  await start([row("1", "Only one")]);
  await choose("Delete");
  const heading = await screen.findByRole("heading", { name: "No dictations yet" });
  await waitFor(() => expect(document.activeElement?.contains(heading)).toBe(true));
  expect(document.activeElement).not.toBe(document.body);
});

test("asks before deleting everything", async () => {
  const { api } = await start();
  const wipe = vi.spyOn(api, "deleteHistory");
  const ask = async () => {
    await press("More");
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete everything" }));
    return screen.getByRole("alertdialog", { name: "Delete all 3 dictations?" });
  };
  await ask();
  expect(document.activeElement).toBe(button("Cancel"));
  await userEvent.keyboard("{Escape}");
  expect(wipe).not.toHaveBeenCalled();
  const question = await ask();
  await userEvent.click(within(question).getByRole("button", { name: "Delete" }));
  await screen.findByRole("heading", { name: "No dictations yet" });
  expect(screen.queryByRole("listbox")).toBeNull();
});

test("offers another try, also in another language", async () => {
  const failed = row("9", null, { error: "no_speech" });
  const rig = createRig([failed, ...rows()], { dictation_languages: ["en", "uk", "fr"] });
  const retry = vi.spyOn(rig.api, "retryDictation");
  open(rig.api);
  await screen.findByRole("heading", { name: "No words found" });
  expect(screen.queryByRole("button", { name: "Copy" })).toBeNull();
  await screen.findByRole("button", { name: "Other language" });
  await press("Other language");
  /* French is not installed, so it is not offered. */
  expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
    "English",
    "Українська",
  ]);
  await userEvent.click(screen.getByRole("menuitem", { name: "Українська" }));
  expect(retry).toHaveBeenLastCalledWith("9", "uk");
  expect(button("Working").getAttribute("aria-disabled")).toBe("true");
  act(() => rig.replace(row("9", "Now it worked", { started_at: failed.started_at })));
  await waitFor(() => expect(shown()).toBe("Now it worked"));
});

test("says why another try did not start", async () => {
  const rig = createRig([row("9", null, { error: "engine_crashed" })]);
  rig.api.retryDictation = () => Promise.resolve({ status: "error", error: { code: "busy" } });
  open(rig.api);
  await screen.findByRole("heading", { name: "Could not transcribe" });
  await press("Try again");
  await screen.findByText("Busy. Try again soon.");
  expect(button("Try again")).toBeTruthy();
});

test("offers no try without a recording", async () => {
  await start([row("9", null, { error: "no_speech", has_audio: false })]);
  expect(screen.getByText("No recording")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Play" })).toBeNull();
});

test("says that a recording was cut off and lets the microphone be chosen", async () => {
  const { api } = await start([row("9", "The meeting moved to", { error: "microphone_lost" })]);
  expect(screen.getByText("Microphone disconnected")).toBeTruthy();
  expect(screen.getByText("Stopped at 6 seconds. That part is saved.")).toBeTruthy();
  await userEvent.click(await screen.findByRole("button", { name: "Choose microphone" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "USB headset" }));
  await screen.findByText("Using USB headset");
  const settings = await api.settings();
  expect(settings.status === "ok" && settings.data.microphone).toBe("usb-headset");
});

test("names the days left only near the end", async () => {
  await start([
    row("2", "Fresh"),
    row("1", "Old", { started_at: Date.now() - 12 * DAY, expires_at: Date.now() + 2 * DAY - 1 }),
  ]);
  expect(option(/Old/).textContent).toContain("2 days left");
  expect(option(/Fresh/).textContent).not.toContain("left");
});

test.each([
  [{}, "No dictations yet", null],
  [{ retention_days: 0 }, "History is off", "Open Settings"],
  [{ dictation_languages: ["ja"] }, "No language yet", "Add language"],
])("explains an empty history %j", async (settings, title, next) => {
  const rig = createRig([], settings);
  const go = vi.spyOn(rig.api, "openScreen");
  open(rig.api);
  await screen.findByRole("heading", { name: title });
  if (!next) return;
  await press(next);
  expect(go).toHaveBeenCalledOnce();
});

test("says when the history cannot be loaded, and tries again", async () => {
  const rig = createRig(rows());
  const answer = rig.api.history;
  rig.api.history = () => Promise.resolve({ status: "error", error: { code: "storage_failed" } });
  open(rig.api);
  await screen.findByRole("heading", { name: "Could not load history" });
  rig.api.history = answer;
  await press("Try again");
  await screen.findByRole("listbox");
});

test.each([...languages, LONG])("has no accessibility faults in %s", async (language) => {
  const view = open(createFake({ pace: 0 }), language);
  await screen.findByRole("listbox");
  const { violations } = await axe.run(view.container, {
    rules: { region: { enabled: false } },
  });
  expect(violations.map((v) => v.id)).toEqual([]);
});

const text = () => screen.getByRole("textbox", { name: "Text" });
const select = (phrase: string) =>
  act(() => {
    const node = document.createTreeWalker(text(), NodeFilter.SHOW_TEXT).nextNode() as Node;
    const start = node.textContent?.indexOf(phrase) ?? -1;
    window.getSelection()?.setBaseAndExtent(node, start, node, start + phrase.length);
    document.dispatchEvent(new Event("selectionchange"));
  });
const field = (name: string) => screen.getByRole("textbox", { name }) as HTMLInputElement;

test("adds selected words as what was heard, and leaves the history alone", async () => {
  const { api } = await start([row("1", "Ask prier ramen, then go.")]);
  const add = vi.spyOn(api, "addWord");
  expect(screen.queryByRole("button", { name: "Add to dictionary" })).toBeNull();
  /* Half a word counts as the whole of it, without the comma. */
  select("ier ramen,");
  await press("Add to dictionary");
  expect(field("Sounds like").value).toBe("prier ramen");
  expect(document.activeElement).toBe(field("Word"));
  await userEvent.keyboard("Priya Rahman{Enter}");
  await screen.findByText("Added to dictionary");
  expect(add).toHaveBeenCalledWith({
    term: "Priya Rahman",
    sounds_like: "prier ramen",
    language: null,
  });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(shown()).toBe("Ask prier ramen, then go.");
  expect(document.activeElement).toBe(text());
});

test("chooses words with the keyboard, also right to left", async () => {
  await start([row("1", "one two three"), row("0", "قطار متأخر", { language: "ar" })]);
  text().focus();
  await userEvent.keyboard("{ArrowRight}{ArrowRight}{Shift>}{ArrowRight}{/Shift}");
  expect(window.getSelection()?.toString()).toBe("two three");
  expect(screen.getByText("Selected: two three")).toBeTruthy();
  await userEvent.keyboard("{Enter}");
  expect(field("Sounds like").value).toBe("two three");
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(document.activeElement).toBe(text()));
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("button", { name: "Add to dictionary" })).toBeNull();

  await userEvent.click(option(/قطار/));
  text().style.direction = "rtl";
  text().focus();
  await userEvent.keyboard("{ArrowLeft}{ArrowLeft}");
  expect(window.getSelection()?.toString()).toBe("متأخر");
});

test("offers the dictionary in the menu, with or without a selection", async () => {
  await start([row("1", "Hello wrold")]);
  await choose("Add to dictionary");
  expect(field("Sounds like").value).toBe("");
  await userEvent.keyboard("{Escape}");
  select("wrold");
  await choose("Add to dictionary");
  expect(field("Sounds like").value).toBe("wrold");
});

test.each(["Priya", "rake ya vick"])("says that %s is already in the dictionary", async (known) => {
  await start([row("1", `Hi ${known === "Priya" ? "Priya Raman" : known}.`)]);
  select(known === "Priya" ? "Priya Raman" : known);
  await waitFor(() => expect(screen.getByText("Already in your dictionary")).toBeTruthy());
  expect(screen.queryByRole("button", { name: "Add to dictionary" })).toBeNull();
  await press("More actions");
  const item = screen.getByRole("menuitem", { name: "Add to dictionary" });
  expect(item.getAttribute("aria-disabled")).toBe("true");
});

test("offers nothing for more words than the dictionary takes", async () => {
  await start([row("1", "a b c d e f g h i")]);
  select("a b c d e f g h i");
  expect(screen.queryByRole("button", { name: "Add to dictionary" })).toBeNull();
});
