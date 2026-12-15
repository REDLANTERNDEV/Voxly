import type {
  NotificationStateResponse,
  PublicUser,
  RoomNotificationSettingsRequest,
  ServerNotificationSettingsRequest
} from "@voxly/shared";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  advanceRoomReadState,
  fetchNotificationState,
  updateRoomNotificationSettings,
  updateServerNotificationSettings
} from "../api.js";
import { notifyFor, roomIndicators, roomStates } from "../lib/serverNotifications.js";

/** One coalesced refresh pipeline per authenticated Account; old replies never win. */
export function useServerNotifications(user: PublicUser | null, serverIds: string) {
  const [snapshot, setSnapshot] = useState<NotificationStateResponse | null>(null);
  const [error, setError] = useState(false);
  const [loadedFor, setLoadedFor] = useState<string | null>(null);
  const [clock, setClock] = useState(Date.now);
  const refreshRef = useRef<() => void>(() => undefined);
  const stateRef = useRef<{ userId: string; snapshot: NotificationStateResponse; offset: number } | null>(null);
  const userId = user?.id;
  const seenMessagesRef = useRef(new Map<string, number>());
  const refresh = useCallback(() => refreshRef.current(), []);
  useEffect(() => {
    setSnapshot(null);
    stateRef.current = null;
    seenMessagesRef.current.clear();
    setError(false);
    if (!userId) {
      refreshRef.current = () => undefined;
      return;
    }
    let disposed = false,
      busy = false,
      dirty = false,
      version = 0;
    let retry: ReturnType<typeof setTimeout> | undefined;
    const invalidate = () => {
      version++;
      dirty = true;
      void drain();
    };
    const drain = async () => {
      if (busy || disposed) return;
      busy = true;
      try {
        while (dirty && !disposed) {
          dirty = false;
          const requested = version;
          try {
            const next = await fetchNotificationState();
            if (disposed || requested !== version) continue;
            stateRef.current = { userId, snapshot: next, offset: Date.parse(next.serverTime) - Date.now() };
            setSnapshot(next);
            setLoadedFor(userId);
            setClock(Date.now());
            setError(false);
          } catch {
            if (disposed) return;
            setError(true);
            setLoadedFor(userId);
            clearTimeout(retry);
            retry = setTimeout(invalidate, 5_000);
          }
        }
      } finally {
        busy = false;
      }
    };
    refreshRef.current = invalidate;
    const resume = () => {
      setClock(Date.now());
      invalidate();
    };
    window.addEventListener("focus", resume);
    document.addEventListener("visibilitychange", resume);
    invalidate();
    return () => {
      disposed = true;
      clearTimeout(retry);
      refreshRef.current = () => undefined;
      window.removeEventListener("focus", resume);
      document.removeEventListener("visibilitychange", resume);
    };
  }, [userId]);
  useEffect(() => {
    if (!snapshot) return;
    const offset = stateRef.current?.offset ?? 0;
    const nextExpiry = Math.min(
      ...snapshot.servers
        .flatMap((server) => [server.mute, ...server.rooms.map((room) => room.mute)])
        .flatMap((mute) => (mute.mode === "until" ? [Date.parse(mute.until) - offset] : []))
        .filter((time) => time > clock)
    );
    if (!Number.isFinite(nextExpiry)) return;
    const timer = setTimeout(
      () => {
        setClock(Date.now());
        refresh();
      },
      Math.min(2_147_483_647, Math.max(1, nextExpiry - Date.now()))
    );
    return () => clearTimeout(timer);
  }, [snapshot, clock, refresh]);
  useEffect(refresh, [refresh, serverIds]);
  const markRead = useCallback(
    async (roomId: string, sequence: number) => {
      await advanceRoomReadState(roomId, sequence);
      refresh();
    },
    [refresh]
  );
  /** Mark a whole channel read, through the latest message the snapshot knows of. */
  const markRoomRead = useCallback(
    async (roomId: string) => {
      const room = stateRef.current?.snapshot.servers
        .flatMap((server) => server.rooms)
        .find((candidate) => candidate.roomId === roomId);
      if (!room || room.latestSequence <= room.lastReadSequence) return;
      await advanceRoomReadState(roomId, room.latestSequence);
      refresh();
    },
    [refresh]
  );
  // A settings reply is a whole snapshot; only the changed Server's settings
  // are taken from it, so a refresh in flight still decides the counts.
  const adopt = useCallback(
    (response: NotificationStateResponse, serverId: string) => {
      const current = stateRef.current;
      const confirmed = response.servers.find((server) => server.serverId === serverId);
      if (current && userId && current.userId === userId && confirmed) {
        const next = {
          ...current.snapshot,
          servers: current.snapshot.servers.map((server) =>
            server.serverId === serverId
              ? {
                  ...server,
                  mute: confirmed.mute,
                  level: confirmed.level,
                  rooms: server.rooms.map((room) => {
                    const settings = confirmed.rooms.find((candidate) => candidate.roomId === room.roomId);
                    return settings ? { ...room, level: settings.level, mute: settings.mute } : room;
                  })
                }
              : server
          )
        };
        stateRef.current = { userId, snapshot: next, offset: Date.parse(response.serverTime) - Date.now() };
        setSnapshot(next);
        setClock(Date.now());
      }
      refresh();
    },
    [refresh, userId]
  );
  const setServerSettings = useCallback(
    async (serverId: string, setting: ServerNotificationSettingsRequest) => {
      adopt(await updateServerNotificationSettings(serverId, setting), serverId);
    },
    [adopt]
  );
  const setRoomSettings = useCallback(
    async (roomId: string, setting: RoomNotificationSettingsRequest) => {
      const serverId = stateRef.current?.snapshot.servers.find((server) =>
        server.rooms.some((room) => room.roomId === roomId)
      )?.serverId;
      const response = await updateRoomNotificationSettings(roomId, setting);
      if (serverId) adopt(response, serverId);
      else refresh();
    },
    [adopt, refresh]
  );
  const messageAllowed = useCallback(
    (message: import("@voxly/shared").ChatMessage) => {
      if (message.sequence <= (seenMessagesRef.current.get(message.roomId) ?? 0)) return false;
      seenMessagesRef.current.set(message.roomId, message.sequence);
      // A Welcome notice counts as unread but never sounds or alerts: a join pings nobody.
      if (message.kind !== "message") return false;
      const current = stateRef.current;
      if (!current || current.userId !== userId) return false;
      const server = current.snapshot.servers.find((server) => server.serverId === message.serverId);
      return notifyFor(message, server, current.userId, Date.now() + current.offset);
    },
    [userId]
  );
  return {
    snapshot,
    error,
    refresh,
    /**
     * Null until this Account's read state has been asked for: a visit holds
     * off marking its channel read until then, so the NEW divider and the
     * new-messages bar can take where the unread messages began. A failed
     * read counts, so the cursor still moves while the snapshot is retried.
     */
    markRead: userId && loadedFor === userId ? markRead : null,
    markRoomRead,
    setServerSettings,
    setRoomSettings,
    messageAllowed,
    presentation: {
      roomIndicators: roomIndicators(snapshot, clock + (stateRef.current?.offset ?? 0)),
      roomNotificationStates: roomStates(snapshot),
      serverNotificationState: snapshot,
      serverNotificationTime: clock + (stateRef.current?.offset ?? 0),
      serverNotificationError: error,
      onServerNotificationSettingsChange: setServerSettings,
      onRoomNotificationSettingsChange: setRoomSettings,
      onMarkRoomRead: markRoomRead
    }
  };
}
