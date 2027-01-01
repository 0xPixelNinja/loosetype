import "./dialog.css";
import type { ReactNode } from "react";
import { Dialog as AriaDialog } from "react-aria-components/Dialog";
import { Heading } from "react-aria-components/Heading";
import { Modal, ModalOverlay } from "react-aria-components/Modal";
import { useTranslation } from "react-i18next";
import { Button } from "./button";

export type DialogProps = {
  title: string;
  isOpen: boolean;
  /** Called by Escape, a press outside and the buttons. */
  onClose: () => void;
  children?: ReactNode;
  /** Buttons, the main one last. */
  actions: ReactNode;
  /** A question that must be answered: a press outside does not close it. */
  isQuestion?: boolean;
};

export function Dialog({ title, isOpen, onClose, children, actions, isQuestion }: DialogProps) {
  return (
    <ModalOverlay
      className="k-dialog-back"
      isOpen={isOpen}
      isDismissable={!isQuestion}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Modal className="k-dialog">
        <AriaDialog role={isQuestion ? "alertdialog" : "dialog"}>
          <Heading slot="title">{title}</Heading>
          <div className="k-dialog-text">{children}</div>
          <div className="k-dialog-actions">{actions}</div>
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

export type ConfirmDialogProps = {
  title: string;
  isOpen: boolean;
  onClose: () => void;
  children?: ReactNode;
  /** Names the action: `Delete all`, never `Yes`. */
  confirm: string;
  onConfirm: () => void;
};

export function ConfirmDialog(props: ConfirmDialogProps) {
  const { confirm, onConfirm, onClose, ...rest } = props;
  const { t } = useTranslation("kit");
  return (
    <Dialog
      {...rest}
      isQuestion
      onClose={onClose}
      actions={
        <>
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
        </>
      }
    />
  );
}
