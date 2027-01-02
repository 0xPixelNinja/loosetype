import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { MOST_WORDS, type Unit, units } from "./words";

/** Places among the words: where the choice began and where it was taken to. */
type Choice = { anchor: number; head: number };

/* Focus in these leaves the choice alone: they are there to act on it. */
const ACTING = '[role="menu"], [role="dialog"], [role="alertdialog"], .history-offer';

const first = ({ anchor, head }: Choice) => Math.min(anchor, head);
const last = ({ anchor, head }: Choice) => Math.max(anchor, head);

function phraseOf(text: string, words: Unit[], choice: Choice) {
  const chosen = words.slice(first(choice), last(choice) + 1);
  const [start, end] = [chosen[0]?.start, chosen.at(-1)?.end];
  if (start === undefined || chosen.length > MOST_WORDS) return undefined;
  const phrase = text.slice(start, end);
  return /[\r\n]/.test(phrase) ? undefined : phrase.replace(/[ \t]+/g, " ");
}

/** The text nodes of `root` and how far into its text each one begins. */
function textNodes(root: Node) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const nodes: { node: Text; start: number }[] = [];
  let start = 0;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    nodes.push({ node: node as Text, start });
    start += (node as Text).length;
  }
  return nodes;
}

/** What the selection covers of the text in `root`, snapped to whole words. */
function selected(root: HTMLElement, words: Unit[]): Choice | undefined {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return undefined;
  const range = selection.getRangeAt(0);
  if (!range.intersectsNode(root)) return undefined;
  const offset = (node: Node, at: number, outside: number) => {
    if (!root.contains(node)) return outside;
    const before = document.createRange();
    before.selectNodeContents(root);
    before.setEnd(node, at);
    return before.toString().length;
  };
  const start = offset(range.startContainer, range.startOffset, 0);
  const end = offset(range.endContainer, range.endOffset, root.textContent?.length ?? 0);
  const anchor = words.findIndex((word) => word.end > start && word.start < end);
  if (anchor < 0) return undefined;
  return { anchor, head: words.findLastIndex((word) => word.start < end) };
}

/** Selects the chosen words on the page and brings them into view. */
function show(root: HTMLElement, words: Unit[], choice: Choice) {
  const nodes = textNodes(root);
  const place = (offset: number) => {
    const found = nodes.findLast((entry) => entry.start < offset) ?? nodes[0];
    return found && ([found.node, offset - found.start] as const);
  };
  const from = words[first(choice)];
  const to = words[last(choice)];
  const start = from && place(from.start + 1);
  const end = to && place(to.end);
  if (!start || !end) return;
  window.getSelection()?.setBaseAndExtent(start[0], start[1] - 1, end[0], end[1]);
  start[0].parentElement?.scrollIntoView?.({ block: "nearest" });
}

/**
 * The words chosen in a text, by selecting them or with the arrow keys. `of` names what is
 * shown: another one starts with nothing chosen.
 */
export function usePicked(of: string, text: string, language: string | undefined) {
  const ref = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<{ of: string; choice?: Choice }>({ of });
  if (state.of !== of) setState({ of });
  const choice = state.of === of ? state.choice : undefined;
  const words = units(text, language);
  const phrase = choice && phraseOf(text, words, choice);

  const choose = (next: Choice | undefined) =>
    setState((old) => {
      const same =
        old.choice && next && first(old.choice) === first(next) && last(old.choice) === last(next);
      return same ? old : { of, ...(next ? { choice: next } : {}) };
    });

  useEffect(() => {
    const read = () => {
      if (!ref.current || document.activeElement?.closest(ACTING)) return;
      choose(selected(ref.current, units(text, language)));
    };
    document.addEventListener("selectionchange", read);
    return () => document.removeEventListener("selectionchange", read);
  });

  const clear = () => {
    window.getSelection()?.removeAllRanges();
    choose(undefined);
  };

  /** True when the key was used. */
  const onKey = (event: KeyboardEvent<HTMLElement>) => {
    const root = ref.current;
    if (!root || event.ctrlKey || event.metaKey || event.altKey) return false;
    if (event.key === "Escape" && phrase) {
      clear();
      return true;
    }
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return false;
    const isRightToLeft = getComputedStyle(root).direction === "rtl";
    const step = (event.key === "ArrowRight") !== isRightToLeft ? 1 : -1;
    const within = (place: number) => Math.min(Math.max(place, 0), words.length - 1);
    let next: Choice;
    if (!choice) next = { anchor: 0, head: 0 };
    else if (event.shiftKey) next = { anchor: choice.anchor, head: within(choice.head + step) };
    else {
      const head = within((step > 0 ? last(choice) : first(choice)) + step);
      next = { anchor: head, head };
    }
    if (words.length > 0 && phraseOf(text, words, next)) {
      setState({ of, choice: next });
      show(root, words, next);
    }
    return true;
  };

  return {
    ref,
    phrase,
    onKey,
    clear,
    restore: () => choice && ref.current && show(ref.current, words, choice),
  };
}
