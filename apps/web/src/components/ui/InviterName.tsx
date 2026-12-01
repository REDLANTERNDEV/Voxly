import type { Translate } from "../../app/types.js";
import type { InviteTrailPerson } from "../../types.js";

/** An Inviter as shown beside their Invite: nickname here and Mention code, or Deleted member. */
export function InviterName({ person, t }: { person: InviteTrailPerson; t: Translate }) {
  if (person.state === "deleted" || person.nickname === null) return <strong>{t("common.deletedMember")}</strong>;
  return (
    <>
      <strong>{person.nickname}</strong>
      {person.mentionCode ? <span className="mono"> #{person.mentionCode}</span> : null}
    </>
  );
}
