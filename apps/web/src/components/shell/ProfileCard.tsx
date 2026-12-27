import type { MemberProfile, PresenceUser, VoiceModerationState } from "@voxly/shared";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ApiError, fetchMemberProfile } from "../../api.js";
import type { ProfileCardPerson } from "../../app/profileCardContext.js";
import { useServerRoles } from "../../app/serverRolesContext.js";
import type { Translate } from "../../app/types.js";
import { copyText } from "../../lib/copyText.js";
import type { LanguageCode } from "../../lib/i18n.js";
import type { MemberPresenceState } from "../../lib/memberDirectory.js";
import { formatDividerDate } from "../../lib/messages.js";
import { heldRoles } from "../../lib/roles.js";
import { AnchoredPopover, anchorReturnFocus, type PopoverAnchor } from "../ui/AnchoredPopover.js";
import { Avatar, avatarTint } from "../ui/Avatar.js";
import { CopyIcon, CrownIcon, EditIcon } from "../ui/Icons.js";
import { RoleLabels } from "../ui/RoleLabels.js";
import { PresenceDot } from "./AccountStatusMenu.js";
import { MemberActionMenu } from "./SidebarMenus.js";
import { useMemberMenu } from "./StageMemberActions.js";

/**
 * Who somebody is, opened from their name or avatar anywhere in the app.
 *
 * Nicknames repeat, so under the one this Server reads stands what does not
 * change: the Account's own nickname and the Mention code. What the directory
 * already told us draws at once; the rest is asked for on opening (ADR-0047).
 */
export function ProfileCard({
  person,
  anchor,
  serverId,
  member,
  presence,
  isSelf,
  voiceRoomId,
  moderation,
  language,
  t,
  onMention,
  onEditProfile,
  onSelectServer,
  onClose
}: {
  person: ProfileCardPerson;
  anchor: PopoverAnchor;
  serverId: string;
  /** Their row in the directory; undefined once they are no longer a member here. */
  member: PresenceUser | undefined;
  presence: MemberPresenceState;
  isSelf: boolean;
  /** The voice channel they are in, which is what makes voice actions apply. */
  voiceRoomId: string | null;
  moderation?: VoiceModerationState;
  language: LanguageCode;
  t: Translate;
  /** Absent where the channel on screen cannot be written in, or they cannot read it. */
  onMention?: () => void;
  onEditProfile: () => void;
  onSelectServer: (serverId: string) => void;
  onClose: () => void;
}) {
  const surfaceRef = useRef<HTMLDivElement | null>(null);
  const [loaded, setLoaded] = useState<MemberProfile | null>(null);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const userId = person.userId;
  const [gone, setGone] = useState(false);
  const isMember = Boolean(member) && !gone;
  // Another person's answer is never shown under this one's name.
  const profile = loaded?.userId === userId ? loaded : null;

  useEffect(() => {
    if (!isMember) return;
    let mounted = true;
    setFailed(false);
    void fetchMemberProfile(serverId, userId)
      .then((response) => {
        if (mounted) setLoaded(response.profile);
      })
      .catch((cause: unknown) => {
        if (!mounted) return;
        // They left between the press and the answer: nothing to retry.
        if (cause instanceof ApiError && cause.status === 404) setGone(true);
        else setFailed(true);
      });
    return () => {
      mounted = false;
    };
  }, [serverId, userId, isMember, attempt]);

  return (
    <AnchoredPopover
      anchor={anchor}
      placement="right-start"
      labelledBy="profileCardName"
      className="profile-card"
      initialFocus={surfaceRef}
      onClose={onClose}
    >
      <div ref={surfaceRef} tabIndex={-1} className="profile-card-surface">
        <ProfileCardContent
          person={person}
          serverId={serverId}
          member={isMember ? member : undefined}
          presence={presence}
          isSelf={isSelf}
          profile={profile}
          failed={failed}
          language={language}
          t={t}
          menu={
            member && isMember && !isSelf ? (
              <ProfileCardMenu
                member={member}
                voiceRoomId={voiceRoomId}
                moderation={moderation}
                returnFocus={anchorReturnFocus(anchor)}
                onClose={onClose}
              />
            ) : null
          }
          onRetry={() => setAttempt((value) => value + 1)}
          onMention={onMention}
          onEditProfile={onEditProfile}
          onSelectServer={onSelectServer}
        />
      </div>
    </AnchoredPopover>
  );
}

/** What the card says about somebody, apart from where it hangs and how it is fetched. */
export function ProfileCardContent({
  person,
  serverId,
  member,
  presence,
  isSelf,
  profile,
  failed,
  language,
  t,
  menu,
  onRetry,
  onMention,
  onEditProfile,
  onSelectServer
}: {
  person: ProfileCardPerson;
  serverId: string;
  member: PresenceUser | undefined;
  presence: MemberPresenceState;
  isSelf: boolean;
  /** Null until the server has answered. */
  profile: MemberProfile | null;
  failed: boolean;
  language: LanguageCode;
  t: Translate;
  menu?: ReactNode;
  onRetry: () => void;
  onMention?: () => void;
  onEditProfile: () => void;
  onSelectServer: (serverId: string) => void;
}) {
  const serverRoles = useServerRoles();
  const [copied, setCopied] = useState<"copied" | "failed" | null>(null);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(null), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const nickname = member?.nickname ?? person.nickname;
  const mentionCode = member?.mentionCode ?? person.mentionCode;
  const roles = member ? heldRoles(serverRoles, member) : [];
  const mutualServers = profile?.mutualServers ?? [];

  return (
    <>
      <div className="profile-card-banner" style={avatarTint(person.userId)} aria-hidden="true" />
      {menu}
      <Avatar userId={person.userId} name={nickname} className="profile-card-avatar" decorative={!member}>
        {member ? <PresenceDot state={presence} label={t(`presence.${presence}` as const)} /> : null}
      </Avatar>
      <div className="profile-card-body">
        <header className="profile-card-head">
          <h2 id="profileCardName">
            <span>{nickname}</span>
            {member?.role === "owner" ? (
              <span
                className="member-owner-crown"
                role="img"
                aria-label={t("member.serverOwner")}
                title={t("member.serverOwner")}
              >
                <CrownIcon />
              </span>
            ) : null}
            {member?.isBot ? (
              <span className="member-role-tag is-bot" title={t("member.botRole")}>
                {t("common.bot")}
              </span>
            ) : null}
          </h2>
          {member || mentionCode ? (
            <p className="profile-card-identity">
              {profile ? <span title={t("profileCard.accountNickname")}>{profile.accountNickname}</span> : null}
              {mentionCode ? <span className="mono">#{mentionCode}</span> : null}
            </p>
          ) : null}
        </header>
        {member ? (
          <div className="profile-card-actions">
            {isSelf ? (
              <button className="btn btn-primary" type="button" onClick={onEditProfile}>
                <EditIcon />
                <span>{t("shell.editProfile")}</span>
              </button>
            ) : onMention ? (
              <button className="btn btn-primary" type="button" onClick={onMention}>
                <span aria-hidden="true">@</span>
                <span>{t("profileCard.mention")}</span>
              </button>
            ) : null}
            {mentionCode ? (
              <button
                className="btn btn-ghost"
                type="button"
                onClick={() => void copyText(`#${mentionCode}`).then((ok) => setCopied(ok ? "copied" : "failed"))}
              >
                <CopyIcon />
                <span aria-live="polite">
                  {t(
                    copied === "copied"
                      ? "shell.mentionCodeCopied"
                      : copied === "failed"
                        ? "shell.mentionCodeCopyFailed"
                        : "profileCard.copyCode"
                  )}
                </span>
              </button>
            ) : null}
          </div>
        ) : (
          <p className="profile-card-note">{t("chat.formerMember")}</p>
        )}
        {member ? (
          <dl className="profile-card-facts">
            <div>
              <dt>{t("profileCard.memberSince")}</dt>
              <dd>
                {profile ? (
                  <time dateTime={profile.joinedAt}>{formatDividerDate(profile.joinedAt, language)}</time>
                ) : failed ? (
                  <button className="profile-card-retry" type="button" onClick={onRetry}>
                    {t("profileCard.loadFailed")}
                  </button>
                ) : (
                  <span className="profile-card-loading" role="status" aria-label={t("common.loading")} />
                )}
              </dd>
            </div>
            {roles.length ? (
              <div>
                <dt>{t("member.roles")}</dt>
                <dd>
                  <RoleLabels roles={roles} t={t} />
                </dd>
              </div>
            ) : null}
            {mutualServers.length ? (
              <div>
                <dt>{t("profileCard.mutualServers", { count: mutualServers.length })}</dt>
                <dd>
                  <ul className="profile-card-servers">
                    {mutualServers.map((server) => (
                      <li key={server.id}>
                        {server.id === serverId ? (
                          <span className="profile-card-server" aria-current="true">
                            {server.name}
                          </span>
                        ) : (
                          <button
                            className="profile-card-server"
                            type="button"
                            onClick={() => onSelectServer(server.id)}
                          >
                            {server.name}
                          </button>
                        )}
                      </li>
                    ))}
                  </ul>
                </dd>
              </div>
            ) : null}
          </dl>
        ) : null}
      </div>
    </>
  );
}

/** The ellipsis: the same menu their row has, so the card never offers a different set of actions. */
function ProfileCardMenu({
  member,
  voiceRoomId,
  moderation,
  returnFocus,
  onClose
}: {
  member: PresenceUser;
  voiceRoomId: string | null;
  moderation?: VoiceModerationState;
  returnFocus: HTMLElement | null;
  onClose: () => void;
}) {
  const menu = useMemberMenu(member, voiceRoomId, `profile-card:${member.userId}`, moderation);
  if (!menu) return null;
  // These open a dialog of their own; the card would only stand behind it. It
  // goes first, handing focus back, so the dialog keeps what it then takes.
  const instead = (open: () => void) => {
    onClose();
    requestAnimationFrame(open);
  };
  return (
    <div className="profile-card-menu">
      <MemberActionMenu
        {...menu.props}
        showProfile={false}
        onRename={() => instead(() => menu.props.onRename(returnFocus))}
        onRequestAction={(action) => instead(() => menu.props.onRequestAction(action))}
      />
    </div>
  );
}
