import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef } from "react";
import { useApi } from "../api";
import type { BarPlacement, BarSpot } from "../generated/bindings";
import { LONGEST } from "./motion";

type Place = {
  spot: BarSpot | undefined;
  /** Nothing is drawn. The size is then 0. */
  isHidden: boolean;
  /** Changes with what is drawn. */
  shape: string;
};

/**
 * Keeps the window as small as what is drawn. It grows before a movement and shrinks after it, so
 * that nothing is cut off.
 */
export function usePlace(host: RefObject<HTMLElement | null>, { spot, isHidden, shape }: Place) {
  const api = useApi();
  const placed = useRef<BarPlacement>(undefined);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const fit = useCallback(() => {
    const element = host.current;
    if (!element || !spot) return;
    const box = element.getBoundingClientRect();
    const size = isHidden
      ? { width: 0, height: 0 }
      : { width: Math.ceil(box.width), height: Math.ceil(box.height) };
    const place = (next: BarPlacement) => {
      const old = placed.current;
      if (old?.spot === next.spot && old.width === next.width && old.height === next.height) return;
      placed.current = next;
      void api.placeBar(next);
    };
    clearTimeout(timer.current);
    place({
      spot,
      width: Math.max(size.width, placed.current?.width ?? 0),
      height: Math.max(size.height, placed.current?.height ?? 0),
    });
    timer.current = setTimeout(() => place({ spot, ...size }), LONGEST);
  }, [api, host, isHidden, spot]);

  /* A hidden window draws no frames, and an observer alone would never run there. */
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new shape has a new size
  useLayoutEffect(fit, [fit, shape]);

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => {
      observer.disconnect();
      clearTimeout(timer.current);
    };
  }, [fit, host]);
}
