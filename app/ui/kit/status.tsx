import "./status.css";
import type { ReactNode } from "react";
import { Mark } from "./block";

/**
 * One line about what is going on. Keep it on the page and change its text, so that screen readers
 * notice it. An error interrupts them, other news waits.
 */
export function StatusLine({ children, isError }: { children?: ReactNode; isError?: boolean }) {
  return (
    <p className="k-status" role={isError ? "alert" : "status"}>
      {children}
    </p>
  );
}

export type NoticeProps = { title: string; children?: ReactNode; action?: ReactNode };

/** Something went wrong, and the rest of the screen still works. */
export function Notice({ title, children, action }: NoticeProps) {
  return (
    <div className="k-notice" role="alert">
      <Mark kind="down" />
      <div>
        <b>{title}</b>
        {children}
      </div>
      {action}
    </div>
  );
}

export type EmptyStateProps = {
  title: string;
  children?: ReactNode;
  action?: ReactNode;
  /** There should be something here, but it could not be shown. */
  isError?: boolean;
  /** One line inside a section instead of a whole screen. */
  small?: boolean;
};

export function EmptyState({ title, children, action, isError, small }: EmptyStateProps) {
  return (
    <div className={small ? "k-none" : "k-empty"} role={isError ? "alert" : undefined}>
      <Mark kind={isError ? "down" : "slot"} />
      <div className="k-empty-text">
        {small ? <b>{title}</b> : <h2>{title}</h2>}
        {children && <p>{children}</p>}
      </div>
      {action}
    </div>
  );
}
