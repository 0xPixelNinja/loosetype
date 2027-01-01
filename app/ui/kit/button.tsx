import "./button.css";
import type { ReactNode, Ref } from "react";
import {
  Button as AriaButton,
  type ButtonProps as AriaButtonProps,
} from "react-aria-components/Button";
import { Icon, type IconName } from "./icon";
import { Tooltip } from "./tooltip";

type Shared = Omit<AriaButtonProps, "children" | "className" | "style" | "isPending"> & {
  ref?: Ref<HTMLButtonElement>;
  /** Cannot be pressed yet, but stays reachable so that its reason can be read. */
  isBlocked?: boolean;
};

function blocked({ isBlocked, ...props }: Shared): AriaButtonProps {
  if (!isBlocked) return props;
  const { onPress: _, type: __, ...rest } = props;
  return { ...rest, "aria-disabled": "true" };
}

export type ButtonProps = Shared & {
  children: ReactNode;
  icon?: IconName;
  /** `main` is filled, `quiet` is outlined, `link` looks like a link. */
  look?: "main" | "quiet" | "link";
  small?: boolean;
};

export function Button({ children, icon, look = "main", small, ...props }: ButtonProps) {
  return (
    <AriaButton
      {...blocked(props)}
      className={`k-button k-button-${look}${small ? " k-button-small" : ""}`}
    >
      {icon && <Icon name={icon} />}
      {children}
    </AriaButton>
  );
}

export type IconButtonProps = Shared & {
  icon: IconName;
  label: string;
  /** `big` is the filled block used for play and pause. */
  big?: boolean;
};

/** Shows its label as a tooltip. */
export function IconButton({ icon, label, big, ...props }: IconButtonProps) {
  return (
    <Tooltip text={label}>
      <AriaButton
        {...blocked(props)}
        aria-label={label}
        className={`k-icon-button${big ? " k-icon-button-big" : ""}`}
        /* The tooltip repeats the name. As a description it would be read twice. */
        render={(button) => <button {...button} aria-describedby={props["aria-describedby"]} />}
      >
        <Icon name={icon} />
      </AriaButton>
    </Tooltip>
  );
}
