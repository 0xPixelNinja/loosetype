import "./switch.css";
import { Switch as AriaSwitch } from "react-aria-components/Switch";
import { useNaming } from "./row-label";
import { sortPath } from "./sort";

const BLOCK = sortPath(0, 0, 18, 18);

export type SwitchProps = {
  /** Leave out inside a `SettingRow`. */
  label?: string;
  isSelected: boolean;
  onChange: (isSelected: boolean) => void;
  isDisabled?: boolean;
};

/** Off is loose, on is set. */
export function Switch({ label, ...props }: SwitchProps) {
  return (
    <AriaSwitch {...props} {...useNaming(label)} className="k-switch">
      <svg viewBox="0 0 18 18" aria-hidden="true">
        <path className="k-mirror" d={BLOCK} />
      </svg>
    </AriaSwitch>
  );
}
