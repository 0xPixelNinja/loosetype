import "./radio-cards.css";
import { type ReactNode, useId } from "react";
import { Radio, RadioGroup } from "react-aria-components/RadioGroup";

export type RadioCard<T extends string> = {
  value: T;
  title: ReactNode;
  description?: ReactNode;
  isDisabled?: boolean;
};

export type RadioCardsProps<T extends string> = {
  label: string;
  cards: readonly RadioCard<T>[];
  /** `null` until the person has chosen. */
  value: T | null;
  onChange: (value: T) => void;
  /** Two large cards next to each other, for one important question. */
  pair?: boolean;
};

export function RadioCards<T extends string>(props: RadioCardsProps<T>) {
  const { label, cards, value, onChange, pair } = props;
  const group = useId();
  return (
    <RadioGroup
      className={`k-cards${pair ? " k-cards-pair" : ""}`}
      aria-label={label}
      value={value}
      onChange={(chosen) => {
        const card = cards.find((c) => c.value === chosen);
        if (card) onChange(card.value);
      }}
    >
      {cards.map((card) => (
        <Radio
          key={card.value}
          className="k-card"
          value={card.value}
          isDisabled={card.isDisabled ?? false}
          aria-labelledby={`${group}-${card.value}`}
          {...(card.description ? { "aria-describedby": `${group}-${card.value}-more` } : {})}
        >
          <span className="k-card-dot" />
          <span>
            <b id={`${group}-${card.value}`}>{card.title}</b>
            {card.description && (
              <span id={`${group}-${card.value}-more`} className="k-card-more">
                {card.description}
              </span>
            )}
          </span>
        </Radio>
      ))}
    </RadioGroup>
  );
}
