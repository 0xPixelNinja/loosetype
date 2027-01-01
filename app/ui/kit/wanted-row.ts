import { createContext, type RefObject, useContext, useEffect } from "react";

/** The `name` of the `SettingRow` to go to. `onLeave` is called when the focus leaves it. */
export type WantedRowValue = { name: string; onLeave: () => void };

export const WantedRow = createContext<WantedRowValue | undefined>(undefined);

/** Brings the wanted row into view and puts the focus on its control. */
export function useWanted(row: RefObject<HTMLElement | null>, name: string | undefined): boolean {
  const wanted = useContext(WantedRow);
  const isWanted = name !== undefined && wanted?.name === name;
  useEffect(() => {
    const element = row.current;
    if (!isWanted || !element) return;
    element.scrollIntoView({ block: "center" });
    element.querySelector<HTMLElement>("button, input, select, a[href]")?.focus();
    element.addEventListener("focusout", wanted.onLeave, { once: true });
    return () => element.removeEventListener("focusout", wanted.onLeave);
  }, [row, isWanted, wanted]);
  return isWanted;
}
