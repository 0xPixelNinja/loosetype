import "./menu.css";
import {
  Menu as AriaMenu,
  MenuItem as AriaMenuItem,
  MenuTrigger,
} from "react-aria-components/Menu";
import { Popover as AriaPopover } from "react-aria-components/Popover";
import { IconButton } from "./button";
import { Icon, type IconName } from "./icon";

export type MenuItem = {
  id: string;
  label: string;
  icon?: IconName;
  /** Takes something away. Set apart from the others, so put it last. */
  isDestructive?: boolean;
  isDisabled?: boolean;
  onAction: () => void;
};

export type MenuProps = {
  /** Names the button, and what it belongs to: `More for Priya`. */
  label: string;
  items: readonly MenuItem[];
  isDisabled?: boolean;
};

/** Actions on one thing, behind a button with three dots. */
export function Menu({ label, items, isDisabled = false }: MenuProps) {
  return (
    <MenuTrigger>
      <IconButton icon="more" label={label} isDisabled={isDisabled} />
      <AriaPopover className="k-popover" placement="bottom end" offset={4}>
        <AriaMenu className="k-actions-menu">
          {items.map((item) => (
            <AriaMenuItem
              key={item.id}
              id={item.id}
              className={`k-action${item.isDestructive ? " k-action-destructive" : ""}`}
              textValue={item.label}
              isDisabled={item.isDisabled ?? false}
              onAction={item.onAction}
            >
              {item.icon && <Icon name={item.icon} />}
              {item.label}
            </AriaMenuItem>
          ))}
        </AriaMenu>
      </AriaPopover>
    </MenuTrigger>
  );
}
