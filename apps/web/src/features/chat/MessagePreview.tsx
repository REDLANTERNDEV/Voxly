import type { ChatMessage, PresenceUser } from "@voxly/shared";
import type { ReactNode } from "react";
import type { Translate } from "../../app/types.js";
import { Avatar } from "../../components/ui/Avatar.js";
import type { LanguageCode } from "../../lib/i18n.js";
import { formatMessageDateTime, formatMessageTimestamp } from "../../lib/messages.js";
import type { TimeFormatPreference } from "../../lib/timeFormat.js";
import { MessageBody } from "./MessageBody.js";

/** One message out of its channel: in the pinned messages, and in the question asked before pinning. */
export function MessagePreview({
  message,
  members,
  language,
  timeFormat,
  t,
  actions
}: {
  message: ChatMessage;
  members: PresenceUser[];
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  actions?: ReactNode;
}) {
  return (
    <article className="message-preview">
      <Avatar userId={message.authorDeleted ? null : message.userId} name={message.nickname} />
      <div className="message-preview-copy">
        <header>
          <strong>{previewAuthor(message, members, t)}</strong>
          <time
            className="mono"
            dateTime={message.createdAt}
            title={formatMessageDateTime(message.createdAt, language, timeFormat)}
          >
            {formatMessageTimestamp(message.createdAt, language, new Date(), timeFormat)}
          </time>
        </header>
        <div className="message-preview-body">
          {message.kind === "memberJoined" ? (
            t("chat.welcomeQuote")
          ) : (
            <MessageBody
              body={message.body}
              mentions={message.mentions}
              members={members}
              t={t}
              links={false}
              cards={false}
            />
          )}
        </div>
      </div>
      {actions}
    </article>
  );
}

/** The name the author reads as now, not the one they wrote under. */
export function previewAuthor(message: ChatMessage, members: PresenceUser[], t: Translate) {
  if (message.authorDeleted) return t("common.deletedMember");
  return members.find((member) => member.userId === message.userId)?.nickname ?? message.nickname;
}
