import { createContext, useContext } from "react";

type Naming = { "aria-label"?: string; "aria-labelledby"?: string; "aria-describedby"?: string };

export const RowLabel = createContext<Naming>({});

/** A control in a `SettingRow` takes its name from the row. Elsewhere it needs a `label`. */
export function useNaming(label: string | undefined): Naming {
  const row = useContext(RowLabel);
  return label === undefined ? row : { "aria-label": label };
}
