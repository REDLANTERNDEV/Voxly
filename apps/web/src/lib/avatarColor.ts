import { roleColors, type RoleColor } from "@voxly/shared";

/** Grey is left out: it is what an avatar with nobody behind it looks like. */
export const avatarColors: readonly RoleColor[] = roleColors.filter((color) => color !== "#7a8591");

/**
 * The colour of an Account's letter avatar: fixed by its identity, so two
 * members sharing a nickname are told apart at a glance and nobody's colour
 * moves when they rename themselves or change Server. With nine colours two
 * people can share one; the Profile card is what settles who is who.
 */
export function avatarColor(userId: string): RoleColor {
  // FNV-1a: short, stable, and spreads ids that differ in one character.
  let hash = 0x811c9dc5;
  for (let index = 0; index < userId.length; index++) {
    hash ^= userId.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return avatarColors[(hash >>> 0) % avatarColors.length]!;
}
