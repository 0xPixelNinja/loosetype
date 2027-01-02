import "./frame.css";
import { type ReactNode, useEffect, useRef } from "react";
import { Button as AriaButton } from "react-aria-components/Button";
import { Icon, type IconName } from "./icon";
import { Logo } from "./logo";
import { Menu, type MenuItem } from "./menu";
import { Messages } from "./messages";

type MenuEntry<T extends string> = {
  id: T;
  label: string;
  icon: IconName;
  /** Set apart from the others, above Help. */
  atFoot?: boolean;
};

export type SideMenuProps<T extends string> = {
  label: string;
  items: readonly MenuEntry<T>[];
  value: T;
  onChange: (id: T) => void;
  /** At the foot: which key to hold. */
  hint?: ReactNode;
  /** In its place: what is wrong, and the button that leads to it. */
  problem?: { text: ReactNode; action: ReactNode } | undefined;
  /** The last item. It opens a menu. */
  help?: { label: string; items: readonly MenuItem[] };
  /** Starts with the focus on the current screen, so that it is read aloud. */
  takesFocus?: boolean;
};

export function SideMenu<T extends string>(props: SideMenuProps<T>) {
  const { label, items, value, onChange, hint, problem, help, takesFocus = false } = props;
  const nav = useRef<HTMLElement>(null);
  const starts = useRef(takesFocus);
  useEffect(() => {
    if (starts.current) nav.current?.querySelector<HTMLElement>("[aria-current]")?.focus();
  }, []);
  const show = (item: MenuEntry<T>) => (
    <button
      key={item.id}
      type="button"
      className="k-menu-item"
      /* WebKit on a Mac leaves a button without it out of the Tab order. */
      tabIndex={0}
      aria-current={item.id === value ? "page" : undefined}
      onClick={() => onChange(item.id)}
    >
      <Icon name={item.icon} />
      {item.label}
    </button>
  );
  return (
    <header className="k-menu k-scroll">
      <Logo />
      <nav ref={nav} aria-label={label}>
        <div className="k-menu-items">{items.filter((item) => !item.atFoot).map(show)}</div>
        <div className="k-menu-items k-menu-foot">
          {problem ? (
            <div className="k-menu-problem">
              <div role="status">{problem.text}</div>
              {problem.action}
            </div>
          ) : (
            hint && <div className="k-menu-hint">{hint}</div>
          )}
          {items.filter((item) => item.atFoot).map(show)}
          {help && (
            <Menu
              {...help}
              trigger={
                <AriaButton className="k-menu-item">
                  <Icon name="help" />
                  {help.label}
                </AriaButton>
              }
            />
          )}
        </div>
      </nav>
    </header>
  );
}

/** The main window: menu, screen and messages. The screen is a `Page` or a `SplitPage`. */
export function AppFrame({ menu, children }: { menu: ReactNode; children: ReactNode }) {
  return (
    <div className="k-frame k-scroll">
      {menu}
      <main>{children}</main>
      <Messages />
    </div>
  );
}

export function Page({ children }: { children: ReactNode }) {
  return <div className="k-page k-scroll">{children}</div>;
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
        <div className="k-split-list k-scroll">{list}</div>
      </div>
      <div className="k-split-details k-scroll">{children}</div>
    </div>
  );
}

/** Buttons next to each other. */
export function Actions({ children }: { children: ReactNode }) {
  return <div className="k-actions">{children}</div>;
}
