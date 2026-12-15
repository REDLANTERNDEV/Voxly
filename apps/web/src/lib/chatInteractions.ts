import type { ClipboardEvent } from "react";
import type { ChatMessage, MessageMentionInput, MessageReactionState, PresenceUser, RoleSummary } from "@voxly/shared";

/** Keep ranges through one textarea edit; editing a label makes it ordinary text. */
export function editMentionRanges<T extends MessageMentionInput>(
  before: string,
  after: string,
  mentions: T[],
  edit?: { start: number; end: number }
): T[] {
  if (before === after && (!edit || edit.start === edit.end)) return mentions;
  let start = edit?.start ?? 0;
  let oldEnd = edit?.end ?? before.length;
  let newEnd = oldEnd + after.length - before.length;
  // Input events and picker insertions supply the exact replaced range. Fall
  // back for external/undo changes only when that range cannot explain the edit.
  if (
    !edit ||
    newEnd < start ||
    before.slice(0, start) !== after.slice(0, start) ||
    before.slice(oldEnd) !== after.slice(newEnd)
  ) {
    start = 0;
    while (start < before.length && start < after.length && before[start] === after[start]) start++;
    oldEnd = before.length;
    newEnd = after.length;
    while (oldEnd > start && newEnd > start && before[oldEnd - 1] === after[newEnd - 1]) {
      oldEnd--;
      newEnd--;
    }
  }
  const delta = newEnd - oldEnd;
  return mentions.flatMap((mention) => {
    if (mention.end <= start) return [mention];
    if (mention.start >= oldEnd) return [{ ...mention, start: mention.start + delta, end: mention.end + delta }];
    return [];
  });
}

/** Keep the caret anchored to authored text when identity labels change length. */
export function rebaseMentionSelection(
  before: MessageMentionInput[],
  after: MessageMentionInput[],
  selection: { start: number; end: number }
) {
  const rebase = (position: number) => {
    let delta = 0;
    for (let index = 0; index < before.length; index++) {
      const old = before[index],
        next = after[index];
      if (!next || old.id !== next.id) return position;
      if (position <= old.start) return position + delta;
      if (position < old.end) return next.start + Math.min(position - old.start, next.end - next.start);
      delta = next.end - old.end;
    }
    return position + delta;
  };
  return { start: rebase(selection.start), end: rebase(selection.end) };
}

export function trimMentionDraft<T extends MessageMentionInput>(body: string, mentions: T[]) {
  const leading = body.length - body.trimStart().length;
  const trimmed = body.trim();
  return {
    body: trimmed,
    mentions: mentions
      .filter((mention) => mention.start >= leading && mention.end <= leading + trimmed.length)
      .map((mention) => ({ ...mention, start: mention.start - leading, end: mention.end - leading }))
  };
}

export function mergeReactionState(current: MessageReactionState, next: MessageReactionState) {
  return next.version >= current.version ? next : current;
}

export function isMentioned(message: Pick<ChatMessage, "mentions" | "userId">, userId: string) {
  return message.userId !== userId && message.mentions.some((mention) => mention.recipientIds.includes(userId));
}

export function mentionCandidates(members: PresenceUser[], onlineIds: Set<string>, query: string) {
  const normalized = query.toLocaleLowerCase();
  return members
    .filter(
      (member) =>
        !member.isBot &&
        Boolean(member.mentionCode) &&
        `${member.nickname} #${member.mentionCode}`.toLocaleLowerCase().includes(normalized)
    )
    .sort(
      (a, b) =>
        Number(onlineIds.has(b.userId)) - Number(onlineIds.has(a.userId)) ||
        a.nickname.localeCompare(b.nickname) ||
        a.mentionCode!.localeCompare(b.mentionCode!)
    );
}

/** One row of the Mention picker. */
export type MentionOption =
  | { section: "people"; kind: "person"; key: string; member: PresenceUser }
  | { section: "collective"; kind: "everyone" | "here"; key: string }
  | { section: "roles"; kind: "role"; key: string; role: RoleSummary; label: string };

/**
 * The Mention picker's rows in the order they are shown and moved through:
 * people first, then `@everyone` and `@here`, then Roles. A Role is offered
 * when anyone may Mention it, or to a member who may Mention every Role;
 * `@everyone` the Role is never offered, as it has its own label.
 */
export function mentionOptions(input: {
  members: PresenceUser[];
  onlineIds: Set<string>;
  roles: readonly RoleSummary[];
  canMentionAllRoles: boolean;
  query: string;
  roleLabel: (role: RoleSummary) => string;
}): MentionOption[] {
  const normalized = input.query.toLocaleLowerCase();
  const people: MentionOption[] = mentionCandidates(input.members, input.onlineIds, input.query).map((member) => ({
    section: "people",
    kind: "person",
    key: member.userId,
    member
  }));
  const collective: MentionOption[] = (["everyone", "here"] as const)
    .filter((kind) => kind.includes(normalized))
    .map((kind) => ({ section: "collective", kind, key: kind }));
  const roles: MentionOption[] = input.roles
    .filter((role) => role.kind !== "everyone" && (role.mentionable || input.canMentionAllRoles))
    .map((role) => ({ role, label: input.roleLabel(role) }))
    .filter(({ label }) => label.toLocaleLowerCase().includes(normalized))
    .sort((a, b) => b.role.position - a.role.position)
    .map(({ role, label }) => ({ section: "roles", kind: "role", key: `role:${role.id}`, role, label }));
  return [...people, ...collective, ...roles];
}

/** A message as copied: who wrote it, and the part of its body that was selected. */
export interface CopiedMessage {
  /** Two people may share a nickname, so a run is told by account. */
  authorId: string;
  author: string;
  text: string;
}

/**
 * Selected messages as plain text: one message is exactly what was selected of
 * it; several are named once per run of the same author.
 */
export function copiedMessagesText(messages: CopiedMessage[]) {
  if (messages.length < 2) return messages[0]?.text ?? "";
  return messages
    .map((message, index) => {
      const continues = messages[index - 1]?.authorId === message.authorId;
      return continues ? message.text : `${index > 0 ? "\n" : ""}${message.author}\n${message.text}`;
    })
    .join("\n");
}

/** A message body as written: without the "edited" and "pinned" marks drawn beside it. */
export function messageBodyText(body: Node) {
  const copy = body.cloneNode(true) as Element;
  copy.querySelectorAll("[data-copy-skip]").forEach((mark) => mark.remove());
  return copy.textContent ?? "";
}

function selectedBodyText(body: Element, range: Range) {
  const part = document.createRange();
  part.selectNodeContents(body);
  if (range.compareBoundaryPoints(Range.START_TO_START, part) > 0)
    part.setStart(range.startContainer, range.startOffset);
  if (range.compareBoundaryPoints(Range.END_TO_END, part) < 0) part.setEnd(range.endContainer, range.endOffset);
  const holder = document.createElement("div");
  holder.append(part.cloneContents());
  return messageBodyText(holder);
}

/**
 * The selection inside a message list, reduced to what people wrote. Times,
 * marks, reactions, previews and buttons sit between the bodies and are left
 * out. "" when the selection touches no message body.
 */
export function copiedMessages(list: ParentNode, selection: Selection | null) {
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) return "";
  // Firefox splits one drag into several ranges around unselectable text.
  const ranges = Array.from({ length: selection.rangeCount }, (_, index) => selection.getRangeAt(index));
  const messages: CopiedMessage[] = [];
  for (const body of Array.from(list.querySelectorAll("[data-message-author] .message-body"))) {
    const text = ranges
      .filter((range) => range.intersectsNode(body))
      .map((range) => selectedBodyText(body, range))
      .filter((part) => part.trim())
      .join("\n");
    const row = body.closest("[data-message-author]");
    if (!text || !row) continue;
    messages.push({
      authorId: row.getAttribute("data-message-author-id") ?? "",
      author: row.getAttribute("data-message-author") ?? "",
      text
    });
  }
  return copiedMessagesText(messages);
}

/** A message list's Copy: only what people wrote. A field being edited copies its own text. */
export function copySelectedMessages(event: ClipboardEvent<HTMLElement>) {
  if (event.target instanceof Element && event.target.closest("textarea, input")) return;
  const text = copiedMessages(event.currentTarget, window.getSelection());
  if (!text) return;
  event.preventDefault();
  event.clipboardData.setData("text/plain", text);
}

/**
 * The text a member selected that touches this message, or "" when nothing is
 * selected there. A selection running across several messages is copied whole,
 * since our menu replaces the browser's Copy; in a message list it reads as
 * Ctrl+C there would.
 */
export function selectedTextIn(node: Node, selection: Selection | null, list?: ParentNode | null) {
  if (!selection || selection.isCollapsed) return "";
  for (let index = 0; index < selection.rangeCount; index += 1) {
    if (selection.getRangeAt(index).intersectsNode(node)) {
      const text = (list && copiedMessages(list, selection)) || selection.toString();
      return text.trim() ? text : "";
    }
  }
  return "";
}

/** Real anchors retain the browser's menu, including their child text/icons. */
export function usesNativeMessageMenu(target: EventTarget | null) {
  return target instanceof Element && Boolean(target.closest("a[href], textarea, input"));
}
