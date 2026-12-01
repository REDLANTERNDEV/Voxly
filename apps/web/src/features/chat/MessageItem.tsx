import {
  maxMessageReactionKinds,
  type ChatMessage,
  type MessageMention,
  type PresenceUser,
  type PublicUser
} from "@voxly/shared";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ApiError } from "../../api.js";
import { initial } from "../../app/presentation.js";
import type { Translate } from "../../app/types.js";
import { ConfirmDialog } from "../../components/ui/Dialogs.js";
import { ArrowIcon, CloseIcon } from "../../components/ui/Icons.js";
import { clampContextMenuPosition } from "../../lib/contextMenu.js";
import { copyText } from "../../lib/copyText.js";
import { type LanguageCode } from "../../lib/i18n.js";
import { messageEmbeds, type MessageEmbed } from "../../lib/messageEmbeds.js";
import {
  aroundNickname,
  canWaveAt,
  formatMessageClock,
  formatMessageDateTime,
  formatMessageTimestamp,
  messageDeleteFailureCopy,
  messagePermissions
} from "../../lib/messages.js";
import type { TimeFormatPreference } from "../../lib/timeFormat.js";
import type { ExternalPreviewPreferences } from "../../lib/externalPreviewPreferences.js";
import { MessageBody } from "./MessageBody.js";
import { MessageReactions } from "./MessageReactions.js";
import { useAutoHeight } from "./useAutoHeight.js";
import { ChatComposerInput } from "./ChatComposerInput.js";
import {
  isMentioned,
  messageBodyText,
  selectedTextIn,
  trimMentionDraft,
  usesNativeMessageMenu
} from "../../lib/chatInteractions.js";
import { ReplyQuote } from "./ReplyQuote.js";
import { MessageToolbar } from "./MessageToolbar.js";
import { quickReactions, rememberEmoji, useRecentEmoji } from "../../lib/recentReactions.js";
import {
  reconcileMentionContent,
  noMemberIdentityChanges,
  type MemberIdentityChanges
} from "../../lib/memberIdentity.js";
import { useServerRoles } from "../../app/serverRolesContext.js";
import { RoleTintedName } from "../../components/ui/RoleTintedName.js";
import { memberColor } from "../../lib/roles.js";
export function MessageItem({
  message,
  user,
  language,
  timeFormat,
  externalPreviews,
  t,
  onUpdate,
  onDelete,
  onSuppressEmbed,
  onReply,
  onJumpToMessage,
  onShowEmbedOnce,
  onOpenPrivacySettings,
  revealedEmbedKeys,
  members,
  onlineUsers,
  canPin,
  onPin,
  onReact,
  onClearReactions,
  waved = false,
  onWave,
  identityChanges = noMemberIdentityChanges,
  grouped = false,
  readOnly = false
}: {
  message: ChatMessage;
  user: PublicUser;
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  externalPreviews: ExternalPreviewPreferences;
  t: Translate;
  onUpdate: (messageId: string, body: string, mentions: MessageMention[]) => Promise<void>;
  onDelete: (messageId: string) => Promise<void>;
  onSuppressEmbed: (messageId: string, embedKey: string) => Promise<void>;
  onReply: (message: ChatMessage) => void;
  onJumpToMessage: (messageId: string) => void;
  onShowEmbedOnce: (embedKey: string) => void;
  onOpenPrivacySettings: () => void;
  revealedEmbedKeys: ReadonlySet<string>;
  members: PresenceUser[];
  onlineUsers: PresenceUser[];
  canPin: boolean;
  onPin(messageId: string, pinned: boolean): Promise<void>;
  onReact(messageId: string, emoji: string, add: boolean): Promise<void>;
  onClearReactions(messageId: string, emoji?: string): Promise<void>;
  /** Whether this member already waved at this Welcome notice. */
  waved?: boolean;
  onWave?(messageId: string): Promise<void>;
  identityChanges?: MemberIdentityChanges;
  /** Continues the previous message's group: no avatar or author line of its own. */
  grouped?: boolean;
  /** Shown in a Listed channel the viewer cannot enter. */
  readOnly?: boolean;
}) {
  const [isEditing, setIsEditing] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [draft, setDraft] = useState(message.body);
  const [draftMentions, setDraftMentions] = useState(message.mentions);
  const resolvedDraft = reconcileMentionContent({ body: draft, mentions: draftMentions }, identityChanges);
  if (resolvedDraft.body !== draft || resolvedDraft.mentions !== draftMentions) {
    setDraft(resolvedDraft.body);
    setDraftMentions(resolvedDraft.mentions);
  }
  const [isBusy, setIsBusy] = useState(false);
  const [actionError, setActionError] = useState("");
  const [pendingEmbed, setPendingEmbed] = useState<MessageEmbed | null>(null);
  const [menuPosition, setMenuPosition] = useState<{ x: number; y: number } | null>(null);
  const [wavedNow, setWavedNow] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const quick = quickReactions(useRecentEmoji());
  const ownEmoji = new Set(
    message.reactionState.reactions
      .filter((reaction) => reaction.userIds.includes(user.id))
      .map((reaction) => reaction.emoji)
  );
  const existingEmoji = new Set(message.reactionState.reactions.map((reaction) => reaction.emoji));
  // Read when the menu opens: by the time an item is chosen the selection may be gone.
  const [menuSelection, setMenuSelection] = useState("");
  const articleRef = useRef<HTMLElement | null>(null);
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const editRef = useRef<HTMLTextAreaElement | null>(null);
  useAutoHeight(editRef, draft, { active: isEditing, viewportShare: 0.5 });
  const menuRef = useRef<HTMLDivElement | null>(null);
  const menuTriggerRef = useRef<HTMLButtonElement | null>(null);
  const permissions = messagePermissions({
    currentUserId: user.id,
    currentUserRole: canPin ? "owner" : "member",
    messageUserId: message.userId,
    messageKind: message.kind
  });
  const isNotice = message.kind === "memberJoined";
  const isOwn = message.userId === user.id;
  const displayNickname = message.authorDeleted ? t("common.deletedMember") : message.nickname;
  const serverRoles = useServerRoles();
  const author = members.find((member) => member.userId === message.userId);
  const authorColor = author ? memberColor(serverRoles, author) : null;
  // Anyone who can read a message can answer it, so every row has a menu.
  // A Listed channel the viewer cannot enter is read, never acted on (ADR-0037).
  const hasActions = !readOnly;
  const embeds = messageEmbeds(message.body, message.suppressedEmbedKeys);

  // Editing starts where the text ends, with the whole box in view.
  useEffect(() => {
    const field = editRef.current;
    if (!isEditing || !field) return;
    field.focus();
    field.setSelectionRange(field.value.length, field.value.length);
    field.closest(".message-edit")?.scrollIntoView({ block: "nearest" });
  }, [isEditing]);

  useEffect(() => {
    if (!menuPosition) return;

    menuRef.current?.querySelector<HTMLButtonElement>("[role='menuitem']")?.focus();
    function closeOnOutsidePointer(event: PointerEvent) {
      if (!menuRef.current?.contains(event.target as Node)) setMenuPosition(null);
    }
    function closeOnEscape(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      setMenuPosition(null);
      menuTriggerRef.current?.focus();
    }
    document.addEventListener("pointerdown", closeOnOutsidePointer);
    document.addEventListener("keydown", closeOnEscape);
    return () => {
      document.removeEventListener("pointerdown", closeOnOutsidePointer);
      document.removeEventListener("keydown", closeOnEscape);
    };
  }, [menuPosition]);

  function openMenu(x: number, y: number) {
    setMenuSelection(
      articleRef.current
        ? selectedTextIn(articleRef.current, window.getSelection(), articleRef.current.parentElement)
        : ""
    );
    setMenuPosition(
      clampContextMenuPosition({
        x,
        y,
        menuWidth: 160,
        menuHeight:
          50 +
          (permissions.canEdit ? 42 : 0) +
          (permissions.canDelete ? 42 : 0) +
          (canPin ? 84 : 0) +
          (isNotice ? 0 : 42) +
          42,
        viewportWidth: window.innerWidth,
        viewportHeight: window.innerHeight
      })
    );
  }

  function startEditing() {
    setDraft(message.body);
    setDraftMentions(message.mentions);
    setIsEditing(true);
  }

  async function reactQuickly(emoji: string, add: boolean) {
    if (add) rememberEmoji(emoji);
    setIsBusy(true);
    setActionError("");
    try {
      await onReact(message.id, emoji, add);
    } catch (error) {
      setActionError(t(error instanceof ApiError && error.status === 409 ? "chat.reactionLimit" : "chat.actionFailed"));
    } finally {
      setIsBusy(false);
    }
  }

  /** The selection when there is one, otherwise the message as it reads on screen. */
  async function copyMessage() {
    const text = menuSelection || (bodyRef.current ? messageBodyText(bodyRef.current) : message.body);
    if (!(await copyText(text))) setActionError(t("chat.copyFailed"));
  }

  async function saveEdit() {
    const retainedIds = new Set(message.mentions.map((mention) => mention.id));
    const { body, mentions } = trimMentionDraft(
      draft,
      draftMentions.filter((mention) => !mention.authorDeleted || retainedIds.has(mention.id))
    );
    if (!body) return;
    setIsBusy(true);
    setActionError("");
    try {
      await onUpdate(message.id, body, mentions);
      setIsEditing(false);
    } catch {
      setActionError(t("room.messageCouldNotSend"));
    } finally {
      setIsBusy(false);
    }
  }

  async function deleteCurrentMessage() {
    setIsBusy(true);
    setActionError("");
    try {
      await onDelete(message.id);
    } catch (error) {
      setActionError(messageDeleteFailureCopy(error instanceof ApiError ? error.status : undefined, t));
    } finally {
      setIsBusy(false);
    }
  }

  async function waveAtNotice() {
    if (!onWave) return;
    setIsBusy(true);
    setActionError("");
    try {
      await onWave(message.id);
      setWavedNow(true);
    } catch (error) {
      // Already waved from another Device: the button simply has nothing left to do.
      if (error instanceof ApiError && error.status === 409) setWavedNow(true);
      else setActionError(t("chat.welcomeWaveFailed"));
    } finally {
      setIsBusy(false);
    }
  }

  async function suppressCurrentEmbed(embed: MessageEmbed) {
    setIsBusy(true);
    setActionError("");
    try {
      await onSuppressEmbed(message.id, embed.key);
    } catch {
      setActionError(t("room.suppressEmbedError"));
    } finally {
      setIsBusy(false);
    }
  }

  return (
    <article
      ref={articleRef}
      data-message-id={message.id}
      data-message-author={displayNickname}
      data-message-author-id={message.userId}
      className={`message ${grouped ? "is-grouped" : ""} ${isEditing ? "is-editing" : ""} ${isNotice ? "message-notice" : ""} ${isOwn && !isNotice ? "message-own" : ""} ${isMentioned(message, user.id) ? "message-mentioned" : ""}`}
      onContextMenu={
        hasActions
          ? (event) => {
              if (usesNativeMessageMenu(event.target)) {
                setMenuPosition(null);
                return;
              }
              event.preventDefault();
              openMenu(event.clientX, event.clientY);
            }
          : undefined
      }
    >
      {isNotice ? (
        <span className="message-notice-mark" aria-hidden="true">
          <ArrowIcon />
        </span>
      ) : grouped ? (
        <span
          className="message-gutter-time mono"
          aria-hidden="true"
          title={formatMessageDateTime(message.createdAt, language, timeFormat)}
        >
          {formatMessageClock(message.createdAt, language, timeFormat)}
        </span>
      ) : (
        <span className={`avatar ${isOwn ? "owner" : ""}`}>
          {message.authorDeleted ? "—" : initial(message.nickname)}
        </span>
      )}
      <div className="message-content">
        {isNotice ? (
          <WelcomeNoticeLine
            nickname={displayNickname}
            createdAt={message.createdAt}
            language={language}
            timeFormat={timeFormat}
            t={t}
            canWave={canWaveAt(message, user.id, waved || wavedNow) && Boolean(onWave)}
            busy={isBusy}
            onWave={() => void waveAtNotice()}
          />
        ) : null}
        {isNotice ? null : (
          // A grouped row keeps its author and time for screen readers; sighted
          // readers have the name above and the time in the gutter on hover.
          <div className={`message-meta${grouped ? " sr-only" : ""}`}>
            <span className="message-author">
              <RoleTintedName as="span" name={displayNickname} color={message.authorDeleted ? null : authorColor} />
            </span>
            {message.pinnedAt ? <span className="message-pin-label">{t("chat.pinned")}</span> : null}
            {isMentioned(message, user.id) ? <span className="sr-only">{t("chat.mentioned")}</span> : null}
            <span className="message-time mono">
              <time dateTime={message.createdAt}>
                {formatMessageTimestamp(message.createdAt, language, new Date(), timeFormat)}
              </time>
              {message.editedAt ? (
                <span
                  className="message-edited"
                  title={t("room.editedAt", { time: formatMessageDateTime(message.editedAt, language, timeFormat) })}
                >
                  ({t("status.edited")})
                </span>
              ) : null}
            </span>
          </div>
        )}
        {message.replyToMessageId ? (
          <ReplyQuote
            reply={message.replyTo}
            t={t}
            onJump={onJumpToMessage}
            members={members}
            onlineUsers={onlineUsers}
          />
        ) : null}
        {isEditing ? (
          <div className="message-edit">
            <ChatComposerInput
              inputRef={editRef}
              label={t("common.edit")}
              body={draft}
              mentions={draftMentions}
              onChange={(body, mentions) => {
                setDraft(body);
                setDraftMentions(mentions);
              }}
              members={members}
              onlineUsers={onlineUsers}
              t={t}
              onSubmit={() => {
                if (!isBusy) void saveEdit();
              }}
              onEscape={() => setIsEditing(false)}
            />
            <div className="message-actions">
              <button className="btn btn-primary" type="button" disabled={isBusy} onClick={saveEdit}>
                {t("common.save")}
              </button>
              <button
                className="btn btn-ghost"
                type="button"
                disabled={isBusy}
                onClick={() => {
                  setDraft(message.body);
                  setDraftMentions(message.mentions);
                  setIsEditing(false);
                }}
              >
                {t("common.cancel")}
              </button>
            </div>
          </div>
        ) : isNotice ? null : (
          <>
            <div className="message-body" ref={bodyRef}>
              <MessageBody
                body={message.body}
                mentions={message.mentions}
                members={members}
                onlineUsers={onlineUsers}
                t={t}
              />
              {grouped && (message.editedAt || message.pinnedAt) ? (
                <span className="message-inline-meta" aria-hidden="true" data-copy-skip="">
                  {message.pinnedAt ? <span className="message-pin-label">{t("chat.pinned")}</span> : null}
                  {message.editedAt ? <span className="message-edited">({t("status.edited")})</span> : null}
                </span>
              ) : null}
            </div>
            {embeds.length > 0 ? (
              <div className="message-rich-embeds">
                {embeds.map((embed) => {
                  const provider = embedProviderLabel(embed.provider);
                  const previewEnabled = externalPreviews[embed.provider] || revealedEmbedKeys.has(embed.key);
                  return (
                    <section className={`message-embed is-${embed.provider}`} key={embed.key}>
                      <header className="message-embed-head">
                        <a href={embed.sourceUrl} target="_blank" rel="noopener noreferrer">
                          {provider}
                        </a>
                        {permissions.canDelete ? (
                          <button
                            className="message-embed-close"
                            type="button"
                            aria-label={t("room.suppressEmbed", { provider })}
                            title={t("room.suppressEmbed", { provider })}
                            disabled={isBusy}
                            onClick={() => setPendingEmbed(embed)}
                          >
                            <CloseIcon />
                          </button>
                        ) : null}
                      </header>
                      {previewEnabled ? (
                        <iframe
                          src={embed.embedUrl}
                          title={t("room.embedTitle", { provider })}
                          loading="lazy"
                          referrerPolicy="strict-origin-when-cross-origin"
                          sandbox="allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox allow-presentation"
                          allow="autoplay; clipboard-write; encrypted-media; fullscreen; picture-in-picture"
                          allowFullScreen
                        />
                      ) : (
                        <div className="message-embed-disabled">
                          <span>{t("room.previewOff")}</span>
                          <span aria-hidden="true">·</span>
                          <button type="button" onClick={() => onShowEmbedOnce(embed.key)}>
                            {t("room.previewShowOnce")}
                          </button>
                          <span aria-hidden="true">·</span>
                          <button type="button" onClick={onOpenPrivacySettings}>
                            {t("room.previewSettings")}
                          </button>
                        </div>
                      )}
                    </section>
                  );
                })}
              </div>
            ) : null}
          </>
        )}
        {!isEditing ? (
          <MessageReactions
            state={message.reactionState}
            userId={user.id}
            canModerate={canPin}
            members={members}
            t={t}
            onReact={(emoji, add) => onReact(message.id, emoji, add)}
            onClear={(emoji) => onClearReactions(message.id, emoji)}
            pickerOpen={pickerOpen}
            onPickerChange={setPickerOpen}
            readOnly={readOnly}
          />
        ) : null}
        {isBusy ? (
          <p className="chat-help" role="status">
            {t("common.loading")}…
          </p>
        ) : null}
        {actionError ? (
          <p className="error-text" aria-live="polite">
            {actionError}
          </p>
        ) : null}
      </div>
      {hasActions && !isEditing ? (
        <MessageToolbar
          t={t}
          nickname={displayNickname}
          quick={quick}
          own={ownEmoji}
          existing={existingEmoji}
          full={message.reactionState.reactions.length >= maxMessageReactionKinds}
          canEdit={permissions.canEdit}
          busy={isBusy}
          menuOpen={Boolean(menuPosition)}
          menuTriggerRef={menuTriggerRef}
          onQuickReact={(emoji, add) => void reactQuickly(emoji, add)}
          onOpenPicker={() => setPickerOpen(true)}
          onEdit={startEditing}
          onReply={() => onReply(message)}
          onOpenMenu={(trigger) => {
            const rect = trigger.getBoundingClientRect();
            openMenu(rect.right - 160, rect.bottom + 4);
          }}
        />
      ) : null}
      {menuPosition
        ? createPortal(
            <div
              ref={menuRef}
              className="message-context-menu"
              role="menu"
              aria-label={t("room.messageActions")}
              style={{ left: menuPosition.x, top: menuPosition.y }}
            >
              {isNotice ? null : (
                <button
                  role="menuitem"
                  type="button"
                  onClick={() => {
                    setMenuPosition(null);
                    setActionError("");
                    void copyMessage();
                  }}
                >
                  {t(menuSelection ? "chat.copySelection" : "chat.copyText")}
                </button>
              )}
              <button
                role="menuitem"
                type="button"
                onClick={() => {
                  setMenuPosition(null);
                  setPickerOpen(true);
                }}
              >
                {t("chat.addReactionPicker")}
              </button>
              <button
                role="menuitem"
                type="button"
                onClick={() => {
                  setMenuPosition(null);
                  onReply(message);
                }}
              >
                {t("room.reply")}
              </button>
              {permissions.canEdit ? (
                <button
                  role="menuitem"
                  type="button"
                  onClick={() => {
                    setMenuPosition(null);
                    startEditing();
                  }}
                >
                  {t("common.edit")}
                </button>
              ) : null}
              {canPin ? (
                <>
                  <button
                    role="menuitem"
                    type="button"
                    disabled={isBusy}
                    onClick={() => {
                      setMenuPosition(null);
                      setIsBusy(true);
                      setActionError("");
                      void onPin(message.id, !message.pinnedAt)
                        .catch(() => setActionError(t("chat.actionFailed")))
                        .finally(() => setIsBusy(false));
                    }}
                  >
                    {t(message.pinnedAt ? "chat.unpin" : "chat.pin")}
                  </button>
                  <button
                    role="menuitem"
                    type="button"
                    disabled={isBusy || message.reactionState.reactions.length === 0}
                    onClick={() => {
                      setMenuPosition(null);
                      setIsBusy(true);
                      setActionError("");
                      void onClearReactions(message.id)
                        .catch(() => setActionError(t("chat.actionFailed")))
                        .finally(() => setIsBusy(false));
                    }}
                  >
                    {t("chat.clearAllReactions")}
                  </button>
                </>
              ) : null}
              {permissions.canDelete ? (
                <button
                  className="is-danger"
                  role="menuitem"
                  type="button"
                  onClick={() => {
                    setMenuPosition(null);
                    setConfirmingDelete(true);
                  }}
                >
                  {t("common.delete")}
                </button>
              ) : null}
            </div>,
            document.body
          )
        : null}
      {confirmingDelete ? (
        <ConfirmDialog
          cancelLabel={t("common.cancel")}
          title={t("room.deleteMessageConfirm")}
          copy={t("room.deleteMessageCopy")}
          confirmLabel={t("common.delete")}
          onCancel={() => setConfirmingDelete(false)}
          onConfirm={() => {
            setConfirmingDelete(false);
            void deleteCurrentMessage();
          }}
        />
      ) : null}
      {pendingEmbed ? (
        <ConfirmDialog
          title={t("room.suppressEmbedTitle")}
          copy={t("room.suppressEmbedCopy")}
          confirmLabel={t("room.suppressEmbedConfirm")}
          cancelLabel={t("common.cancel")}
          onCancel={() => setPendingEmbed(null)}
          onConfirm={() => {
            const embed = pendingEmbed;
            setPendingEmbed(null);
            void suppressCurrentEmbed(embed);
          }}
        />
      ) : null}
    </article>
  );
}

/**
 * A Welcome notice in place of a message's author line and body. The sentence
 * is the viewer's own translation, with the member's nickname set apart.
 */
function WelcomeNoticeLine(props: {
  nickname: string;
  createdAt: string;
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  canWave: boolean;
  busy: boolean;
  onWave(): void;
}) {
  const { before, after } = aroundNickname((nickname) => props.t("chat.welcomeNotice", { nickname }));
  return (
    <>
      <p className="message-notice-line">
        <span className="message-notice-text">
          {before}
          <strong className="message-notice-name">{props.nickname}</strong>
          {after}
        </span>
        <span className="message-time mono">
          <time
            dateTime={props.createdAt}
            title={formatMessageDateTime(props.createdAt, props.language, props.timeFormat)}
          >
            {formatMessageTimestamp(props.createdAt, props.language, new Date(), props.timeFormat)}
          </time>
        </span>
      </p>
      {props.canWave ? (
        <button
          className="message-notice-wave"
          type="button"
          disabled={props.busy}
          aria-label={props.t("chat.welcomeWaveLabel", { nickname: props.nickname })}
          onClick={props.onWave}
        >
          <span aria-hidden="true">👋</span>
          {props.t("chat.welcomeWave")}
        </button>
      ) : null}
    </>
  );
}

export function embedProviderLabel(provider: MessageEmbed["provider"]) {
  if (provider === "youtube") return "YouTube";
  if (provider === "x") return "X / Twitter";
  if (provider === "vimeo") return "Vimeo";
  return "Spotify";
}
