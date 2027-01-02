import type { ReactNode } from "react";
import { SettingRow, type SettingRowProps } from "../kit";

/** A row that says what went wrong in place of its explanation. */
export function Row({ problem, ...row }: SettingRowProps & { problem?: ReactNode }) {
  if (!problem) return <SettingRow {...row} />;
  return (
    <SettingRow
      {...row}
      description={
        <span className="s-problem" role="alert">
          {problem}
        </span>
      }
    />
  );
}
