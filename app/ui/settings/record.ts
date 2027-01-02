import { useEffect, useRef, useState } from "react";
import { useApi } from "../api";
import type { Modifier, Shortcut } from "../generated/bindings";

/** The app ends a pause by itself after three seconds, in case this window is gone. */
const PAUSE_AGAIN = 1_000;

const MODIFIER_KEY = /^(Control|Alt|Shift|Meta)(Left|Right)$/;

/** By `MouseEvent.button`. Left and right are not here: they have to go on clicking. */
const MOUSE_KEYS: Partial<Record<number, string>> = {
  1: "MouseMiddle",
  3: "MouseBack",
  4: "MouseForward",
};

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
 * Takes the next shortcut pressed on the keyboard, also a modifier alone, and with `mouse` also a
 * middle or side button. While it records, no key does anything else. Escape stops it, and Tab
 * stops it and moves on.
 */
export function useRecorder(onRecord: (shortcut: Shortcut) => void, mouse: boolean) {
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
    /* The modifier that is down by itself. Any second key ends that. */
    let alone: string | undefined;
    let held = 0;
    /* A webview may leave the Windows key out of a mouse event. */
    let winDown = false;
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
      if (event.code.startsWith("Meta")) winDown = true;
      const modifiers = modifiersOf(event);
      if (event.code === "Tab" && modifiers.length === 0) return stop();
      swallow(event);
      if (event.repeat || !event.code) return;
      if (event.code === "Escape" && modifiers.length === 0) return stop();
      /* AltGr arrives as a left Ctrl that nobody pressed, then the right Alt. */
      if (event.key === "AltGraph") alone = event.code;
      else if (MODIFIER_KEY.test(event.code)) alone = held === 0 ? event.code : undefined;
      else return take({ modifiers, key: event.code });
      held += 1;
    };
    const up = (event: KeyboardEvent) => {
      swallow(event);
      if (event.code.startsWith("Meta")) winDown = false;
      if (!MODIFIER_KEY.test(event.code)) return;
      held = Math.max(0, held - 1);
      if (event.code === alone) take({ modifiers: [], key: event.code });
      alone = undefined;
    };
    /* Taken on release: the webview goes back or forward then, if nothing stops it. */
    const button = (event: MouseEvent) => {
      const key = MOUSE_KEYS[event.button];
      if (!key) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      alone = undefined;
      if (event.type === "mouseup") take({ modifiers: modifiersOf(event, winDown), key });
    };
    if (mouse) {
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
  }, [isRecording, mouse]);
  return { isRecording, toggle: () => setRecording((now) => !now) };
}
