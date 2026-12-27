import type { PresenceUser, RoomSummary, VoiceModerationState } from "@voxly/shared";
import type { CSSProperties, MouseEvent, ReactNode } from "react";
import { useId, useRef } from "react";
import { useProfileCard } from "../../app/profileCardContext.js";
import type { MemberAction, Translate } from "../../app/types.js";
import {
  CloseIcon,
  EditIcon,
  HangUpIcon,
  HeadsetIcon,
  LeaveIcon,
  MicIcon,
  MoreIcon,
  ProfileIcon
} from "../../components/ui/Icons.js";
import { VolumeControl } from "../../components/ui/Primitives.js";
import { type ContextMenuDescriptor } from "../../lib/contextMenu.js";
import { roleDisplayName, type RoleLock, type RoleMenuRow } from "../../lib/roles.js";
import { MenuSubmenu } from "../MenuSubmenu.js";
import { ContextMenu } from "../ContextMenu.js";
export interface SidebarActionMenuController {
  active: ContextMenuDescriptor | null;
  close: () => void;
  open: (input: {
    key: string;
    x: number;
    y: number;
    menuWidth: number;
    menuHeight: number;
    trigger: HTMLButtonElement | null;
  }) => void;
}

export function SidebarMenuTrigger({
  actionMenu,
  menuKey,
  label,
  menuWidth,
  menuHeight,
  icon,
  className,
  title
}: {
  actionMenu: SidebarActionMenuController;
  menuKey: string;
  label: string;
  menuWidth: number;
  menuHeight: number;
  /** Replaces the ellipsis, as the gear does in a channel row. */
  icon?: ReactNode;
  /** Replaces the ellipsis trigger's own styling. */
  className?: string;
  title?: string;
}) {
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  return (
    <button
      ref={triggerRef}
      className={className ?? "sidebar-menu-trigger"}
      type="button"
      title={title}
      aria-label={label}
      aria-haspopup="dialog"
      aria-expanded={actionMenu.active?.key === menuKey}
      onClick={() => {
        const rect = triggerRef.current?.getBoundingClientRect();
        if (!rect) return;
        actionMenu.open({
          key: menuKey,
          x: rect.right - menuWidth,
          y: rect.bottom + 4,
          menuWidth,
          menuHeight,
          trigger: triggerRef.current
        });
      }}
    >
      {icon ?? <MoreIcon />}
    </button>
  );
}

export function openSidebarMenuFromPointer(
  event: MouseEvent<HTMLElement>,
  actionMenu: SidebarActionMenuController,
  key: string,
  menuWidth: number,
  menuHeight: number
) {
  event.preventDefault();
  actionMenu.open({
    key,
    x: event.clientX,
    y: event.clientY,
    menuWidth,
    menuHeight,
    trigger: null
  });
}

/**
 * Whether a press on a person's row was on the row itself: not on a control in
 * it, and not on a menu drawn from it, whose events bubble back through React.
 */
export function isRowPress(event: MouseEvent<HTMLElement>) {
  const target = event.target as Element;
  return event.currentTarget.contains(target) && !target.closest("button, a, input, [role='dialog']");
}

export function memberActionMenuHeight({
  hasVolume,
  canRename,
  canDisconnect,
  canModerate,
  canVoiceModerate = false,
  canAssignRoles = false,
  canMove = false,
  hasSelfControls = false
}: {
  hasVolume: boolean;
  canRename: boolean;
  canDisconnect: boolean;
  canModerate: boolean;
  canVoiceModerate?: boolean;
  canAssignRoles?: boolean;
  canMove?: boolean;
  hasSelfControls?: boolean;
}) {
  return (
    60 +
    (hasVolume ? 64 : 0) +
    (hasSelfControls ? 80 : 0) +
    (canRename ? 40 : 0) +
    (canAssignRoles ? 40 : 0) +
    (canVoiceModerate ? 80 : 0) +
    (canMove ? 40 : 0) +
    (canDisconnect ? 40 : 0) +
    (canModerate ? 80 : 0)
  );
}

export function MemberActionMenu({
  actionMenu,
  menuKey,
  member,
  volume,
  onVolumeChange,
  canRename,
  canDisconnect,
  canModerate,
  moderation,
  onVoiceModeration,
  roles,
  moveTargets,
  onMove,
  onRename,
  onRequestAction,
  selfControls,
  showTrigger = true,
  showProfile = true,
  t
}: {
  actionMenu: SidebarActionMenuController;
  menuKey: string;
  member: PresenceUser;
  volume?: number;
  onVolumeChange?: (volume: number) => void;
  canRename: boolean;
  canDisconnect: boolean;
  canModerate: boolean;
  moderation?: VoiceModerationState;
  onVoiceModeration?: (moderation: Partial<VoiceModerationState>) => void;
  /**
   * The member's Roles submenu (ADR-0038): every Role, ticked when held and
   * locked where the actor may not change it. Absent when the actor may change
   * none of them on this member.
   */
  roles?: { rows: RoleMenuRow[]; onToggle: (roleId: string, give: boolean) => void };
  /** Voice rooms this member may be moved to; empty hides the entry. */
  moveTargets?: RoomSummary[];
  onMove?: (roomId: string) => void;
  onRename: (returnFocus: HTMLButtonElement | null) => void;
  onRequestAction: (action: MemberAction) => void;
  /**
   * Your own microphone and headset, on your own row.
   *
   * The dock already has these as buttons, and this is the same two switches
   * where a member is already right-clicking themselves — which is where every
   * other application of this shape puts them, and where somebody looking for
   * "mute me" looks second.
   */
  selfControls?: {
    mic: boolean;
    deafen: boolean;
    /**
     * Whether each switch may be thrown at all — the same rules the dock
     * buttons follow. An owner's mute, and the AFK channel's, are not something
     * a member can undo from a menu any more than from the dock, and offering
     * it as if they could is the worse half of that.
     */
    micEnabled: boolean;
    deafenEnabled: boolean;
    onToggle: (control: "mic" | "deafen") => void;
  };
  showTrigger?: boolean;
  /** Off on the Profile card itself. */
  showProfile?: boolean;
  t: Translate;
}) {
  const label = t("member.actionsFor", { nickname: member.nickname });
  const openProfileCard = useProfileCard();
  const menuHeight = memberActionMenuHeight({
    hasVolume: volume !== undefined && Boolean(onVolumeChange),
    canRename,
    canDisconnect,
    canModerate,
    canVoiceModerate: Boolean(moderation && onVoiceModeration),
    canAssignRoles: Boolean(roles),
    canMove: Boolean(onMove && moveTargets && moveTargets.length > 0),
    hasSelfControls: Boolean(selfControls)
  });
  return (
    <>
      {showTrigger ? (
        <SidebarMenuTrigger
          actionMenu={actionMenu}
          menuKey={menuKey}
          label={label}
          menuWidth={220}
          menuHeight={menuHeight}
        />
      ) : null}
      {actionMenu.active?.key === menuKey ? (
        <ContextMenu descriptor={actionMenu.active} label={label} onClose={actionMenu.close}>
          {showProfile && openProfileCard ? (
            <button
              type="button"
              onClick={() => {
                const menu = actionMenu.active;
                actionMenu.close();
                if (menu) openProfileCard(member, menu.trigger ?? menu.anchor ?? menu.position);
              }}
            >
              <span>{t("profileCard.open")}</span>
              <ProfileIcon />
            </button>
          ) : null}
          <MenuSeparator />
          {volume !== undefined && onVolumeChange ? (
            <VolumeControl
              label={t("voice.memberVolume", { nickname: member.nickname })}
              value={volume}
              onChange={onVolumeChange}
            />
          ) : null}
          {selfControls ? (
            <>
              <button
                className={selfControls.mic ? "" : "is-danger"}
                type="button"
                role="menuitemcheckbox"
                aria-checked={!selfControls.mic}
                disabled={!selfControls.micEnabled}
                onClick={() => selfControls.onToggle("mic")}
              >
                <MicIcon off={!selfControls.mic} />
                <span>{selfControls.mic ? t("member.muteSelf") : t("member.unmuteSelf")}</span>
              </button>
              <button
                className={selfControls.deafen ? "is-danger" : ""}
                type="button"
                role="menuitemcheckbox"
                aria-checked={selfControls.deafen}
                disabled={!selfControls.deafenEnabled}
                onClick={() => selfControls.onToggle("deafen")}
              >
                <HeadsetIcon off={selfControls.deafen} />
                <span>{selfControls.deafen ? t("member.undeafenSelf") : t("member.deafenSelf")}</span>
              </button>
            </>
          ) : null}
          <MenuSeparator />
          {canRename ? (
            <button
              type="button"
              onClick={() => {
                const returnFocus = actionMenu.active?.trigger ?? null;
                actionMenu.close();
                onRename(returnFocus);
              }}
            >
              <span>{t("member.changeNickname")}</span>
              <EditIcon />
            </button>
          ) : null}
          {roles ? (
            <MemberRolesSubmenu nickname={member.nickname} rows={roles.rows} onToggle={roles.onToggle} t={t} />
          ) : null}
          <MenuSeparator />
          {moderation && onVoiceModeration ? (
            <>
              <button
                className={moderation.muted ? "is-danger" : ""}
                type="button"
                aria-pressed={moderation.muted}
                onClick={() => onVoiceModeration({ muted: !moderation.muted })}
              >
                <span>{moderation.muted ? t("member.ownerUnmute") : t("member.ownerMute")}</span>
                <MicIcon off={!moderation.muted} />
              </button>
              <button
                className={moderation.deafened ? "is-danger" : ""}
                type="button"
                aria-pressed={moderation.deafened}
                onClick={() => onVoiceModeration({ deafened: !moderation.deafened })}
              >
                <span>{moderation.deafened ? t("member.ownerUndeafen") : t("member.ownerDeafen")}</span>
                <HeadsetIcon off={!moderation.deafened} />
              </button>
            </>
          ) : null}
          {onMove && moveTargets && moveTargets.length > 0 ? (
            <MemberMoveSubmenu
              label={t("member.moveTo")}
              rooms={moveTargets}
              onSelect={(roomId) => {
                actionMenu.close();
                onMove(roomId);
              }}
            />
          ) : null}
          {canDisconnect ? (
            <button type="button" onClick={() => onRequestAction("disconnect")}>
              <span>{t("member.disconnect")}</span>
              <HangUpIcon />
            </button>
          ) : null}
          <MenuSeparator />
          {canModerate ? (
            <>
              <button className="is-danger" type="button" onClick={() => onRequestAction("kick")}>
                <span>{t("member.kick")}</span>
                <LeaveIcon />
              </button>
              <button className="is-danger" type="button" onClick={() => onRequestAction("ban")}>
                <span>{t("member.ban")}</span>
                <CloseIcon />
              </button>
            </>
          ) : null}
        </ContextMenu>
      ) : null}
    </>
  );
}

/**
 * Between two groups of a menu. Groups come and go with the viewer's
 * Permissions, so CSS drops one that has nothing on either side of it.
 */
export function MenuSeparator() {
  return <hr className="context-menu-separator" aria-hidden="true" />;
}

export function MemberMoveSubmenu({
  label,
  rooms,
  onSelect
}: {
  label: string;
  rooms: RoomSummary[];
  onSelect: (roomId: string) => void;
}) {
  return (
    <MenuSubmenu label={label} items={rooms.map((room) => ({ id: room.id, label: room.name }))} onSelect={onSelect} />
  );
}

/**
 * Roles › in a member's menu. Each row toggles one Role at once and the
 * flyout stays open, so several can be given in a row; the menu closes only by
 * the ordinary ways out. The answer comes back as the member's updated
 * `roleIds`, which is what ticks the box.
 */
export function MemberRolesSubmenu({
  nickname,
  rows,
  onToggle,
  t
}: {
  nickname: string;
  rows: RoleMenuRow[];
  onToggle: (roleId: string, give: boolean) => void;
  t: Translate;
}) {
  return (
    <MenuSubmenu
      label={t("member.roles")}
      panelLabel={t("member.rolesFor", { nickname })}
      className="member-roles-trigger"
    >
      {rows.map((row) => (
        <MemberRoleRow key={row.role.id} row={row} onToggle={onToggle} t={t} />
      ))}
    </MenuSubmenu>
  );
}

/**
 * One Role as a checkbox row. A locked row stays focusable, so a keyboard or
 * screen-reader user reaches it and hears why, but it does nothing: it is
 * `aria-disabled` rather than `disabled`, which would also hide its reason.
 */
export function MemberRoleRow({
  row,
  onToggle,
  t
}: {
  row: RoleMenuRow;
  onToggle: (roleId: string, give: boolean) => void;
  t: Translate;
}) {
  const reasonId = useId();
  const lockKeys: Record<RoleLock, "role.lockEveryone" | "role.lockOwnerOnly" | "role.lockBelowYours"> = {
    everyone: "role.lockEveryone",
    ownerOnly: "role.lockOwnerOnly",
    belowYours: "role.lockBelowYours"
  };
  const reason = row.lock ? t(lockKeys[row.lock]) : undefined;
  return (
    <button
      type="button"
      role="menuitemcheckbox"
      aria-checked={row.held}
      aria-disabled={row.lock ? true : undefined}
      title={reason}
      aria-describedby={reason ? reasonId : undefined}
      className={`member-role-option${row.lock ? " is-locked" : ""}`}
      onClick={() => {
        if (!row.lock) onToggle(row.role.id, !row.held);
      }}
    >
      <span className="member-role-check" aria-hidden="true" />
      <span
        className={`member-role-dot${row.role.color ? "" : " is-plain"}`}
        aria-hidden="true"
        style={row.role.color ? ({ "--role-color": row.role.color } as CSSProperties) : undefined}
      />
      <span className="member-role-name">{roleDisplayName(row.role, t)}</span>
      {reason ? (
        <span className="sr-only" id={reasonId}>
          {reason}
        </span>
      ) : null}
    </button>
  );
}
