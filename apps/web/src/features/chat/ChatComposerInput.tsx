import type { MessageMention, PresenceUser, RoleSummary } from "@voxly/shared";
import {
  useEffect,
  useEffectEvent,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
  type ReactNode
} from "react";
import type { Translate } from "../../app/types.js";
import { shouldSubmitComposer } from "../../lib/messages.js";
import {
  editMentionRanges,
  mentionOptions,
  rebaseMentionSelection,
  type MentionOption
} from "../../lib/chatInteractions.js";
import { roleDisplayName } from "../../lib/roles.js";
import { useServerRoles } from "../../app/serverRolesContext.js";
import { EmojiIcon } from "../../components/ui/Icons.js";
import { EmojiPicker } from "./EmojiPicker.js";
import { avatarTint } from "../../components/ui/Avatar.js";
import { composerMentionEvent, mentionSelection } from "../../lib/composerMention.js";

export function ChatComposerInput({
  body,
  mentions,
  onChange,
  members,
  onlineUsers,
  t,
  inputRef,
  onSubmit,
  onEscape,
  label,
  id,
  placeholder,
  trailingControl,
  canMentionAllRoles = false,
  acceptsCardMentions = false
}: {
  body: string;
  mentions: MessageMention[];
  onChange(body: string, mentions: MessageMention[]): void;
  members: PresenceUser[];
  onlineUsers: PresenceUser[];
  t: Translate;
  inputRef?: RefObject<HTMLTextAreaElement | null>;
  onSubmit(): void;
  onEscape?(): void;
  label: string;
  id?: string;
  placeholder?: string;
  trailingControl?: ReactNode;
  /** Manage roles may Mention every Role, not only those anyone may. */
  canMentionAllRoles?: boolean;
  /** The channel's own composer, which Mention on a Profile card writes into. */
  acceptsCardMentions?: boolean;
}) {
  const roles = useServerRoles();
  const localRef = useRef<HTMLTextAreaElement | null>(null);
  const fieldRef = inputRef ?? localRef;
  const listId = useId();
  const [caret, setCaret] = useState(body.length);
  const [active, setActive] = useState(0);
  const [dismissed, setDismissed] = useState(false);
  const [picker, setPicker] = useState<HTMLElement | null>(null);
  const [composing, setComposing] = useState(false);
  const selection = useRef({ start: body.length, end: body.length });
  const pendingEdit = useRef<{ start: number; end: number; inputType: string } | null>(null);
  const previousContent = useRef({ body, mentions });
  const insertedMention = useRef<MessageMention | null>(null);
  // The browser's undo history restores text but knows nothing of Mentions, so
  // recent texts remember theirs and Ctrl+Z brings a real Mention back.
  const recentContent = useRef(new Map<string, MessageMention[]>());
  const match = /(?:^|\s)@([^\s@]*)$/.exec(body.slice(0, caret));
  const query = match?.[1] ?? "";
  const start = match ? caret - query.length - 1 : -1;
  const onlineIds = new Set(onlineUsers.map((member) => member.userId));
  const roleLabel = (role: RoleSummary) => roleDisplayName(role, t);
  const options: MentionOption[] = mentionOptions({
    members,
    onlineIds,
    roles,
    canMentionAllRoles,
    query,
    roleLabel
  });
  const optionText = (option: MentionOption) =>
    option.kind === "person"
      ? `@${option.member.nickname}`
      : option.kind === "role"
        ? `@${option.label}`
        : `@${option.kind}`;
  const showSuggestions =
    start >= 0 &&
    !composing &&
    !dismissed &&
    options.length > 0 &&
    !mentions.some((mention) => start >= mention.start && start < mention.end);

  useEffect(() => {
    if (showSuggestions)
      document
        .getElementById(`${listId}-${Math.min(active, options.length - 1)}`)
        ?.scrollIntoView({ block: "nearest" });
  }, [active, showSuggestions, listId, options.length]);

  useEffect(() => {
    const field = fieldRef.current;
    if (!field) return;
    const beforeInput = (event: InputEvent) => {
      pendingEdit.current = { start: field.selectionStart, end: field.selectionEnd, inputType: event.inputType };
    };
    field.addEventListener("beforeinput", beforeInput);
    return () => field.removeEventListener("beforeinput", beforeInput);
  }, [fieldRef]);

  useLayoutEffect(() => {
    const previous = previousContent.current;
    const identityChanged = previous.mentions.some((mention, index) => {
      const next = mentions[index];
      return (
        next?.id === mention.id &&
        (next.nickname !== mention.nickname ||
          next.authorDeleted !== mention.authorDeleted ||
          next.mentionCode !== mention.mentionCode)
      );
    });
    if (identityChanged && previous.body !== body) {
      const next = rebaseMentionSelection(previous.mentions, mentions, selection.current);
      selection.current = next;
      setCaret(next.start);
      const field = fieldRef.current;
      field?.setSelectionRange(next.start, next.end, field.selectionDirection ?? undefined);
    }
    previousContent.current = { body, mentions };
    const recent = recentContent.current;
    recent.delete(body);
    recent.set(body, mentions);
    if (recent.size > 100) recent.delete(recent.keys().next().value!);
  }, [body, mentions, fieldRef]);

  // Through the browser's own editing, so Ctrl+Z still reaches what was typed
  // before; handing React a new value would wipe the field's undo history.
  // The resulting input event runs onChange like any keystroke.
  function insertText(from: number, to: number, text: string) {
    const field = fieldRef.current;
    if (!field) return false;
    field.focus();
    field.setSelectionRange(from, to);
    return document.execCommand("insertText", false, text);
  }
  function placeCaret(position: number) {
    setCaret(position);
    selection.current = { start: position, end: position };
    requestAnimationFrame(() => {
      fieldRef.current?.focus();
      fieldRef.current?.setSelectionRange(position, position);
    });
  }
  function selectMention(index: number) {
    const option = options[index];
    if (option) insertMention(option, start, caret);
  }
  /** Replaces `from`–`to` with a Mention, after a space where the text before it needs one. */
  function insertMention(option: MentionOption, from: number, to: number) {
    const lead = from > 0 && !/\s/.test(body[from - 1]!) ? " " : "";
    const start = from + lead.length;
    const text = optionText(option);
    const next = body.slice(0, from) + lead + text + " " + body.slice(to);
    const ranges = editMentionRanges(body, next, mentions, { start: from, end: to });
    const base = {
      id: crypto.randomUUID(),
      start,
      end: start + text.length,
      nickname: option.kind === "person" ? option.member.nickname : "",
      mentionCode: option.kind === "person" ? (option.member.mentionCode ?? "") : "",
      authorDeleted: false,
      recipientIds: option.kind === "person" ? [option.member.userId] : []
    };
    const mention: MessageMention =
      option.kind === "person"
        ? { ...base, kind: "person", userId: option.member.userId }
        : option.kind === "role"
          ? {
              ...base,
              kind: "role",
              roleId: option.role.id,
              roleName: option.role.name,
              roleColor: option.role.color,
              roleKind: option.role.kind
            }
          : { ...base, kind: option.kind };
    insertedMention.current = mention;
    if (!insertText(from, to, `${lead}${text} `)) {
      insertedMention.current = null;
      onChange(
        next,
        [...ranges, mention].sort((a, b) => a.start - b.start)
      );
    }
    setDismissed(true);
    placeCaret(start + text.length + 1);
  }
  const mentionFromCard = useEffectEvent((member: PresenceUser) => {
    const { from, to } = mentionSelection(selection.current, body.length);
    insertMention({ kind: "person", section: "people", key: member.userId, member }, from, to);
  });
  useEffect(() => {
    if (!acceptsCardMentions) return;
    const listen = (event: Event) => mentionFromCard((event as CustomEvent<PresenceUser>).detail);
    window.addEventListener(composerMentionEvent, listen);
    return () => window.removeEventListener(composerMentionEvent, listen);
  }, [acceptsCardMentions]);
  return (
    <div className="chat-composer-input">
      <textarea
        ref={fieldRef}
        className="textarea"
        id={id}
        name="message"
        aria-label={label}
        placeholder={placeholder}
        value={body}
        rows={1}
        aria-autocomplete="list"
        aria-controls={showSuggestions ? listId : undefined}
        aria-expanded={showSuggestions}
        aria-activedescendant={showSuggestions ? `${listId}-${Math.min(active, options.length - 1)}` : undefined}
        onSelect={(event) => {
          const field = event.currentTarget;
          selection.current = { start: field.selectionStart, end: field.selectionEnd };
          setCaret(field.selectionStart);
        }}
        onChange={(event) => {
          const field = event.target;
          const edit = pendingEdit.current;
          pendingEdit.current = null;
          if (edit && edit.start === edit.end && field.value.length < body.length) {
            const removed = body.length - field.value.length;
            if (/Backward$/u.test(edit.inputType)) edit.start -= removed;
            else if (/Forward$/u.test(edit.inputType)) edit.end += removed;
            else {
              edit.start = field.selectionStart;
              edit.end = edit.start + removed;
            }
          }
          const ranges = editMentionRanges(body, field.value, mentions, edit ?? undefined);
          const inserted = insertedMention.current;
          insertedMention.current = null;
          const undoing = (event.nativeEvent as InputEvent).inputType?.startsWith("history");
          const restored = undoing ? recentContent.current.get(field.value) : undefined;
          onChange(
            field.value,
            restored ?? (inserted ? [...ranges, inserted].sort((a, b) => a.start - b.start) : ranges)
          );
          setCaret(event.target.selectionStart);
          selection.current = { start: event.target.selectionStart, end: event.target.selectionEnd };
          setActive(0);
          setDismissed(false);
        }}
        onCompositionStart={() => setComposing(true)}
        onCompositionEnd={() => setComposing(false)}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (showSuggestions && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
            event.preventDefault();
            setActive((current) => (current + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
            return;
          }
          if (showSuggestions && event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            selectMention(Math.min(active, options.length - 1));
            return;
          }
          if (event.key === "Escape") {
            event.preventDefault();
            if (showSuggestions) setDismissed(true);
            else onEscape?.();
            return;
          }
          if (
            shouldSubmitComposer({
              key: event.key,
              shiftKey: event.shiftKey,
              isComposing: event.nativeEvent.isComposing
            })
          ) {
            event.preventDefault();
            onSubmit();
          }
        }}
      />
      {trailingControl}
      {showSuggestions ? (
        <div className="mention-suggestions" id={listId} role="listbox" aria-label={t("chat.mentionSuggestions")}>
          {(["people", "collective", "roles"] as const).map((section, sectionIndex, sections) => {
            const rows = options
              .map((option, index) => ({ option, index }))
              .filter(({ option }) => option.section === section);
            if (!rows.length) return null;
            const earlier = sections.slice(0, sectionIndex).some((other) => options.some((o) => o.section === other));
            const heading =
              section === "people"
                ? query
                  ? t("chat.membersMatching", { query })
                  : t("chat.membersHeading")
                : section === "roles"
                  ? t("chat.rolesHeading")
                  : t("chat.collectiveHeading");
            const headingId = `${listId}-${section}`;
            return (
              <div className="mention-section" role="group" aria-labelledby={headingId} key={section}>
                {earlier ? <hr className="mention-separator" aria-hidden="true" /> : null}
                <div className={`mention-section-heading${section === "people" ? "" : " sr-only"}`} id={headingId}>
                  {heading}
                </div>
                {rows.map(({ option, index }) => {
                  const selected = Math.min(active, options.length - 1) === index;
                  const online = option.kind === "person" && onlineIds.has(option.member.userId);
                  return (
                    <button
                      type="button"
                      role="option"
                      tabIndex={-1}
                      id={`${listId}-${index}`}
                      key={option.key}
                      className={`mention-option is-${option.kind}`}
                      aria-selected={selected}
                      onMouseDown={(event) => event.preventDefault()}
                      onMouseEnter={() => setActive(index)}
                      onClick={() => selectMention(index)}
                    >
                      {option.kind === "person" ? (
                        <>
                          <span
                            className={`mention-avatar is-tinted${online ? " is-online" : ""}`}
                            style={avatarTint(option.member.userId)}
                            aria-hidden="true"
                          >
                            {option.member.nickname.slice(0, 1).toLocaleUpperCase()}
                          </span>
                          <span className="mention-name">{option.member.nickname}</span>
                          <small>
                            <span className="sr-only">
                              {`${t(option.member.role === "owner" ? "chat.owner" : "chat.member")}, ${t(online ? "chat.online" : "chat.offline")}, `}
                            </span>
                            #{option.member.mentionCode}
                          </small>
                        </>
                      ) : option.kind === "role" ? (
                        <>
                          <span
                            className="mention-name mention-role-name"
                            style={option.role.color ? { color: option.role.color } : undefined}
                          >
                            @{option.label}
                          </span>
                          <small>{t("chat.roleHelp")}</small>
                        </>
                      ) : (
                        <>
                          <span className="mention-name">@{option.kind}</span>
                          <small>{t(option.kind === "everyone" ? "chat.everyoneHelp" : "chat.hereHelp")}</small>
                        </>
                      )}
                    </button>
                  );
                })}
              </div>
            );
          })}
        </div>
      ) : null}
      <button
        type="button"
        className="chat-emoji-trigger icon-btn"
        aria-label={t("chat.addEmoji")}
        title={t("chat.addEmoji")}
        aria-haspopup="dialog"
        aria-expanded={picker !== null}
        onClick={(event) => {
          const field = fieldRef.current;
          if (field) selection.current = { start: field.selectionStart, end: field.selectionEnd };
          setPicker(picker ? null : event.currentTarget);
        }}
      >
        <EmojiIcon />
      </button>
      {picker ? (
        <EmojiPicker
          anchor={picker}
          placement="top-start"
          t={t}
          onClose={() => setPicker(null)}
          onSelect={(emoji) => {
            const { from, to } = mentionSelection(selection.current, body.length);
            const next = body.slice(0, from) + emoji + body.slice(to);
            if (!insertText(from, to, emoji))
              onChange(next, editMentionRanges(body, next, mentions, { start: from, end: to }));
            setPicker(null);
            setDismissed(true);
            placeCaret(from + emoji.length);
          }}
        />
      ) : null}
    </div>
  );
}
