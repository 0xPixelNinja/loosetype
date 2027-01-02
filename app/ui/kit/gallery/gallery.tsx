import "./gallery.css";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import type { BarSpot, Shortcut } from "../../generated/bindings";
import { ownName, useFormat } from "../../i18n";
import {
  Actions,
  AppFrame,
  Button,
  Checkbox,
  ConfirmDialog,
  EmptyState,
  FactList,
  FormDialog,
  Icon,
  IconButton,
  ItemList,
  ItemRow,
  KeyCap,
  LanguageBlock,
  LetterBlock,
  Link,
  Menu,
  Notice,
  Page,
  PageHeader,
  PickList,
  PickRow,
  PickSection,
  Popover,
  Progress,
  RadioCards,
  SearchField,
  SearchPicker,
  Section,
  Segments,
  Select,
  SettingRow,
  SideMenu,
  Slider,
  SplitPage,
  SpotPicker,
  StatusLine,
  Stepper,
  Steps,
  Switch,
  showMessage,
  Table,
  TextField,
  Tooltip,
  useShortcutName,
} from "..";
import { iconNames } from "../icon";
import { textsFor } from "./texts";

const KEYS: Shortcut[] = [
  { modifiers: [], key: "ControlRight" },
  { modifiers: [], key: "CapsLock" },
  { modifiers: ["alt"], key: "Space" },
];

const MENU = ["history", "dictionary", "languages", "settings"] as const;

function Block({ children }: { children: ReactNode }) {
  return <div className="gallery-block">{children}</div>;
}

function Controls() {
  const texts = textsFor(useTranslation().i18n.language);
  const nameOf = useShortcutName();
  const [on, setOn] = useState(true);
  const [off, setOff] = useState(false);
  const [key, setKey] = useState("ControlRight");
  const [days, setDays] = useState(14);
  const [theme, setTheme] = useState<"system" | "light" | "dark">("light");
  const [spot, setSpot] = useState<BarSpot>("bottom_center");
  return (
    <Section title={texts.settings}>
      <SettingRow title={texts.key}>
        <Select
          value={key}
          onChange={setKey}
          options={KEYS.map((shortcut) => ({
            value: shortcut.key,
            label: nameOf(shortcut, shortcut.modifiers.length > 0 ? "mac" : "windows"),
          }))}
        />
      </SettingRow>
      <SettingRow title={texts.clean} description={texts.clean_more}>
        <Switch isSelected={on} onChange={setOn} />
      </SettingRow>
      <SettingRow title={texts.automatic}>
        <Switch isSelected={off} onChange={setOff} />
      </SettingRow>
      <SettingRow title={texts.model}>
        <Actions>
          <Switch label={texts.yes} isSelected isDisabled onChange={setOn} />
          <Switch label={texts.no} isSelected={false} isDisabled onChange={setOff} />
        </Actions>
      </SettingRow>
      <SettingRow title={texts.keep} description={texts.keep_more}>
        <Stepper value={days} onChange={setDays} min={1} max={90} unit="day" />
      </SettingRow>
      <SettingRow title={texts.looks}>
        <Segments
          value={theme}
          onChange={setTheme}
          options={[
            { value: "system", label: texts.system },
            { value: "light", label: texts.light },
            { value: "dark", label: texts.dark },
          ]}
        />
      </SettingRow>
      <SettingRow title={texts.settings}>
        <SpotPicker value={spot} onChange={setSpot} />
      </SettingRow>
      <SettingRow title={texts.microphone} description={texts.lost}>
        <Select value={null} onChange={setKey} options={[]} placeholder={texts.choose} isDisabled />
      </SettingRow>
    </Section>
  );
}

function Choices() {
  const texts = textsFor(useTranslation().i18n.language);
  const [model, setModel] = useState<"automatic" | "own">("automatic");
  const [crash, setCrash] = useState<"yes" | "no" | null>(null);
  const [spoken, setSpoken] = useState(["en"]);
  const [query, setQuery] = useState("");
  const toggle = (tag: string) => (isSelected: boolean) =>
    setSpoken((all) => (isSelected ? [...all, tag] : all.filter((t) => t !== tag)));
  return (
    <>
      <Block>
        <div className="gallery-pair">
          {["en", "de", "ar", "ja"].map((tag) => (
            <Checkbox key={tag} lang={tag} isSelected={spoken.includes(tag)} onChange={toggle(tag)}>
              {ownName(tag)}
            </Checkbox>
          ))}
          <Checkbox isSelected isDisabled onChange={toggle("fr")}>
            {ownName("fr")}
          </Checkbox>
          <Checkbox isSelected={false} isDisabled onChange={toggle("es")}>
            {ownName("es")}
          </Checkbox>
        </div>
        <SearchPicker
          label={texts.search}
          options={["en", "de", "ar"].map((id) => ({ id, textValue: ownName(id) }))}
          search={query}
          onSearch={setQuery}
          onPick={(id) => setSpoken((all) => [...all, id])}
          empty={texts.search}
        >
          {({ id, textValue }) => <span lang={id}>{textValue}</span>}
        </SearchPicker>
      </Block>
      <Section title={texts.model} size="list">
        <RadioCards
          label={texts.model}
          value={model}
          onChange={setModel}
          cards={[
            { value: "automatic", title: texts.automatic, description: texts.automatic_more },
            { value: "own", title: texts.own, description: texts.own_more },
          ]}
        />
      </Section>
      <Block>
        <PageHeader title={texts.crash} large>
          {texts.crash_more}
        </PageHeader>
        <RadioCards
          label={texts.crash}
          pair
          value={crash}
          onChange={setCrash}
          cards={[
            { value: "yes", title: texts.yes },
            { value: "no", title: texts.no },
          ]}
        />
        <div className="gallery-pair">
          <FactList mark="check" facts={[texts.in_report]} />
          <FactList mark="close" facts={[texts.not_in_report]} />
        </div>
      </Block>
    </>
  );
}

function Fields() {
  const texts = textsFor(useTranslation().i18n.language);
  const [word, setWord] = useState("");
  const [search, setSearch] = useState("");
  return (
    <Block>
      <div className="gallery-pair">
        <TextField label={texts.word} value={word} onChange={setWord} placeholder="Nguyễn" />
        <TextField
          label={texts.sounds}
          value=""
          onChange={setWord}
          description={texts.sounds_more}
        />
        <TextField label={texts.word} value="Priya" onChange={setWord} error={texts.repeated} />
        <TextField label={texts.word} value="Priya" onChange={setWord} isDisabled />
        <SearchField label={texts.search} value={search} onChange={setSearch} />
        <SearchField label={`${texts.search} 2`} value="Priya" onChange={setSearch} />
      </div>
    </Block>
  );
}

function Buttons() {
  const texts = textsFor(useTranslation().i18n.language);
  const [asking, setAsking] = useState(false);
  const say = () => showMessage(texts.copied);
  return (
    <Block>
      <Actions>
        <Button icon="copy" onPress={say}>
          {texts.copy}
        </Button>
        <Button
          icon="trash"
          look="quiet"
          onPress={() => showMessage(texts.deleted, () => showMessage(texts.ready))}
        >
          {texts.remove}
        </Button>
        <Button look="link" onPress={say}>
          {texts.copy}
        </Button>
        <Button look="quiet" onPress={() => setAsking(true)}>
          {texts.all}
        </Button>
      </Actions>
      <Actions>
        <Button small>{texts.retry}</Button>
        <Button small look="quiet">
          {texts.download}
        </Button>
        <Button icon="back" look="quiet">
          {texts.back}
        </Button>
        <Button isBlocked aria-describedby="why">
          {texts.next}
        </Button>
        <span id="why">{texts.locked}</span>
      </Actions>
      <Actions>
        <Button isDisabled>{texts.copy}</Button>
        <Button isDisabled look="quiet">
          {texts.copy}
        </Button>
        <Button isDisabled look="link">
          {texts.copy}
        </Button>
        <IconButton icon="trash" label={texts.remove} />
        <IconButton icon="trash" label={texts.remove} isDisabled />
        <IconButton icon="play" label={texts.play} big />
        <Link href="https://www.apache.org/licenses/LICENSE-2.0">Apache-2.0</Link>
        <KeyCap>Ctrl+V</KeyCap>
      </Actions>
      <Actions>
        {iconNames.map((name) => (
          <Icon key={name} name={name} />
        ))}
      </Actions>
      <ConfirmDialog
        title={texts.all}
        isOpen={asking}
        onClose={() => setAsking(false)}
        confirm={texts.remove}
        onConfirm={() => showMessage(texts.deleted)}
      >
        {texts.all_more}
      </ConfirmDialog>
    </Block>
  );
}

function Overlays() {
  const texts = textsFor(useTranslation().i18n.language);
  const [isAdding, setAdding] = useState(false);
  const [word, setWord] = useState("");
  const [sounds, setSounds] = useState("");
  const isKnown = word.trim().toLowerCase() === "priya";
  const items = [
    { id: "copy", label: texts.copy, icon: "copy", onAction: () => showMessage(texts.copied) },
    { id: "retry", label: texts.retry, blocked: texts.locked, icon: "history", onAction: () => {} },
    {
      id: "remove",
      label: texts.remove,
      icon: "trash",
      isDestructive: true,
      onAction: () => showMessage(texts.deleted, () => {}),
    },
  ] as const;
  return (
    <Block>
      <Actions>
        <Menu label={texts.more} items={items} />
        <Menu label={texts.more} items={items} showsLabel />
        <Popover label={texts.keep} trigger={<Button look="link">{texts.keep}</Button>}>
          {texts.keep_more}
        </Popover>
        <Tooltip text={texts.clean_more}>
          <Button small look="quiet">
            {texts.clean}
          </Button>
        </Tooltip>
        <Button icon="plus" onPress={() => setAdding(true)}>
          {texts.add}
        </Button>
      </Actions>
      <FormDialog
        title={texts.add}
        isOpen={isAdding}
        onClose={() => setAdding(false)}
        submit={texts.add}
        isBlocked={!word.trim() || isKnown}
        onSubmit={() => {
          setAdding(false);
          showMessage(word);
        }}
      >
        <TextField
          label={texts.word}
          value={word}
          onChange={setWord}
          error={isKnown && texts.repeated}
        />
        <TextField label={texts.sounds} value={sounds} onChange={setSounds} />
      </FormDialog>
    </Block>
  );
}

function Rows() {
  const texts = textsFor(useTranslation().i18n.language);
  const format = useFormat();
  const size = format.megabytes(36_000_000);
  return (
    <>
      <Section title={texts.languages} size="list">
        <ItemList label={texts.languages}>
          {["en", "de", "ar", "fr", "ja"].map((tag) => (
            <ItemRow
              key={tag}
              lang={tag}
              title={ownName(tag)}
              description={size}
              mark={<LanguageBlock language={tag} fill="full" />}
              action={
                <Button small look="quiet">
                  {texts.remove}
                </Button>
              }
            />
          ))}
          <ItemRow
            lang="es"
            title={ownName("es")}
            description={size}
            mark={<LanguageBlock language="es" fill="empty" />}
            action={
              <Button small look="quiet">
                {texts.download}
              </Button>
            }
          />
          <ItemRow
            lang="ko"
            title={ownName("ko")}
            description={format.percent(62)}
            mark={<LanguageBlock language="ko" fill={62} />}
          />
          <ItemRow
            lang="hi"
            title={ownName("hi")}
            description={texts.stopped}
            isWrong
            mark={<LanguageBlock language="hi" fill="stopped" />}
            action={<Button small>{texts.retry}</Button>}
          />
        </ItemList>
      </Section>
      <Section
        title={texts.dictionary}
        size="text"
        action={<Button look="link">{texts.copy}</Button>}
      >
        <Table
          label={texts.dictionary}
          rows={[
            { word: "Kowalczyk", sounds: "ko-val-chick" },
            { word: "Siobhán", sounds: "shi-vawn" },
          ]}
          rowId={(row) => row.word}
          columns={[
            { id: "word", title: texts.word, isMain: true, cell: (row) => <bdi>{row.word}</bdi> },
            { id: "sounds", title: texts.sounds, cell: (row) => <bdi>{row.sounds}</bdi> },
            {
              id: "remove",
              title: texts.remove,
              isAction: true,
              cell: (row) => <IconButton icon="trash" label={`${texts.remove}: ${row.word}`} />,
            },
          ]}
        />
      </Section>
    </>
  );
}

function States() {
  const texts = textsFor(useTranslation().i18n.language);
  const format = useFormat();
  const [at, setAt] = useState(2);
  return (
    <Block>
      <Notice title={texts.lost} action={<Button small>{texts.choose}</Button>}>
        {texts.lost_more}
      </Notice>
      <StatusLine>{texts.ready}</StatusLine>
      <StatusLine isError>{texts.repeated}</StatusLine>
      <Progress label={texts.download} value={62} text={format.percent(62)} />
      <Progress label={`${texts.download} 2`} value={null} />
      <Actions>
        <IconButton icon="pause" label={texts.play} big />
        <Slider
          label={texts.position}
          value={at}
          max={7}
          onChange={setAt}
          text={format.length(at)}
        />
        <time dir="ltr">
          {format.length(at)} / {format.length(7)}
        </time>
      </Actions>
      <EmptyState small title={texts.none} action={<Button small>{texts.add}</Button>}>
        {texts.none_more}
      </EmptyState>
      <EmptyState title={texts.none}>{texts.none_more}</EmptyState>
      <EmptyState isError title={texts.lost} action={<Button>{texts.retry}</Button>}>
        {texts.lost_more}
      </EmptyState>
    </Block>
  );
}

function Blocks() {
  const { language } = useTranslation().i18n;
  const texts = textsFor(language);
  const [step, setStep] = useState<"languages" | "microphone" | "crash" | "practice">("microphone");
  return (
    <>
      <Steps
        label={texts.settings}
        value={step}
        onChange={setStep}
        steps={[
          { id: "languages", label: texts.languages, state: "done" },
          { id: "microphone", label: texts.microphone, state: "todo" },
          { id: "crash", label: texts.settings, state: "skipped", note: texts.skipped },
          { id: "practice", label: texts.practice, state: "todo", blocked: texts.locked },
        ]}
      />
      <div className="gallery-blocks">
        <LanguageBlock large language={null} fill="empty" />
        <LanguageBlock large language={language} fill={45} />
        <LanguageBlock large language="ja" fill="empty" />
        <LetterBlock letter={language === "ar" ? "ع" : "a"} isDown />
        <LetterBlock letter={language === "ar" ? "ع" : "ä"} level={90} />
      </div>
    </>
  );
}

function List() {
  const { language } = useTranslation().i18n;
  const texts = textsFor(language);
  const [row, setRow] = useState("1");
  const [search, setSearch] = useState("");
  return (
    <div className="gallery-split">
      <SplitPage
        header={
          <>
            <PageHeader title={texts.history} />
            <SearchField label={texts.search} value={search} onChange={setSearch} />
          </>
        }
        list={
          <PickList label={texts.history} value={row} onChange={setRow}>
            <PickSection title={texts.ready}>
              <PickRow id="1" lang={language} title={texts.sentence} meta={["14:02", "Mail"]} />
              <PickRow
                id="2"
                lang="ar"
                title={textsFor("ar").sentence}
                meta={["19:20", "Chat"]}
                note={texts.left}
              />
            </PickSection>
            <PickSection title={texts.none}>
              <PickRow id="3" lang="de" title={textsFor("de").sentence} meta={["09:15"]} />
            </PickSection>
          </PickList>
        }
      >
        <p>{row}</p>
      </SplitPage>
    </div>
  );
}

/** Every component in every state. */
export function Gallery() {
  const texts = textsFor(useTranslation().i18n.language);
  const nameOf = useShortcutName();
  const [screen, setScreen] = useState<(typeof MENU)[number]>("settings");
  return (
    <AppFrame
      menu={
        <SideMenu
          label={texts.settings}
          value={screen}
          onChange={setScreen}
          items={MENU.map((id) => ({ id, icon: id, label: texts[id] }))}
          status={{
            title: texts.ready,
            children: (
              <>
                {texts.hold}{" "}
                <KeyCap>{nameOf({ modifiers: [], key: "ControlRight" }, "windows")}</KeyCap>
              </>
            ),
          }}
        />
      }
    >
      <Page>
        <PageHeader title={texts[screen]}>{texts.lead}</PageHeader>
        <Buttons />
        <Overlays />
        <Fields />
        <Controls />
        <Choices />
        <Rows />
        <States />
        <Blocks />
        <List />
      </Page>
    </AppFrame>
  );
}
