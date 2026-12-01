import type {
  PresenceUser,
  PublicUser,
  RoleSummary,
  RoomSummary,
  VoiceModerationState,
  VoiceSnapshot
} from "@voxly/shared";
import { useState, type ComponentProps } from "react";
import { initial } from "../../app/presentation.js";
import type { MemberAction, Translate } from "../../app/types.js";
import { PresenceDot } from "./AccountStatusMenu.js";
import {
  canDisconnectMember,
  canMemberEnter,
  canModeratePerson as canModeratePersonFor,
  canMovePerson,
  canRenameMember,
  canVoiceModerate,
  type ModerationActor,
  countPeople,
  currentServerPresence,
  groupDirectoryMembers,
  memberPresenceState,
  type MemberPresenceState
} from "../../lib/memberDirectory.js";
import { DEFAULT_VOLUME_PERCENT } from "../../lib/voiceVolume.js";
import { groupOnlineByRole, memberColor, roleDisplayName } from "../../lib/roles.js";
import { CrownIcon } from "../ui/Icons.js";
import { RoleTintedName } from "../ui/RoleTintedName.js";
import {
  MemberActionMenu,
  memberActionMenuHeight,
  openSidebarMenuFromPointer,
  type SidebarActionMenuController
} from "./SidebarMenus.js";
export function MemberPanel({
  members,
  onlineUsers,
  selfPresence,
  voiceRooms,
  voiceSnapshots,
  currentUser,
  actor,
  memberVolumes,
  onMemberVolumeChange,
  onVoiceModeration,
  serverRoles,
  rolesMenuFor,
  onMoveMember,
  onRequestNickname,
  onRequestMemberAction,
  actionMenu,
  selfVoice,
  scopedToChannel = false,
  t
}: {
  members: PresenceUser[];
  onlineUsers: PresenceUser[];
  /** Your own dot, from the Status you picked rather than what others are told. */
  selfPresence?: MemberPresenceState;
  voiceRooms: RoomSummary[];
  voiceSnapshots: Record<string, VoiceSnapshot>;
  currentUser: PublicUser;
  /**
   * The member's own microphone and headset, when they are in a call. Absent
   * outside one, which is when there is nothing to silence.
   */
  selfVoice?: {
    mic: boolean;
    deafen: boolean;
    micEnabled: boolean;
    deafenEnabled: boolean;
    onToggle: (control: "mic" | "deafen") => void;
  };
  /** The viewer as an actor here; every action below reads its Permissions and rank (ADR-0038). */
  actor: ModerationActor | undefined;
  memberVolumes: Record<string, number>;
  onMemberVolumeChange: (userId: string, volume: number) => void;
  onVoiceModeration: (
    userId: string,
    moderation: Partial<VoiceModerationState>
  ) => Promise<{ moderation: VoiceModerationState }>;
  serverRoles: RoleSummary[];
  /** The member's Roles submenu, or undefined where the viewer may change none of their Roles. */
  rolesMenuFor: (user: PresenceUser) => ComponentProps<typeof MemberActionMenu>["roles"];
  onMoveMember: (userId: string, roomId: string) => void;
  onRequestNickname: (user: PresenceUser, returnFocus: HTMLButtonElement | null) => void;
  onRequestMemberAction: (user: PresenceUser, action: MemberAction, roomId?: string) => void;
  actionMenu: SidebarActionMenuController;
  /** True when the list is narrowed to the private channel on screen. */
  scopedToChannel?: boolean;
  t: Translate;
}) {
  const [query, setQuery] = useState("");
  const roomByMemberId = new Map<string, RoomSummary>();
  for (const room of voiceRooms) {
    for (const member of voiceSnapshots[room.id]?.members ?? []) {
      roomByMemberId.set(member.user.userId, room);
    }
  }
  const groupedMembers = groupDirectoryMembers(
    members,
    onlineUsers,
    currentServerPresence(currentUser, members),
    selfPresence === "invisible"
  );
  const normalizedQuery = query.trim().toLocaleLowerCase();
  const visibleOnline = normalizedQuery
    ? groupedMembers.online.filter((member) => member.nickname.toLocaleLowerCase().includes(normalizedQuery))
    : groupedMembers.online;
  const visibleOffline = normalizedQuery
    ? groupedMembers.offline.filter((member) => member.nickname.toLocaleLowerCase().includes(normalizedQuery))
    : groupedMembers.offline;
  const onlineGroups = groupOnlineByRole(serverRoles, visibleOnline);
  const renderMembers = (users: PresenceUser[], online: boolean) =>
    users.map((user) => {
      const voiceRoom = roomByMemberId.get(user.userId);
      const voiceMember = voiceRoom
        ? voiceSnapshots[voiceRoom.id]?.members.find((member) => member.user.userId === user.userId)
        : undefined;
      const isSelf = user.userId === currentUser.id;
      // Your own row shows the Status you picked, Invisible included, where
      // everyone else sees what the server told them.
      const presenceState = isSelf && selfPresence ? selfPresence : memberPresenceState(user, online);
      // Your own name is yours; somebody else's takes Manage members and rank.
      const canRename = isSelf || canRenameMember(actor, serverRoles, user);
      // The two self-silences belong on your own row here as much as in the rail.
      const selfControls = isSelf && selfVoice ? selfVoice : undefined;
      const canModerateRemote = canVoiceModerate(actor, serverRoles, user);
      const canModeratePerson = canModeratePersonFor(actor, serverRoles, user);
      const canDisconnect = canDisconnectMember(actor, user);
      const canMove = canMovePerson(actor, user);
      const roles = rolesMenuFor(user);
      const canAssignRoles = Boolean(roles);
      const hasRemoteActions = user.userId !== currentUser.id;
      const hasActions = hasRemoteActions || canRename || canAssignRoles || Boolean(selfControls);
      const menuHeight = memberActionMenuHeight({
        hasVolume: user.userId !== currentUser.id,
        canRename,
        canDisconnect: Boolean(voiceRoom && canDisconnect),
        canModerate: canModeratePerson,
        canVoiceModerate: Boolean(voiceRoom && canModerateRemote),
        canAssignRoles,
        canMove: Boolean(voiceRoom && canMove && voiceRooms.length > 1),
        hasSelfControls: Boolean(selfControls)
      });
      const menuKey = `directory-member:${user.userId}`;
      return (
        <div
          className={`member-row ${online ? "is-online" : "is-offline"}`}
          key={user.userId}
          onContextMenu={
            hasActions ? (event) => openSidebarMenuFromPointer(event, actionMenu, menuKey, 220, menuHeight) : undefined
          }
        >
          {/* A row is a picture and a name, the way Discord's is. Roles show
              through name colour, separate groups and the profile card, and
              voice through the channel rail, so neither repeats under the
              name. The owner's crown and a Bot's tag sit beside it. */}
          <span className="avatar">
            {initial(user.nickname)}
            <PresenceDot state={presenceState} label={t(`presence.${presenceState}` as const)} />
          </span>
          <span className="member-copy">
            <span className="member-name-line">
              <RoleTintedName name={user.nickname} color={memberColor(serverRoles, user)} />
              {user.role === "owner" ? (
                <span
                  className="member-owner-crown"
                  role="img"
                  aria-label={t("member.serverOwner")}
                  title={t("member.serverOwner")}
                >
                  <CrownIcon />
                </span>
              ) : null}
              {user.isBot ? (
                <span className="member-role-tag is-bot" title={t("member.botRole")}>
                  {t("common.bot")}
                </span>
              ) : null}
            </span>
          </span>
          {hasActions ? (
            <MemberActionMenu
              actionMenu={actionMenu}
              menuKey={menuKey}
              member={user}
              volume={
                user.userId !== currentUser.id ? (memberVolumes[user.userId] ?? DEFAULT_VOLUME_PERCENT) : undefined
              }
              onVolumeChange={
                user.userId !== currentUser.id ? (volume) => onMemberVolumeChange(user.userId, volume) : undefined
              }
              canRename={canRename}
              canDisconnect={Boolean(voiceRoom && canDisconnect)}
              canModerate={canModeratePerson}
              moderation={voiceRoom && canModerateRemote ? voiceMember?.moderation : undefined}
              onVoiceModeration={
                voiceRoom && canModerateRemote
                  ? (moderation) => {
                      void onVoiceModeration(user.userId, moderation);
                    }
                  : undefined
              }
              roles={roles}
              moveTargets={
                canMove && voiceRoom
                  ? voiceRooms.filter((room) => room.id !== voiceRoom.id && canMemberEnter(room, user, serverRoles))
                  : undefined
              }
              onMove={canMove && voiceRoom ? (roomId) => onMoveMember(user.userId, roomId) : undefined}
              selfControls={selfControls}
              onRename={(returnFocus) => onRequestNickname(user, returnFocus)}
              onRequestAction={(action) =>
                onRequestMemberAction(user, action, action === "disconnect" ? voiceRoom?.id : undefined)
              }
              t={t}
            />
          ) : null}
        </div>
      );
    });
  return (
    <aside className="member-panel">
      <div className="member-panel-toolbar">
        <strong>{t(scopedToChannel ? "channel.accessMembers" : "common.members")}</strong>
        <span>
          {countPeople(groupedMembers.online)} {t("common.online").toLocaleLowerCase()}
        </span>
      </div>
      <label className="member-panel-search">
        <span className="sr-only">{t("member.search")}</span>
        <input
          type="search"
          value={query}
          onChange={(event) => setQuery(event.currentTarget.value)}
          placeholder={t("member.search")}
        />
      </label>
      {normalizedQuery && visibleOnline.length === 0 && visibleOffline.length === 0 ? (
        <p className="member-panel-no-results">{t("member.noResults")}</p>
      ) : null}
      {/* A Role shown separately gathers its online members under its own
          heading, highest first; everyone else online stays under Online
          (ADR-0038, design decision 11). */}
      {onlineGroups.groups.map((group) => (
        <section className="member-section member-section-role" key={group.role.id}>
          <div className="member-section-head">
            <span className="label member-section-role-name">
              <RoleTintedName
                as="span"
                name={t("member.roleGroup", {
                  role: roleDisplayName(group.role, t),
                  count: countPeople(group.members)
                })}
                color={group.role.color}
              />
            </span>
          </div>
          {renderMembers(group.members, true)}
        </section>
      ))}
      {/* Online stays while it holds anyone, or while nobody has loaded yet. */}
      {onlineGroups.rest.length > 0 || onlineGroups.groups.length === 0 ? (
        <section className="member-section">
          <div className="member-section-head">
            <span className="label">{t("common.online")}</span>
            <span className="badge">{countPeople(onlineGroups.rest)}</span>
          </div>
          {visibleOnline.length === 0 && !normalizedQuery ? (
            <p className="muted small">{t("room.presenceWaiting")}</p>
          ) : (
            renderMembers(onlineGroups.rest, true)
          )}
        </section>
      ) : null}
      {visibleOffline.length > 0 ? (
        <section className="member-section member-section-offline">
          <div className="member-section-head">
            <span className="label">{t("common.offline")}</span>
            <span className="badge">{countPeople(visibleOffline)}</span>
          </div>
          {renderMembers(visibleOffline, false)}
        </section>
      ) : null}
    </aside>
  );
}
