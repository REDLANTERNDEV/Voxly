import { createContext, useContext } from "react";
import type { PopoverAnchor } from "../components/ui/AnchoredPopover.js";

/** Who a Profile card is about, as the surface that was pressed knows them. */
export interface ProfileCardPerson {
  userId: string;
  nickname: string;
  mentionCode?: string;
}

/**
 * Opens the one Profile card, owned by the app chrome, from wherever a person
 * is shown, without threading a handler through every message row and voice
 * tile. Null outside the signed-in shell, where nobody can be looked up.
 */
export type OpenProfileCard = (person: ProfileCardPerson, anchor: PopoverAnchor) => void;

export const ProfileCardContext = createContext<OpenProfileCard | null>(null);

export function useProfileCard() {
  return useContext(ProfileCardContext);
}
