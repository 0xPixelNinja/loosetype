import "./menu.css";
import type { ReactElement } from "react";
import {
  Menu as AriaMenu,
  MenuItem as AriaMenuItem,
  MenuTrigger,
} from "react-aria-components/Menu";
import { Popover as AriaPopover } from "react-aria-components/Popover";
import { Text } from "react-aria-components/Text";
import { Button, IconButton } from "./button";
import { Icon, type IconName } from "./icon";

export type MenuItem = {
  id: string;
  label: string;
  icon?: IconName;
  /** Takes something away. Set apart from the others, so put it last. */
  isDestructive?: boolean;
  /** Why it cannot be chosen now. Shown under the label. */
  blocked?: string;
  onAction: () => void;
};

export type MenuProps = {
  /** Names the button, and what it belongs to: `More for Priya`. */
  label: string;
  items: readonly MenuItem[];
  /** Shows the label on the button, in place of three dots. */
  showsLabel?: boolean;
  /** Another button in place of both. */
  trigger?: ReactElement;
};

/** Actions on one thing, behind a button with three dots. */
export function Menu({ label, items, showsLabel = false, trigger }: MenuProps) {
  return (
    <MenuTrigger>
      {trigger ??
        (showsLabel ? (
          <Button look="link">{label}</Button>
        ) : (
          <IconButton icon="more" label={label} />
        ))}
      <AriaPopover
        className="k-popover k-nick k-nick-line"
        placement={showsLabel || trigger ? "bottom start" : "bottom end"}
        offset={4}
      >
        <AriaMenu className="k-actions-menu">
          {items.map((item) => (
            <AriaMenuItem
              key={item.id}
              id={item.id}
              className={`k-action${item.isDestructive ? " k-action-destructive" : ""}`}
              textValue={item.label}
              isDisabled={item.blocked !== undefined}
              onAction={item.onAction}
            >
              {item.icon && <Icon name={item.icon} />}
              <span>
                <Text slot="label">{item.label}</Text>
                {item.blocked && (
                  <Text slot="description" className="k-action-reason">
                    {item.blocked}
                  </Text>
                )}
              </span>
            </AriaMenuItem>
          ))}
        </AriaMenu>
      </AriaPopover>
    </MenuTrigger>
  );
}
