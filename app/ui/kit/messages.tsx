import "./messages.css";
import { Text } from "react-aria-components/Text";
import {
  UNSTABLE_Toast as Toast,
  UNSTABLE_ToastContent as ToastContent,
  UNSTABLE_ToastQueue as ToastQueue,
  UNSTABLE_ToastRegion as ToastRegion,
} from "react-aria-components/Toast";
import { useTranslation } from "react-i18next";
import { Button } from "./button";

type Message = { text: string; onUndo?: () => void };

const SHORT = 1_800;
const WITH_UNDO = 8_000;

const queue = new ToastQueue<Message>({ maxVisibleToasts: 1 });

/** Says shortly what happened. A new message replaces the old one. */
export function showMessage(text: string, onUndo?: () => void) {
  queue.clear();
  queue.add({ text, ...(onUndo ? { onUndo } : {}) }, { timeout: onUndo ? WITH_UNDO : SHORT });
}

/** Where messages appear. `AppFrame` already has it. */
export function Messages() {
  const { t } = useTranslation("kit");
  return (
    <ToastRegion queue={queue} className="k-messages">
      {({ toast }) => (
        <Toast toast={toast} className="k-message k-nick">
          <ToastContent>
            <Text slot="title">{toast.content.text}</Text>
          </ToastContent>
          {toast.content.onUndo && (
            <Button
              look="link"
              onPress={() => {
                toast.content.onUndo?.();
                queue.close(toast.key);
              }}
            >
              {t("undo")}
            </Button>
          )}
        </Toast>
      )}
    </ToastRegion>
  );
}
