import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { type Api, useApi } from "../api";
import type { BarSpot, BarState, PressMode } from "../generated/bindings";

/** A press that lasts longer is hold-to-talk. A shorter one is press-again-to-type. */
const LONG_PRESS = 320;
/** The pointer has to go this far before a press turns into a pull. */
const PULL = 26;

/** The place on the physical screen that is nearest to a point. */
export function nearestSpot(x: number, y: number): BarSpot {
  const area = screen as Screen & { availLeft?: number; availTop?: number };
  const across = (x - (area.availLeft ?? 0)) / area.availWidth;
  const down = (y - (area.availTop ?? 0)) / area.availHeight;
  if (down < 0.45) return across < 0.5 ? "top_left" : "top_right";
  if (across < 0.3) return "bottom_left";
  return across > 0.7 ? "bottom_right" : "bottom_center";
}

type Press = {
  at: number;
  /** This press started the dictation. */
  started: boolean;
  /** Letting go ends it. */
  holds: boolean;
  /** Unset for a key. */
  pointer?: { id: number; x: number; y: number; lastX: number; speed: number };
};

type Options = { kind: BarState["kind"] | undefined; mode: PressMode };

/** Hold to talk, press to stop, pull to move, Escape to cancel. */
export function usePress({ kind, mode }: Options) {
  const api = useApi();
  const press = useRef<Press>(undefined);
  const [pulledTo, setPulledTo] = useState<BarSpot>();
  const [tilt, setTilt] = useState(0);
  const [isHeld, setHeld] = useState(false);
  const busy = useRef<Promise<unknown>>(Promise.resolve());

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
      ...(pointer ? { pointer } : {}),
    };
    if (isOn) ask((a) => a.stopDictation());
    else ask((a) => a.startDictation(mode === "toggle"));
  };
  const up = () => {
    const ended = press.current;
    press.current = undefined;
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
      const pointer = press.current?.pointer;
      if (pointer?.id !== event.pointerId) return;
      const { screenX, screenY } = event;
      if (!pulledTo) {
        if (Math.hypot(screenX - pointer.x, screenY - pointer.y) < PULL) return;
        if (press.current?.started) ask((a) => a.cancelDictation());
        if (press.current) Object.assign(press.current, { started: false, holds: false });
      }
      pointer.speed = pointer.speed * 0.7 + (screenX - pointer.lastX) * 0.3;
      pointer.lastX = screenX;
      setTilt(Math.max(-34, Math.min(66, pointer.speed * 3)));
      setPulledTo(nearestSpot(screenX, screenY));
    },
    onPointerUp(event: PointerEvent<HTMLElement>) {
      if (press.current?.pointer?.id !== event.pointerId) return;
      setHeld(false);
      if (!pulledTo) return up();
      press.current = undefined;
      setTilt(0);
      void api
        .changeSetting({ name: "bar_spot", value: pulledTo })
        .finally(() => setPulledTo(undefined));
    },
    /* Something took the pointer away. After a normal release there is no press left to drop. */
    onLostPointerCapture() {
      setHeld(false);
      drop();
      setPulledTo(undefined);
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
  return { handlers, isHeld, pulledTo, tilt };
}
