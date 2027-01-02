import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { type ReactNode, useState } from "react";
import { I18nProvider } from "react-aria-components/I18nProvider";
import { I18nextProvider } from "react-i18next";
import { afterEach, expect, test, vi } from "vitest";
import type { Platform, Shortcut } from "../generated/bindings";
import { createI18n, direction, LONG, languages, numerals } from "../i18n";
import {
  AppFrame,
  Button,
  ConfirmDialog,
  FormDialog,
  IconButton,
  Menu,
  PickList,
  PickRow,
  PickSection,
  Popover,
  RadioCards,
  SearchField,
  Segments,
  Select,
  SettingRow,
  SideMenu,
  SpotPicker,
  Stepper,
  Steps,
  Switch,
  showMessage,
  TextField,
  useShortcutName,
  WantedRow,
} from ".";
import { Gallery } from "./gallery/gallery";

function show(content: ReactNode, language = "en") {
  document.documentElement.lang = language;
  document.documentElement.dir = direction(language);
  return render(
    <I18nextProvider i18n={createI18n(language)}>
      <I18nProvider locale={numerals(language)}>{content}</I18nProvider>
    </I18nextProvider>,
  );
}

function List() {
  const [row, setRow] = useState("1");
  return (
    <PickList label="History" value={row} onChange={setRow}>
      <PickSection title="Today">
        <PickRow id="1" title="First" meta={["14:02"]} />
      </PickSection>
      <PickSection title="Yesterday">
        <PickRow id="2" title="Second" note="2 days left" />
      </PickSection>
    </PickList>
  );
}

function Question({ onConfirm }: { onConfirm: () => void }) {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Button onPress={() => setOpen(true)}>Delete all</Button>
      <ConfirmDialog
        title="Delete every dictation?"
        confirm="Delete"
        isOpen={isOpen}
        onClose={() => setOpen(false)}
        onConfirm={onConfirm}
      />
    </>
  );
}

function Row({ onRemove }: { onRemove: () => void }) {
  const [isAsking, setAsking] = useState(false);
  return (
    <>
      <Menu
        label="More for Priya"
        items={[
          { id: "retry", label: "Try again", blocked: "No recording", onAction: onRemove },
          { id: "copy", label: "Copy text", onAction: () => {} },
          {
            id: "remove",
            label: "Delete",
            isDestructive: true,
            onAction: () => setAsking(true),
          },
        ]}
      />
      <ConfirmDialog
        title="Delete Priya?"
        confirm="Delete"
        isOpen={isAsking}
        onClose={() => setAsking(false)}
        onConfirm={onRemove}
      />
    </>
  );
}

function AddWord({ onAdd }: { onAdd: (word: string) => void }) {
  const [isOpen, setOpen] = useState(false);
  const [word, setWord] = useState("");
  return (
    <>
      <Button onPress={() => setOpen(true)}>New word</Button>
      <FormDialog
        title="New word"
        submit="Add word"
        isOpen={isOpen}
        onClose={() => setOpen(false)}
        isBlocked={!word}
        onSubmit={() => {
          onAdd(word);
          setOpen(false);
        }}
      >
        <TextField label="Word" value={word} onChange={setWord} />
      </FormDialog>
    </>
  );
}

function Choose({ onClose }: { onClose: () => void }) {
  const [search, setSearch] = useState("");
  const [model, setModel] = useState("small");
  const [isOn, setOn] = useState(false);
  return (
    <FormDialog title="Choose" submit="Save" isOpen onClose={onClose} onSubmit={() => {}}>
      <SearchField label="Search" value={search} onChange={setSearch} />
      <Select
        label="Model"
        value={model}
        onChange={setModel}
        options={[
          { value: "small", label: "Small" },
          { value: "large", label: "Large" },
        ]}
      />
      <Switch label="Sound" isSelected={isOn} onChange={setOn} />
    </FormDialog>
  );
}

async function pressOutside() {
  const back = document.querySelector(".k-dialog-back");
  if (back) await userEvent.click(back);
}

function KeyName({ shortcut, platform }: { shortcut: Shortcut; platform: Platform }) {
  return useShortcutName()(shortcut, platform);
}

afterEach(() => vi.useRealTimers());

test.each([...languages, LONG])(
  "the gallery has no accessibility faults in %s",
  async (language) => {
    show(<Gallery />, language);
    const { violations } = await axe.run(document.body);
    expect(violations.map((v) => [v.id, v.nodes.map((n) => n.html)])).toEqual([]);
  },
);

test("a row names its control", async () => {
  const change = vi.fn();
  show(
    <SettingRow title="Clean up the text" description="Drops fillers.">
      <Switch isSelected={false} onChange={change} />
    </SettingRow>,
  );
  const control = screen.getByRole("switch", { name: "Clean up the text" });
  expect(control.getAttribute("aria-describedby")).toBe(screen.getByText("Drops fillers.").id);
  await userEvent.click(control);
  expect(change).toHaveBeenCalledWith(true);
});

test("a blocked button stays reachable, says why and does nothing", async () => {
  const press = vi.fn();
  const submit = vi.fn((event: { preventDefault: () => void }) => event.preventDefault());
  show(
    <form onSubmit={submit}>
      <Button type="submit" isBlocked aria-describedby="why" onPress={press}>
        Continue
      </Button>
      <span id="why">Add a language first</span>
    </form>,
  );
  await userEvent.tab();
  const button = screen.getByRole("button", { name: "Continue" });
  expect(document.activeElement).toBe(button);
  expect(button.getAttribute("aria-disabled")).toBe("true");
  await userEvent.keyboard("{Enter}");
  await userEvent.click(button);
  expect(press).not.toHaveBeenCalled();
  expect(submit).not.toHaveBeenCalled();
});

test("a list is chosen from with the keyboard", async () => {
  const change = vi.fn();
  show(
    <SettingRow title="Microphone">
      <Select
        value="a"
        onChange={change}
        options={[
          { value: "a", label: "Built-in" },
          { value: "b", label: "USB headset" },
        ]}
      />
    </SettingRow>,
  );
  await userEvent.tab();
  expect(document.activeElement?.textContent).toContain("Built-in");
  await userEvent.keyboard("{Enter}{ArrowDown}{Enter}");
  expect(change).toHaveBeenCalledWith("b");
  expect(screen.getByRole("button", { name: /Microphone/ })).toBeTruthy();
});

test("nothing is chosen before the person chooses", async () => {
  const change = vi.fn();
  show(
    <RadioCards
      label="Crash reports"
      value={null}
      onChange={change}
      cards={[
        { value: "yes", title: "Yes, send" },
        { value: "no", title: "No", description: "You can change it later." },
      ]}
    />,
  );
  for (const radio of screen.getAllByRole<HTMLInputElement>("radio")) {
    expect(radio.checked).toBe(false);
  }
  await userEvent.click(screen.getByRole("radio", { name: "No" }));
  expect(change).toHaveBeenCalledWith("no");
});

test.each([
  ["en", "14 days"],
  ["de", "14 Tage"],
  ["ar", "14 يومًا"],
])("the stepper counts in %s and stops at its ends", async (language, text) => {
  const change = vi.fn();
  show(<Stepper label="Keep" value={14} onChange={change} min={1} max={14} unit="day" />, language);
  expect(screen.getByRole<HTMLInputElement>("textbox").value).toBe(text);
  const [less, more] = screen.getAllByRole<HTMLButtonElement>("button");
  expect(more?.disabled).toBe(true);
  if (less) await userEvent.click(less);
  expect(change).toHaveBeenCalledWith(13);
});

test("a segment cannot be switched off", async () => {
  const change = vi.fn();
  const options = [
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ] as const;
  show(<Segments label="Appearance" options={options} value="light" onChange={change} />);
  await userEvent.click(screen.getByRole("radio", { name: "Light" }));
  expect(change).not.toHaveBeenCalledWith("dark");
  await userEvent.click(screen.getByRole("radio", { name: "Dark" }));
  expect(change).toHaveBeenLastCalledWith("dark");
});

test("the bar spot is chosen by name", async () => {
  const change = vi.fn();
  show(<SpotPicker value="bottom_center" onChange={change} />);
  const group = screen.getByRole("radiogroup", { name: "Where the bar sits" });
  await userEvent.click(within(group).getByRole("radio", { name: "Top left" }));
  expect(change).toHaveBeenCalledWith("top_left");
});

test.each(["en", "ar"])("arrow keys walk the eight places as they lie, in %s", async (language) => {
  const change = vi.fn();
  show(<SpotPicker value="top_left" onChange={change} />, language);
  expect(screen.getAllByRole("radio")).toHaveLength(8);
  await userEvent.tab();
  await userEvent.keyboard("{ArrowRight}");
  expect(change).toHaveBeenLastCalledWith("top_center");
});

test("arrow keys move through the rows of every section", async () => {
  show(<List />);
  await userEvent.tab();
  await userEvent.keyboard("{ArrowDown}");
  const second = screen.getByRole("option", { name: /Second/ });
  expect(second.getAttribute("aria-selected")).toBe("true");
});

test("search is cleared with its button and with Escape", async () => {
  const change = vi.fn();
  show(<SearchField label="Search" value="Priya" onChange={change} />);
  await userEvent.click(screen.getByRole("button", { name: "Clear search" }));
  expect(change).toHaveBeenLastCalledWith("");
  change.mockClear();
  await userEvent.click(screen.getByRole("searchbox", { name: "Search" }));
  await userEvent.keyboard("{Escape}");
  expect(change).toHaveBeenLastCalledWith("");
});

test("a wrong field is marked and explained", () => {
  show(<TextField label="Word" value="" onChange={() => {}} error="Type a word first." />);
  const field = screen.getByRole("textbox", { name: "Word" });
  expect(field.getAttribute("aria-invalid")).toBe("true");
  const ids = field.getAttribute("aria-describedby")?.split(" ") ?? [];
  const texts = ids.map((id) => document.getElementById(id)?.textContent);
  expect(texts).toContain("Type a word first.");
});

test("a question starts on the safe answer and gives the focus back", async () => {
  const confirm = vi.fn();
  show(<Question onConfirm={confirm} />);
  await userEvent.click(screen.getByRole("button", { name: "Delete all" }));
  const dialog = screen.getByRole("alertdialog", { name: "Delete every dictation?" });
  expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Cancel" }));
  await pressOutside();
  expect(screen.getByRole("alertdialog")).toBe(dialog);
  await vi.waitFor(() => expect(document.activeElement?.textContent).toBe("Cancel"));
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(confirm).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(document.activeElement?.textContent).toBe("Delete all"));
});

test("undo works until the message goes away", () => {
  vi.useFakeTimers();
  const undo = vi.fn();
  show(<AppFrame menu={null}>History</AppFrame>);
  act(() => showMessage("Copied"));
  act(() => showMessage("Deleted", undo));
  expect(screen.queryByText("Copied")).toBeNull();
  act(() => vi.advanceTimersByTime(7_000));
  act(() => screen.getByRole("button", { name: "Undo" }).click());
  expect(undo).toHaveBeenCalledOnce();
  expect(screen.queryByText("Deleted")).toBeNull();
  act(() => showMessage("Deleted", undo));
  act(() => vi.advanceTimersByTime(8_500));
  expect(screen.queryByText("Deleted")).toBeNull();
});

test("a step says where it stands and a blocked one does not open", async () => {
  const change = vi.fn();
  show(
    <Steps
      label="Setup"
      value="b"
      onChange={change}
      steps={[
        { id: "a", label: "Languages", state: "done" },
        { id: "b", label: "Microphone", state: "todo" },
        { id: "c", label: "Try it", state: "todo", blocked: "Add a language first" },
      ]}
    />,
  );
  await userEvent.click(
    screen.getByRole("button", { name: /^Step 3 of 3:\s*Try it\s*, Add a language first$/ }),
  );
  expect(change).not.toHaveBeenCalled();
  await userEvent.click(
    screen.getByRole("button", { name: /^Step 1 of 3:\s*Languages\s*, done$/ }),
  );
  expect(change).toHaveBeenCalledWith("a");
});

/* WebKit on a Mac passes over a button in the Tab order unless it says where it stands. */
test("the side menu and the steps are reached with Tab on a Mac too", () => {
  show(
    <>
      <SideMenu
        label="Screens"
        items={[{ id: "history", label: "History", icon: "history" }]}
        value="history"
        onChange={() => {}}
      />
      <Steps
        label="Setup"
        value="a"
        onChange={() => {}}
        steps={[{ id: "a", label: "Languages", state: "todo" }]}
      />
    </>,
  );
  for (const button of screen.getAllByRole("button")) {
    expect(button.getAttribute("tabindex")).toBe("0");
  }
});

test.each([
  [{ modifiers: [], key: "ControlRight" }, "windows", "en", "Right Ctrl"],
  [{ modifiers: [], key: "ControlRight" }, "windows", "de", "Strg rechts"],
  [{ modifiers: ["alt"], key: "Space" }, "mac", "de", "Option+Leertaste"],
  [{ modifiers: [], key: "MetaRight" }, "mac", "en", "Right Command"],
  [{ modifiers: ["meta"], key: "KeyV" }, "mac", "ar", "Cmd+V"],
  [{ modifiers: ["ctrl", "shift"], key: "Digit1" }, "windows", "en", "Ctrl+Shift+1"],
  [{ modifiers: [], key: "F9" }, "linux", "en", "F9"],
  [{ modifiers: [], key: "ArrowUp" }, "linux", "en", "Arrow Up"],
  [{ modifiers: ["ctrl", "meta"], key: "" }, "windows", "en", "Ctrl + Win"],
  [{ modifiers: ["ctrl", "meta"], key: "" }, "windows", "de", "Strg + Win"],
  [{ modifiers: ["ctrl", "meta"], key: "" }, "windows", "ar", "Ctrl + Win"],
  [{ modifiers: [], key: "MouseMiddle" }, "windows", "en", "Middle mouse button"],
  [{ modifiers: ["ctrl"], key: "MouseBack" }, "windows", "de", "Strg+Zurück-Maustaste"],
  [{ modifiers: [], key: "MouseForward" }, "windows", "ar", "زر التقدم في الفأرة"],
  [{ modifiers: ["shift", "meta"], key: "F23" }, "windows", "en", "Copilot key"],
  [{ modifiers: ["ctrl", "shift", "meta"], key: "F23" }, "windows", "de", "Strg+Copilot-Taste"],
  [{ modifiers: ["meta", "shift"], key: "F23" }, "windows", "ar", "مفتاح Copilot"],
  [{ modifiers: ["shift"], key: "F23" }, "windows", "en", "Shift+F23"],
] as [Shortcut, Platform, string, string][])(
  "names %o on %s in %s",
  (shortcut, platform, language, name) => {
    const { container } = show(<KeyName shortcut={shortcut} platform={platform} />, language);
    expect(container.textContent).toBe(name);
  },
);

test("a menu is used with the keyboard and a question after it gives the focus back", async () => {
  const remove = vi.fn();
  show(<Row onRemove={remove} />);
  await userEvent.tab();
  const more = screen.getByRole("button", { name: "More for Priya" });
  expect(document.activeElement).toBe(more);
  await userEvent.keyboard("{Enter}");
  expect(screen.getByRole("menu", { name: "More for Priya" })).toBeTruthy();
  expect(document.activeElement?.textContent).toBe("Copy text");
  expect(screen.getByRole("menuitem", { name: "Try again" }).textContent).toContain("No recording");
  await userEvent.keyboard("{ArrowDown}{Enter}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.getByRole("alertdialog", { name: "Delete Priya?" })).toBeTruthy();
  await userEvent.keyboard("{Enter}");
  expect(remove).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(document.activeElement).toBe(more));
});

test("the wanted row takes the focus until it is left", async () => {
  const leave = vi.fn();
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  show(
    <WantedRow value={{ name: "microphone", onLeave: leave }}>
      <SettingRow name="shortcut" title="Shortcut">
        <Button>Change</Button>
      </SettingRow>
      <SettingRow name="microphone" title="Microphone">
        <Button>Choose</Button>
      </SettingRow>
    </WantedRow>,
  );
  expect(document.activeElement?.textContent).toBe("Choose");
  expect(scroll).toHaveBeenCalledOnce();
  expect(leave).not.toHaveBeenCalled();
  await userEvent.tab({ shift: true });
  expect(leave).toHaveBeenCalledOnce();
});

test("a popover opens next to its button and Escape closes it", async () => {
  show(
    <Popover label="What is kept" trigger={<Button look="link">What is kept?</Button>}>
      Text and audio.
    </Popover>,
  );
  const button = screen.getByRole("button", { name: "What is kept?" });
  await userEvent.click(button);
  expect(screen.getByRole("dialog", { name: "What is kept" }).textContent).toBe("Text and audio.");
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  await vi.waitFor(() => expect(document.activeElement).toBe(button));
});

test("an icon button shows its name on keyboard focus and is not read twice", async () => {
  show(<IconButton icon="trash" label="Delete" />);
  expect(screen.queryByRole("tooltip")).toBeNull();
  await userEvent.tab();
  expect((await screen.findByRole("tooltip")).textContent).toBe("Delete");
  const button = screen.getByRole("button", { name: "Delete" });
  expect(button.getAttribute("aria-describedby")).toBeNull();
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("tooltip")).toBeNull();
});

test("a form dialog starts in its first field and Enter sends it", async () => {
  const add = vi.fn();
  show(<AddWord onAdd={add} />);
  const opener = screen.getByRole("button", { name: "New word" });
  await userEvent.click(opener);
  const field = screen.getByRole("textbox", { name: "Word" });
  expect(document.activeElement).toBe(field);
  await userEvent.keyboard("{Enter}");
  expect(add).not.toHaveBeenCalled();
  await userEvent.keyboard("Priya{Enter}");
  expect(add).toHaveBeenCalledWith("Priya");
  expect(screen.queryByRole("dialog")).toBeNull();
  await vi.waitFor(() => expect(document.activeElement).toBe(opener));
});

test("a press outside closes a form dialog while nothing was typed", async () => {
  show(<AddWord onAdd={() => {}} />);
  const opener = screen.getByRole("button", { name: "New word" });
  await userEvent.click(opener);
  await pressOutside();
  expect(screen.queryByRole("dialog")).toBeNull();
  await vi.waitFor(() => expect(document.activeElement).toBe(opener));
  await userEvent.click(opener);
  await userEvent.keyboard("P");
  await pressOutside();
  expect(screen.getByRole("dialog")).toBeTruthy();
  await vi.waitFor(() => expect(document.activeElement?.tagName).toBe("INPUT"));
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  await userEvent.click(opener);
  await pressOutside();
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a press outside keeps a choice in a form dialog, but not a search", async () => {
  const close = vi.fn();
  const { unmount } = show(<Choose onClose={close} />);
  await userEvent.type(screen.getByRole("searchbox"), "a");
  await pressOutside();
  expect(close).toHaveBeenCalledOnce();
  await userEvent.click(screen.getByRole("switch", { name: "Sound" }));
  await pressOutside();
  expect(close).toHaveBeenCalledOnce();
  unmount();
  show(<Choose onClose={close} />);
  await userEvent.click(screen.getByRole("button", { name: /Model/ }));
  await userEvent.click(screen.getByRole("option", { name: "Large" }));
  await pressOutside();
  expect(close).toHaveBeenCalledOnce();
});

test("a press outside keeps the input of a form dialog, Escape closes it", async () => {
  show(<AddWord onAdd={() => {}} />);
  await userEvent.click(screen.getByRole("button", { name: "New word" }));
  await userEvent.keyboard("Priya");
  await pressOutside();
  const field = screen.getByRole<HTMLInputElement>("textbox", { name: "Word" });
  expect(field.value).toBe("Priya");
  await vi.waitFor(() => expect(document.activeElement).toBe(field));
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
});
