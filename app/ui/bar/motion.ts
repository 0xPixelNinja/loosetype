const SET = "cubic-bezier(.25,.8,.3,1)";
const DROP = "cubic-bezier(.45,0,.9,.55)";
const LOOSE = -16;
const IDLE = 11;
/** No change of shape takes longer. */
export const LONGEST = 360;

const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

type Body = { x: number; y: number; width: number; height: number };

/** What the bar looked like just before it changed. */
export type Before = { body: Body; layers: HTMLElement[] };

const layersOf = (line: Element) => [...line.querySelectorAll<HTMLElement>(".layer")];

function bodyOf(host: HTMLElement): Body | undefined {
  const ink = host.querySelector(".line .ink");
  const box = (ink ?? host.querySelector(".idle svg"))?.getBoundingClientRect();
  if (!box) return undefined;
  const middle = { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  return ink
    ? { ...middle, width: box.width, height: box.height }
    : { ...middle, width: IDLE, height: IDLE };
}

/** Call it while the old state is still drawn, even halfway through a movement. */
export function lookBefore(host: HTMLElement): Before | undefined {
  const body = bodyOf(host);
  const line = host.querySelector(".line");
  return body && { body, layers: line ? layersOf(line) : [] };
}

/** One body that changes size, never a swap. Returns what ends the movement at once. */
export function moveFrom(host: HTMLElement, before: Before, rtl: boolean): () => void {
  const now = bodyOf(host);
  const line = host.querySelector<HTMLElement>(".line");
  const idle = host.querySelector<SVGElement>(".idle svg");
  if (!now) return () => {};
  const running: Animation[] = [];
  const animate = (element: Element, frames: Keyframe[], timing: KeyframeAnimationOptions) => {
    const animation = element.animate(frames, timing);
    running.push(animation);
    return animation;
  };
  let ghost: HTMLElement | undefined;
  const end = () => {
    for (const animation of running) animation.cancel();
    ghost?.remove();
  };
  const wasIdle = before.layers.length === 0;

  if (calm()) {
    animate(line ?? host, [{ opacity: 0.3 }, { opacity: 1 }], { duration: 120 });
    return end;
  }
  if (idle) {
    if (wasIdle) return end;
    ghost = shrink(host, before, now, animate);
    animate(
      idle,
      [
        { opacity: 0, transform: "rotate(0)" },
        { opacity: 0, transform: "rotate(0)", offset: 0.55 },
        { opacity: 1, transform: "rotate(0)", offset: 0.56 },
        { opacity: 1, transform: "rotate(0)", offset: 0.68, easing: SET },
        { opacity: 1, transform: `rotate(${LOOSE}deg)` },
      ],
      { duration: 350 },
    );
    return end;
  }
  if (!line) return end;
  if (wasIdle) open(line, before.body, now, rtl, animate);
  else stretch(line, before.body, now, animate);
  for (const [index, piece] of [...line.querySelectorAll(".piece")].entries()) {
    dropAgain(piece, index, animate);
  }
  return end;
}

type Animate = (
  element: Element,
  frames: Keyframe[],
  timing: KeyframeAnimationOptions,
) => Animation;

/** The line draws in to the small block, which stands square for a moment and then tips over. */
function shrink(host: HTMLElement, { body, layers }: Before, now: Body, animate: Animate) {
  const ghost = document.createElement("div");
  ghost.className = "ghost";
  const box = host.getBoundingClientRect();
  Object.assign(ghost.style, {
    insetBlockStart: `${body.y - body.height / 2 - box.top}px`,
    translate: `${body.x - body.width / 2 - box.left}px`,
    width: `${body.width}px`,
    height: `${body.height}px`,
  });
  const move = `translate(${now.x - body.x}px,${now.y - body.y}px)`;
  const to = (size: number) => `${move} scale(${size / body.width},${size / body.height})`;
  host.append(ghost);
  for (const layer of layers) {
    if (layer.classList.contains("blank")) continue;
    const isInk = layer.classList.contains("ink");
    const copy = layer.cloneNode() as HTMLElement;
    copy.style.backgroundColor = getComputedStyle(layer).backgroundColor;
    ghost.append(copy);
    const last: Keyframe = { transform: to(isInk ? IDLE : 14) };
    if (isInk) last.backgroundColor = getComputedStyle(host).getPropertyValue("--blue");
    animate(copy, [{ transform: "none" }, last], { duration: 190, easing: SET, fill: "both" });
  }
  setTimeout(() => ghost.remove(), 190);
  return ghost;
}

/** The small block squares up, grows to full height and opens towards the end of the line. */
function open(line: HTMLElement, from: Body, now: Body, rtl: boolean, animate: Animate) {
  const { width, height } = now;
  const side = (width - height) / 2;
  const start = now.x + (rtl ? side : -side);
  const closed = rtl
    ? `inset(-3px -3px -3px ${width - height}px)`
    : `inset(-3px ${width - height}px -3px -3px)`;
  line.style.transformOrigin = rtl ? `${width - height / 2}px 50%` : `${height / 2}px 50%`;
  const at = (scale: number, turn: number) =>
    `translate(${from.x - start}px,${from.y - now.y}px) scale(${scale}) rotate(${turn}deg)`;
  const tiny = IDLE / height;
  animate(
    line,
    [
      { transform: at(tiny, LOOSE), clipPath: closed, easing: SET },
      { transform: at(tiny * 0.86, 0), clipPath: closed, offset: 0.2, easing: SET },
      { transform: at(1, 0), clipPath: closed, offset: 0.56, easing: SET },
      { transform: "none", clipPath: "inset(-3px)" },
    ],
    { duration: 300 },
  );
}

/** From line to line the same body draws in or pulls out. What it carries follows a beat later. */
function stretch(line: HTMLElement, from: Body, now: Body, animate: Animate) {
  const isDone = line.classList.contains("green");
  const start = `translate(${from.x - now.x}px,${from.y - now.y}px) scale(${from.width / now.width},${from.height / now.height})`;
  for (const child of line.children) {
    if (child.classList.contains("layer")) {
      animate(child, [{ transform: start }, { transform: "none" }], {
        duration: isDone ? 170 : 150,
        easing: SET,
      });
    } else {
      animate(child, [{ opacity: 0 }, { opacity: 0, offset: 0.5 }, { opacity: 1 }], {
        duration: 150,
      });
    }
  }
  if (!isDone) return;
  const push = line.querySelector(".push");
  if (push) {
    animate(push, [{ scale: "1 1" }, { scale: "0 1" }], { duration: 140, easing: SET });
  }
  animate(
    line,
    [
      { transform: "translateY(-5px)" },
      { transform: "translateY(-5px)", offset: 0.35, easing: "cubic-bezier(.5,0,1,.6)" },
      { transform: "none" },
    ],
    { duration: 190 },
  );
}

/** Each piece drops in after the one before and stops dead. Then the row lifts and sets again. */
const FALL = [
  [-12, -13, 0],
  [-15, 11, 0],
  [-12, 15, -1],
  [-16, -17, -4],
] as const;

function dropAgain(piece: Element, index: number, animate: Animate) {
  const [height, turn, close] = FALL[index] ?? FALL[0];
  const start = (90 + index * 95) / 1_000;
  const loose = `translate(${index * 1.5}px,${height}px) rotate(${turn}deg)`;
  const set = `translateX(${close}px)`;
  animate(
    piece,
    [
      { transform: loose, opacity: 0 },
      { transform: loose, opacity: 0, offset: start, easing: DROP },
      { opacity: 1, offset: start + 0.045 },
      { transform: set, opacity: 1, offset: start + 0.15 },
      { transform: set, opacity: 1 },
    ],
    { duration: 1_000, iterations: Number.POSITIVE_INFINITY },
  );
}
