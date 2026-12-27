import type { CSSProperties, MouseEventHandler, ReactNode } from "react";
import { initial } from "../../app/presentation.js";
import { avatarColor } from "../../lib/avatarColor.js";

/** The style an Account's colour travels in; pair it with the `is-tinted` class. */
export function avatarTint(userId: string) {
  return { "--avatar-color": avatarColor(userId) } as CSSProperties;
}

/** A person's letter avatar in their own colour. Without an id it stays neutral grey. */
export function Avatar({
  userId,
  name,
  className = "",
  decorative = true,
  onClick,
  children
}: {
  /** Null for a Deleted account, whose tombstone has neither a colour nor an initial. */
  userId?: string | null;
  name: string;
  className?: string;
  /** False when a child, such as a labelled presence dot, has something to say. */
  decorative?: boolean;
  /** A pointer shortcut only: whatever it opens also has a control with a name. */
  onClick?: MouseEventHandler<HTMLElement>;
  children?: ReactNode;
}) {
  return (
    <span
      onClick={onClick}
      className={`avatar${userId ? " is-tinted" : ""}${onClick ? " is-pressable" : ""}${className ? ` ${className}` : ""}`}
      style={userId ? avatarTint(userId) : undefined}
      aria-hidden={decorative ? "true" : undefined}
    >
      {userId === null ? "—" : initial(name)}
      {children}
    </span>
  );
}
