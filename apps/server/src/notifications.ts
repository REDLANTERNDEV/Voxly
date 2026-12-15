import { z } from "zod";
import {
  notificationLevels,
  type NotificationLevel,
  type NotificationStateResponse,
  type RoomNotificationLevel,
  type ServerNotificationMute,
  type RoomUnreadState,
  notificationMuteMinutes,
  type NotificationMuteMinutes
} from "@voxly/shared";
import { requireUser } from "./auth/sessions.js";
import { activeServerMembership, requireRoomAccess, roomAccess } from "./members.js";
import { all, one, run, type VoxlyDatabase } from "./db/database.js";
import { roomById } from "./rooms.js";
import { requireJoinedServer, roomIdParam, type RouteContext } from "./http.js";
import { socketsForUser, type VoxlyIoServer } from "./socket.js";

/** A stored mute read against server time: an expired one reads as enabled. */
function storedMute(muted: number, until: string | null, now: number): ServerNotificationMute {
  return !muted || (until !== null && Date.parse(until) <= now)
    ? { mode: "enabled" }
    : until === null
      ? { mode: "indefinite" }
      : { mode: "until", until };
}

function storedLevel(level: string | null): NotificationLevel | null {
  return (notificationLevels as readonly string[]).includes(level ?? "") ? (level as NotificationLevel) : null;
}

const muteRequestSchema = z.discriminatedUnion("mode", [
  z.object({ mode: z.literal("enabled") }),
  z.object({ mode: z.literal("indefinite") }),
  z.object({
    mode: z.literal("timed"),
    durationMinutes: z
      .number()
      .refine((minutes): minutes is NotificationMuteMinutes =>
        (notificationMuteMinutes as readonly number[]).includes(minutes)
      )
  })
]);

/** The columns a mute request writes: whether muted, and until when (null for indefinite or none). */
function muteColumns(request: z.infer<typeof muteRequestSchema>, now = Date.now()) {
  return {
    muted: request.mode === "enabled" ? 0 : 1,
    until: request.mode === "timed" ? new Date(now + request.durationMinutes * 60_000).toISOString() : null
  };
}

export function notificationState(
  database: VoxlyDatabase,
  userId: string,
  now = Date.now()
): NotificationStateResponse {
  const memberships = all<{ serverId: string; muted: number; until: string | null; level: string | null }>(
    database.sqlite,
    `select server_id as serverId, message_notifications_muted as muted, message_notifications_mute_until as until,
       message_notification_level as level
     from server_members where user_id = ? and removed_at is null and banned_at is null`,
    [userId]
  );
  return {
    serverTime: new Date(now).toISOString(),
    servers: memberships
      .filter((member) => activeServerMembership(database.sqlite, member.serverId, userId))
      .map((member) => {
        const mute = storedMute(member.muted, member.until, now);
        type Row = Omit<RoomUnreadState, "level" | "mute"> & {
          isPrivateFlag: number;
          listedFlag: number;
          roomLevel: string | null;
          roomMuted: number | null;
          roomMuteUntil: string | null;
        };
        // A Mention counts by the recipients frozen on it when it was sent, so
        // `@here` keeps meaning who was online then.
        const rows = all<Row & Record<string, unknown>>(
          database.sqlite,
          `select rooms.id as roomId, coalesce(rooms.is_private, 0) as isPrivateFlag, coalesce(rooms.listed, 0) as listedFlag,
      rooms.message_sequence as latestSequence, coalesce(c.last_read_sequence, 0) as lastReadSequence,
      (select count(*) from messages m where m.room_id = rooms.id and m.sequence > coalesce(c.last_read_sequence, 0)
        and m.user_id != ? and m.deleted_at is null) as unreadCount,
      (select count(*) from messages m where m.room_id = rooms.id and m.sequence > coalesce(c.last_read_sequence, 0)
        and m.user_id != ? and m.deleted_at is null
        and exists (select 1 from json_each(m.mentions) j, json_each(j.value, '$.recipientIds') r where r.value = ?)
      ) as mentionCount,
      s.level as roomLevel, s.muted as roomMuted, s.mute_until as roomMuteUntil
      from rooms left join room_read_cursors c on c.room_id = rooms.id and c.user_id = ?
      left join room_notification_settings s on s.room_id = rooms.id and s.user_id = ?
      where rooms.server_id = ? and rooms.kind = 'text'`,
          [userId, userId, userId, userId, userId, member.serverId]
        );
        // Unread state is reading, so it follows the one access rule (ADR-0037).
        const rooms = rows
          .filter(
            ({ roomId, isPrivateFlag, listedFlag }) =>
              roomAccess(
                database.sqlite,
                { id: roomId, serverId: member.serverId, isPrivate: isPrivateFlag === 1, listed: listedFlag === 1 },
                userId
              ).canRead
          )
          .map(
            ({
              isPrivateFlag: _private,
              listedFlag: _listed,
              roomLevel,
              roomMuted,
              roomMuteUntil,
              ...room
            }): RoomUnreadState => ({
              ...room,
              level: storedLevel(roomLevel) ?? "server",
              mute: storedMute(roomMuted ?? 0, roomMuteUntil, now)
            })
          );
        return { serverId: member.serverId, mute, level: storedLevel(member.level) ?? "all", rooms };
      })
  };
}

/** Personal changes go only to the Account's still-authorized Devices. */
function invalidateAccount(io: VoxlyIoServer, database: VoxlyDatabase, userId: string, serverId: string) {
  if (!activeServerMembership(database.sqlite, serverId, userId)) return;
  for (const socket of socketsForUser(io, userId)) socket.emit("notifications:changed", { serverId });
}

export function registerNotificationRoutes(context: RouteContext) {
  const { fastify, database, io, secureCookies } = context;
  fastify.get("/api/notifications", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    return notificationState(database, user.id);
  });
  fastify.put("/api/rooms/:roomId/read-state", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const { roomId } = z.object({ roomId: roomIdParam }).parse(request.params);
    const { throughSequence } = z
      .object({ throughSequence: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER) })
      .parse(request.body);
    const room = roomById(database.sqlite, roomId);
    if (!room || room.kind !== "text") return reply.code(404).send({ error: "room_not_found" });
    if (!requireRoomAccess(database, room, user.id, "read", reply)) return;
    const latest = one<{ sequence: number }>(
      database.sqlite,
      "select message_sequence as sequence from rooms where id = ?",
      [roomId]
    )!.sequence;
    if (throughSequence > latest) return reply.code(400).send({ error: "read_sequence_invalid" });
    run(
      database.sqlite,
      `insert into room_read_cursors(user_id, room_id, last_read_sequence) values (?, ?, ?)
      on conflict(user_id, room_id) do update set last_read_sequence = max(last_read_sequence, excluded.last_read_sequence)`,
      [user.id, roomId, throughSequence]
    );
    database.save();
    invalidateAccount(io, database, user.id, room.serverId);
    return {
      throughSequence: one<{ sequence: number }>(
        database.sqlite,
        "select last_read_sequence as sequence from room_read_cursors where user_id = ? and room_id = ?",
        [user.id, roomId]
      )!.sequence
    };
  });
  fastify.patch("/api/rooms/:roomId/notification-settings", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const { roomId } = z.object({ roomId: roomIdParam }).parse(request.params);
    const body = z
      .object({
        mute: muteRequestSchema.optional(),
        level: z
          .enum([...notificationLevels, "server"] as [RoomNotificationLevel, ...RoomNotificationLevel[]])
          .optional()
      })
      .strict()
      .refine((settings) => settings.mute !== undefined || settings.level !== undefined)
      .parse(request.body);
    const room = roomById(database.sqlite, roomId);
    if (!room || room.kind !== "text") return reply.code(404).send({ error: "room_not_found" });
    if (!requireRoomAccess(database, room, user.id, "read", reply)) return;
    run(
      database.sqlite,
      "insert into room_notification_settings (user_id, room_id) values (?, ?) on conflict(user_id, room_id) do nothing",
      [user.id, roomId]
    );
    if (body.mute) {
      const { muted, until } = muteColumns(body.mute);
      run(
        database.sqlite,
        "update room_notification_settings set muted = ?, mute_until = ? where user_id = ? and room_id = ?",
        [muted, until, user.id, roomId]
      );
    }
    if (body.level) {
      run(database.sqlite, "update room_notification_settings set level = ? where user_id = ? and room_id = ?", [
        body.level === "server" ? null : body.level,
        user.id,
        roomId
      ]);
    }
    database.save();
    invalidateAccount(io, database, user.id, room.serverId);
    return notificationState(database, user.id);
  });
  fastify.patch("/api/servers/:serverId/notification-settings", async (request, reply) => {
    const scope = requireJoinedServer(context, request, reply);
    if (!scope) return;
    // A bare mute request is the original shape and is still accepted.
    const body = z
      .union([
        muteRequestSchema.transform((mute) => ({ mute, level: undefined })),
        z
          .object({ mute: muteRequestSchema.optional(), level: z.enum(notificationLevels).optional() })
          .strict()
          .refine((settings) => settings.mute !== undefined || settings.level !== undefined)
      ])
      .parse(request.body);
    if (body.mute) {
      const { muted, until } = muteColumns(body.mute);
      run(
        database.sqlite,
        `update server_members set message_notifications_muted = ?, message_notifications_mute_until = ?
        where server_id = ? and user_id = ?`,
        [muted, until, scope.serverId, scope.user.id]
      );
    }
    if (body.level) {
      run(
        database.sqlite,
        "update server_members set message_notification_level = ? where server_id = ? and user_id = ?",
        [body.level, scope.serverId, scope.user.id]
      );
    }
    database.save();
    invalidateAccount(io, database, scope.user.id, scope.serverId);
    return notificationState(database, scope.user.id);
  });
}
