import { useEffect, useState } from "react";
import { revokeServerInvite } from "../../api.js";
import { formatShortDate } from "../../app/presentation.js";
import type { Translate } from "../../app/types.js";
import { ConfirmDialog } from "../../components/ui/Dialogs.js";
import { TrashIcon } from "../../components/ui/Icons.js";
import { InviterName } from "../../components/ui/InviterName.js";
import { EmptyState } from "../../components/ui/Primitives.js";
import type { LanguageCode } from "../../lib/i18n.js";
import { inviteReference } from "../../lib/invites.js";
import { activeInvites, inviteCountdown } from "../../lib/inviteTrail.js";
import type { TimeFormatPreference } from "../../lib/timeFormat.js";
import type { OwnerInvite } from "../../types.js";

/**
 * Server settings › Invites, for anyone holding Manage invites: the links that
 * still admit someone, who made each, and how long it has left (ADR-0042). Who
 * joined with one is in the Audit log.
 *
 * A link is named by its short reference. Its code is stored only as a hash and
 * is never shown again after it was made.
 */
export function ServerInvitesSection({
  serverId,
  invites,
  language,
  timeFormat,
  t,
  onChanged,
  onError
}: {
  serverId: string;
  invites: OwnerInvite[];
  language: LanguageCode;
  timeFormat: TimeFormatPreference;
  t: Translate;
  onChanged: () => Promise<void>;
  onError: (message: string) => void;
}) {
  const [revoking, setRevoking] = useState<OwnerInvite | null>(null);
  const now = useSecondClock(invites.some((invite) => invite.expiresAt !== null));
  const active = activeInvites(invites, now);
  return (
    <section className="dash-panel server-settings-panel">
      <header className="dash-panel-head">
        <p className="muted small">
          {t("owner.inviteTableCopy")} {t("serverSettings.activeInvites", { count: active.length })}
        </p>
      </header>
      {active.length === 0 ? (
        <EmptyState title={t("owner.noInvites")} copy={t("owner.noActiveInvites")} />
      ) : (
        <div className="dash-table is-invites" role="table" aria-label={t("serverSettings.invites")}>
          <div className="dash-table-head" role="row">
            <span role="columnheader">{t("invite.inviter")}</span>
            <span role="columnheader">{t("owner.uses")}</span>
            <span role="columnheader">{t("common.expiry")}</span>
            <span role="columnheader">{t("common.actions")}</span>
          </div>
          {active.map((invite) => (
            <div className="dash-table-row" role="row" key={invite.id}>
              <span className="dash-cell" role="cell">
                <span className="invite-creator">
                  <InviterName person={invite.createdBy} t={t} />
                </span>
                <span className="invite-creator muted small">
                  {invite.label ? `${invite.label} · ` : null}
                  <span className="mono">{inviteReference(invite.id)}</span>
                </span>
              </span>
              <span className="dash-cell" role="cell">
                {invite.maxUses === null
                  ? t("invite.usedUnlimited", { used: invite.usedCount })
                  : t("invite.usedOfLimit", { used: invite.usedCount, limit: invite.maxUses })}
              </span>
              <span className="dash-cell" role="cell">
                {invite.expiresAt === null ? (
                  t("common.noExpiry")
                ) : (
                  <>
                    {/* The digits change every second; assistive technology reads the date instead. */}
                    <span className="invite-countdown" aria-hidden="true">
                      {inviteCountdown(Date.parse(invite.expiresAt) - now, t)}
                    </span>
                    <span className="sr-only">{formatShortDate(invite.expiresAt, language, t, timeFormat)}</span>
                  </>
                )}
              </span>
              <span className="dash-cell is-actions" role="cell">
                <button className="btn btn-ghost" type="button" onClick={() => setRevoking(invite)}>
                  <TrashIcon />
                  <span>{t("common.revoke")}</span>
                </button>
              </span>
            </div>
          ))}
        </div>
      )}
      {revoking ? (
        <ConfirmDialog
          cancelLabel={t("common.cancel")}
          title={t("owner.revokeInviteTitle")}
          copy={t("owner.revokeConfirm")}
          confirmLabel={t("common.revoke")}
          onCancel={() => setRevoking(null)}
          onConfirm={() => {
            const invite = revoking;
            setRevoking(null);
            void revokeServerInvite(serverId, invite.id)
              .then(onChanged)
              .catch(() => onError(t("owner.actionFailed")));
          }}
        />
      ) : null}
    </section>
  );
}

/** The current time, moving once a second while something on screen counts down. */
function useSecondClock(running: boolean) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!running) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [running]);
  return now;
}
