import "./select.css";
import { useContext } from "react";
import { Button as AriaButton } from "react-aria-components/Button";
import { Label } from "react-aria-components/Label";
import { ListBox, ListBoxItem } from "react-aria-components/ListBox";
import { Popover } from "react-aria-components/Popover";
import { Select as AriaSelect, SelectValue } from "react-aria-components/Select";
import { FormChange } from "./form-change";
import { Icon } from "./icon";
import { useNaming } from "./row-label";

export type SelectOption<T extends string> = { value: T; label: string; lang?: string };

export type SelectProps<T extends string> = {
  /** Shown above the list. Leave out inside a `SettingRow`. */
  label?: string;
  options: readonly SelectOption<T>[];
  value: T | null;
  onChange: (value: T) => void;
  placeholder?: string;
  isDisabled?: boolean;
  /** As wide as the space around it. */
  wide?: boolean;
};

/** The list puts its value before its name. Everything else on the page is read the other way. */
function nameFirst(ids = "") {
  const [value, ...name] = ids.split(" ");
  return [...name, value].join(" ");
}

export function Select<T extends string>(props: SelectProps<T>) {
  const noteChange = useContext(FormChange);
  const { label, options, value, onChange, placeholder = "", isDisabled = false, wide } = props;
  const naming = useNaming(undefined);
  return (
    <AriaSelect
      {...(label === undefined ? naming : {})}
      className={`k-select${wide ? " k-select-wide" : ""}`}
      value={value}
      isDisabled={isDisabled}
      placeholder={placeholder}
      onChange={(chosen) => {
        const option = options.find((o) => o.value === chosen);
        if (!option) return;
        noteChange();
        onChange(option.value);
      }}
    >
      {label !== undefined && <Label>{label}</Label>}
      <AriaButton
        className="k-select-button"
        render={(button) => (
          <button {...button} aria-labelledby={nameFirst(button["aria-labelledby"])} />
        )}
      >
        <SelectValue className="k-select-value" />
        <Icon name="down" />
      </AriaButton>
      <Popover className="k-popover k-nick k-nick-line k-select-list" offset={4}>
        <ListBox items={options.map((option) => ({ ...option, id: option.value }))}>
          {(option) => (
            <ListBoxItem className="k-select-option" textValue={option.label}>
              <span lang={option.lang}>{option.label}</span>
              <Icon name="check" />
            </ListBoxItem>
          )}
        </ListBox>
      </Popover>
    </AriaSelect>
  );
}
