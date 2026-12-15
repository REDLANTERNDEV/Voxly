import {
  notificationMuteMinutes,
  type NotificationLevel,
  type NotificationMuteMinutes,
  type NotificationMuteRequest,
  type RoomNotificationLevel
} from "@voxly/shared";
import type { Translate } from "../../app/types.js";
import { MenuSubmenu } from "../MenuSubmenu.js";

const muteLabels = {
  15: "server.mute15m",
  60: "server.mute1h",
  180: "server.mute3h",
  480: "server.mute8h",
  1440: "server.mute24h"
} as const satisfies Record<NotificationMuteMinutes, string>;

const mutePresets = [
  ...notificationMuteMinutes.map((minutes) => ({ id: String(minutes), key: muteLabels[minutes] })),
  { id: "indefinite", key: "server.muteIndefinite" } as const
];

const levelKeys = {
  server: "notify.levelServer",
  all: "notify.levelAll",
  mentions: "notify.levelMentions",
  nothing: "notify.levelNothing"
} as const;

export function muteRequest(id: string): NotificationMuteRequest {
  return id === "indefinite"
    ? { mode: "indefinite" }
    : { mode: "timed", durationMinutes: Number(id) as NotificationMuteMinutes };
}

/**
 * The mute and Notification level rows shared by the server menu and a
 * channel's menu. A channel adds "Use server default"; a Server cannot follow
 * anything.
 */
export function NotificationMenuItems<Level extends NotificationLevel | RoomNotificationLevel>({
  scope,
  muted,
  level,
  onMute,
  onLevel,
  t
}: {
  scope: "server" | "channel";
  muted: boolean;
  level: Level;
  onMute(request: NotificationMuteRequest): void;
  onLevel(level: Level): void;
  t: Translate;
}) {
  const levels = (
    scope === "channel" ? ["server", "all", "mentions", "nothing"] : ["all", "mentions", "nothing"]
  ) as Level[];
  return (
    <>
      <MenuSubmenu
        label={t(scope === "channel" ? "notify.muteChannel" : "server.muteNotifications")}
        items={mutePresets.map((preset) => ({ id: preset.id, label: t(preset.key) }))}
        onSelect={(id) => onMute(muteRequest(id))}
      />
      {muted ? (
        <button type="button" role="menuitem" onClick={() => onMute({ mode: "enabled" })}>
          {t(scope === "channel" ? "notify.unmuteChannel" : "server.unmuteNotifications")}
        </button>
      ) : null}
      <MenuSubmenu
        label={t("notify.settings")}
        items={levels.map((choice) => ({
          id: choice,
          label: choice === level ? t("notify.current", { label: t(levelKeys[choice]) }) : t(levelKeys[choice])
        }))}
        onSelect={(id) => onLevel(id as Level)}
      />
    </>
  );
}
