/** How far a layer reaches past the ink, and how much narrower its nick is. */
const LAYERS = { key: [2, -2], ink: [0, 0], blank: [-2, 2] } as const;

export type Layer = keyof typeof LAYERS;
export const layers = Object.keys(LAYERS) as Layer[];

const AT = 9;
const WIDE = 10;
const DEEP = 6;

/** The same nick cut through each layer of a line, 2 px apart. */
export function nickPath(layer: Layer, scale: number, rtl: boolean): string {
  const [reach, gap] = LAYERS[layer];
  const from = AT * scale + reach - gap / 2;
  const to = (AT + WIDE) * scale + reach + gap / 2;
  const x = (at: number) => (rtl ? `calc(100% - ${at}px)` : `${at}px`);
  const top = `calc(100% - ${DEEP * scale}px)`;
  const [first, last] = rtl ? [from, to] : [to, from];
  return `polygon(0 0, 100% 0, 100% 100%, ${x(first)} 100%, ${x(first)} ${top}, ${x(last)} ${top}, ${x(last)} 100%, 0 100%)`;
}
