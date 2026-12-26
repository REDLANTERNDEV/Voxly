export const memberPanelStorageKey = "voxly:member-panel:v1";

/**
 * One choice for every text channel on this device. Anything but a stored
 * "hidden", including storage that cannot be read, leaves the panel open.
 */
export function readMemberPanelOpen(storage: Pick<Storage, "getItem">): boolean {
  try {
    return storage.getItem(memberPanelStorageKey) !== "hidden";
  } catch {
    return true;
  }
}

export function saveMemberPanelOpen(storage: Pick<Storage, "setItem">, open: boolean) {
  try {
    storage.setItem(memberPanelStorageKey, open ? "open" : "hidden");
  } catch {
    // The choice still holds until this page closes.
  }
}
