import "./stepper.css";
import { useContext } from "react";
import { Button as AriaButton } from "react-aria-components/Button";
import { Group } from "react-aria-components/Group";
import { Input } from "react-aria-components/Input";
import { NumberField } from "react-aria-components/NumberField";
import { FormChange } from "./form-change";
import { Icon } from "./icon";
import { useNaming } from "./row-label";

export type StepperProps = {
  /** Leave out inside a `SettingRow`. */
  label?: string;
  value: number;
  onChange: (value: number) => void;
  min: number;
  max: number;
  /** Written after the number in the language of the app: `14 days`. */
  unit?: "day" | "hour" | "minute" | "second" | "megabyte";
  isDisabled?: boolean;
};

export function Stepper({ label, min, max, unit, onChange, ...props }: StepperProps) {
  const noteChange = useContext(FormChange);
  return (
    <NumberField
      {...props}
      {...useNaming(label)}
      minValue={min}
      maxValue={max}
      onChange={(value) => {
        if (Number.isNaN(value)) return;
        noteChange();
        onChange(value);
      }}
      formatOptions={unit ? { style: "unit", unit, unitDisplay: "long" } : {}}
    >
      <Group className="k-stepper">
        <AriaButton slot="decrement">
          <Icon name="minus" />
        </AriaButton>
        <Input />
        <AriaButton slot="increment">
          <Icon name="plus" />
        </AriaButton>
      </Group>
    </NumberField>
  );
}
