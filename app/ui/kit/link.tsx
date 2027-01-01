import "./link.css";
import type { ReactNode } from "react";
import { Link as AriaLink } from "react-aria-components/Link";

/** An address. To do something in the app, use `<Button look="link">`. */
export function Link({ href, children }: { href: string; children: ReactNode }) {
  return (
    <AriaLink href={href} target="_blank" rel="noreferrer" className="k-link">
      {children}
    </AriaLink>
  );
}
