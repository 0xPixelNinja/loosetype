import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { I18nextProvider } from "react-i18next";
import { expect, test, vi } from "vitest";
import { ApiProvider } from "../api";
import { createFake, type Scene } from "../api/fake";
import { createI18n, LONG, languages } from "../i18n";
import { Messages } from "../kit";
import { Dictionary } from ".";

function open(scene: Scene = "normal", language = "en", api = createFake({ scene, pace: 0 })) {
  const view = render(
    <ApiProvider value={api}>
      <I18nextProvider i18n={createI18n(language)}>
        <Dictionary />
        <Messages />
      </I18nextProvider>
    </ApiProvider>,
  );
  return { api, view };
}

const terms = async (api: ReturnType<typeof createFake>) => {
  const words = await api.dictionary();
  return words.status === "ok" ? words.data.map((word) => word.term) : [];
};
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const field = (name: string) => screen.getByRole("textbox", { name });

test.each([...languages, LONG])("has no accessibility faults in %s", async (language) => {
  const { view } = open("normal", language);
  await screen.findByRole("table");
  expect((await axe.run(view.container)).violations.map((v) => v.id)).toEqual([]);
});

test("adds a word with the keyboard and gives the focus back", async () => {
  const { api } = open();
  await screen.findByRole("table");
  await userEvent.keyboard("{Control>}n{/Control}");
  await userEvent.keyboard("Siobhán{Tab}shi-vawn{Enter}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(await terms(api)).toContain("Siobhán");
  expect(screen.getByRole("row", { name: /Siobhán/ }).textContent).toContain("shi-vawn");
  await waitFor(() => expect(document.activeElement).toBe(button("Add word")));
});

test("says that the first word was added, and keeps the focus on the page", async () => {
  const { api } = open("empty");
  await userEvent.click(await screen.findByRole("button", { name: "Add word" }));
  await userEvent.keyboard("Priya{Enter}");
  await screen.findByRole("table");
  expect(screen.getByRole("alert").textContent).toBe("Priya added");
  await waitFor(() => expect(document.activeElement).toBe(button("Add word")));
  await userEvent.keyboard("{Control>}n{/Control}Aino{Enter}");
  await waitFor(async () => expect(await terms(api)).toEqual(["Priya", "Aino"]));
});

test("says under the field what is wrong", async () => {
  const { api } = open();
  await screen.findByRole("table");
  await userEvent.keyboard("{Meta>}n{/Meta}");
  await userEvent.keyboard("{Enter}");
  expect(field("Word").getAttribute("aria-invalid")).toBe("true");
  screen.getByText("Type a word first.");
  await userEvent.type(field("Word"), "priya raman{Enter}");
  await screen.findByText("Already in your dictionary.");
  expect(await terms(api)).toHaveLength(2);
});

test("edits the word of a pressed row", async () => {
  const { api } = open();
  await userEvent.click(await screen.findByText("rake ya vick"));
  screen.getByRole("dialog", { name: "Edit word" });
  await userEvent.clear(field("Sounds like"));
  await userEvent.click(button("Save"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.queryByText("rake ya vick")).toBeNull();
  await waitFor(() => expect(document.activeElement).toBe(button("Reykjavík")));
  expect(await terms(api)).toEqual(["Priya Raman", "Reykjavík"]);
});

test("keeps the dialog and says so when saving fails", async () => {
  const api = createFake();
  api.addWord = () => Promise.resolve({ status: "error", error: { code: "storage_failed" } });
  open("normal", "en", api);
  await screen.findByRole("table");
  await userEvent.click(button("Add word"));
  await userEvent.type(field("Word"), "Zürich{Enter}");
  await screen.findByText("Could not save. Try again.");
  screen.getByRole("dialog");
});

test("deletes with undo", async () => {
  const { api } = open();
  await userEvent.click(await screen.findByRole("button", { name: "More for Reykjavík" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  await waitFor(() => expect(screen.queryByText("rake ya vick")).toBeNull());
  expect(document.activeElement).toBe(button("Priya Raman"));
  await userEvent.click(button("Undo"));
  await screen.findByText("rake ya vick");
  await waitFor(() => expect(screen.getByRole("alert").textContent).toBe("Reykjavík restored"));
  expect(await terms(api)).toContain("Reykjavík");
});

test("an undone word goes back to its old place", async () => {
  const { api } = open();
  await userEvent.click(await screen.findByRole("button", { name: "More for Priya Raman" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  await waitFor(async () => expect(await terms(api)).toEqual(["Reykjavík"]));
  await userEvent.click(button("Undo"));
  await waitFor(async () => expect(await terms(api)).toEqual(["Priya Raman", "Reykjavík"]));
});

test("says when a word could not be deleted", async () => {
  const api = createFake();
  api.removeWord = () => Promise.resolve({ status: "error", error: { code: "storage_failed" } });
  open("normal", "en", api);
  await userEvent.click(await screen.findByRole("button", { name: "More for Reykjavík" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  await screen.findByText("Could not delete");
});

test("offers search once there are more than ten words", async () => {
  const { api } = open();
  await screen.findByRole("table");
  const add = (count: number) =>
    act(async () => {
      await api.addWord({ term: `Word ${count}`, sounds_like: null, language: null });
    });
  for (let count = 3; count <= 10; count += 1) await add(count);
  expect(screen.queryByRole("searchbox")).toBeNull();
  await add(11);
  await userEvent.type(screen.getByRole("searchbox", { name: "Search" }), "RAKE");
  expect(within(screen.getByRole("table")).getAllByRole("rowheader")).toHaveLength(1);
  await userEvent.type(screen.getByRole("searchbox"), "xx");
  expect(screen.queryByRole("table")).toBeNull();
  expect(screen.getByRole("status").textContent).toBe("Nothing for “RAKExx”");
});

test("an empty dictionary has a title and a button", async () => {
  open("empty");
  await screen.findByRole("heading", { name: "Your dictionary is empty" });
  expect(screen.getAllByRole("button", { name: "Add word" })).toHaveLength(1);
});

test("offers to load again when loading fails", async () => {
  const api = createFake();
  const load = vi.spyOn(api, "dictionary");
  load.mockResolvedValueOnce({ status: "error", error: { code: "storage_failed" } });
  open("normal", "en", api);
  await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await screen.findByRole("table");
});
