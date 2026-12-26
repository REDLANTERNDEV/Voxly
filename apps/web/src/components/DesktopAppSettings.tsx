import type { Translate } from "../app/types.js";
import type { DesktopLaunchControl } from "./useDesktopLaunch.js";
import { DesktopAppIcon, ExternalLinkIcon } from "./ui/Icons.js";

type Props = { t: Translate; launch: DesktopLaunchControl };

/**
 * A press before the launch is prepared does nothing, and one after a failed
 * preparation prepares again. The button stays focusable throughout, so closing
 * the approval dialog always has somewhere to return the keyboard to.
 */
function pressProps(launch: DesktopLaunchControl) {
  return {
    type: "button" as const,
    "aria-disabled": !launch.ready && !launch.failed,
    onClick: launch.failed ? launch.retry : launch.start
  };
}

/** The app, named and explained, above the Devices it signs in alongside. */
export function DesktopAppCard({ t, launch }: Props) {
  if (!launch.href) return null;
  return (
    <section className="theme-card desktop-app-card">
      <span className="desktop-app-mark" aria-hidden="true">
        <DesktopAppIcon />
      </span>
      <div className="desktop-app-copy">
        <strong>{t("desktop.app")}</strong>
        {launch.failed ? (
          <p className="error-text small" role="alert">
            {t("desktop.prepareFailed")}
          </p>
        ) : (
          <p className="muted small">{t("desktop.appHint")}</p>
        )}
      </div>
      <button className="btn btn-primary" {...pressProps(launch)}>
        {t(launch.failed ? "common.retry" : "desktop.openInApp")}
      </button>
    </section>
  );
}

/**
 * The same action at the foot of Settings' navigation, in reach from every
 * section. `explainsFailure` is off where the card already says what went wrong.
 */
export function DesktopAppNavButton({ t, launch, explainsFailure }: Props & { explainsFailure: boolean }) {
  if (!launch.href) return null;
  return (
    <div className="settings-open-app">
      <button className="settings-nav-item" {...pressProps(launch)}>
        <span className="settings-nav-icon" aria-hidden="true">
          <DesktopAppIcon />
        </span>
        <span>{t("desktop.openInApp")}</span>
        <span className="settings-nav-external" aria-hidden="true">
          <ExternalLinkIcon />
        </span>
      </button>
      {launch.failed && explainsFailure ? (
        <p className="error-text small" role="alert">
          {t("desktop.prepareFailed")}
        </p>
      ) : null}
    </div>
  );
}
