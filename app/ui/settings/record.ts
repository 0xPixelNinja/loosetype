import { useEffect, useRef, useState } from "react";
import { useApi } from "../api";
import type { Modifier, Platform, Shortcut } from "../generated/bindings";

/** The app ends a pause by itself after three seconds, in case this window is gone. */
const PAUSE_AGAIN = 1_000;

const MODIFIER_KEY = /^(Control|Alt|Shift|Meta)(Left|Right)$/;

/** By `MouseEvent.button`. Left and right are not here: they have to go on clicking. */
const MOUSE_KEYS: Partial<Record<number, string>> = {
  1: "MouseMiddle",
  3: "MouseBack",
  4: "MouseForward",
};

/** A modifier alone or a mouse button. On the Mac only a listener with full access sees these. */
export const isWatched = ({ key }: Shortcut) =>
  MODIFIER_KEY.test(key) || Object.values(MOUSE_KEYS).includes(key);

const KINDS: Record<string, Modifier> = {
  Control: "ctrl",
  Alt: "alt",
  Shift: "shift",
  Meta: "meta",
};

/** What letting go takes while only these modifiers are down: one of them, or a pair. */
function modifiersAlone(codes: string[], pairs: boolean): Shortcut | undefined {
  const [first, second, third] = codes;
  if (!first || third) return;
  if (!second) return { modifiers: [], key: first };
  const held = codes.map((code) => KINDS[code.match(MODIFIER_KEY)?.[1] ?? ""]);
  const modifiers = Object.values(KINDS).filter((kind) => held.includes(kind));
  if (pairs && modifiers.length === 2) return { modifiers, key: "" };
}

function modifiersOf(event: KeyboardEvent | MouseEvent, winDown = false): Modifier[] {
  const held: [Modifier, boolean][] = [
    ["ctrl", event.ctrlKey],
    ["alt", event.altKey],
    ["shift", event.shiftKey],
    ["meta", event.metaKey || winDown],
  ];
  return held.flatMap(([modifier, isHeld]) => (isHeld ? [modifier] : []));
}

/**
 * Takes the next shortcut pressed on the keyboard, also a modifier alone, on Windows and the Mac
 * also a middle or side mouse button, and on Windows two modifiers. While it records, no key does
 * anything else. Escape stops it, and Tab stops it and moves on.
 */
export function useRecorder(onRecord: (shortcut: Shortcut) => void, platform: Platform) {
  const api = useApi();
  const [isRecording, setRecording] = useState(false);
  const report = useRef(onRecord);
  useEffect(() => {
    report.current = onRecord;
  });
  useEffect(() => {
    if (!isRecording) return;
    /* Otherwise the shortcut in use would dictate instead of reaching this window. */
    void api.pauseShortcuts(true);
    const again = setInterval(() => void api.pauseShortcuts(true), PAUSE_AGAIN);
    return () => {
      clearInterval(again);
      void api.pauseShortcuts(false);
    };
  }, [api, isRecording]);
  useEffect(() => {
    if (!isRecording) return;
    /* The modifiers that are down, and what letting one of them go would take. */
    const held = new Set<string>();
    let alone: Shortcut | undefined;
    const stop = () => setRecording(false);
    const take = (shortcut: Shortcut) => {
      report.current(shortcut);
      stop();
    };
    const swallow = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    const down = (event: KeyboardEvent) => {
      const modifiers = modifiersOf(event);
      if (event.code === "Tab" && modifiers.length === 0) return stop();
      swallow(event);
      if (event.repeat || !event.code) return;
      if (event.code === "Escape" && modifiers.length === 0) return stop();
      /* AltGr arrives as a left Ctrl that nobody pressed, then the right Alt. */
      if (event.key === "AltGraph") held.delete("ControlLeft");
      else if (!MODIFIER_KEY.test(event.code)) return take({ modifiers, key: event.code });
      held.add(event.code);
      alone = modifiersAlone([...held], platform === "windows");
    };
    const up = (event: KeyboardEvent) => {
      swallow(event);
      if (!held.delete(event.code)) return;
      if (alone) take(alone);
    };
    /* Taken on release: the webview goes back or forward then, if nothing stops it. */
    const button = (event: MouseEvent) => {
      const key = MOUSE_KEYS[event.button];
      if (!key) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      alone = undefined;
      /* A webview may leave the Windows key out of a mouse event. */
      const winDown = [...held].some((code) => code.startsWith("Meta"));
      if (event.type === "mouseup") take({ modifiers: modifiersOf(event, winDown), key });
    };
    const takesMouse = platform !== "linux";
    if (takesMouse) {
      addEventListener("mousedown", button, true);
      addEventListener("mouseup", button, true);
    }
    addEventListener("keydown", down, true);
    addEventListener("keyup", up, true);
    addEventListener("blur", stop);
    return () => {
      removeEventListener("mousedown", button, true);
      removeEventListener("mouseup", button, true);
      removeEventListener("keydown", down, true);
      removeEventListener("keyup", up, true);
      removeEventListener("blur", stop);
    };
  }, [isRecording, platform]);
  return { isRecording, toggle: () => setRecording((now) => !now) };
}
