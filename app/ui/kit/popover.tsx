import "./popover.css";
import type { ReactElement, ReactNode } from "react";
import { Dialog, DialogTrigger } from "react-aria-components/Dialog";
import { Popover as AriaPopover } from "react-aria-components/Popover";

export type PopoverProps = {
  /** Names the content for a screen reader. */
  label: string;
  /** The button that opens it. */
  trigger: ReactElement;
  children: ReactNode;
};

/** A little more, next to what opened it. Escape and a press outside close it. */
export function Popover({ label, trigger, children }: PopoverProps) {
  return (
    <DialogTrigger>
      {trigger}
      <AriaPopover className="k-popover k-nick k-nick-line" placement="bottom start" offset={6}>
        <Dialog className="k-popover-text" aria-label={label}>
          {children}
        </Dialog>
      </AriaPopover>
    </DialogTrigger>
  );
}
