import type { ReactNode } from "react";
import { useProfileCard, type ProfileCardPerson } from "../../app/profileCardContext.js";

/** A person's name that opens their Profile card; plain text where there is no card to open. */
export function PersonButton({
  person,
  className = "",
  children
}: {
  /** Null for a Deleted account, which is nobody to look up. */
  person: ProfileCardPerson | null;
  className?: string;
  children: ReactNode;
}) {
  const openProfileCard = useProfileCard();
  if (!person || !openProfileCard) return <span className={className}>{children}</span>;
  return (
    <button
      type="button"
      className={`person-button ${className}`}
      aria-haspopup="dialog"
      onClick={(event) => openProfileCard(person, event.currentTarget)}
    >
      {children}
    </button>
  );
}
