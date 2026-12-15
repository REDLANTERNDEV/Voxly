import type { NotificationLevel, NotificationMuteRequest, RoomNotificationLevel } from "@voxly/shared";
import type { Translate } from "../../app/types.js";
import { MenuSubmenu } from "../MenuSubmenu.js";

const mutePresets = [
  { id: "15", key: "server.mute15m" },
  { id: "60", key: "server.mute1h" },
  { id: "180", key: "server.mute3h" },
  { id: "480", key: "server.mute8h" },
  { id: "1440", key: "server.mute24h" },
  { id: "indefinite", key: "server.muteIndefinite" }
] as const;

const levelKeys = {
  server: "notify.levelServer",
  all: "notify.levelAll",
  mentions: "notify.levelMentions",
  nothing: "notify.levelNothing"
} as const;

export function muteRequest(id: string): NotificationMuteRequest {
  return id === "indefinite"
    ? { mode: "indefinite" }
    : { mode: "timed", durationMinutes: Number(id) as 15 | 60 | 180 | 480 | 1440 };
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
