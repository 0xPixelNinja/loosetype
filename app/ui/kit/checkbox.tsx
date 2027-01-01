import "./checkbox.css";
import type { ReactNode } from "react";
import { Checkbox as AriaCheckbox } from "react-aria-components/Checkbox";
import { Icon } from "./icon";

export type CheckboxProps = {
  children: ReactNode;
  isSelected: boolean;
  onChange: (isSelected: boolean) => void;
  isDisabled?: boolean;
  /** The language of the text, when it is not the language of the app. */
  lang?: string;
};

export function Checkbox({ children, lang, ...props }: CheckboxProps) {
  return (
    <AriaCheckbox {...props} className="k-checkbox">
      <span className="k-checkbox-box">
        <Icon name="check" />
      </span>
      <span lang={lang}>{children}</span>
    </AriaCheckbox>
  );
}
