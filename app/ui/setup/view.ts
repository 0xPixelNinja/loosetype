import type { ReactNode } from "react";

/** What one step puts on the page. */
export type View = {
  title: string;
  lead?: ReactNode;
  body: ReactNode;
  /** Decoration beside the text. Without it the step takes the whole width. */
  art?: ReactNode;
};
