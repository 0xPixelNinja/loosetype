import "./header.css";
import { type ReactNode, useEffect, useId, useRef } from "react";

export type PageHeaderProps = {
  title: string;
  /** One or two sentences under the title. */
  children?: ReactNode;
  /** The larger title of a setup step. */
  large?: boolean;
  /** Moves the focus here when `title` changes, so that a new step is read aloud. */
  takesFocus?: boolean;
};

export function PageHeader({ title, children, large, takesFocus }: PageHeaderProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  const shown = useRef(title);
  useEffect(() => {
    if (!takesFocus || shown.current === title) return;
    shown.current = title;
    heading.current?.focus();
  }, [takesFocus, title]);
  return (
    <header className={`k-header${large ? " k-header-large" : ""}`}>
      <h1 ref={heading} tabIndex={takesFocus ? -1 : undefined}>
        {title}
      </h1>
      {children && <p>{children}</p>}
    </header>
  );
}

export type SectionProps = {
  title: string;
  children: ReactNode;
  /** `page` divides a screen, `text` is a small title above a few lines. */
  size?: "page" | "list" | "text";
  /** A button next to the title. */
  action?: ReactNode;
};

export function Section({ title, children, size = "page", action }: SectionProps) {
  const id = useId();
  return (
    <section className={`k-section k-section-${size}`} aria-labelledby={id}>
      <div className="k-section-head">
        <h2 id={id}>{title}</h2>
        {action}
      </div>
      {children}
    </section>
  );
}
