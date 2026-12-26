import { useCallback, useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import type { Translate } from "../app/types.js";
import {
  answerDesktopAuthorization,
  cancelDesktopLaunch,
  createDesktopLaunch,
  fetchDesktopAuthorization,
  fetchDesktopLaunch
} from "../api.js";
import { DesktopLaunchDialog } from "./DesktopLaunchDialog.js";
import { DesktopLaunchPreparation, type PreparedDesktopLaunch } from "../lib/desktopLaunchPreparation.js";
import { desktopOpenLink } from "../lib/desktopLinks.js";

export interface DesktopLaunchControl {
  /** Null where this page can never open the app, such as inside the app itself. */
  href: string | null;
  /** The launch is prepared, so a press can open the app at once. */
  ready: boolean;
  failed: boolean;
  /** Must run directly from a press: a browser opens another app only then. */
  start: (event: MouseEvent<HTMLButtonElement>) => void;
  retry: () => void;
  /** The approval dialog. Render it once, however many buttons share this. */
  dialog: ReactNode;
}

/**
 * One prepared launch, shared by every button on the surface that offers it.
 * Launch ids are public correlation only. Approval never travels in the URI.
 */
export function useDesktopLaunch(t: Translate, enabled: boolean, title = t("desktop.open")): DesktopLaunchControl {
  const [launch, setLaunch] = useState<PreparedDesktopLaunch | null>(null);
  const [waiting, setWaiting] = useState<{
    id: string;
    confirmation: string;
    label: string;
    origin: string;
    expiresAt: string;
  } | null>(null);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<"waiting" | "approved" | "failed" | "continue" | "expired">("waiting");
  const [showing, setShowing] = useState(false);
  const preparation = useRef<DesktopLaunchPreparation | null>(null);
  if (!preparation.current)
    preparation.current = new DesktopLaunchPreparation(createDesktopLaunch, cancelDesktopLaunch);
  const [preparing, setPreparing] = useState(true);
  const [prepareFailed, setPrepareFailed] = useState(false);
  const mounted = useRef(false);
  const opener = useRef<HTMLButtonElement | null>(null);
  const cancelButton = useRef<HTMLButtonElement>(null);
  const href =
    typeof window === "undefined"
      ? null
      : desktopOpenLink(window.location.origin, window.__VOXLY_DESKTOP_V1__?.version === 1, launch?.id);
  const canOpenDesktop = Boolean(href);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      preparation.current?.clear();
    };
  }, []);

  const prepare = useCallback(async () => {
    setPreparing(true);
    setPrepareFailed(false);
    try {
      const next = await preparation.current!.prepare();
      if (mounted.current) {
        if (next) setLaunch(next);
        else setPrepareFailed(true);
      }
    } catch {
      if (mounted.current) setPrepareFailed(true);
    } finally {
      if (mounted.current) setPreparing(false);
    }
  }, []);
  useEffect(() => {
    if (!enabled || !canOpenDesktop || waiting || (showing && outcome === "waiting") || outcome === "approved") return;
    if (!launch) {
      void prepare();
      return;
    }
    const refresh = () => {
      if (Date.now() < launch.expiresAt) return;
      preparation.current!.clear();
      setLaunch(null);
    };
    const timer = window.setTimeout(refresh, Math.max(0, launch.expiresAt - Date.now()));
    window.addEventListener("focus", refresh);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", refresh);
    };
  }, [enabled, canOpenDesktop, showing, outcome, waiting, launch, prepare]);

  useEffect(() => {
    if (!showing || !launch || outcome !== "waiting" || waiting) return;
    let live = true;
    let timer = 0;
    const deadline = launch.expiresAt;
    const poll = async () => {
      if (Date.now() >= deadline) {
        if (live) {
          setOutcome("continue");
          preparation.current!.clear();
          setLaunch(null);
        }
        return;
      }
      try {
        const response = await fetchDesktopLaunch(launch.id);
        if (!live) return;
        if (response.authorizationId) {
          const request = await fetchDesktopAuthorization(response.authorizationId);
          if (live) setWaiting({ id: response.authorizationId, ...request });
          return;
        }
      } catch {
        // Retry transient errors; the bounded request expires on the server.
      }
      if (live) timer = window.setTimeout(() => void poll(), 2500);
    };
    timer = window.setTimeout(() => void poll(), 1500);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [showing, launch, outcome, waiting]);

  useEffect(() => {
    if (waiting) cancelButton.current?.focus();
  }, [waiting]);
  useEffect(() => {
    if (!waiting || outcome === "approved") return;
    const timeout = window.setTimeout(
      () => {
        preparation.current!.clear();
        setLaunch(null);
        setWaiting(null);
        setOutcome("expired");
      },
      Math.max(0, Date.parse(waiting.expiresAt) - Date.now())
    );
    return () => window.clearTimeout(timeout);
  }, [waiting, outcome]);

  const cancel = () => {
    if (busy) return;
    preparation.current!.clear(outcome === "approved");
    setShowing(false);
    setLaunch(null);
    setOutcome("waiting");
    setWaiting(null);
    opener.current?.focus();
  };

  // Invoke directly from the click so the browser retains user activation.
  const launchApp = () => {
    if (busy || !launch || !href) return;
    if (Date.now() >= launch.expiresAt) {
      preparation.current!.clear();
      setLaunch(null);
      setOutcome("continue");
      return;
    }
    setShowing(true);
    setOutcome("waiting");
    setWaiting(null);
    window.location.assign(href);
  };

  const approve = async () => {
    if (!waiting || busy) return;
    setBusy(true);
    try {
      await answerDesktopAuthorization(waiting.id, true);
      if (mounted.current) {
        preparation.current!.clear(true);
        setOutcome("approved");
        setWaiting(null);
      }
    } catch {
      if (mounted.current) setOutcome("failed");
    } finally {
      if (mounted.current) setBusy(false);
    }
  };

  const dialog = showing ? (
    <DesktopLaunchDialog
      title={waiting && outcome === "waiting" ? t("desktopSignIn.approvalTitle") : title}
      onCancel={cancel}
    >
      <p className="desktop-launch-origin">{waiting?.origin ?? window.location.origin}</p>
      {outcome === "approved" ? (
        <p role="status">{t("desktopSignIn.approved")}</p>
      ) : outcome === "failed" ? (
        <p role="alert">{t("desktopSignIn.failed")}</p>
      ) : outcome === "expired" ? (
        <p role="alert">{t("desktopSignIn.expiredBrowser")}</p>
      ) : waiting ? (
        <>
          <p>{t("desktopSignIn.approvalCopy", { account: launch?.account ?? "", device: waiting.label })}</p>
          <span className="link-confirmation code-face" aria-label={t("link.confirmationLabel")}>
            {waiting.confirmation}
          </span>
          <p className="muted small">{t("link.confirmationHint")}</p>
        </>
      ) : (
        <p role="status">{t("desktopSignIn.launchWaiting")}</p>
      )}
      <div className="confirm-actions">
        <button ref={cancelButton} className="btn btn-ghost" type="button" disabled={busy} onClick={cancel}>
          {t(outcome === "approved" || outcome === "continue" || !waiting ? "common.done" : "common.cancel")}
        </button>
        {waiting && (outcome === "waiting" || outcome === "failed") ? (
          <button className="btn btn-primary" type="button" disabled={busy} onClick={() => void approve()}>
            {t(outcome === "failed" ? "common.retry" : "link.approve")}
          </button>
        ) : null}
        {!waiting && outcome !== "approved" ? (
          <button type="button" className="btn btn-primary" disabled={preparing || !launch} onClick={launchApp}>
            {t("common.retry")}
          </button>
        ) : null}
        {!waiting && outcome !== "approved" ? (
          <a
            className="btn btn-ghost"
            href="https://github.com/REDLANTERNDEV/Voxly/releases"
            target="_blank"
            rel="noopener noreferrer"
          >
            {t("desktop.download")}
          </a>
        ) : null}
      </div>
    </DesktopLaunchDialog>
  ) : null;

  return {
    href,
    ready: !busy && !preparing && Boolean(launch) && !showing,
    failed: prepareFailed,
    start: (event) => {
      opener.current = event.currentTarget;
      launchApp();
    },
    retry: () => void prepare(),
    dialog
  };
}
