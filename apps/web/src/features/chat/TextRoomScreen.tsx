import type { ChatMessage, ChatMessageReply, MessageMention, RoomUnreadState } from "@voxly/shared";
import type { FormEvent } from "react";
import { Fragment, useCallback, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import type { ShellActions, ShellModel } from "../../app/types.js";
import { ArrowIcon, CloseIcon, ReplyIcon, PushPinIcon, UsersIcon } from "../../components/ui/Icons.js";
import { EmptyState, RoomHeader } from "../../components/ui/Primitives.js";
import { MessageListSkeleton } from "../../components/AppShellSkeleton.js";
import {
  continuesGroup,
  formatDividerDate,
  formatMessageTimestamp,
  isMessageListNearBottom,
  messageListUpdateAction,
  wavedNotices
} from "../../lib/messages.js";
import { unreadBarText, unreadDividerIndex, unreadEntry, type UnreadEntry } from "../../lib/unreadMarkers.js";
import { composerDrafts } from "../../lib/composerDrafts.js";
import { messageListIds, type OutboxEntry } from "../../lib/messageOutbox.js";
import { requestSettingsSection } from "../../lib/settingsNavigation.js";
import { MessageItem } from "./MessageItem.js";
import { PendingMessageItem } from "./PendingMessageItem.js";
import { ChatComposerInput } from "./ChatComposerInput.js";
import { PinnedMessages } from "./PinnedMessages.js";
import { copySelectedMessages, trimMentionDraft } from "../../lib/chatInteractions.js";
import { useAutoHeight } from "./useAutoHeight.js";
import { ReplyQuote } from "./ReplyQuote.js";
import { canMemberRead } from "../../lib/memberDirectory.js";
import {
  reconcileMentionContent,
  reconcileReplyIdentity,
  type MemberIdentityChanges
} from "../../lib/memberIdentity.js";
import { useServerRoles } from "../../app/serverRolesContext.js";
type TextRoomProps = Pick<
  ShellModel,
  | "user"
  | "language"
  | "timeFormat"
  | "memberPanelOpen"
  | "externalPreviews"
  | "t"
  | "currentRoom"
  | "serverMembers"
  | "onlineUsers"
> &
  Pick<ShellActions, "onMemberPanelOpenChange"> & {
    messages: ChatMessage[];
    /** The room's recent history has not arrived yet, so an empty list says nothing. */
    historyLoading: boolean;
    contextMessages: ChatMessage[] | null;
    pinRevision: number;
    identityChanges: MemberIdentityChanges;
    canPin: boolean;
    /** Manage roles: every Role may be Mentioned, not only those anyone may. */
    canMentionAllRoles?: boolean;
    onOpenContext(messageId: string): Promise<void>;
    onBackToLatest(): Promise<void>;
    onPin(messageId: string, pinned: boolean): Promise<void>;
    onReact(messageId: string, emoji: string, add: boolean): Promise<void>;
    onClearReactions(messageId: string, emoji?: string): Promise<void>;
    onWave(messageId: string): Promise<void>;
    outbox: OutboxEntry[];
    onSendMessage: (body: string, replyTo: ChatMessageReply | null, mentions: MessageMention[]) => void;
    onRetrySend: (localId: string) => void;
    onDiscardSend: (localId: string) => void;
    onUpdateMessage: (messageId: string, body: string, mentions: MessageMention[]) => Promise<void>;
    onDeleteMessage: (messageId: string) => Promise<void>;
    onSuppressEmbed: (messageId: string, embedKey: string) => Promise<void>;
    /** This channel's unread state as the server last reported it. */
    unreadState?: RoomUnreadState;
    onMarkRoomRead(roomId: string): Promise<void>;
  };

export function TextRoomScreen(props: TextRoomProps) {
  // This screen is rebuilt per channel, so a Draft is picked back up from memory.
  const [kept] = useState(() => (props.currentRoom ? composerDrafts.read(props.user.id, props.currentRoom.id) : null));
  const [draft, setDraft] = useState(kept?.body ?? "");
  const [draftMentions, setDraftMentions] = useState<MessageMention[]>(kept?.mentions ?? []);
  const [pinsAnchor, setPinsAnchor] = useState<HTMLElement | null>(null);
  const headerPinsRef = useRef<HTMLButtonElement | null>(null);
  const phonePinsRef = useRef<HTMLButtonElement | null>(null);
  /** From a Pin notice's link: the list still hangs from the pin button on screen. */
  const openPins = () => {
    const shown = [headerPinsRef.current, phonePinsRef.current].find((button) => button?.getClientRects().length);
    setPinsAnchor(shown ?? listRef.current);
  };
  const [jumpTarget, setJumpTarget] = useState<string | null>(null);
  const [contextBusy, setContextBusy] = useState(false);
  const displayedMessages = props.contextMessages ?? props.messages;
  const wavedNoticeIds = wavedNotices(displayedMessages, props.user.id);
  const [replyTarget, setReplyTarget] = useState<ChatMessageReply | null>(kept?.replyTo ?? null);
  const resolvedDraft = reconcileMentionContent({ body: draft, mentions: draftMentions }, props.identityChanges);
  if (resolvedDraft.body !== draft || resolvedDraft.mentions !== draftMentions) {
    setDraft(resolvedDraft.body);
    setDraftMentions(resolvedDraft.mentions);
  }
  const resolvedReply = replyTarget ? reconcileReplyIdentity(replyTarget, props.identityChanges) : null;
  if (resolvedReply !== replyTarget) setReplyTarget(resolvedReply);
  const [error, setError] = useState("");
  const [hasNewMessages, setHasNewMessages] = useState(false);
  const [revealedEmbeds, setRevealedEmbeds] = useState<Set<string>>(() => new Set());
  // Taken once, before arriving here marks the channel read, so the divider
  // and the bar keep saying where the new messages began.
  const [entry, setEntry] = useState<UnreadEntry | null>(null);
  if (entry === null && props.unreadState) setEntry(unreadEntry(props.unreadState));
  const [barDismissed, setBarDismissed] = useState(false);
  const [dividerSeen, setDividerSeen] = useState(false);
  const dividerRef = useRef<HTMLDivElement | null>(null);
  const unreadStateRef = useRef(props.unreadState);
  useEffect(() => {
    unreadStateRef.current = props.unreadState;
  }, [props.unreadState]);
  const listRef = useRef<HTMLElement | null>(null);
  const composerRef = useRef<HTMLTextAreaElement | null>(null);
  const wasNearBottomRef = useRef(true);
  const previousMessageIdsRef = useRef<string[]>([]);
  const roomId = props.currentRoom?.id;
  const userId = props.user.id;
  // A Listed channel the viewer cannot enter is read-only, and a private
  // channel's Mention picker offers only those who can read it (ADR-0037).
  const readOnly = props.currentRoom ? !props.currentRoom.canEnter : false;
  const currentRoom = props.currentRoom;
  const serverRoles = useServerRoles();
  const mentionMembers = currentRoom
    ? props.serverMembers.filter((member) => canMemberRead(currentRoom, member, serverRoles))
    : props.serverMembers;
  useEffect(() => {
    if (roomId) composerDrafts.write(userId, roomId, { body: draft, mentions: draftMentions, replyTo: replyTarget });
  }, [userId, roomId, draft, draftMentions, replyTarget]);

  const scrollToLatest = useCallback((behavior: ScrollBehavior = "smooth") => {
    const list = listRef.current;
    if (!list) return;
    list.scrollTo({ top: list.scrollHeight, behavior });
    wasNearBottomRef.current = true;
    setHasNewMessages(false);
  }, []);

  useAutoHeight(composerRef, draft, { maxLines: 6, viewportShare: 0.4 });

  const resetRoomPresentation = useEffectEvent(() => {
    previousMessageIdsRef.current = messageListIds(
      displayedMessages.map((message) => message.id),
      props.outbox
    );
    wasNearBottomRef.current = true;
    setHasNewMessages(false);
    scrollToLatest("auto");
    setRevealedEmbeds(new Set());
  });
  useLayoutEffect(() => {
    resetRoomPresentation();
  }, [roomId, scrollToLatest]);

  useLayoutEffect(() => {
    const currentIds = messageListIds(
      displayedMessages.map((message) => message.id),
      props.outbox
    );
    if (props.contextMessages !== null) return;
    const action = messageListUpdateAction(previousMessageIdsRef.current, currentIds, wasNearBottomRef.current);
    previousMessageIdsRef.current = currentIds;
    if (action === "scroll") scrollToLatest("auto");
    if (action === "notify") setHasNewMessages(true);
  }, [displayedMessages, props.contextMessages, props.outbox, scrollToLatest]);

  function handleListScroll() {
    const list = listRef.current;
    if (!list) return;
    const isNearBottom = isMessageListNearBottom(list);
    wasNearBottomRef.current = isNearBottom;
    if (isNearBottom) setHasNewMessages(false);
  }

  // The composer hands the draft to the outbox and clears immediately. Delivery
  // failures surface on the message's own row, so nothing here blocks the next
  // keystroke or the next Enter.
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const { body, mentions } = trimMentionDraft(
      draft,
      draftMentions.filter((mention) => !mention.authorDeleted)
    );
    if (!body) {
      setError(props.t("room.writeBeforeSending"));
      return;
    }

    setError("");
    setDraft("");
    setDraftMentions([]);
    props.onSendMessage(body, replyTarget, mentions);
    setReplyTarget(null);
  }

  function startReply(message: ChatMessage) {
    setReplyTarget({
      kind: message.kind,
      messageId: message.id,
      userId: message.userId,
      nickname: message.nickname,
      authorDeleted: message.authorDeleted,
      body: message.body,
      mentions: message.mentions
    });
    composerRef.current?.focus();
  }

  // Coming back to the window is arriving again: what came in meanwhile is new.
  useEffect(() => {
    let away = false;
    const leave = () => {
      away = true;
    };
    const resume = () => {
      if (!away) return;
      away = false;
      const state = unreadStateRef.current;
      if (!state || state.unreadCount === 0) return;
      setEntry(unreadEntry(state));
      setBarDismissed(false);
      setDividerSeen(false);
    };
    window.addEventListener("blur", leave);
    window.addEventListener("focus", resume);
    return () => {
      window.removeEventListener("blur", leave);
      window.removeEventListener("focus", resume);
    };
  }, []);

  const dividerIndex = entry?.count ? unreadDividerIndex(displayedMessages, entry.lastReadSequence, userId) : -1;
  const firstUnread = dividerIndex >= 0 ? displayedMessages[dividerIndex] : undefined;
  // The bar leaves once the divider has been seen; the divider stays until the reader leaves.
  useEffect(() => {
    const divider = dividerRef.current;
    const list = listRef.current;
    if (!divider || !list || dividerSeen) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((item) => item.isIntersecting)) setDividerSeen(true);
      },
      { root: list }
    );
    observer.observe(divider);
    return () => observer.disconnect();
  }, [firstUnread?.id, dividerSeen]);
  const showUnreadBar = Boolean(entry?.count) && !barDismissed && !dividerSeen;
  const unreadSince = firstUnread
    ? formatMessageTimestamp(firstUnread.createdAt, props.language, new Date(), props.timeFormat)
    : null;
  const unreadText = unreadBarText(entry, unreadSince, props.t);

  // Highlighting rather than only scrolling: in a dense room the jump alone
  // leaves the reader hunting for which line they were sent to.
  function jumpToMessage(messageId: string) {
    const target = listRef.current?.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(messageId)}"]`);
    if (!target) {
      setContextBusy(true);
      setError("");
      void props
        .onOpenContext(messageId)
        .then(() => setJumpTarget(messageId))
        .catch(() => setError(props.t("chat.contextError")))
        .finally(() => setContextBusy(false));
      return;
    }
    target.scrollIntoView({ behavior: "smooth", block: "center" });
    target.classList.remove("is-jump-target");
    // Re-trigger the animation when the same message is jumped to twice.
    void target.offsetWidth;
    target.classList.add("is-jump-target");
  }

  useLayoutEffect(() => {
    if (!jumpTarget) return;
    const target = listRef.current?.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(jumpTarget)}"]`);
    if (!target) return;
    target.scrollIntoView({ behavior: "auto", block: "center" });
    target.classList.add("is-jump-target");
    setJumpTarget(null);
  }, [displayedMessages, jumpTarget]);

  return (
    <main className="main-panel" id="main-content">
      <RoomHeader
        title={props.currentRoom?.name ?? "lobby"}
        actions={
          <>
            <button
              className="btn btn-ghost"
              type="button"
              aria-haspopup="dialog"
              aria-label={props.t("chat.pins")}
              title={props.t("chat.pins")}
              ref={headerPinsRef}
              aria-expanded={pinsAnchor !== null}
              onClick={(event) => setPinsAnchor(pinsAnchor ? null : event.currentTarget)}
            >
              <PushPinIcon />
            </button>
            <button
              className="btn btn-ghost member-panel-toggle"
              type="button"
              aria-pressed={props.memberPanelOpen}
              aria-label={props.t("member.list")}
              title={props.t(props.memberPanelOpen ? "member.hideList" : "member.showList")}
              onClick={() => props.onMemberPanelOpenChange(!props.memberPanelOpen)}
            >
              <UsersIcon />
            </button>
          </>
        }
        subtitle={props.t("room.generalTalk")}
      />
      <div className="message-viewport chat-message-viewport">
        {showUnreadBar ? (
          <div className="chat-unread-bar" role="status">
            <button
              className="chat-unread-bar-jump"
              type="button"
              title={props.t("chat.newMessagesJump")}
              onClick={() => {
                if (firstUnread) jumpToMessage(firstUnread.id);
                else listRef.current?.scrollTo({ top: 0, behavior: "smooth" });
              }}
            >
              {unreadText}
            </button>
            <button
              className="chat-unread-bar-read"
              type="button"
              onClick={() => {
                setBarDismissed(true);
                if (roomId) void props.onMarkRoomRead(roomId).catch(() => setError(props.t("chat.actionFailed")));
              }}
            >
              {props.t("notify.markRead")}
            </button>
          </div>
        ) : null}
        <div className={`chat-history-controls${props.contextMessages !== null ? " is-history" : ""}`}>
          <button
            className="btn btn-ghost chat-phone-pins"
            type="button"
            aria-haspopup="dialog"
            aria-label={props.t("chat.pins")}
            title={props.t("chat.pins")}
            ref={phonePinsRef}
            aria-expanded={pinsAnchor !== null}
            onClick={(event) => setPinsAnchor(pinsAnchor ? null : event.currentTarget)}
          >
            <PushPinIcon />
          </button>
          {props.contextMessages !== null ? (
            <button
              className="btn btn-ghost"
              type="button"
              disabled={contextBusy}
              onClick={() => {
                setContextBusy(true);
                setError("");
                void props
                  .onBackToLatest()
                  .then(() => requestAnimationFrame(() => scrollToLatest("auto")))
                  .catch(() => setError(props.t("chat.actionFailed")))
                  .finally(() => setContextBusy(false));
              }}
            >
              {props.t("chat.backToLatest")}
            </button>
          ) : null}
        </div>
        <section
          className="message-list"
          ref={listRef}
          aria-label={props.t("room.messages")}
          onScroll={handleListScroll}
          onCopy={copySelectedMessages}
        >
          <div className="message-day">{props.t("room.today")}</div>
          {displayedMessages.length === 0 && props.outbox.length === 0 ? (
            props.historyLoading && !props.contextMessages ? (
              <MessageListSkeleton label={props.t("room.loadingMessages")} />
            ) : (
              <EmptyState title={props.t("room.noMessages")} copy={props.t("room.noMessagesCopy")} />
            )
          ) : (
            displayedMessages.map((message, index) => (
              <Fragment key={message.id}>
                {index === dividerIndex ? (
                  <div
                    className="chat-unread-divider"
                    ref={dividerRef}
                    role="separator"
                    aria-label={props.t("chat.newDividerLabel", {
                      date: formatDividerDate(message.createdAt, props.language)
                    })}
                  >
                    <span className="chat-unread-divider-date" aria-hidden="true">
                      {formatDividerDate(message.createdAt, props.language)}
                    </span>
                    <span className="chat-unread-divider-tag" aria-hidden="true">
                      {props.t("chat.newDivider")}
                    </span>
                  </div>
                ) : null}
                <MessageItem
                  message={message}
                  grouped={continuesGroup(displayedMessages[index - 1], message)}
                  readOnly={readOnly}
                  user={props.user}
                  members={props.serverMembers}
                  onlineUsers={props.onlineUsers}
                  canPin={props.canPin}
                  identityChanges={props.identityChanges}
                  onPin={props.onPin}
                  onReact={props.onReact}
                  onClearReactions={props.onClearReactions}
                  waved={wavedNoticeIds.has(message.id)}
                  onWave={props.onWave}
                  language={props.language}
                  timeFormat={props.timeFormat}
                  externalPreviews={props.externalPreviews}
                  t={props.t}
                  onUpdate={props.onUpdateMessage}
                  onDelete={props.onDeleteMessage}
                  onSuppressEmbed={props.onSuppressEmbed}
                  onReply={startReply}
                  onJumpToMessage={jumpToMessage}
                  onOpenPins={openPins}
                  onShowEmbedOnce={(embedKey) => setRevealedEmbeds((current) => new Set(current).add(embedKey))}
                  onOpenPrivacySettings={() => requestSettingsSection("privacy")}
                  revealedEmbedKeys={revealedEmbeds}
                />
              </Fragment>
            ))
          )}
          {props.outbox.map((entry, index) => (
            <PendingMessageItem
              key={entry.localId}
              entry={entry}
              grouped={continuesGroup(
                index === 0 ? displayedMessages.at(-1) : { userId: props.user.id, ...props.outbox[index - 1]! },
                {
                  userId: props.user.id,
                  createdAt: entry.createdAt,
                  replyToMessageId: entry.replyTo?.messageId ?? null
                }
              )}
              nickname={props.user.nickname}
              userId={props.user.id}
              language={props.language}
              timeFormat={props.timeFormat}
              t={props.t}
              onRetry={props.onRetrySend}
              onDiscard={props.onDiscardSend}
            />
          ))}
        </section>
        {hasNewMessages ? (
          <button className="new-messages-indicator" type="button" onClick={() => scrollToLatest()}>
            {props.t("room.newMessages")}
            <ArrowIcon />
          </button>
        ) : null}
      </div>
      <footer
        className="composer"
        onClick={(event) => {
          if (
            event.button === 0 &&
            event.target instanceof Element &&
            !event.target.closest("button, a, input, textarea, select, [role=button], .composer-reply")
          ) {
            // A click on the surrounding box also starts typing. Wait for the
            // click so an earlier text selection cannot block this gesture.
            composerRef.current?.focus();
          }
        }}
      >
        {readOnly ? (
          <p className="composer-read-only" role="note">
            {props.t("channel.readOnly")}
          </p>
        ) : null}
        {!readOnly && replyTarget ? (
          <div className="composer-reply">
            <span className="composer-reply-label" aria-hidden="true">
              <ReplyIcon />
            </span>
            <span className="composer-reply-target">
              {props.t("room.replyingTo", {
                nickname: replyTarget.authorDeleted ? props.t("common.deletedMember") : replyTarget.nickname
              })}
            </span>
            <ReplyQuote reply={replyTarget} t={props.t} hideAuthor members={props.serverMembers} />
            <button
              className="icon-btn"
              type="button"
              aria-label={props.t("room.replyCancel")}
              title={props.t("room.replyCancel")}
              onClick={() => {
                setReplyTarget(null);
                composerRef.current?.focus();
              }}
            >
              <CloseIcon />
            </button>
          </div>
        ) : null}
        {readOnly ? null : (
          <form onSubmit={submit}>
            <label className="form-field" htmlFor="messageInput">
              <span className="label composer-field-label">
                {props.t("room.messageLabel", { room: props.currentRoom?.name ?? "lobby" })}
              </span>
              <ChatComposerInput
                inputRef={composerRef}
                id="messageInput"
                label={props.t("room.messageLabel", { room: props.currentRoom?.name ?? "lobby" })}
                placeholder={props.t("room.chatPlaceholder")}
                body={draft}
                mentions={draftMentions}
                members={mentionMembers}
                onlineUsers={props.onlineUsers}
                canMentionAllRoles={props.canMentionAllRoles}
                acceptsCardMentions
                t={props.t}
                onChange={(body, mentions) => {
                  setDraft(body);
                  setDraftMentions(mentions);
                }}
                onSubmit={() => composerRef.current?.form?.requestSubmit()}
                onEscape={() => setReplyTarget(null)}
                trailingControl={
                  <button
                    className="btn btn-primary composer-send"
                    type="submit"
                    aria-label={props.t("common.send")}
                    title={props.t("common.send")}
                  >
                    <ArrowIcon />
                  </button>
                }
              />
            </label>
          </form>
        )}
        <p className="error-text" aria-live="polite">
          {error}
        </p>
      </footer>
      {pinsAnchor && roomId ? (
        <PinnedMessages
          anchor={pinsAnchor}
          language={props.language}
          timeFormat={props.timeFormat}
          onUnpin={props.canPin && !readOnly ? (messageId) => props.onPin(messageId, false) : undefined}
          roomId={roomId}
          revision={props.pinRevision}
          identityChanges={props.identityChanges}
          members={props.serverMembers}
          t={props.t}
          onClose={() => setPinsAnchor(null)}
          onOpen={(messageId) => {
            setPinsAnchor(null);
            jumpToMessage(messageId);
          }}
        />
      ) : null}
    </main>
  );
}
