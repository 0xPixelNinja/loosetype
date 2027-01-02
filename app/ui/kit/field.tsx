import "./field.css";
import type { ReactNode, Ref } from "react";
import { Button as AriaButton } from "react-aria-components/Button";
import { FieldError } from "react-aria-components/FieldError";
import { Input } from "react-aria-components/Input";
import { Label } from "react-aria-components/Label";
import { SearchField as AriaSearchField } from "react-aria-components/SearchField";
import { Text } from "react-aria-components/Text";
import { TextField as AriaTextField } from "react-aria-components/TextField";
import { useTranslation } from "react-i18next";
import { Icon } from "./icon";

export type TextFieldProps = {
  label: ReactNode;
  value: string;
  onChange: (value: string) => void;
  description?: ReactNode;
  /** Shown under the field, which is then marked as wrong. */
  error?: ReactNode;
  placeholder?: string;
  name?: string;
  isDisabled?: boolean;
  isRequired?: boolean;
  /** Turn off for names and words in other languages. */
  spellCheck?: "true" | "false";
  /** More to read aloud with the field, beside its own description. */
  "aria-describedby"?: string;
  ref?: Ref<HTMLInputElement>;
};

export function TextField(props: TextFieldProps) {
  const { label, description, error, placeholder = "", ref = null, ...rest } = props;
  return (
    <AriaTextField {...rest} className="k-field" isInvalid={Boolean(error)} autoComplete="off">
      <Label>{label}</Label>
      <Input ref={ref} className="k-input" placeholder={placeholder} dir="auto" />
      {description && (
        <Text slot="description" className="k-field-note">
          {description}
        </Text>
      )}
      <FieldError className="k-field-error">{error}</FieldError>
    </AriaTextField>
  );
}

export type SearchFieldProps = {
  /** Also the placeholder. */
  label: string;
  value: string;
  onChange: (value: string) => void;
  isDisabled?: boolean;
  ref?: Ref<HTMLInputElement>;
};

export function SearchField({ label, ref = null, ...rest }: SearchFieldProps) {
  const { t } = useTranslation("kit");
  return (
    <AriaSearchField {...rest} className="k-search" aria-label={label}>
      <Icon name="search" />
      <Input ref={ref} className="k-input" placeholder={label} />
      <AriaButton className="k-search-clear" aria-label={t("clear_search")}>
        <Icon name="close" />
      </AriaButton>
    </AriaSearchField>
  );
}
