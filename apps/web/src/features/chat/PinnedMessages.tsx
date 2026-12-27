import type { ChatMessage, PresenceUser } from "@voxly/shared";
import { useEffect, useRef, useState } from "react";
import { fetchPinnedMessages } from "../../api.js";
import type { Translate } from "../../app/types.js";
import { AnchoredPopover, type PopoverAnchor } from "../../components/ui/AnchoredPopover.js";
import { CloseIcon, PushPinIcon } from "../../components/ui/Icons.js";
import type { LanguageCode } from "../../lib/i18n.js";
import { reconcileMessageIdentity, type MemberIdentityChanges } from "../../lib/memberIdentity.js";
import type { TimeFormatPreference } from "../../lib/timeFormat.js";
import { MessagePreview, previewAuthor } from "./MessagePreview.js";
import { PinConfirmDialog } from "./PinConfirmDialog.js";

/** The channel's pinned messages, hanging from the pin button in its header. */
export function PinnedMessages({
  roomId,
  revision,
  identityChanges,
  members,
  anchor,
  language,
  timeFormat,
  t,
  onUnpin,
  onOpen,
  onClose
}: {
  roomId: string;
  revision: number;
  identityChanges: MemberIdentityChanges;
  members: PresenceUser[];
  anchor: PopoverAnchor;
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  /** Absent where the reader may not manage messages here. */
  onUnpin?(messageId: string): Promise<void>;
  onOpen(messageId: string): void;
  onClose(): void;
}) {
  const [messages, setMessages] = useState<ChatMessage[] | null>(null);
  const [error, setError] = useState(false);
  const [unpinFailed, setUnpinFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const [unpinning, setUnpinning] = useState<ChatMessage | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const titleRef = useRef<HTMLHeadingElement | null>(null);
  /** The × that asked, so saying no lands back on it. */
  const unpinTriggerRef = useRef<HTMLButtonElement | null>(null);
  const resolvedMessages = messages?.map((message) => reconcileMessageIdentity(message, identityChanges));
  if (resolvedMessages?.some((message, index) => message !== messages?.[index])) setMessages(resolvedMessages);
  useEffect(() => {
    let mounted = true;
    setError(false);
    void fetchPinnedMessages(roomId)
      .then((response) => {
        if (mounted) setMessages(response.messages);
      })
      .catch(() => {
        if (mounted) setError(true);
      });
    return () => {
      mounted = false;
    };
  }, [roomId, revision, retry, members]);

  function unpin(message: ChatMessage) {
    if (!onUnpin) return;
    setBusyId(message.id);
    setUnpinFailed(false);
    void onUnpin(message.id)
      .then(() => {
        setMessages((current) => current?.filter((item) => item.id !== message.id) ?? null);
        // Its button went with it; without this, focus would fall out of the list.
        titleRef.current?.focus();
      })
      .catch(() => setUnpinFailed(true))
      .finally(() => setBusyId(null));
  }

  return (
    <AnchoredPopover
      anchor={anchor}
      placement="bottom-end"
      labelledBy="pinnedMessagesTitle"
      className="pins-popover"
      initialFocus={titleRef}
      onClose={onClose}
    >
      <header className="pins-head">
        <PushPinIcon />
        <h2 id="pinnedMessagesTitle" ref={titleRef} tabIndex={-1}>
          {t("chat.pins")}
        </h2>
        <button className="icon-btn" type="button" aria-label={t("common.close")} onClick={onClose}>
          <CloseIcon />
        </button>
      </header>
      <div className="pins-body">
        {unpinFailed ? (
          <p className="error-text" role="alert">
            {t("chat.actionFailed")}
          </p>
        ) : null}
        {error ? (
          <div className="pins-status" role="alert">
            <p>{t("chat.actionFailed")}</p>
            <button className="btn btn-ghost" type="button" onClick={() => setRetry((value) => value + 1)}>
              {t("room.messageRetry")}
            </button>
          </div>
        ) : !messages ? (
          <p className="pins-status" role="status">
            {t("common.loading")}…
          </p>
        ) : messages.length === 0 ? (
          <div className="pins-empty">
            <PushPinIcon />
            <p>{t("chat.noPins")}</p>
            <small>{t("chat.pinsTip")}</small>
          </div>
        ) : null}
        <ul className="pins-list">
          {messages?.map((message) => {
            const nickname = previewAuthor(message, members, t);
            return (
              <li key={message.id}>
                <MessagePreview
                  message={message}
                  members={members}
                  language={language}
                  timeFormat={timeFormat}
                  t={t}
                  actions={
                    <span className="pins-actions">
                      <button
                        className="pins-jump"
                        type="button"
                        aria-label={t("chat.jumpFor", { nickname })}
                        onClick={() => onOpen(message.id)}
                      >
                        {t("chat.jump")}
                      </button>
                      {onUnpin ? (
                        <button
                          className="pins-unpin"
                          type="button"
                          disabled={busyId === message.id}
                          aria-label={t("chat.unpinFor", { nickname })}
                          title={t("chat.unpin")}
                          onClick={(event) => {
                            if (event.shiftKey) {
                              unpin(message);
                              return;
                            }
                            unpinTriggerRef.current = event.currentTarget;
                            setUnpinning(message);
                          }}
                        >
                          <CloseIcon />
                        </button>
                      ) : null}
                    </span>
                  }
                />
              </li>
            );
          })}
        </ul>
      </div>
      {unpinning ? (
        <PinConfirmDialog
          message={unpinning}
          pinning={false}
          members={members}
          language={language}
          timeFormat={timeFormat}
          t={t}
          onCancel={() => {
            setUnpinning(null);
            window.setTimeout(() => unpinTriggerRef.current?.focus(), 0);
          }}
          onConfirm={() => {
            const message = unpinning;
            setUnpinning(null);
            unpin(message);
          }}
        />
      ) : null}
    </AnchoredPopover>
  );
}
