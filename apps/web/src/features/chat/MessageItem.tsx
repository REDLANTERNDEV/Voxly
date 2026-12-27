import {
  maxMessageReactionKinds,
  type ChatMessage,
  type MessageMention,
  type PresenceUser,
  type PublicUser
} from "@voxly/shared";
import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError } from "../../api.js";
import { useProfileCard, type ProfileCardPerson } from "../../app/profileCardContext.js";
import type { Translate } from "../../app/types.js";
import { ConfirmDialog } from "../../components/ui/Dialogs.js";
import { ContextMenu } from "../../components/ContextMenu.js";
import { PersonButton } from "../../components/shell/PersonButton.js";
import { MenuSeparator } from "../../components/shell/SidebarMenus.js";
import type { PopoverAnchor } from "../../components/ui/AnchoredPopover.js";
import { Avatar } from "../../components/ui/Avatar.js";
import {
  ArrowIcon,
  CloseIcon,
  CopyIcon,
  EditIcon,
  EmojiIcon,
  PushPinIcon,
  ReplyIcon,
  TrashIcon
} from "../../components/ui/Icons.js";
import type { ContextMenuDescriptor } from "../../lib/contextMenu.js";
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
  isNoticeKind,
  messagePermissions,
  sentenceParts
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
import { PinConfirmDialog } from "./PinConfirmDialog.js";
import { menuReactionCount, quickReactions, rememberEmoji, useRecentEmoji } from "../../lib/recentReactions.js";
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
  onOpenPins,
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
  onOpenPins: () => void;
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
  const [menu, setMenu] = useState<ContextMenuDescriptor | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const [confirmingPin, setConfirmingPin] = useState(false);
  const [wavedNow, setWavedNow] = useState(false);
  const [pickerAnchor, setPickerAnchor] = useState<PopoverAnchor | null>(null);
  const recentEmoji = useRecentEmoji();
  const quick = quickReactions(recentEmoji);
  const ownEmoji = new Set(
    message.reactionState.reactions
      .filter((reaction) => reaction.userIds.includes(user.id))
      .map((reaction) => reaction.emoji)
  );
  const existingEmoji = new Set(message.reactionState.reactions.map((reaction) => reaction.emoji));
  const reactionsFull = message.reactionState.reactions.length >= maxMessageReactionKinds;
  // Read when the menu opens: by the time an item is chosen the selection may be gone.
  const [menuSelection, setMenuSelection] = useState("");
  const articleRef = useRef<HTMLElement | null>(null);
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const editRef = useRef<HTMLTextAreaElement | null>(null);
  useAutoHeight(editRef, draft, { active: isEditing, viewportShare: 0.5 });
  const menuTriggerRef = useRef<HTMLButtonElement | null>(null);
  const permissions = messagePermissions({
    currentUserId: user.id,
    currentUserRole: canPin ? "owner" : "member",
    messageUserId: message.userId,
    messageKind: message.kind
  });
  const isNotice = isNoticeKind(message.kind);
  const isPinNotice = message.kind === "messagePinned";
  const isOwn = message.userId === user.id;
  const displayNickname = message.authorDeleted ? t("common.deletedMember") : message.nickname;
  const serverRoles = useServerRoles();
  const author = members.find((member) => member.userId === message.userId);
  const authorColor = author ? memberColor(serverRoles, author) : null;
  // Someone who has left keeps the name this message knew them by.
  const person: ProfileCardPerson | null = message.authorDeleted
    ? null
    : (author ?? { userId: message.userId, nickname: message.nickname });
  const openProfileCard = useProfileCard();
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

  function openMenu(x: number, y: number, fromTrigger = false) {
    setMenuSelection(
      articleRef.current
        ? selectedTextIn(articleRef.current, window.getSelection(), articleRef.current.parentElement)
        : ""
    );
    setMenu({
      key: `message:${message.id}`,
      position: { x, y },
      trigger: menuTriggerRef.current,
      toggles: fromTrigger
    });
  }

  /** Runs one of the row's own commands, reporting a failure on the row. */
  async function runAction(action: () => Promise<void>) {
    setIsBusy(true);
    setActionError("");
    try {
      await action();
    } catch {
      setActionError(t("chat.actionFailed"));
    } finally {
      setIsBusy(false);
    }
  }

  /** After a question asked from the row's menu: focus goes back to the button that menu hangs from. */
  function returnToRow() {
    window.setTimeout(() => {
      if (document.activeElement === document.body) menuTriggerRef.current?.focus({ preventScroll: true });
    }, 0);
  }

  const togglePin = () => runAction(() => onPin(message.id, !message.pinnedAt));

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
                setMenu(null);
                return;
              }
              event.preventDefault();
              openMenu(event.clientX, event.clientY);
            }
          : undefined
      }
    >
      {isNotice ? (
        <span className={`message-notice-mark ${isPinNotice ? "is-pin" : ""}`} aria-hidden="true">
          {isPinNotice ? <PushPinIcon /> : <ArrowIcon />}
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
        <Avatar
          userId={person ? message.userId : null}
          name={message.nickname}
          onClick={person && openProfileCard ? (event) => openProfileCard(person, event.currentTarget) : undefined}
        />
      )}
      <div className="message-content">
        {isPinNotice ? (
          <PinNoticeLine
            person={person}
            nickname={author?.nickname ?? displayNickname}
            createdAt={message.createdAt}
            language={language}
            timeFormat={timeFormat}
            t={t}
            onJump={message.replyTo ? () => onJumpToMessage(message.replyTo!.messageId) : undefined}
            onOpenPins={onOpenPins}
          />
        ) : isNotice ? (
          <WelcomeNoticeLine
            person={person}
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
            {/* A grouped row's name is for screen readers alone, so it is not a Tab stop nobody can see. */}
            <PersonButton className="message-author" person={grouped ? null : person}>
              <RoleTintedName as="span" name={displayNickname} color={message.authorDeleted ? null : authorColor} />
            </PersonButton>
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
        {/* A Pin notice points at its message in its own sentence. */}
        {message.replyToMessageId && !isPinNotice ? (
          <ReplyQuote reply={message.replyTo} t={t} onJump={onJumpToMessage} members={members} />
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
              <MessageBody body={message.body} mentions={message.mentions} members={members} t={t} />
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
            pickerAnchor={pickerAnchor}
            onPickerChange={setPickerAnchor}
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
          full={reactionsFull}
          canEdit={permissions.canEdit}
          busy={isBusy}
          pickerOpen={pickerAnchor !== null}
          menuOpen={Boolean(menu)}
          menuTriggerRef={menuTriggerRef}
          onQuickReact={(emoji, add) => void reactQuickly(emoji, add)}
          onOpenPicker={(trigger) => setPickerAnchor((current) => (current ? null : trigger))}
          onEdit={startEditing}
          onReply={() => onReply(message)}
          onOpenMenu={(trigger) => {
            if (menu) {
              setMenu(null);
              return;
            }
            const rect = trigger.getBoundingClientRect();
            openMenu(rect.right - 220, rect.bottom + 4, true);
          }}
        />
      ) : null}
      {menu ? (
        <ContextMenu descriptor={menu} role="menu" label={t("room.messageActions")} onClose={closeMenu}>
          <div className="context-menu-strip">
            {quickReactions(recentEmoji, menuReactionCount).map((emoji) => {
              const own = ownEmoji.has(emoji);
              return (
                <button
                  key={emoji}
                  role="menuitem"
                  type="button"
                  aria-label={t(own ? "chat.quickUnreact" : "chat.quickReact", { emoji })}
                  title={t(own ? "chat.quickUnreact" : "chat.quickReact", { emoji })}
                  className={own ? "is-active" : undefined}
                  disabled={isBusy || (reactionsFull && !existingEmoji.has(emoji))}
                  onClick={() => {
                    closeMenu();
                    void reactQuickly(emoji, !own);
                  }}
                >
                  {emoji}
                </button>
              );
            })}
          </div>
          <button
            role="menuitem"
            type="button"
            onClick={() => {
              closeMenu();
              setPickerAnchor({ ...menu.position, returnFocus: menu.trigger });
            }}
          >
            <span>{t("chat.addReactionPicker")}</span>
            <EmojiIcon />
          </button>
          <MenuSeparator />
          {permissions.canEdit ? (
            <button
              role="menuitem"
              type="button"
              onClick={() => {
                closeMenu();
                startEditing();
              }}
            >
              <span>{t("common.edit")}</span>
              <EditIcon />
            </button>
          ) : null}
          <button
            role="menuitem"
            type="button"
            onClick={() => {
              closeMenu();
              onReply(message);
            }}
          >
            <span>{t("room.reply")}</span>
            <ReplyIcon />
          </button>
          <MenuSeparator />
          {isNotice ? null : (
            <button
              role="menuitem"
              type="button"
              onClick={() => {
                closeMenu();
                setActionError("");
                void copyMessage();
              }}
            >
              <span>{t(menuSelection ? "chat.copySelection" : "chat.copyText")}</span>
              <CopyIcon />
            </button>
          )}
          {canPin && !isPinNotice ? (
            <button
              role="menuitem"
              type="button"
              disabled={isBusy}
              onClick={(event) => {
                closeMenu();
                if (event.shiftKey) void togglePin();
                else setConfirmingPin(true);
              }}
            >
              <span>{t(message.pinnedAt ? "chat.unpin" : "chat.pin")}</span>
              <PushPinIcon />
            </button>
          ) : null}
          <MenuSeparator />
          {canPin ? (
            <button
              className="is-danger"
              role="menuitem"
              type="button"
              disabled={isBusy || message.reactionState.reactions.length === 0}
              onClick={() => {
                closeMenu();
                void runAction(() => onClearReactions(message.id));
              }}
            >
              <span>{t("chat.clearAllReactions")}</span>
              <CloseIcon />
            </button>
          ) : null}
          {permissions.canDelete ? (
            <button
              className="is-danger"
              role="menuitem"
              type="button"
              onClick={() => {
                closeMenu();
                setConfirmingDelete(true);
              }}
            >
              <span>{t("common.delete")}</span>
              <TrashIcon />
            </button>
          ) : null}
        </ContextMenu>
      ) : null}
      {confirmingPin ? (
        <PinConfirmDialog
          message={message}
          pinning={!message.pinnedAt}
          members={members}
          language={language}
          timeFormat={timeFormat}
          t={t}
          onCancel={() => {
            setConfirmingPin(false);
            returnToRow();
          }}
          onConfirm={() => {
            setConfirmingPin(false);
            void togglePin().then(returnToRow);
          }}
        />
      ) : null}
      {confirmingDelete ? (
        <ConfirmDialog
          cancelLabel={t("common.cancel")}
          title={t("room.deleteMessageConfirm")}
          copy={t("room.deleteMessageCopy")}
          confirmLabel={t("common.delete")}
          onCancel={() => {
            setConfirmingDelete(false);
            returnToRow();
          }}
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
  person: ProfileCardPerson | null;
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
          <PersonButton person={props.person} className="message-notice-name">
            {props.nickname}
          </PersonButton>
          {after}
        </span>
        <NoticeTime {...props} />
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

/**
 * What a Pin notice says: who pinned, the message to go to, and the way into
 * the pinned messages. The message is plain words once it has been deleted.
 */
function PinNoticeLine(props: {
  person: ProfileCardPerson | null;
  nickname: string;
  createdAt: string;
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  onJump?: () => void;
  onOpenPins(): void;
}) {
  const parts = sentenceParts((values) => props.t("chat.pinNotice", values), ["nickname", "message", "pins"]);
  return (
    <p className="message-notice-line">
      <span className="message-notice-text">
        {parts.map((part) => {
          if ("text" in part) return part.text;
          if (part.slot === "nickname")
            return (
              <PersonButton key={part.slot} person={props.person} className="message-notice-name">
                {props.nickname}
              </PersonButton>
            );
          const label = props.t(part.slot === "message" ? "chat.pinNoticeMessage" : "chat.pinNoticePins");
          const onClick = part.slot === "message" ? props.onJump : props.onOpenPins;
          return onClick ? (
            <button key={part.slot} type="button" className="message-notice-link" onClick={onClick}>
              {label}
            </button>
          ) : (
            <span key={part.slot}>{label}</span>
          );
        })}
      </span>
      <NoticeTime {...props} />
    </p>
  );
}

function NoticeTime(props: { createdAt: string; language: LanguageCode; timeFormat: TimeFormatPreference }) {
  return (
    <span className="message-time mono">
      <time dateTime={props.createdAt} title={formatMessageDateTime(props.createdAt, props.language, props.timeFormat)}>
        {formatMessageTimestamp(props.createdAt, props.language, new Date(), props.timeFormat)}
      </time>
    </span>
  );
}

export function embedProviderLabel(provider: MessageEmbed["provider"]) {
  if (provider === "youtube") return "YouTube";
  if (provider === "x") return "X / Twitter";
  if (provider === "vimeo") return "Vimeo";
  return "Spotify";
}
