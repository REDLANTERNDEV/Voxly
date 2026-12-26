import type { Translate } from "../app/types.js";
import { useDesktopLaunch } from "./useDesktopLaunch.js";

export function OpenInDesktop({ t, authenticated = false }: { t: Translate; authenticated?: boolean }) {
  const { href, ready, failed, start, retry, dialog } = useDesktopLaunch(t, authenticated);
  if (!href) return null;
  if (!authenticated)
    return (
      <a className="btn btn-ghost" href={href} title={t("desktop.openHint")}>
        {t("desktop.open")}
      </a>
    );
  return (
    <>
      <button className="btn btn-ghost" type="button" disabled={!ready} onClick={start}>
        {t("desktop.open")}
      </button>
      {failed ? (
        <p className="small" role="alert">
          {t("desktopSignIn.failed")}{" "}
          <button type="button" className="btn btn-ghost" onClick={retry}>
            {t("common.retry")}
          </button>
        </p>
      ) : null}
      {dialog}
    </>
  );
}
