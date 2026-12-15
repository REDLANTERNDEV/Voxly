import type {
  AfkTimeoutMinutes,
  ServerWelcomeSettings,
  PresenceStatus,
  PresenceUser,
  PublicUser,
  RoleChange,
  RoleSummary,
  RoomSummary,
  ServerRoomLayout,
  VoiceModerationState,
  RoomAccessUpdate
} from "@voxly/shared";
import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import {
  createServer,
  createServerCategory,
  createServerRoom,
  deleteServer,
  deleteServerCategory,
  deleteServerRoom,
  disconnectVoiceMember,
  fetchServerDirectory,
  fetchServerRoles,
  setServerMemberRole,
  createServerRole,
  updateServerRole,
  reorderServerRoles,
  deleteServerRole,
  fetchServerRooms,
  fetchServers,
  moderateServerMember,
  moveVoiceMember,
  renameServerCategory,
  renameServerRoom,
  updateServerRoomAccess,
  updateServer,
  updateServerAfkTimeout,
  updateServerWelcome,
  updateServerMemberNickname,
  updateServerRoomLayout,
  updateVoiceModeration
} from "../api.js";
import { roomsForServer, type RoomHistory } from "../lib/channelState.js";
import { currentServerPresence } from "../lib/memberDirectory.js";
import { replacePresenceUser, replaceServerPresenceUserIfPresent } from "../lib/memberIdentity.js";
import { indexAfkRoom } from "../lib/idleActivity.js";
import { withRoleChanged, withRoleHeld } from "../lib/roles.js";
import { latestRequests } from "../lib/latestRequest.js";
import { defaultServerId, firstServerRoomPath } from "../lib/navigation.js";
import type { ServerSummary } from "../types.js";
import { serverPath } from "./navigation.js";
import { includeCurrentPresence, presenceFromUser, upsertPresence } from "./presentation.js";
import type { Route } from "./types.js";
import { desktopNotificationPath, type DesktopNotificationTarget } from "../lib/desktopNotifications.js";
import {
  channelsAreFresh,
  forgetChannels,
  landingRoom,
  lostRoomIds,
  noChannels,
  storeChannels,
  updateChannels,
  type ChannelsByServer,
  type ServerChannels
} from "../lib/serverChannels.js";

const noRoles: RoleSummary[] = [];
const noServerChannels: ChannelsByServer = {};

export function useWorkspaceController({
  user,
  route,
  navigate,
  roomHistory,
  roomServerIdsRef,
  routeRef
}: {
  user: PublicUser | null;
  route: Route;
  navigate(path: string): void;
  roomHistory: RoomHistory;
  roomServerIdsRef: RefObject<Record<string, string>>;
  routeRef: RefObject<Route>;
}) {
  // Set by the chat controller, which holds the history: drops what the client
  // holds for channels the member can no longer see.
  const forgetRoomsRef = useRef<(roomIds: string[]) => void>(() => undefined);
  const accountId = user?.id;
  const [servers, setServers] = useState<ServerSummary[]>([]);
  const [rolesByServer, setRolesByServer] = useState<Record<string, RoleSummary[]>>({});

  const [serverListReady, setServerListReady] = useState(false);
  const [serverListError, setServerListError] = useState(false);
  // The Server whose first list failed to load. Only a Server that has never
  // loaded can fail to show; one already in `channelsByServer` keeps its last
  // list when a refresh fails.
  const [failedRoomsServerId, setFailedRoomsServerId] = useState("");
  // Tagged with the Account it was loaded for and read only by that Account,
  // so another Account's channels, Hidden ones included, are never drawn, not
  // even for the one render before the reset below runs.
  const [channelsState, setChannelsState] = useState<{ accountId: string | undefined; byServer: ChannelsByServer }>({
    accountId,
    byServer: {}
  });
  const channelsByServer = channelsState.accountId === accountId ? channelsState.byServer : noServerChannels;
  // Read by handlers and by the background fetches, which must not restart
  // whenever any Server's list changes.
  const channelsByServerRef = useRef(channelsByServer);
  const accountIdRef = useRef(accountId);
  useEffect(() => {
    channelsByServerRef.current = channelsByServer;
    accountIdRef.current = accountId;
  });
  const setChannelsByServer = useCallback(
    (update: (current: ChannelsByServer) => ChannelsByServer) =>
      setChannelsState((state) => {
        const account = accountIdRef.current;
        return { accountId: account, byServer: update(state.accountId === account ? state.byServer : {}) };
      }),
    []
  );
  const [onlineUsersByServer, setOnlineUsersByServer] = useState<Record<string, PresenceUser[]>>({});
  const [serverMembersByServer, setServerMembersByServer] = useState<Record<string, PresenceUser[]>>({});
  // Accumulates across servers, like `channelsByServer`. Voice outlives navigation, so anything keyed off the room a member is
  // connected to has to survive them browsing elsewhere.
  const afkRoomIdsByServerRef = useRef<Record<string, string>>({});
  // Rebuilt from the server list, which every member receives, so the idle
  // clock uses the owner's setting rather than a client-side default.
  const afkTimeoutsByServerRef = useRef<Record<string, AfkTimeoutMinutes>>({});
  // Reactive, unlike the ref above, because the media layer has to react to it:
  // knowing a room is AFK is what keeps the local microphone track disabled, and
  // that cannot wait for a render that a ref would not trigger.
  const [afkRoomIds, setAfkRoomIds] = useState<string[]>([]);

  const indexRooms = useCallback(
    (nextRooms: RoomSummary[]) => {
      for (const room of nextRooms) roomServerIdsRef.current[room.id] = room.serverId;
      for (const serverId of new Set(nextRooms.map((room) => room.serverId))) {
        indexAfkRoom(afkRoomIdsByServerRef.current, serverId, nextRooms);
      }
      setAfkRoomIds((current) => {
        const next = Object.values(afkRoomIdsByServerRef.current).sort();
        return next.length === current.length && next.every((id, index) => id === current[index]) ? current : next;
      });
    },
    [roomServerIdsRef]
  );
  const activeServerId =
    route.name === "text" || route.name === "voice" || route.name === "owner"
      ? route.serverId
      : (servers[0]?.id ?? defaultServerId);
  const serverMembers = serverMembersByServer[activeServerId] ?? [];
  const serverRoles = rolesByServer[activeServerId] ?? noRoles;
  const onlineUsers = onlineUsersByServer[activeServerId] ?? (user ? [currentServerPresence(user, serverMembers)] : []);
  const activeChannels: ServerChannels | undefined = channelsByServer[activeServerId];
  const { rooms, categories, uncategorizedPosition } = activeChannels ?? noChannels;
  const activeRooms = useMemo(() => roomsForServer(rooms, activeServerId), [activeServerId, rooms]);
  const currentRoom = activeRooms.find(
    (room) =>
      (route.name === "text" || route.name === "voice") && room.id === route.roomId && room.serverId === route.serverId
  );
  const roomGroups = useMemo(
    () => ({
      text: activeRooms.filter((room) => room.kind === "text"),
      voice: activeRooms.filter((room) => room.kind === "voice")
    }),
    [activeRooms]
  );
  // Every loaded Server's voice rooms, not only the viewed one's: the workspace
  // rail badges each Server by who is in its voice channels. The server already
  // pushes those rosters to every member who may read the channel; this only
  // asks for the starting copy. Keyed on the ids so a switch asks nothing again.
  const voiceRoomKey = useMemo(
    () =>
      Object.values(channelsByServer)
        .flatMap((channels) => channels.rooms)
        .filter((room) => room.kind === "voice")
        .map((room) => room.id)
        .sort()
        .join(","),
    [channelsByServer]
  );
  const voiceRoomIds = useMemo(() => (voiceRoomKey ? voiceRoomKey.split(",") : []), [voiceRoomKey]);
  // The text channel a switch to each other Server would open, the same choice
  // `selectServer` makes, so its history can be fetched before the click.
  const landingRoomIds = useMemo(
    () =>
      Object.entries(channelsByServer)
        .filter(([serverId]) => serverId !== activeServerId)
        .map(([serverId, channels]) => landingRoom(channels, roomHistory[serverId]?.text))
        .filter((room) => room?.kind === "text")
        .map((room) => room!.id)
        .sort()
        .join(","),
    [channelsByServer, activeServerId, roomHistory]
  );

  const refreshServerDirectory = useCallback(
    (serverId: string) =>
      fetchServerDirectory(serverId).then((response) => {
        setServerMembersByServer((current) => ({ ...current, [serverId]: response.members }));
      }),
    []
  );

  /**
   * A Server's Roles and what they now make this member. Asked again on every
   * `server:rolesChanged`, because any change to anyone's Roles can change the
   * viewer's own Permissions, and only the server works those out (ADR-0038).
   */
  const refreshServerRoles = useCallback(
    (serverId: string) =>
      fetchServerRoles(serverId).then((response) => {
        setRolesByServer((current) => ({ ...current, [serverId]: response.roles }));
        setServers((current) =>
          current.map((server) =>
            server.id === serverId ? { ...server, permissions: response.permissions, rank: response.rank } : server
          )
        );
      }),
    []
  );

  // When each Server's list last arrived. Realtime `server:roomsChanged` keeps a
  // stored list current, so one that has just arrived is not fetched again.
  const channelsFetchedAt = useRef<Record<string, number>>({});
  const storeServerChannels = useCallback(
    (serverId: string, channels: ServerChannels) => {
      channelsFetchedAt.current[serverId] = Date.now();
      indexRooms(channels.rooms);
      const lost = lostRoomIds(channelsByServerRef.current[serverId], channels);
      if (lost.length) forgetRoomsRef.current(lost);
      setChannelsByServer((current) => storeChannels(current, serverId, channels));
    },
    [indexRooms, forgetRoomsRef, setChannelsByServer]
  );
  /** A Server the member left, lost or deleted: its list and every channel's history go. */
  const forgetServerChannels = useCallback(
    (serverId: string) => {
      const lost = lostRoomIds(channelsByServerRef.current[serverId], undefined);
      if (lost.length) forgetRoomsRef.current(lost);
      delete channelsFetchedAt.current[serverId];
      setChannelsByServer((current) => forgetChannels(current, serverId));
    },
    [forgetRoomsRef, setChannelsByServer]
  );

  // Each `server:roomsChanged` starts a fetch, and quick changes overlap: only
  // the newest fetch for a Server may apply, or an older answer arriving last
  // puts stale Channel access back on screen.
  const roomRefreshes = useRef(latestRequests<string>());
  const roomsInFlight = useRef(new Set<string>());
  const refreshRooms = useCallback(
    async (serverId: string, deletedRoomId?: string) => {
      const isNewest = roomRefreshes.current.begin(serverId);
      const account = accountIdRef.current;
      roomsInFlight.current.add(serverId);
      const response = await fetchServerRooms(serverId).finally(() => roomsInFlight.current.delete(serverId));
      // An answer for an Account that has since signed out is neither kept nor
      // handed back, so nothing navigates by another Account's channels.
      if (accountIdRef.current !== account) return undefined;
      if (!isNewest()) return response;
      // Every Server's list is kept, so a change to one not being viewed is
      // already in place when the member switches to it.
      storeServerChannels(serverId, response);
      const currentRoute = routeRef.current;
      if (
        (currentRoute.name !== "text" && currentRoute.name !== "voice" && currentRoute.name !== "owner") ||
        currentRoute.serverId !== serverId
      )
        return response;
      // A deleted channel and a Hidden channel the member just lost access to
      // look the same from here: the viewed channel is no longer in their list.
      if (
        (currentRoute.name === "text" || currentRoute.name === "voice") &&
        (currentRoute.roomId === deletedRoomId || !response.rooms.some((room) => room.id === currentRoute.roomId))
      ) {
        const target = response.rooms.find((room) => room.kind === currentRoute.name) ?? response.rooms[0];
        if (target) navigate(serverPath(serverId, target.kind, target.id));
      }
      return response;
    },
    [storeServerChannels, navigate, routeRef]
  );

  const refreshServersAfterDeletion = useCallback(
    async (deletedServerId: string) => {
      const response = await fetchServers();
      setServers(response.servers);
      // Forgotten only as the view leaves it, so the shell is not emptied while
      // the next Server's list is on its way.
      const forget = () => forgetServerChannels(deletedServerId);
      const currentRoute = routeRef.current;
      if (
        (currentRoute.name !== "text" && currentRoute.name !== "voice" && currentRoute.name !== "owner") ||
        currentRoute.serverId !== deletedServerId
      ) {
        forget();
        return;
      }
      const targetServer = response.servers[0];
      if (!targetServer) {
        forget();
        navigate("/invite");
        return;
      }
      const roomResponse = channelsByServerRef.current[targetServer.id] ?? (await fetchServerRooms(targetServer.id));
      storeServerChannels(targetServer.id, roomResponse);
      forget();
      navigate(firstServerRoomPath(targetServer.id, roomResponse.rooms));
    },
    [storeServerChannels, forgetServerChannels, navigate, routeRef]
  );

  const loadAcceptedServer = useCallback(
    async (serverId: string) => {
      const [serverResponse, roomResponse] = await Promise.all([fetchServers(), fetchServerRooms(serverId)]);
      setServers(serverResponse.servers);
      storeServerChannels(serverId, roomResponse);
      navigate(firstServerRoomPath(serverId, roomResponse.rooms));
    },
    [storeServerChannels, navigate]
  );

  // One index rebuilt from the whole list, rather than patched at each write
  // site, so a server that disappears cannot leave a stale timeout behind.
  useEffect(() => {
    const next: Record<string, AfkTimeoutMinutes> = {};
    for (const server of servers) next[server.id] = server.afkTimeoutMinutes;
    afkTimeoutsByServerRef.current = next;
  }, [servers]);

  useEffect(() => {
    channelsFetchedAt.current = {};
    setFailedRoomsServerId("");
    if (!accountId) {
      setServerListReady(false);
      setOnlineUsersByServer({});
      setServerMembersByServer({});
      setRolesByServer({});
      return;
    }
    let mounted = true;
    setServerListReady(false);
    setServerListError(false);
    fetchServers()
      .then((response) => {
        if (!mounted) return;
        setServers(response.servers);
        setServerListReady(true);
        if (response.servers.length === 0) navigate("/invite");
      })
      .catch(() => {
        if (mounted) {
          setServers([]);
          setServerListReady(true);
          setServerListError(true);
        }
      });
    return () => {
      mounted = false;
    };
  }, [navigate, accountId]);

  const hasActiveMembership = servers.some((server) => server.id === activeServerId);
  useEffect(() => {
    if (!accountId || !serverListReady || serverListError || !hasActiveMembership) return;
    let mounted = true;
    setFailedRoomsServerId("");
    // A Server already in memory draws at once; this only brings its list up to
    // date behind it, and leaves the view on the channel it moved off if that
    // channel has gone. A list that has only just arrived, from the click
    // that switched here or the background fetch, is not asked for twice.
    const fresh =
      channelsByServerRef.current[activeServerId] &&
      channelsAreFresh(channelsFetchedAt.current[activeServerId], Date.now());
    if (!fresh)
      refreshRooms(activeServerId).catch(() => {
        if (mounted && !channelsByServerRef.current[activeServerId]) setFailedRoomsServerId(activeServerId);
      });
    fetchServerDirectory(activeServerId)
      .then((response) => {
        if (mounted) setServerMembersByServer((current) => ({ ...current, [activeServerId]: response.members }));
      })
      .catch(() => {
        if (mounted) setServerMembersByServer((current) => ({ ...current, [activeServerId]: [] }));
      });
    void refreshServerRoles(activeServerId).catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [
    activeServerId,
    refreshRooms,
    hasActiveMembership,
    serverListReady,
    serverListError,
    accountId,
    refreshServerRoles
  ]);

  useEffect(() => {
    if (accountId && route.name === "landing" && serverListReady && activeChannels) {
      navigate(activeRooms.length ? firstServerRoomPath(activeServerId, activeRooms) : "/invite");
    }
  }, [accountId, route.name, serverListReady, activeChannels, activeServerId, activeRooms, navigate]);

  // Every other Server's list is fetched once in the background, so the first
  // switch to it is as immediate as a switch back. Private groups belong to a
  // handful of Servers and each list is small.
  const serverIds = servers.map((server) => server.id).join(",");
  useEffect(() => {
    if (!accountId || !serverListReady || serverListError || !serverIds) return;
    const timer = window.setTimeout(() => {
      for (const serverId of serverIds.split(",")) {
        // The viewed Server is already being fetched by the route effect.
        if (channelsByServerRef.current[serverId] || roomsInFlight.current.has(serverId)) continue;
        void refreshRooms(serverId).catch(() => undefined);
      }
    }, 0);
    return () => window.clearTimeout(timer);
  }, [accountId, serverListReady, serverListError, serverIds, refreshRooms]);

  useEffect(() => {
    if (route.name !== "owner" && route.name !== "text" && route.name !== "voice") return;
    const membership = servers.find((server) => server.id === route.serverId);
    // The owner panel is the Installation owner's; anyone else is sent on to a channel.
    if (!serverListReady || serverListError || (membership && (route.name !== "owner" || user?.role === "owner")))
      return;
    let cancelled = false;
    const fallbackId = membership?.id ?? servers[0]?.id;
    if (!fallbackId) {
      navigate("/invite");
      return;
    }
    void fetchServerRooms(fallbackId)
      .then((response) => {
        if (cancelled) return;
        const target = response.rooms.find((room) => room.kind === "text") ?? response.rooms[0];
        navigate(target ? serverPath(fallbackId, target.kind, target.id) : "/invite");
      })
      .catch(() => {
        if (!cancelled) navigate("/invite");
      });
    return () => {
      cancelled = true;
    };
  }, [navigate, route, serverListReady, serverListError, servers, user?.role]);

  const applyMemberUpdate = useCallback((serverId: string, next: PresenceUser) => {
    setOnlineUsersByServer((current) => replaceServerPresenceUserIfPresent(current, serverId, next));
    setServerMembersByServer((current) => ({
      ...current,
      [serverId]: replacePresenceUser(current[serverId] ?? [], next)
    }));
  }, []);

  const patchMemberRoles = (serverId: string, userId: string, roleId: string, give: boolean) => {
    const patch = (members: PresenceUser[]) =>
      members.map((member) =>
        member.userId === userId ? { ...member, roleIds: withRoleHeld(member.roleIds, roleId, give) } : member
      );
    setServerMembersByServer((current) =>
      current[serverId] ? { ...current, [serverId]: patch(current[serverId]) } : current
    );
    setOnlineUsersByServer((current) =>
      current[serverId] ? { ...current, [serverId]: patch(current[serverId]) } : current
    );
  };

  const actions = {
    selectServer: async (serverId: string) => {
      // From memory when the Server has loaded before, so the switch draws in
      // the same frame as the click; only a Server never seen waits for its list.
      const response = channelsByServerRef.current[serverId] ?? (await refreshRooms(serverId));
      const target = response && landingRoom(response, roomHistory[serverId]?.text);
      if (target) navigate(serverPath(serverId, target.kind, target.id));
    },
    createServer: async (name: string) => {
      const response = await createServer(name);
      setServers((current) => [...current, response.server]);
      const result = await refreshRooms(response.server.id);
      const target = result && (result.rooms.find((room) => room.kind === "text") ?? result.rooms[0]);
      if (target) navigate(serverPath(response.server.id, target.kind, target.id));
    },
    updateServerName: async (name: string) => {
      const response = await updateServer(activeServerId, name);
      // Only the name changed; the rest of the summary (AFK, welcome, Permissions) stays.
      setServers((current) =>
        current.map((server) => (server.id === activeServerId ? { ...server, name: response.server.name } : server))
      );
      return response.server;
    },
    createRoom: async (
      name: string,
      kind: "text" | "voice",
      categoryId: string | null = null,
      access?: RoomAccessUpdate
    ) => {
      const serverId = activeServerId;
      const response = await createServerRoom(serverId, name, kind, categoryId, access);
      indexRooms([response.room]);
      setChannelsByServer((current) =>
        updateChannels(current, serverId, (channels) => ({
          ...channels,
          rooms: [...channels.rooms.filter((room) => room.id !== response.room.id), response.room].sort(
            (a, b) => a.position - b.position
          )
        }))
      );
      navigate(serverPath(activeServerId, response.room.kind, response.room.id));
    },
    updateRoomAccess: async (roomId: string, access: RoomAccessUpdate) => {
      const serverId = activeServerId;
      await updateServerRoomAccess(serverId, roomId, access);
      // The server re-shapes every member's view of the list; the owner's own
      // copy is simply fetched again rather than patched by hand.
      await refreshRooms(serverId);
    },
    renameRoom: async (roomId: string, name: string) => {
      const serverId = activeServerId;
      const response = await renameServerRoom(serverId, roomId, name);
      setChannelsByServer((current) =>
        updateChannels(current, serverId, (channels) => ({
          ...channels,
          rooms: channels.rooms.map((room) => (room.id === roomId ? response.room : room))
        }))
      );
    },
    createCategory: async (name: string) => {
      const serverId = activeServerId;
      const response = await createServerCategory(serverId, name);
      setChannelsByServer((current) =>
        updateChannels(current, serverId, (channels) => ({
          ...channels,
          categories: [
            ...channels.categories.filter((category) => category.id !== response.category.id),
            response.category
          ].sort((a, b) => a.position - b.position)
        }))
      );
    },
    renameCategory: async (categoryId: string, name: string) => {
      const serverId = activeServerId;
      const response = await renameServerCategory(serverId, categoryId, name);
      setChannelsByServer((current) =>
        updateChannels(current, serverId, (channels) => ({
          ...channels,
          categories: channels.categories.map((category) => (category.id === categoryId ? response.category : category))
        }))
      );
    },
    deleteCategory: async (categoryId: string) => {
      await deleteServerCategory(activeServerId, categoryId);
      await refreshRooms(activeServerId);
    },
    saveRoomLayout: async (layout: ServerRoomLayout) => {
      const response = await updateServerRoomLayout(activeServerId, layout);
      storeServerChannels(activeServerId, response);
    },
    setAfkTimeout: async (minutes: AfkTimeoutMinutes) => {
      await updateServerAfkTimeout(activeServerId, minutes);
      setServers((current) =>
        current.map((server) => (server.id === activeServerId ? { ...server, afkTimeoutMinutes: minutes } : server))
      );
    },
    setWelcome: async (settings: ServerWelcomeSettings) => {
      const saved = await updateServerWelcome(activeServerId, settings);
      setServers((current) =>
        current.map((server) => (server.id === activeServerId ? { ...server, ...saved } : server))
      );
    },
    deleteRoom: async (roomId: string) => {
      await deleteServerRoom(activeServerId, roomId);
      await refreshRooms(activeServerId, roomId);
    },
    deleteServer: async () => {
      await deleteServer(activeServerId);
      await refreshServersAfterDeletion(activeServerId);
    },
    moderateMember: async (userId: string, action: "ban" | "unban" | "kick") => {
      await moderateServerMember(activeServerId, userId, action);
      await refreshServerDirectory(activeServerId);
    },
    voiceModeration: (userId: string, moderation: Partial<VoiceModerationState>) =>
      updateVoiceModeration(activeServerId, userId, moderation),
    updateMemberNickname: async (userId: string, nickname: string) => {
      const response = await updateServerMemberNickname(activeServerId, userId, nickname);
      applyMemberUpdate(activeServerId, response.user);
      return response.user;
    },
    // The Profile dialog edits every server at once, so this one names its server
    // rather than following the one being viewed.
    updateOwnNickname: async (serverId: string, nickname: string | null) => {
      if (!accountId) throw new Error("not_signed_in");
      const response = await updateServerMemberNickname(serverId, accountId, nickname);
      applyMemberUpdate(serverId, response.user);
      return response.user;
    },
    // Each answer is applied at once; `server:rolesChanged` then brings the
    // viewer's own Permissions, which only the server works out.
    createRole: async (name: string) => {
      const serverId = activeServerId;
      const response = await createServerRole(serverId, name);
      await refreshServerRoles(serverId);
      return response.role;
    },
    updateRole: async (roleId: string, change: RoleChange) => {
      const serverId = activeServerId;
      // Shown at once, so the editor's unsaved bar clears on Save rather than
      // after the round trip; a refusal puts the Role back as it was.
      const previous = rolesByServer[serverId]?.find((role) => role.id === roleId);
      const shown = previous && withRoleChanged([previous], roleId, change)[0];
      if (shown)
        setRolesByServer((current) => ({
          ...current,
          [serverId]: (current[serverId] ?? []).map((role) => (role.id === roleId ? shown : role))
        }));
      let response: Awaited<ReturnType<typeof updateServerRole>>;
      try {
        response = await updateServerRole(serverId, roleId, change);
      } catch (error) {
        // Only the guess is taken back: a Role a `server:rolesChanged` refresh
        // replaced meanwhile is already the server's word and stays.
        if (previous && shown)
          setRolesByServer((current) => ({
            ...current,
            [serverId]: (current[serverId] ?? []).map((role) => (role === shown ? previous : role))
          }));
        throw error;
      }
      setRolesByServer((current) => ({
        ...current,
        [serverId]: (current[serverId] ?? []).map((role) => (role.id === roleId ? response.role : role))
      }));
      return response.role;
    },
    reorderRoles: async (roleIds: string[]) => {
      const serverId = activeServerId;
      const response = await reorderServerRoles(serverId, roleIds);
      setRolesByServer((current) => ({ ...current, [serverId]: response.roles }));
    },
    deleteRole: async (roleId: string) => {
      const serverId = activeServerId;
      await deleteServerRole(serverId, roleId);
      // The server renumbered every position; read them back rather than guess.
      await refreshServerRoles(serverId);
    },
    setMemberRole: async (userId: string, roleId: string, give: boolean) => {
      const serverId = activeServerId;
      // The checkbox, the name's colour and the member's heading move on the
      // press; the server's answer replaces the guess, and a refusal undoes it.
      // Permissions are never guessed here: they still arrive from the server.
      const held = serverMembersByServer[serverId]?.find((member) => member.userId === userId)?.roleIds ?? [];
      const changes = held.includes(roleId) !== give;
      if (changes) patchMemberRoles(serverId, userId, roleId, give);
      try {
        const response = await setServerMemberRole(serverId, userId, roleId, give);
        applyMemberUpdate(serverId, response.user);
        return response.user;
      } catch (error) {
        if (changes) patchMemberRoles(serverId, userId, roleId, !give);
        throw error;
      }
    },
    disconnectMember: (roomId: string, userId: string) => disconnectVoiceMember(activeServerId, roomId, userId),
    // Fire and forget: the move is carried out by the target's own client, so
    // there is no state here to reconcile — the voice snapshot reports it.
    moveMember: (userId: string, roomId: string) => {
      void moveVoiceMember(activeServerId, userId, roomId).catch(() => undefined);
    }
  };

  return {
    openNotificationTarget: (target: DesktopNotificationTarget) => {
      const path = desktopNotificationPath(target, roomServerIdsRef.current, servers);
      if (user && path) navigate(path);
    },
    workspaceReady: serverListReady && activeChannels !== undefined,
    workspaceError: serverListError || (failedRoomsServerId === activeServerId && activeChannels === undefined),
    servers,
    rooms,
    categories,
    uncategorizedPosition,
    serverListReady,
    activeServerId,
    onlineUsers,
    serverMembers,
    serverRoles,
    activeRooms,
    currentRoom,
    roomGroups,
    voiceRoomIds,
    channelsByServer,
    landingRoomIds,
    /** Every Server the member belongs to, as one comma-separated key that changes only with the list. */
    serverIds,
    afkRoomIds,
    afkTimeoutsByServerRef,
    afkRoomIdsByServerRef,
    roomServerIdsRef,
    loadAcceptedServer,
    forgetRoomsRef,
    refreshServerDirectory,
    refreshServerRoles,
    refreshRooms,
    refreshServersAfterDeletion,
    actions,
    setServers,
    setOnlineUsersByServer,
    setServerMembersByServer,
    applyPresenceSnapshot: (serverId: string, users: PresenceUser[]) =>
      setOnlineUsersByServer((current) => ({
        ...current,
        [serverId]: user ? includeCurrentPresence(users, user) : users
      })),
    applyPresenceOnline: (serverId: string, next: PresenceUser) =>
      user &&
      setOnlineUsersByServer((current) => ({
        ...current,
        [serverId]: upsertPresence(current[serverId] ?? [presenceFromUser(user)], next, user)
      })),
    applyPresenceOffline: (serverId: string, userId: string) =>
      setOnlineUsersByServer((current) => ({
        ...current,
        [serverId]: (current[serverId] ?? []).filter((item) => item.userId !== userId)
      })),
    applyMemberUpdate,
    // Status only ever updates an entry that is already present. Someone who is
    // not in the online list is offline, and an idle report must not resurrect
    // them into it.
    applyPresenceStatus: (serverId: string, userId: string, status: PresenceStatus) =>
      setOnlineUsersByServer((current) => {
        const present = current[serverId];
        if (!present?.some((item) => item.userId === userId)) return current;
        return { ...current, [serverId]: present.map((item) => (item.userId === userId ? { ...item, status } : item)) };
      }),
    /** The server summary fields an owner changes, as they arrive over realtime, keyed by event handler. */
    serverSummaryUpdates: {
      // A Role change missed while offline must not leave stale Permissions.
      reconnected: () => {
        void refreshServerRoles(activeServerId).catch(() => undefined);
        // Channel changes missed while offline: every stored list is fetched
        // again, so a switch never draws a channel that turned Hidden meanwhile.
        channelsFetchedAt.current = {};
        for (const serverId of new Set([activeServerId, ...Object.keys(channelsByServerRef.current)]))
          void refreshRooms(serverId).catch(() => undefined);
      },
      rolesChanged: (serverId: string) => {
        void refreshServerRoles(serverId).catch(() => undefined);
      },
      serverUpdated: (serverId: string, name: string) =>
        setServers((current) => current.map((server) => (server.id === serverId ? { ...server, name } : server))),
      afkUpdated: (serverId: string, afkTimeoutMinutes: AfkTimeoutMinutes) =>
        setServers((current) =>
          current.map((server) => (server.id === serverId ? { ...server, afkTimeoutMinutes } : server))
        ),
      welcomeUpdated: (serverId: string, settings: ServerWelcomeSettings) =>
        setServers((current) =>
          current.map((server) =>
            server.id === serverId
              ? { ...server, welcomeNotices: settings.welcomeNotices, welcomeRoomId: settings.welcomeRoomId }
              : server
          )
        )
    },
    revokeAccess: (serverId: string) => {
      forgetServerChannels(serverId);
      setOnlineUsersByServer((current) => {
        const next = { ...current };
        delete next[serverId];
        return next;
      });
      setServerMembersByServer((current) => {
        const next = { ...current };
        delete next[serverId];
        return next;
      });
      setRolesByServer((current) => {
        const next = { ...current };
        delete next[serverId];
        return next;
      });
    }
  };
}
