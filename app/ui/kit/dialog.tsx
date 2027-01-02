import "./dialog.css";
import { type ChangeEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { Dialog as AriaDialog } from "react-aria-components/Dialog";
import { Heading } from "react-aria-components/Heading";
import { Modal, ModalOverlay } from "react-aria-components/Modal";
import { useTranslation } from "react-i18next";
import { Button } from "./button";
import { FormChange } from "./form-change";

export type DialogProps = {
  title: string;
  isOpen: boolean;
  /** Called by Escape, a press outside and the buttons. */
  onClose: () => void;
  children?: ReactNode;
  /** Buttons, the main one last. */
  actions: ReactNode;
};

type FrameProps = Omit<DialogProps, "actions"> & {
  /** Read aloud as something that needs an answer. */
  isQuestion?: boolean;
  /** A press outside closes it. */
  closesOutside?: boolean;
};

function DialogFrame(props: FrameProps) {
  const { title, isOpen, onClose, children, isQuestion = false, closesOutside = false } = props;
  return (
    <ModalOverlay
      className="k-dialog-back k-scroll"
      isOpen={isOpen}
      isDismissable={closesOutside}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Modal className="k-dialog k-nick k-nick-line">
        <AriaDialog role={isQuestion ? "alertdialog" : "dialog"}>
          <Heading slot="title">{title}</Heading>
          {children}
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

export function Dialog({ children, actions, ...frame }: DialogProps) {
  return (
    <DialogFrame {...frame} closesOutside>
      <div className="k-dialog-text">{children}</div>
      <div className="k-dialog-actions">{actions}</div>
    </DialogFrame>
  );
}

export type ConfirmDialogProps = {
  title: string;
  isOpen: boolean;
  /** Called by both buttons and by Escape, which means Cancel. */
  onClose: () => void;
  children?: ReactNode;
  /** Names the action: `Delete all`, never `Yes`. */
  confirm: string;
  onConfirm: () => void;
};

/**
 * Asks before something that cannot be undone. Starts on the safe button. A press outside
 * does nothing.
 */
export function ConfirmDialog(props: ConfirmDialogProps) {
  const { confirm, onConfirm, onClose, children, ...frame } = props;
  const { t } = useTranslation("kit");
  return (
    <DialogFrame {...frame} isQuestion onClose={onClose}>
      <div className="k-dialog-text">{children}</div>
      <div className="k-dialog-actions">
        <Button look="quiet" autoFocus onPress={onClose}>
          {t("cancel")}
        </Button>
        <Button
          onPress={() => {
            onConfirm();
            onClose();
          }}
        >
          {confirm}
        </Button>
      </div>
    </DialogFrame>
  );
}

export type FormDialogProps = {
  title: string;
  isOpen: boolean;
  /** Called by Escape, by Cancel, and by a press outside while nothing was typed or chosen. */
  onClose: () => void;
  /** The fields. The first one gets the focus. */
  children: ReactNode;
  /** Names the action: `Add word`. */
  submit: string;
  /** Called by the button and by Enter. Close the dialog when it worked. */
  onSubmit: () => void;
  /** Something required is missing, or the last press is still being worked on. */
  isBlocked?: boolean;
  /** Why it did not work, when that belongs to no single field. */
  error?: string | undefined;
};

export function FormDialog({ title, isOpen, onClose, ...form }: FormDialogProps) {
  const [isChanged, setChanged] = useState(false);
  return (
    <DialogFrame title={title} isOpen={isOpen} onClose={onClose} closesOutside={!isChanged}>
      <DialogForm {...form} onClose={onClose} setChanged={setChanged} />
    </DialogFrame>
  );
}

type DialogFormProps = Omit<FormDialogProps, "title" | "isOpen"> & {
  setChanged: (isChanged: boolean) => void;
};

function DialogForm(props: DialogFormProps) {
  const { children, submit, onSubmit, onClose, isBlocked = false, error, setChanged } = props;
  const { t } = useTranslation("kit");
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    form.current?.querySelector<HTMLElement>("input, select, textarea")?.focus();
    return () => setChanged(false);
  }, [setChanged]);
  const onChange = ({ target }: ChangeEvent<HTMLElement>) => {
    /* Words to search with are no loss. */
    if (!target.matches("[type=search]")) setChanged(true);
  };
  return (
    <form
      ref={form}
      noValidate
      onChangeCapture={onChange}
      onSubmit={(event) => {
        event.preventDefault();
        if (!isBlocked) onSubmit();
      }}
    >
      <FormChange value={() => setChanged(true)}>
        <div className="k-dialog-fields">{children}</div>
      </FormChange>
      <p className="k-dialog-error" role="alert">
        {error}
      </p>
      <div className="k-dialog-actions">
        <Button look="quiet" onPress={onClose}>
          {t("cancel")}
        </Button>
        <Button type="submit" isBlocked={isBlocked}>
          {submit}
        </Button>
      </div>
    </form>
  );
}
