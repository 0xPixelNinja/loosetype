import "./frame.css";
import { type ReactNode, useEffect, useRef } from "react";
import { Icon, type IconName } from "./icon";
import { Logo } from "./logo";
import { Menu, type MenuItem } from "./menu";
import { Messages } from "./messages";

export type SideMenuProps<T extends string> = {
  label: string;
  items: readonly { id: T; label: string; icon: IconName }[];
  value: T;
  onChange: (id: T) => void;
  /** At the foot: whether the app is ready, and which key to hold. */
  status?: { title: string; children: ReactNode };
  /** A quiet menu under it. */
  help?: { label: string; items: readonly MenuItem[] };
  /** Starts with the focus on the current screen, so that it is read aloud. */
  takesFocus?: boolean;
};

export function SideMenu<T extends string>(props: SideMenuProps<T>) {
  const { label, items, value, onChange, status, help, takesFocus = false } = props;
  const nav = useRef<HTMLElement>(null);
  const starts = useRef(takesFocus);
  useEffect(() => {
    if (starts.current) nav.current?.querySelector<HTMLElement>("[aria-current]")?.focus();
  }, []);
  return (
    <header className="k-menu">
      <Logo />
      <nav ref={nav} aria-label={label}>
        {items.map((item) => (
          <button
            key={item.id}
            type="button"
            /* WebKit on a Mac leaves a button without it out of the Tab order. */
            tabIndex={0}
            aria-current={item.id === value ? "page" : undefined}
            onClick={() => onChange(item.id)}
          >
            <Icon name={item.icon} />
            {item.label}
          </button>
        ))}
      </nav>
      <div className="k-menu-foot">
        {status && (
          <div className="k-menu-status">
            <b>{status.title}</b>
            {status.children}
          </div>
        )}
        {help && <Menu {...help} showsLabel />}
      </div>
    </header>
  );
}

/** The main window: menu, screen and messages. The screen is a `Page` or a `SplitPage`. */
export function AppFrame({ menu, children }: { menu: ReactNode; children: ReactNode }) {
  return (
    <div className="k-frame">
      {menu}
      <main>{children}</main>
      <Messages />
    </div>
  );
}

export function Page({ children }: { children: ReactNode }) {
  return <div className="k-page">{children}</div>;
}

export type SplitPageProps = {
  /** Stays above the list: title and search. */
  header: ReactNode;
  list: ReactNode;
  /** Details of the chosen row. */
  children: ReactNode;
};

export function SplitPage({ header, list, children }: SplitPageProps) {
  return (
    <div className="k-split">
      <div className="k-split-side">
        <div className="k-split-header">{header}</div>
        <div className="k-split-list">{list}</div>
      </div>
      <div className="k-split-details">{children}</div>
    </div>
  );
}

/** Buttons next to each other. */
export function Actions({ children }: { children: ReactNode }) {
  return <div className="k-actions">{children}</div>;
}
