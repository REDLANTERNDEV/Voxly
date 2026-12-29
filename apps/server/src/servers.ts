/**
 * A server and the rooms inside it: who may create one, rename one, delete one,
 * and how long a member may sit idle before their client parks them.
 *
 * A room only exists inside a server, and the two lifecycles are the same
 * lifecycle. Creating a server creates its first three rooms and its Music bot;
 * deleting one deletes every room in it in the same transaction; the last-room
 * floor and the last-owner-server refusal are the same rule applied one level
 * apart. Splitting them across two modules would put the halves of those pairs
 * where they cannot see each other.
 *
 * `rooms.ts` stays underneath this: it owns the row shape and the lookup that
 * `voice.ts` and `music.ts` also authorize against, and it reaches for nothing
 * live, so it can stay a leaf that everyone may import.
 *
 * This module registers its own routes; `app.ts` composes it and hands it a
 * `RouteContext`. See
 * `docs/adr/0013-route-modules-register-their-own-routes.md`.
 */

import type { FastifyReply } from "fastify";
import { z } from "zod";
import {
  afkRoomName,
  DEFAULT_AFK_TIMEOUT_MINUTES,
  isAfkTimeoutMinutes,
  type CategorySummary,
  type AfkTimeoutMinutes,
  type RoomSummary,
  type JoinedServersResponse,
  type RoomsResponse
} from "@voxly/shared";
import { audit, auditRoom } from "./audit.js";
import { requireOwner, requireUser } from "./auth/sessions.js";
import { createMusicBotAccount } from "./bots.js";
import { all, defaultServerId, one, run, type VoxlyDatabase } from "./db/database.js";
import {
  activateServerMembership,
  permissionsFor,
  rankOf,
  requireServerMember,
  requireServerPermission,
  roomAccess,
  roomGrantRoleIds,
  roomReaderIds,
  serverRoles
} from "./members.js";
import { baselineRoomReadState } from "./readState.js";
import { seedServerRoles } from "./roleSeeds.js";
import { roomById, roomsVisibleTo } from "./rooms.js";
import {
  authenticatedWriteLimit,
  requireJoinedServer,
  requireOwnedServer,
  requirePermittedServer,
  roomIdParam,
  serverIdParam,
  type RouteContext
} from "./http.js";

/**
 * Resource ceilings.
 *
 * Voxly targets small private groups, so these are deliberately far above any
 * legitimate use and exist only to stop unbounded growth on a single-file
 * SQLite database. Tune them freely — nothing else depends on the exact values.
 */
const maxRoomsPerServer = 100;
const maxServersPerOwner = 50;
const maxCategoriesPerServer = 100;

export const serverNameSchema = z.string().trim().min(2).max(64);
export const roomNameSchema = z.string().trim().min(2).max(64);
export const categoryNameSchema = z.string().trim().min(2).max(64);

type CategoryRow = Record<string, unknown> & CategorySummary;
const categoryColumns = "id, server_id as serverId, name, position";

function categoriesForServer(database: VoxlyDatabase, serverId: string) {
  return all<CategoryRow>(
    database.sqlite,
    `select ${categoryColumns} from categories where server_id = ? order by position asc`,
    [serverId]
  );
}

function uncategorizedPositionForServer(database: VoxlyDatabase, serverId: string) {
  return (
    one<{ position: number }>(database.sqlite, "select uncategorized_position as position from servers where id = ?", [
      serverId
    ])?.position ?? 0
  );
}

export function registerServerRoutes(context: RouteContext) {
  const { fastify, database, io, realtime, secureCookies } = context;

  /**
   * Manage channels reaches the channels its holder can enter. A Hidden one
   * they cannot see answers as if it did not exist; a Listed one they may only
   * read is refused. Otherwise the Channel access route would let them add
   * themselves to any Private channel, which ADR-0038 keeps for its access,
   * Administrator and the owner. Returns true once it has answered.
   */
  function refuseUnenteredRoom(room: RoomSummary, actorId: string, reply: FastifyReply) {
    const access = roomAccess(database.sqlite, room, actorId);
    if (access.canEnter) return false;
    reply.code(access.canSee ? 403 : 404).send({ error: access.canSee ? "room_forbidden" : "room_not_found" });
    return true;
  }
  fastify.get("/api/servers", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const memberships = all<{
      id: string;
      name: string;
      role: "owner" | "member";
      afkTimeoutMinutes: number | null;
      welcomeNotices: number;
      welcomeRoomId: string | null;
      nickname: string | null;
      mentionCode: string | null;
    }>(
      database.sqlite,
      `select servers.id, servers.name, server_members.role,
        server_members.nickname as nickname, server_members.mention_code as mentionCode,
        servers.afk_timeout_minutes as afkTimeoutMinutes,
        servers.welcome_notices as welcomeNotices, servers.welcome_room_id as welcomeRoomId
       from server_members
       join servers on servers.id = server_members.server_id
       where server_members.user_id = ?
         and server_members.banned_at is null
         and server_members.removed_at is null
       order by servers.created_at asc`,
      [user.id]
    );
    return {
      servers: memberships.map((membership) => ({
        ...membership,
        // What the member's Roles make them here, worked out on the server so
        // the client only reflects it (ADR-0038).
        permissions: permissionsFor(database.sqlite, membership.id, user.id),
        rank: rankOf(database.sqlite, membership.id, user.id),
        afkTimeoutMinutes: afkTimeoutOf(membership.afkTimeoutMinutes),
        welcomeNotices: Boolean(membership.welcomeNotices),
        // A deleted or converted choice reads as the top-channel default it now behaves as.
        welcomeRoomId: chosenWelcomeRoom(database, membership.id, membership.welcomeRoomId)
      }))
    } satisfies JoinedServersResponse;
  });

  fastify.post("/api/servers", { config: authenticatedWriteLimit }, async (request, reply) => {
    const owner = requireOwner(database, request, reply, secureCookies);
    if (!owner) return;
    const body = z.object({ name: serverNameSchema }).parse(request.body);
    const ownedServers =
      one<{ count: number }>(database.sqlite, "select count(*) as count from servers where created_by_user_id = ?", [
        owner.id
      ])?.count ?? 0;
    if (ownedServers >= maxServersPerOwner) {
      return reply.code(409).send({ error: "server_limit_reached" });
    }
    const serverId = crypto.randomUUID();
    const now = new Date().toISOString();
    run(database.sqlite, "insert into servers (id, name, created_by_user_id, created_at) values (?, ?, ?, ?)", [
      serverId,
      body.name,
      owner.id,
      now
    ]);
    activateServerMembership(database, serverId, owner.id, "owner", now);
    seedServerRoles(database.sqlite, serverId, now);
    createServerRoom(database, serverId, "general", "text", 10);
    createServerRoom(database, serverId, "Lobby", "voice", 20);
    createServerRoom(database, serverId, afkRoomName, "voice", 30, true);
    const bot = createMusicBotAccount(database, serverId, now);
    audit(database, owner.id, "server.created", null, serverId);
    audit(database, owner.id, "bot.created", bot.userId, serverId);
    database.save();
    await realtime.grantServerAccess(serverId, owner.id);
    realtime.notifyBotOfServerChange();
    return reply.code(201).send({
      server: {
        id: serverId,
        name: body.name,
        role: "owner",
        permissions: permissionsFor(database.sqlite, serverId, owner.id),
        rank: rankOf(database.sqlite, serverId, owner.id)
      }
    });
  });

  fastify.get("/api/servers/:serverId/rooms", async (request, reply) => {
    const scope = requireJoinedServer(context, request, reply);
    if (!scope) return;
    const { serverId, user } = scope;
    return {
      rooms: roomsVisibleTo(database.sqlite, serverId, user.id),
      categories: categoriesForServer(database, serverId),
      uncategorizedPosition: uncategorizedPositionForServer(database, serverId)
    };
  });

  fastify.post("/api/servers/:serverId/rooms", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels");
    if (!scope) return;
    const { user: actor, serverId } = scope;
    const body = z
      .object({
        name: roomNameSchema,
        kind: z.enum(["text", "voice"]),
        categoryId: z.string().min(1).max(128).nullable().optional(),
        access: roomAccessSchema.optional()
      })
      .parse(request.body);
    const roomTotal =
      one<{ count: number }>(database.sqlite, "select count(*) as count from rooms where server_id = ?", [serverId])
        ?.count ?? 0;
    if (roomTotal >= maxRoomsPerServer) {
      return reply.code(409).send({ error: "room_limit_reached" });
    }
    const categoryId = body.categoryId ?? null;
    if (
      categoryId &&
      !one<{ id: string }>(database.sqlite, "select id from categories where id = ? and server_id = ?", [
        categoryId,
        serverId
      ])
    ) {
      return reply.code(404).send({ error: "category_not_found" });
    }
    const position =
      one<{ position: number | null }>(
        database.sqlite,
        "select max(position) as position from rooms where server_id = ?",
        [serverId]
      )?.position ?? 0;
    // A channel born private is checked before anything is written, then
    // created with its Channel access in one transaction (ADR-0037), so no
    // member ever sees it public in between.
    const access = body.access?.isPrivate ? body.access : null;
    const resolved = access
      ? resolveRoomAccess(database, serverId, { ...access, roleIds: access.roleIds ?? [] })
      : null;
    if (resolved && "error" in resolved) return reply.code(400).send({ error: resolved.error });
    let room: RoomSummary;
    database.sqlite.exec("begin immediate");
    try {
      room = createServerRoom(database, serverId, body.name, body.kind, position + 10, false, categoryId);
      audit(database, actor.id, "room.created", null, serverId, null, auditRoom(room, Boolean(access)));
      if (access && resolved) {
        writeRoomAccess(database, serverId, room.id, { ...access, ...resolved }, actor.id, new Date().toISOString());
        audit(database, actor.id, "room.accessChanged", null, serverId, null, {
          ...auditRoom(room, true),
          enabled: true
        });
        room = {
          ...roomById(database.sqlite, room.id)!,
          accessUserIds: resolved.userIds,
          accessRoleIds: resolved.roleIds
        };
      }
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    // Members already in the server hold a cached room list, so a new channel is
    // invisible until they reload unless the same signal that covers deletion
    // also covers creation.
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    return reply.code(201).send({ room });
  });

  fastify.post("/api/servers/:serverId/categories", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels");
    if (!scope) return;
    const { user: actor, serverId } = scope;
    const { name } = z.object({ name: categoryNameSchema }).parse(request.body);
    const categoryCount =
      one<{ count: number }>(database.sqlite, "select count(*) as count from categories where server_id = ?", [
        serverId
      ])?.count ?? 0;
    if (categoryCount >= maxCategoriesPerServer) {
      return reply.code(409).send({ error: "category_limit_reached" });
    }
    const categoryPosition =
      one<{ position: number | null }>(
        database.sqlite,
        "select max(position) as position from categories where server_id = ?",
        [serverId]
      )?.position ?? 0;
    const position = Math.max(categoryPosition, uncategorizedPositionForServer(database, serverId)) + 10;
    const category: CategorySummary = { id: crypto.randomUUID(), serverId, name, position };
    run(database.sqlite, "insert into categories (id, server_id, name, position) values (?, ?, ?, ?)", [
      category.id,
      category.serverId,
      category.name,
      category.position
    ]);
    audit(database, actor.id, "category.created", null, serverId, null, { name });
    database.save();
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    return reply.code(201).send({ category });
  });

  fastify.patch("/api/servers/:serverId/categories/:categoryId", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels", {
      categoryId: z.string().min(1).max(128)
    });
    if (!scope) return;
    const { user: actor, serverId, categoryId } = scope;
    const { name } = z.object({ name: categoryNameSchema }).parse(request.body);
    const current = one<CategoryRow>(
      database.sqlite,
      `select ${categoryColumns} from categories where id = ? and server_id = ?`,
      [categoryId, serverId]
    );
    if (!current) return reply.code(404).send({ error: "category_not_found" });
    run(database.sqlite, "update categories set name = ? where id = ? and server_id = ?", [name, categoryId, serverId]);
    audit(database, actor.id, "category.renamed", null, serverId, null, { name, previousName: current.name });
    database.save();
    const category = { ...current, name };
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    return { category };
  });

  fastify.delete("/api/servers/:serverId/categories/:categoryId", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels", {
      categoryId: z.string().min(1).max(128)
    });
    if (!scope) return;
    const { user: actor, serverId, categoryId } = scope;
    const category = one<CategoryRow>(
      database.sqlite,
      `select ${categoryColumns} from categories where id = ? and server_id = ?`,
      [categoryId, serverId]
    );
    if (!category) return reply.code(404).send({ error: "category_not_found" });
    database.sqlite.exec("begin immediate");
    try {
      run(database.sqlite, "update rooms set category_id = null where server_id = ? and category_id = ?", [
        serverId,
        categoryId
      ]);
      run(database.sqlite, "delete from categories where id = ? and server_id = ?", [categoryId, serverId]);
      // The category's rooms retain their relative order when joined to the
      // existing ungrouped rooms. Re-number this one visible group to keep the
      // following layout write simple and deterministic.
      const uncategorized = all<{ id: string }>(
        database.sqlite,
        "select id from rooms where server_id = ? and category_id is null order by position asc, id asc",
        [serverId]
      );
      uncategorized.forEach((room, index) => {
        run(database.sqlite, "update rooms set position = ? where id = ? and server_id = ?", [
          (index + 1) * 10,
          room.id,
          serverId
        ]);
      });
      audit(database, actor.id, "category.deleted", null, serverId, null, { name: category.name });
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    return reply.code(204).send();
  });

  fastify.patch("/api/servers/:serverId/layout", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels");
    if (!scope) return;
    const { serverId } = scope;
    const body = z
      .object({
        groups: z
          .array(
            z
              .object({
                categoryId: z.string().min(1).max(128).nullable(),
                roomIds: z.array(z.string().min(1).max(128)).max(maxRoomsPerServer)
              })
              .strict()
          )
          .max(maxCategoriesPerServer + 1)
      })
      .strict()
      .parse(request.body);

    database.sqlite.exec("begin immediate");
    try {
      // The layout names the channels its sender can see. A Hidden channel they
      // cannot see keeps its category and its place among the others there.
      const allRooms = all<{ id: string; category_id: string | null }>(
        database.sqlite,
        "select id, category_id from rooms where server_id = ? order by position asc",
        [serverId]
      );
      const visibleIds = new Set(roomsVisibleTo(database.sqlite, serverId, scope.user.id).map((room) => room.id));
      const currentRooms = allRooms.filter((room) => visibleIds.has(room.id));
      const currentCategories = all<{ id: string }>(database.sqlite, "select id from categories where server_id = ?", [
        serverId
      ]);
      const requestedRoomIds = body.groups.flatMap((group) => group.roomIds);
      const requestedCategoryIds = body.groups.flatMap((group) =>
        group.categoryId === null ? [] : [group.categoryId]
      );
      const sameIds = (requested: string[], current: string[]) => {
        const requestedSet = new Set(requested);
        const currentSet = new Set(current);
        return (
          requestedSet.size === requested.length &&
          requestedSet.size === currentSet.size &&
          [...requestedSet].every((id) => currentSet.has(id))
        );
      };
      if (
        body.groups.filter((group) => group.categoryId === null).length !== 1 ||
        !sameIds(
          requestedRoomIds,
          currentRooms.map((room) => room.id)
        ) ||
        !sameIds(
          requestedCategoryIds,
          currentCategories.map((category) => category.id)
        )
      ) {
        database.sqlite.exec("rollback");
        return reply.code(400).send({ error: "invalid_room_layout" });
      }

      body.groups.forEach((group, index) => {
        if (group.categoryId === null) {
          run(database.sqlite, "update servers set uncategorized_position = ? where id = ?", [index * 10, serverId]);
        } else {
          run(database.sqlite, "update categories set position = ? where id = ? and server_id = ?", [
            index * 10,
            group.categoryId,
            serverId
          ]);
        }
      });
      let position = 10;
      for (const group of body.groups) {
        const visibleQueue = [...group.roomIds];
        const ordered: string[] = [];
        for (const room of allRooms.filter((item) => item.category_id === group.categoryId)) {
          if (visibleIds.has(room.id)) {
            const next = visibleQueue.shift();
            if (next) ordered.push(next);
          } else {
            ordered.push(room.id);
          }
        }
        ordered.push(...visibleQueue);
        for (const roomId of ordered) {
          run(database.sqlite, "update rooms set category_id = ?, position = ? where id = ? and server_id = ?", [
            group.categoryId,
            position,
            roomId,
            serverId
          ]);
          position += 10;
        }
      }
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    return {
      rooms: roomsVisibleTo(database.sqlite, serverId, scope.user.id),
      categories: categoriesForServer(database, serverId),
      uncategorizedPosition: uncategorizedPositionForServer(database, serverId)
    };
  });

  fastify.patch("/api/servers/:serverId/afk", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageServer");
    if (!scope) return;
    const { user: actor, serverId } = scope;
    const { afkTimeoutMinutes } = z
      .object({
        afkTimeoutMinutes: z.number().int().refine(isAfkTimeoutMinutes, { message: "unsupported_timeout" })
      })
      .parse(request.body);
    run(database.sqlite, "update servers set afk_timeout_minutes = ? where id = ?", [afkTimeoutMinutes, serverId]);
    audit(database, actor.id, "server.afkTimeoutChanged", null, serverId, null, { minutes: afkTimeoutMinutes });
    database.save();
    // Every member runs their own idle clock, so all of them need the new value
    // rather than only the owner who set it.
    io.to(`server:${serverId}`).emit("server:afkUpdated", { serverId, afkTimeoutMinutes });
    return { afkTimeoutMinutes };
  });

  fastify.patch("/api/servers/:serverId/welcome", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageServer");
    if (!scope) return;
    const { user: actor, serverId } = scope;
    const { welcomeNotices, welcomeRoomId } = z
      .object({ welcomeNotices: z.boolean(), welcomeRoomId: z.string().min(1).max(128).nullable() })
      .parse(request.body);
    if (welcomeRoomId !== null && chosenWelcomeRoom(database, serverId, welcomeRoomId) === null) {
      return reply.code(400).send({ error: "welcome_room_invalid" });
    }
    run(database.sqlite, "update servers set welcome_notices = ?, welcome_room_id = ? where id = ?", [
      welcomeNotices ? 1 : 0,
      welcomeRoomId,
      serverId
    ]);
    audit(database, actor.id, "server.welcomeChanged", null, serverId, null, { enabled: welcomeNotices });
    database.save();
    // Everyone else with Server settings open keeps the setting on screen too.
    io.to(`server:${serverId}`).emit("server:welcomeUpdated", { serverId, welcomeNotices, welcomeRoomId });
    return { welcomeNotices, welcomeRoomId };
  });

  fastify.patch("/api/servers/:serverId", async (request, reply) => {
    // Spelled out rather than using `requirePermittedServer`: this route
    // answers a malformed body before it answers a caller without Manage
    // server, and which of the two a client sees is observable.
    const actor = requireUser(database, request, reply, secureCookies);
    if (!actor) return;
    const { serverId } = z.object({ serverId: serverIdParam }).parse(request.params);
    const { name } = z.object({ name: serverNameSchema }).parse(request.body);
    const membership = requireServerPermission(database, serverId, actor.id, "manageServer", reply);
    if (!membership) return;
    const previousName =
      one<{ name: string }>(database.sqlite, "select name from servers where id = ?", [serverId])?.name ?? null;
    run(database.sqlite, "update servers set name = ? where id = ?", [name, serverId]);
    audit(database, actor.id, "server.renamed", null, serverId, null, { name, previousName });
    database.save();
    io.to(`server:${serverId}`).emit("server:updated", { serverId, name });
    return {
      server: {
        id: serverId,
        name,
        role: membership.role,
        permissions: permissionsFor(database.sqlite, serverId, actor.id),
        rank: rankOf(database.sqlite, serverId, actor.id)
      }
    };
  });

  fastify.patch("/api/servers/:serverId/rooms/:roomId", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels", { roomId: roomIdParam });
    if (!scope) return;
    const { user: actor, serverId, roomId } = scope;
    const { name } = z.object({ name: roomNameSchema }).strict().parse(request.body);
    const current = roomById(database.sqlite, roomId);
    if (!current || current.serverId !== serverId) return reply.code(404).send({ error: "room_not_found" });
    if (refuseUnenteredRoom(current, actor.id, reply)) return;
    run(database.sqlite, "update rooms set name = ? where id = ? and server_id = ?", [name, roomId, serverId]);
    audit(database, actor.id, "room.renamed", null, serverId, null, {
      ...auditRoom({ ...current, name }),
      previousRoom: current.name
    });
    database.save();
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    return { room: { ...current, name } };
  });

  // One route replaces a channel's privacy and Channel access together, so an
  // owner never leaves a channel half-configured (ADR-0037).
  fastify.put("/api/servers/:serverId/rooms/:roomId/access", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels", { roomId: roomIdParam });
    if (!scope) return;
    const { user: actor, serverId, roomId } = scope;
    const body = roomAccessSchema.parse(request.body);
    const current = roomById(database.sqlite, roomId);
    if (!current || current.serverId !== serverId) return reply.code(404).send({ error: "room_not_found" });
    if (refuseUnenteredRoom(current, actor.id, reply)) return;
    if (body.isPrivate && current.isAfk) return reply.code(409).send({ error: "afk_room_cannot_be_private" });
    const welcomeRoomId = one<{ welcome_room_id: string | null }>(
      database.sqlite,
      "select welcome_room_id from servers where id = ?",
      [serverId]
    )?.welcome_room_id;
    if (body.isPrivate && welcomeRoomId === roomId) {
      return reply.code(409).send({ error: "welcome_room_cannot_be_private" });
    }

    // Left out, the Role entries already there stay, so a caller that only
    // knows about people never clears them by accident.
    const resolved = resolveRoomAccess(database, serverId, {
      ...body,
      roleIds: body.roleIds ?? roomGrantRoleIds(database.sqlite, roomId)
    });
    if ("error" in resolved) return reply.code(400).send({ error: resolved.error });
    const { userIds, roleIds } = resolved;

    const readersBefore = roomReaderIds(database.sqlite, current);
    const now = new Date().toISOString();
    database.sqlite.exec("begin immediate");
    try {
      writeRoomAccess(database, serverId, roomId, { ...body, userIds, roleIds }, actor.id, now);
      const updated = roomById(database.sqlite, roomId)!;
      const newReaders = [...roomReaderIds(database.sqlite, updated)].filter((userId) => !readersBefore.has(userId));
      baselineRoomReadState(database.sqlite, roomId, newReaders);
      // Private either side: a channel made public was hidden until now.
      audit(database, actor.id, "room.accessChanged", null, serverId, null, {
        ...auditRoom(updated, current.isPrivate || updated.isPrivate),
        enabled: updated.isPrivate
      });
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    realtime.revokeRoomAccess(serverId, roomId);
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId });
    const room = roomById(database.sqlite, roomId)!;
    return { room: room.isPrivate ? { ...room, accessUserIds: userIds, accessRoleIds: roleIds } : room };
  });

  fastify.delete("/api/servers/:serverId/rooms/:roomId", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageChannels", { roomId: roomIdParam });
    if (!scope) return;
    const { user: actor, serverId, roomId } = scope;
    const room = roomById(database.sqlite, roomId);
    if (!room || room.serverId !== serverId) return reply.code(404).send({ error: "room_not_found" });
    if (refuseUnenteredRoom(room, actor.id, reply)) return;
    const roomCount =
      one<{ count: number }>(database.sqlite, "select count(*) as count from rooms where server_id = ?", [serverId])
        ?.count ?? 0;
    if (roomCount <= 1) return reply.code(409).send({ error: "last_room" });

    database.sqlite.exec("begin immediate");
    try {
      run(database.sqlite, "delete from room_read_cursors where room_id = ?", [roomId]);
      run(database.sqlite, "delete from room_notification_settings where room_id = ?", [roomId]);
      run(database.sqlite, "delete from room_access where room_id = ?", [roomId]);
      run(database.sqlite, "delete from room_access_roles where room_id = ?", [roomId]);
      run(database.sqlite, "delete from messages where room_id = ?", [roomId]);
      run(database.sqlite, "delete from rooms where id = ? and server_id = ?", [roomId, serverId]);
      audit(database, actor.id, "room.deleted", null, serverId, null, auditRoom(room));
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    realtime.deleteRoom(serverId, roomId);
    io.to(`server:${serverId}`).emit("server:roomsChanged", { serverId, deletedRoomId: roomId });
    return reply.code(204).send();
  });

  fastify.delete("/api/servers/:serverId", async (request, reply) => {
    const scope = requireOwnedServer(context, request, reply);
    if (!scope) return;
    const { owner, serverId } = scope;
    const otherAccessibleServers =
      one<{ count: number }>(
        database.sqlite,
        `select count(*) as count from server_members
       where user_id = ? and server_id != ?
         and banned_at is null and removed_at is null`,
        [owner.id, serverId]
      )?.count ?? 0;
    if (otherAccessibleServers === 0) return reply.code(409).send({ error: "last_owner_server" });

    const roomIds = all<{ id: string }>(database.sqlite, "select id from rooms where server_id = ?", [serverId]).map(
      (room) => room.id
    );
    const affectedUserIds = all<{ user_id: string }>(
      database.sqlite,
      "select user_id from server_members where server_id = ?",
      [serverId]
    ).map((membership) => membership.user_id);
    database.sqlite.exec("begin immediate");
    try {
      run(
        database.sqlite,
        "delete from room_read_cursors where room_id in (select id from rooms where server_id = ?)",
        [serverId]
      );
      run(
        database.sqlite,
        "delete from room_notification_settings where room_id in (select id from rooms where server_id = ?)",
        [serverId]
      );
      run(database.sqlite, "delete from room_access where room_id in (select id from rooms where server_id = ?)", [
        serverId
      ]);
      run(
        database.sqlite,
        "delete from room_access_roles where room_id in (select id from rooms where server_id = ?)",
        [serverId]
      );
      run(database.sqlite, "delete from messages where room_id in (select id from rooms where server_id = ?)", [
        serverId
      ]);
      run(database.sqlite, "delete from invite_uses where invite_id in (select id from invites where server_id = ?)", [
        serverId
      ]);
      run(database.sqlite, "delete from invites where server_id = ?", [serverId]);
      run(database.sqlite, "delete from access_claims where server_id = ?", [serverId]);
      run(database.sqlite, "delete from member_roles where server_id = ?", [serverId]);
      run(database.sqlite, "delete from roles where server_id = ?", [serverId]);
      run(database.sqlite, "delete from server_members where server_id = ?", [serverId]);
      run(database.sqlite, "delete from rooms where server_id = ?", [serverId]);
      run(database.sqlite, "delete from categories where server_id = ?", [serverId]);
      audit(database, owner.id, "server.deleted", null, serverId);
      run(database.sqlite, "delete from servers where id = ?", [serverId]);
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    realtime.deleteServer(serverId, roomIds, affectedUserIds);
    realtime.notifyBotOfServerChange();
    return reply.code(204).send();
  });

  // The unscoped room list from before servers existed, still answering for the
  // default server. It is the same room list as the scoped route above, so it
  // lives beside it rather than wherever a client last called it from.
  fastify.get("/api/rooms", async (request, reply) => {
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) {
      return;
    }
    if (!requireServerMember(database, defaultServerId, user.id, reply)) return;

    return {
      rooms: roomsVisibleTo(database.sqlite, defaultServerId, user.id),
      categories: categoriesForServer(database, defaultServerId),
      uncategorizedPosition: uncategorizedPositionForServer(database, defaultServerId)
    } satisfies RoomsResponse;
  });
}

/** Legacy rows carry no timeout, so the default is applied on read. */
export function afkTimeoutOf(stored: number | null | undefined): AfkTimeoutMinutes {
  return isAfkTimeoutMinutes(stored) ? stored : DEFAULT_AFK_TIMEOUT_MINUTES;
}

/**
 * The default server's first text and voice rooms keep the fixed ids they were
 * created with before rooms were server-scoped, because saved links and older
 * clients still name them. Every other room gets a UUID, so two servers may
 * hold rooms of the same name.
 */
const roomAccessSchema = z
  .object({
    isPrivate: z.boolean(),
    listed: z.boolean(),
    userIds: z.array(z.string().min(1).max(128)).max(500),
    roleIds: z.array(z.string().uuid()).max(50).optional()
  })
  .strict();

/**
 * Checks a proposed Channel access against the Server and returns the lists
 * to store. Only ordinary active human members are listed: owners always have
 * access, and a Bot is let in by a Summon, never by the list. A Role lets its
 * members in (ADR-0038); `@everyone` would only make the channel public under
 * another name.
 */
function resolveRoomAccess(
  database: VoxlyDatabase,
  serverId: string,
  access: { isPrivate: boolean; userIds: string[]; roleIds: string[] }
): { userIds: string[]; roleIds: string[] } | { error: "access_member_invalid" | "access_role_invalid" } {
  const eligible = new Set(
    all<{ user_id: string }>(
      database.sqlite,
      `select m.user_id from server_members m join users u on u.id = m.user_id
       where m.server_id = ? and m.role = 'member' and m.banned_at is null and m.removed_at is null
         and u.banned_at is null and u.deleted_at is null and coalesce(u.is_bot, 0) = 0`,
      [serverId]
    ).map((row) => row.user_id)
  );
  const owners = new Set(
    all<{ user_id: string }>(
      database.sqlite,
      "select user_id from server_members where server_id = ? and role = 'owner'",
      [serverId]
    ).map((row) => row.user_id)
  );
  const grantees = access.userIds.filter((userId) => !owners.has(userId));
  if (grantees.some((userId) => !eligible.has(userId))) return { error: "access_member_invalid" };
  const serverRoleKinds = new Map(serverRoles(database.sqlite, serverId).map((role) => [role.id, role.kind]));
  if (access.roleIds.some((id) => !serverRoleKinds.has(id) || serverRoleKinds.get(id) === "everyone")) {
    return { error: "access_role_invalid" };
  }
  return {
    userIds: access.isPrivate ? [...new Set(grantees)] : [],
    roleIds: access.isPrivate ? [...new Set(access.roleIds)] : []
  };
}

/** Replaces one channel's privacy and Channel access. Runs inside the caller's transaction. */
function writeRoomAccess(
  database: VoxlyDatabase,
  serverId: string,
  roomId: string,
  access: { isPrivate: boolean; listed: boolean; userIds: string[]; roleIds: string[] },
  actorId: string,
  now: string
) {
  run(database.sqlite, "update rooms set is_private = ?, listed = ? where id = ? and server_id = ?", [
    access.isPrivate ? 1 : 0,
    access.isPrivate && access.listed ? 1 : 0,
    roomId,
    serverId
  ]);
  run(database.sqlite, "delete from room_access where room_id = ?", [roomId]);
  run(database.sqlite, "delete from room_access_roles where room_id = ?", [roomId]);
  for (const roleId of access.roleIds) {
    run(
      database.sqlite,
      "insert into room_access_roles (room_id, role_id, granted_by_user_id, granted_at) values (?, ?, ?, ?)",
      [roomId, roleId, actorId, now]
    );
  }
  for (const userId of access.userIds) {
    run(
      database.sqlite,
      "insert into room_access (room_id, user_id, granted_by_user_id, granted_at) values (?, ?, ?, ?)",
      [roomId, userId, actorId, now]
    );
  }
}

export function createServerRoom(
  database: VoxlyDatabase,
  serverId: string,
  name: string,
  kind: "text" | "voice",
  position: number,
  isAfk = false,
  categoryId: string | null = null
) {
  const id =
    serverId === defaultServerId && name === "general" && kind === "text"
      ? "general"
      : serverId === defaultServerId && name === "Lobby" && kind === "voice"
        ? "lobby"
        : crypto.randomUUID();
  const room: RoomSummary = {
    id,
    serverId,
    name,
    kind,
    position,
    categoryId,
    isAfk,
    isPrivate: false,
    listed: false,
    canEnter: true
  };
  run(
    database.sqlite,
    "insert into rooms (id, server_id, name, kind, position, is_afk, category_id) values (?, ?, ?, ?, ?, ?, ?)",
    [room.id, room.serverId, room.name, room.kind, room.position, room.isAfk ? 1 : 0, room.categoryId]
  );
  return room;
}

/** The owner's Welcome notice channel while it is still a text channel of this server. */
function chosenWelcomeRoom(database: VoxlyDatabase, serverId: string, roomId: string | null) {
  const room = roomId ? roomById(database.sqlite, roomId) : null;
  // A Welcome notice in a channel the newcomer cannot read greets nobody, so a
  // Private channel is never one (ADR-0037).
  return room && room.serverId === serverId && room.kind === "text" && !room.isPrivate ? room.id : null;
}
