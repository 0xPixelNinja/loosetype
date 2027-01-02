import "./segments.css";
import { useContext } from "react";
import { ToggleButton } from "react-aria-components/ToggleButton";
import { ToggleButtonGroup } from "react-aria-components/ToggleButtonGroup";
import { FormChange } from "./form-change";
import { useNaming } from "./row-label";

export type SegmentsProps<T extends string> = {
  /** Leave out inside a `SettingRow`. */
  label?: string;
  options: readonly { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
};

/** Two or three short choices, all visible. */
export function Segments<T extends string>({ label, options, value, onChange }: SegmentsProps<T>) {
  const noteChange = useContext(FormChange);
  return (
    <ToggleButtonGroup
      {...useNaming(label)}
      className="k-segments"
      disallowEmptySelection
      selectedKeys={[value]}
      onSelectionChange={(keys) => {
        const option = options.find((o) => keys.has(o.value));
        if (!option) return;
        noteChange();
        onChange(option.value);
      }}
    >
      {options.map((option) => (
        <ToggleButton key={option.value} id={option.value}>
          {option.label}
        </ToggleButton>
      ))}
    </ToggleButtonGroup>
  );
}
