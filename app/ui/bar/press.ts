import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { type Api, useApi } from "../api";
import type { BarState, PressMode } from "../generated/bindings";

/** A press that lasts longer is hold-to-talk. A shorter one is press-again-to-type. */
const LONG_PRESS = 320;
/** The pointer has to go further than this before a press picks the bar up. */
const DRAG = 5;

type Press = {
  at: number;
  /** This press started the dictation. */
  started: boolean;
  /** Letting go ends it. */
  holds: boolean;
  /** A pointer on a running dictation stops it only on release, as it may yet pick the bar up. */
  stops: boolean;
  isDragged: boolean;
  /** Unset for a key. */
  pointer?: { id: number; x: number; y: number; lastX: number; speed: number };
};

type Options = { kind: BarState["kind"] | undefined; mode: PressMode };

/** Hold to talk, press to stop, drag to move, Escape to cancel. */
export function usePress({ kind, mode }: Options) {
  const api = useApi();
  const press = useRef<Press>(undefined);
  const [isDragged, setDragged] = useState(false);
  const [tilt, setTilt] = useState(0);
  const [isHeld, setHeld] = useState(false);
  const busy = useRef<Promise<unknown>>(Promise.resolve());
  /* The last start failed, so there is nothing of this press to cancel. */
  const refused = useRef(false);

  /* A quick press and release must reach the app in that order. */
  const ask = (command: (api: Api) => Promise<unknown>) => {
    busy.current = busy.current.then(() => command(api)).catch(() => {});
  };

  const down = (pointer?: Press["pointer"]) => {
    const isOn = kind === "listening";
    press.current = {
      at: performance.now(),
      started: !isOn,
      holds: !isOn && mode === "hold",
      stops: isOn && pointer !== undefined,
      isDragged: false,
      ...(pointer ? { pointer } : {}),
    };
    if (!isOn) {
      ask(async (a) => {
        refused.current = (await a.startDictation(mode === "toggle")).status === "error";
      });
    } else if (!pointer) ask((a) => a.stopDictation());
  };
  const up = () => {
    const ended = press.current;
    press.current = undefined;
    if (ended?.stops) ask((a) => a.stopDictation());
    if (!ended?.holds) return;
    const isLong = performance.now() - ended.at > LONG_PRESS;
    ask((a) => (isLong ? a.stopDictation() : a.keepListening()));
  };
  const drop = () => {
    const ended = press.current;
    press.current = undefined;
    if (ended?.started) ask((a) => a.cancelDictation());
  };
  const cancel = () => {
    press.current = undefined;
    if (kind === "listening" || kind === "working") ask((a) => a.cancelDictation());
  };

  const latestCancel = useRef(cancel);
  useEffect(() => {
    latestCancel.current = cancel;
  });
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") latestCancel.current();
    };
    /* A right click or the menu key. A long touch also asks for a menu, but there it is talking. */
    const onMenu = (event: Event) => {
      event.preventDefault();
      if (!press.current) void api.openBarMenu();
    };
    addEventListener("keydown", onKey);
    addEventListener("contextmenu", onMenu);
    return () => {
      removeEventListener("keydown", onKey);
      removeEventListener("contextmenu", onMenu);
    };
  }, [api]);

  const settle = () => {
    setDragged(false);
    setTilt(0);
  };
  /* The app moves the window: it knows where the pointer is on every screen. */
  const pickUp = (picked: Press) => {
    if (picked.started) ask(async (a) => (refused.current ? undefined : a.cancelDictation()));
    Object.assign(picked, { started: false, holds: false, stops: false, isDragged: true });
    setDragged(true);
    /* Not in line with the dictation commands, which must go on while the bar is held. */
    void api
      .dragBar()
      .catch(() => {})
      .finally(() => {
        if (press.current === picked) {
          press.current = undefined;
          setHeld(false);
        }
        settle();
      });
  };

  const isTalkKey = (event: KeyboardEvent) => event.key === " " || event.key === "Enter";
  const handlers = {
    onPointerDown(event: PointerEvent<HTMLElement>) {
      /* With Ctrl it is a right click on a Mac. */
      if (event.button !== 0 || event.ctrlKey || press.current) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      const { pointerId: id, screenX: x, screenY: y } = event;
      setHeld(true);
      down({ id, x, y, lastX: x, speed: 0 });
    },
    /* The window itself moves and changes size, so only places on the screen are steady. */
    onPointerMove(event: PointerEvent<HTMLElement>) {
      const held = press.current;
      const pointer = held?.pointer;
      if (!held || pointer?.id !== event.pointerId) return;
      const { screenX, screenY } = event;
      if (!held.isDragged) {
        if (Math.hypot(screenX - pointer.x, screenY - pointer.y) <= DRAG) return;
        pickUp(held);
      }
      pointer.speed = pointer.speed * 0.7 + (screenX - pointer.lastX) * 0.3;
      pointer.lastX = screenX;
      setTilt(Math.max(-34, Math.min(66, pointer.speed * 3)));
    },
    onPointerUp(event: PointerEvent<HTMLElement>) {
      const held = press.current;
      if (held?.pointer?.id !== event.pointerId) return;
      setHeld(false);
      if (!held.isDragged) return up();
      press.current = undefined;
      setTilt(0);
    },
    /* Something took the pointer away. After a normal release there is no press left to drop. */
    onLostPointerCapture() {
      setHeld(false);
      drop();
      setTilt(0);
    },
    onKeyDown(event: KeyboardEvent<HTMLElement>) {
      if (!isTalkKey(event)) return;
      event.preventDefault();
      if (!event.repeat && !press.current) down();
    },
    onKeyUp(event: KeyboardEvent<HTMLElement>) {
      if (!isTalkKey(event)) return;
      event.preventDefault();
      if (press.current && !press.current.pointer) up();
    },
    onBlur() {
      if (press.current && !press.current.pointer) drop();
    },
    /* A screen reader presses without a pointer or a key. */
    onClick(event: { detail: number }) {
      if (event.detail !== 0 || press.current) return;
      ask((a) => (kind === "listening" ? a.stopDictation() : a.startDictation(true)));
    },
  };
  return { handlers, isDragged, isHeld, tilt };
}
