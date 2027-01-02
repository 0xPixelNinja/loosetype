import "./combo.css";
import "./field.css";
import "./popover.css";
import {
  type ReactNode,
  type Ref,
  type RefObject,
  useContext,
  useImperativeHandle,
  useRef,
} from "react";
import { ComboBox, ComboBoxStateContext } from "react-aria-components/ComboBox";
import { Input } from "react-aria-components/Input";
import { ListBox, ListBoxItem } from "react-aria-components/ListBox";
import { Popover } from "react-aria-components/Popover";
import { Icon } from "./icon";

export type ComboOption = { id: string; textValue: string };

export type SearchPickerProps<T extends ComboOption> = {
  /** Also the placeholder. */
  label: string;
  /** What the search has found. */
  options: readonly T[];
  search: string;
  onSearch: (search: string) => void;
  onPick: (id: string) => void;
  /** Said when the search finds nothing. */
  empty: string;
  /** What one row of the list shows. */
  children: (option: T) => ReactNode;
  ref?: Ref<HTMLInputElement>;
};

/** A search field with its list under it, to pick one thing after another. */
export function SearchPicker<T extends ComboOption>(props: SearchPickerProps<T>) {
  const { label, options, search, onSearch, onPick, empty, children, ref = null } = props;
  const list = useRef<List>(null);
  return (
    <ComboBox
      className="k-combo k-search"
      aria-label={label}
      items={options}
      inputValue={search}
      onInputChange={onSearch}
      value={null}
      onChange={(id) => {
        if (id === null) return;
        onPick(String(id));
        onSearch("");
        /* The list would stay, as the field itself keeps no choice. */
        list.current?.close();
      }}
      menuTrigger="focus"
      allowsEmptyCollection
    >
      <Icon name="search" />
      <Field label={label} ref={ref} list={list} />
      <Popover
        className="k-popover k-nick k-nick-line k-combo-list"
        placement="bottom start"
        offset={4}
        maxHeight={272}
        shouldFlip={false}
      >
        <ListBox<T> renderEmptyState={() => <p className="k-combo-empty">{empty}</p>}>
          {(option) => (
            <ListBoxItem id={option.id} className="k-combo-option" textValue={option.textValue}>
              {children(option)}
            </ListBoxItem>
          )}
        </ListBox>
      </Popover>
    </ComboBox>
  );
}

type List = { close: () => void };

/** A press on the field that has the focus already opens the list again. */
function Field(props: { label: string; ref: Ref<HTMLInputElement>; list: RefObject<List | null> }) {
  const { label, ref, list } = props;
  const state = useContext(ComboBoxStateContext);
  useImperativeHandle(list, () => ({ close: () => state?.close() }), [state]);
  return (
    <Input
      ref={ref}
      className="k-input"
      placeholder={label}
      spellCheck="false"
      onClick={() => state?.open(null, "manual")}
    />
  );
}
