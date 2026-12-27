import type { ChatMessage, PresenceUser } from "@voxly/shared";
import type { Translate } from "../../app/types.js";
import { ConfirmDialog } from "../../components/ui/Dialogs.js";
import type { LanguageCode } from "../../lib/i18n.js";
import type { TimeFormatPreference } from "../../lib/timeFormat.js";
import { MessagePreview } from "./MessagePreview.js";

/** Asked before a message is pinned or unpinned, showing which one. Holding Shift goes past it. */
export function PinConfirmDialog({
  message,
  pinning,
  members,
  language,
  timeFormat,
  t,
  onCancel,
  onConfirm
}: {
  message: ChatMessage;
  pinning: boolean;
  members: PresenceUser[];
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  onCancel(): void;
  onConfirm(): void;
}) {
  return (
    <ConfirmDialog
      title={t(pinning ? "chat.pinConfirmTitle" : "chat.unpinConfirmTitle")}
      copy={t(pinning ? "chat.pinConfirmCopy" : "chat.unpinConfirmCopy")}
      confirmLabel={t(pinning ? "chat.pinConfirm" : "chat.unpinConfirm")}
      cancelLabel={t("common.cancel")}
      tone={pinning ? "neutral" : "danger"}
      onCancel={onCancel}
      onConfirm={onConfirm}
    >
      <div className="pin-confirm-preview">
        <MessagePreview message={message} members={members} language={language} timeFormat={timeFormat} t={t} />
      </div>
      <p className="pin-confirm-tip">{t("chat.pinShiftTip")}</p>
    </ConfirmDialog>
  );
}
