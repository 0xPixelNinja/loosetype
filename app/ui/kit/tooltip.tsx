import "./tooltip.css";
import type { ReactElement } from "react";
import { Tooltip as AriaTooltip, TooltipTrigger } from "react-aria-components/Tooltip";

const DELAY = 500;

export type TooltipProps = {
  text: string;
  /** One button. */
  children: ReactElement;
};

/**
 * A few words on hover and on keyboard focus. `IconButton` has one already. Never the only place
 * for something the person must know.
 */
export function Tooltip({ text, children }: TooltipProps) {
  return (
    <TooltipTrigger delay={DELAY} closeDelay={0}>
      {children}
      <AriaTooltip className="k-tooltip k-nick" offset={9}>
        {text}
      </AriaTooltip>
    </TooltipTrigger>
  );
}
