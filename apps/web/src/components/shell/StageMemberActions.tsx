import type { PresenceUser, VoiceModerationState } from "@voxly/shared";
import { createContext, useContext, type ComponentProps, type ReactNode } from "react";
import { useProfileCard } from "../../app/profileCardContext.js";
import { memberRolesMenu, moderationActor } from "../../app/presentation.js";
import type { MemberAction, ShellActions, ShellModel } from "../../app/types.js";
import {
  canMemberEnter,
  canModeratePerson,
  canDisconnectMember,
  canMovePerson,
  canRenameMember,
  canVoiceModerate
} from "../../lib/memberDirectory.js";
import { DEFAULT_VOLUME_PERCENT } from "../../lib/voiceVolume.js";
import {
  isRowPress,
  MemberActionMenu,
  memberActionMenuHeight,
  openSidebarMenuFromPointer,
  type SidebarActionMenuController
} from "./SidebarMenus.js";

type StageActions = Pick<
  ShellModel,
  | "activeServerId"
  | "servers"
  | "serverRoles"
  | "user"
  | "rooms"
  | "memberVolumes"
  | "activeVoiceRoomId"
  | "controls"
  | "micLockedByRoom"
  | "voiceModeration"
  | "socketState"
  | "microphoneTestActive"
  | "t"
> &
  Pick<
    ShellActions,
    "onMemberVolumeChange" | "onVoiceModeration" | "onSetMemberRole" | "onMoveMember" | "onToggleControl"
  > & {
    actionMenu: SidebarActionMenuController;
    onRequestNickname(member: PresenceUser, returnFocus: HTMLElement | null): void;
    onRequestMemberAction(member: PresenceUser, action: MemberAction, roomId?: string): void;
  };

export const StageActionsContext = createContext<StageActions | null>(null);

/**
 * A member's menu as this viewer may use it, worked out once for the call area
 * and the Profile card. `roomId` is the voice channel they are in; without one
 * there is nothing to mute, move or disconnect. Null outside the app chrome.
 */
export function useMemberMenu(
  member: PresenceUser,
  roomId: string | null,
  menuKey: string,
  moderation?: VoiceModerationState
) {
  const props = useContext(StageActionsContext);
  if (!props) return null;
  const actor = moderationActor(props);
  const isRemote = member.userId !== props.user.id;
  const canRename = !isRemote || canRenameMember(actor, props.serverRoles, member);
  const canVoiceModerateMember = Boolean(roomId && moderation) && canVoiceModerate(actor, props.serverRoles, member);
  const canModerate = canModeratePerson(actor, props.serverRoles, member);
  const canDisconnect = Boolean(roomId) && canDisconnectMember(actor, member);
  const canMove = Boolean(roomId) && canMovePerson(actor, member);
  const roles = memberRolesMenu(props, member);
  const selfControls =
    !isRemote && props.activeVoiceRoomId
      ? {
          mic: props.controls.mic.on,
          deafen: props.controls.deafen.on,
          micEnabled:
            !props.micLockedByRoom &&
            !props.voiceModeration.muted &&
            props.controls.mic.enabled &&
            props.socketState === "live",
          deafenEnabled:
            !props.voiceModeration.deafened &&
            props.controls.deafen.enabled &&
            !props.microphoneTestActive &&
            props.socketState === "live",
          onToggle: props.onToggleControl
        }
      : undefined;
  const menuHeight = memberActionMenuHeight({
    hasVolume: isRemote,
    canRename,
    canDisconnect,
    canModerate,
    canVoiceModerate: canVoiceModerateMember,
    canAssignRoles: Boolean(roles),
    canMove: canMove && props.rooms.voice.length > 1,
    hasSelfControls: Boolean(selfControls)
  });
  return {
    actionMenu: props.actionMenu,
    menuHeight,
    props: {
      actionMenu: props.actionMenu,
      menuKey,
      member,
      volume: isRemote ? (props.memberVolumes[member.userId] ?? DEFAULT_VOLUME_PERCENT) : undefined,
      onVolumeChange: isRemote ? (volume: number) => props.onMemberVolumeChange(member.userId, volume) : undefined,
      canRename,
      canDisconnect,
      canModerate,
      moderation: canVoiceModerateMember ? moderation : undefined,
      onVoiceModeration: canVoiceModerateMember
        ? (value: Partial<VoiceModerationState>) => {
            void props.onVoiceModeration(member.userId, value);
          }
        : undefined,
      roles,
      moveTargets: canMove
        ? props.rooms.voice.filter((room) => room.id !== roomId && canMemberEnter(room, member, props.serverRoles))
        : undefined,
      onMove: canMove ? (target: string) => props.onMoveMember(member.userId, target) : undefined,
      selfControls,
      onRename: (focus: HTMLElement | null) => props.onRequestNickname(member, focus),
      onRequestAction: (action: MemberAction) => props.onRequestMemberAction(member, action, roomId ?? undefined),
      t: props.t
    } satisfies ComponentProps<typeof MemberActionMenu>
  };
}

export function StageMemberActions({
  member,
  roomId,
  moderation,
  children
}: {
  member: PresenceUser;
  roomId: string;
  moderation?: VoiceModerationState;
  children: ReactNode;
}) {
  const menuKey = `stage-member:${member.userId}`;
  const menu = useMemberMenu(member, roomId, menuKey, moderation);
  const openProfileCard = useProfileCard();
  if (!menu) return <>{children}</>;
  return (
    <div
      className="stage-member-actions"
      tabIndex={0}
      // A camera is its own button and keeps its press; the Profile is in the menu there.
      onClick={(event) => {
        if (isRowPress(event)) openProfileCard?.(member, event.currentTarget);
      }}
      onContextMenu={(event) => openSidebarMenuFromPointer(event, menu.actionMenu, menuKey, 220, menu.menuHeight)}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target === event.currentTarget) {
          event.preventDefault();
          openProfileCard?.(member, event.currentTarget);
          return;
        }
        if (event.key !== "ContextMenu" && !(event.shiftKey && event.key === "F10")) return;
        event.preventDefault();
        const rect = event.currentTarget.getBoundingClientRect();
        menu.actionMenu.open({
          key: menuKey,
          x: rect.right - 220,
          y: rect.bottom,
          menuWidth: 220,
          menuHeight: menu.menuHeight,
          trigger: null
        });
      }}
    >
      {children}
      <MemberActionMenu {...menu.props} />
    </div>
  );
}
