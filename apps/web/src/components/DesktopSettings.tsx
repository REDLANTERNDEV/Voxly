import { useEffect, useId, useRef, useState } from "react";
import type { Translate } from "../app/types.js";
import { HomeIcon, ExternalLinkIcon, CloseIcon, RefreshIcon } from "./ui/Icons.js";
import {
  applyDesktopSettings,
  desktopSettingsAvailable,
  desktopBindingLabel,
  desktopMouseCode,
  desktopRecordingLimitMs,
  desktopActions,
  emptyShortcutChord,
  isShortcutModifier,
  observeShortcutChord,
  requestedBinding,
  shortcutChordBinding,
  shortcutOwner,
  type DesktopAction,
  type DesktopSettingsOperation,
  type DesktopSettingsSnapshot,
  type ShortcutOperation
} from "../lib/desktopSettings.js";

function useDesktopSettings() {
  const [snapshot, setSnapshot] = useState<DesktopSettingsSnapshot | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const live = useRef(false);
  useEffect(() => {
    live.current = true;
    if (desktopSettingsAvailable(window))
      void applyDesktopSettings({ kind: "read" })
        .then((next) => {
          if (live.current) setSnapshot(next);
        })
        .catch(() => {
          if (live.current) setError("failed");
        });
    return () => {
      live.current = false;
    };
  }, []);
  useEffect(() => {
    if (error !== "shortcut_pending") return;
    // The member answers in the Home window; focus returns here afterwards.
    const refresh = () =>
      void applyDesktopSettings({ kind: "read" })
        .then((next) => {
          if (!live.current) return;
          setSnapshot(next);
          setError("");
        })
        .catch(() => undefined);
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [error]);
  async function save(operation: DesktopSettingsOperation) {
    setPending(true);
    setError("");
    try {
      const next = await applyDesktopSettings(operation);
      if (live.current) setSnapshot(next);
      return true;
    } catch (error) {
      if (live.current) setError(typeof error === "string" ? error : "failed");
      try {
        const next = await applyDesktopSettings({ kind: "read" });
        if (live.current) setSnapshot(next);
      } catch {
        /* Keep last usable snapshot. */
      }
      return false;
    } finally {
      if (live.current) setPending(false);
    }
  }
  return { snapshot, setSnapshot, pending, error, setError, save };
}
function Feedback({ error, t }: { error: string; t: Translate }) {
  // Not a failure: the Home window is asking the member to confirm.
  if (error === "shortcut_pending")
    return (
      <p className="muted small" role="status">
        {t("desktopSettings.pending")}
      </p>
    );
  return error ? (
    <p className="error-text small" role="alert">
      {t(
        error === "shortcut_duplicate"
          ? "desktopSettings.duplicate"
          : error === "shortcut_required"
            ? "desktopSettings.required"
            : error === "shortcut_unavailable"
              ? "desktopSettings.conflict"
              : error === "shortcut_unobserved"
                ? "desktopSettings.unobserved"
                : "desktopSettings.failed"
      )}
    </p>
  ) : null;
}
export function DesktopHomeButton({ t, onOpened }: { t: Translate; onOpened?: () => void }) {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState(false);
  if (typeof window === "undefined" || !desktopSettingsAvailable(window)) return null;
  return (
    <>
      <button
        className="settings-nav-item settings-home"
        type="button"
        disabled={pending}
        onClick={() => {
          setPending(true);
          setError(false);
          void applyDesktopSettings({ kind: "home" })
            .then(onOpened)
            .catch(() => setError(true))
            .finally(() => setPending(false));
        }}
      >
        <span className="settings-nav-icon" aria-hidden="true">
          <HomeIcon />
        </span>
        <span className="settings-home-label">
          {t("desktopSettings.home")}
          <ExternalLinkIcon />
        </span>
      </button>
      {error ? (
        <p className="error-text small" role="alert">
          {t("desktopSettings.failed")}
        </p>
      ) : null}
    </>
  );
}
export function DesktopGeneralSettings({ t }: { t: Translate }) {
  const { snapshot, pending, error, save } = useDesktopSettings();
  const labelId = useId();
  const descriptionId = useId();
  const supported = typeof snapshot?.preferences.quitOnClose === "boolean";
  const enabled = snapshot?.preferences.quitOnClose ?? false;
  return (
    <section className="settings-card">
      <div className="desktop-general-toggle">
        <div className="desktop-general-copy">
          <strong id={labelId}>{t("desktopSettings.quitOnClose")}</strong>
          <p id={descriptionId} className="muted small">
            {t("desktopSettings.quitOnCloseHint")}
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={enabled}
          aria-labelledby={labelId}
          aria-describedby={descriptionId}
          className={`audio-switch ${enabled ? "is-on" : ""}`}
          disabled={!supported || pending}
          onClick={() => void save({ kind: "quitOnClose", enabled: !enabled })}
        >
          <span aria-hidden="true" />
        </button>
      </div>
      {snapshot && !supported ? <p className="muted small">{t("desktopSettings.updateRequired")}</p> : null}
      <Feedback error={error} t={t} />
    </section>
  );
}

export function DesktopMicrophoneSettings({ t, onShortcuts }: { t: Translate; onShortcuts: () => void }) {
  const { snapshot, pending, error, save } = useDesktopSettings();
  const preferences = snapshot?.preferences;
  const [delay, setDelay] = useState(0);
  const [resetting, setResetting] = useState(false);
  const [resetStatus, setResetStatus] = useState<Parameters<Translate>[0] | "">("");
  const mediaPermissions = typeof window !== "undefined" ? window.__VOXLY_DESKTOP_MEDIA_PERMISSIONS_V1__ : undefined;
  async function resetMediaPermission(kind: "microphone" | "camera") {
    if (resetting || !mediaPermissions) return;
    setResetting(true);
    setResetStatus("");
    try {
      const ok = await (kind === "microphone" ? mediaPermissions.resetMicrophone() : mediaPermissions.resetCamera());
      setResetStatus(ok ? `desktopSettings.${kind}ResetDone` : "desktopSettings.permissionResetFailed");
    } catch {
      setResetStatus("desktopSettings.permissionResetFailed");
    } finally {
      setResetting(false);
    }
  }
  useEffect(() => {
    setDelay(preferences?.pushToTalkReleaseDelayMs ?? 0);
  }, [preferences?.pushToTalkReleaseDelayMs]);
  if (typeof window === "undefined" || !desktopSettingsAvailable(window)) return null;
  return (
    <div className="desktop-microphone-settings">
      <label className="form-field">
        <span>{t("desktopSettings.mode")}</span>
        <select
          className="input"
          disabled={!preferences || pending}
          value={preferences?.microphoneMode ?? "openMic"}
          onChange={(event) =>
            void save({
              kind: "microphone",
              mode: event.target.value as NonNullable<typeof preferences>["microphoneMode"]
            })
          }
        >
          <option value="openMic">{t("desktopSettings.openMic")}</option>
          <option value="pushToTalk">{t("desktopSettings.pushToTalk")}</option>
          <option value="pushToMute">{t("desktopSettings.pushToMute")}</option>
        </select>
      </label>
      {preferences?.microphoneMode === "pushToTalk" ? (
        <div className="desktop-release-delay">
          <label className="audio-toggle-control">
            <span>{t("desktopSettings.delayEnabled")}</span>
            <input
              type="checkbox"
              checked={delay > 0}
              disabled={pending}
              onChange={(event) => void save({ kind: "delay", milliseconds: event.target.checked ? 200 : 0 })}
            />
          </label>
          <label className="audio-level-control">
            <span>
              <span>{t("desktopSettings.delay")}</span>
              <strong>{delay} ms</strong>
            </span>
            <input
              type="range"
              min={0}
              max={2000}
              step={10}
              value={delay}
              disabled={pending || delay === 0}
              aria-valuetext={`${delay} ms`}
              onChange={(event) => setDelay(Number(event.target.value))}
              onPointerUp={() => void save({ kind: "delay", milliseconds: delay })}
              onKeyUp={(event) => {
                if (
                  ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(
                    event.key
                  )
                )
                  void save({ kind: "delay", milliseconds: delay });
              }}
            />
          </label>
        </div>
      ) : null}
      {preferences?.microphoneMode !== "openMic" ? (
        <button type="button" className="btn btn-ghost desktop-settings-link" onClick={onShortcuts}>
          {t("desktopSettings.editShortcuts")}
        </button>
      ) : null}
      <div className="desktop-permission-recovery">
        <p className="muted small">{t("desktopSettings.permissionResetHint")}</p>
        {(["microphone", "camera"] as const).map((kind) => (
          <button
            key={kind}
            type="button"
            className="btn btn-ghost desktop-settings-link"
            disabled={resetting || mediaPermissions?.version !== 1}
            onClick={() => void resetMediaPermission(kind)}
          >
            {t(`desktopSettings.${kind}Reset`)}
          </button>
        ))}
        {mediaPermissions?.version !== 1 ? <p className="muted small">{t("desktopSettings.updateRequired")}</p> : null}
        {resetStatus ? (
          <p
            className={resetStatus === "desktopSettings.permissionResetFailed" ? "error-text small" : "muted small"}
            role="status"
          >
            {t(resetStatus)}
          </p>
        ) : null}
      </div>
      <Feedback error={error} t={t} />
    </div>
  );
}
function ShortcutRow({
  action,
  settings,
  attempted,
  onAttempt,
  t,
  recording,
  onRecording,
  onAudio
}: {
  action: DesktopAction;
  settings: ReturnType<typeof useDesktopSettings>;
  /** The change the current error is about, when it was made in this row. */
  attempted: ShortcutOperation | null;
  onAttempt: (operation: ShortcutOperation | null) => void;
  t: Translate;
  recording: boolean;
  onRecording: (action: DesktopAction | null) => void;
  onAudio: () => void;
}) {
  const { snapshot, setSnapshot, pending, setError, save } = settings;
  const error = attempted ? settings.error : "";
  const [draft, setDraft] = useState<string>();
  // A modifier still held alone may be the start of a longer chord.
  const [choosing, setChoosing] = useState(false);
  const [invalid, setInvalid] = useState(false);
  const [recordError, setRecordError] = useState(false);
  const [expired, setExpired] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const edit = useRef<HTMLButtonElement>(null);
  const alertId = useId();
  const binding = snapshot?.preferences[`${action}Shortcut`];
  const registration =
    snapshot?.[
      (
        {
          mute: "registeredMuteShortcut",
          deafen: "registeredDeafenShortcut",
          pushToTalk: "registeredPushToTalkShortcut",
          pushToMute: "registeredPushToMuteShortcut"
        } as const
      )[action]
    ];
  useEffect(() => {
    if (!recording) return;
    let live = true;
    void applyDesktopSettings({ kind: "recording", enabled: true })
      .then((next) => {
        if (!live) return;
        // Home may have changed a binding since this page last read them.
        setSnapshot(next);
        input.current?.focus();
      })
      .catch(() => {
        if (live) {
          setRecordError(true);
          onRecording(null);
        }
      });
    // The desktop stops watching keys at its limit and keeps what was pressed
    // until then; the draft freezes with it so Stop saves what it saw.
    let frozen = false;
    const expiry = window.setTimeout(() => {
      frozen = true;
      if (live) {
        setExpired(true);
        setChoosing(false);
      }
    }, desktopRecordingLimitMs);
    let capture = emptyShortcutChord;
    let suppressed: number | null = null;
    const observe = (code: string, pressed: boolean) => {
      if (frozen) return;
      capture = observeShortcutChord(capture, code, pressed);
      setChoosing(capture.held.length > 0 && capture.chord.every(isShortcutModifier));
      if (!pressed) return;
      const result = shortcutChordBinding(capture.chord);
      if (result === "invalid") setInvalid(true);
      else {
        // Modifiers alone are a chord still being chosen, not the previous one.
        setDraft(result === "incomplete" ? undefined : result.binding);
        setInvalid(false);
      }
    };
    const mouse = (event: MouseEvent) => {
      const code = desktopMouseCode(event.button);
      if (!code) return;
      event.preventDefault();
      event.stopPropagation();
      suppressed = event.button;
      observe(code, true);
    };
    const release = (event: MouseEvent) => {
      if (event.button === suppressed) {
        event.preventDefault();
        event.stopPropagation();
      }
      const code = event.type === "mouseup" ? desktopMouseCode(event.button) : null;
      if (code) observe(code, false);
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onRecording(null);
        edit.current?.focus();
        return;
      }
      if (event.key === "Tab" || (event.target !== input.current && ["Enter", " "].includes(event.key))) return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) observe(event.code, true);
    };
    const keyRelease = (event: KeyboardEvent) => observe(event.code, false);
    const blur = () => onRecording(null);
    window.addEventListener("keydown", key, true);
    window.addEventListener("keyup", keyRelease, true);
    window.addEventListener("mousedown", mouse, true);
    window.addEventListener("mouseup", release, true);
    window.addEventListener("auxclick", release, true);
    window.addEventListener("blur", blur);
    return () => {
      live = false;
      window.clearTimeout(expiry);
      void applyDesktopSettings({ kind: "recording", enabled: false }).catch(() => undefined);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("keyup", keyRelease, true);
      window.removeEventListener("mousedown", mouse, true);
      window.removeEventListener("mouseup", release, true);
      window.removeEventListener("auxclick", release, true);
      window.removeEventListener("blur", blur);
    };
  }, [recording, onRecording, setSnapshot]);
  const ownerOf = (wanted: string | null | undefined) =>
    wanted && snapshot ? shortcutOwner(snapshot.preferences, action, wanted) : null;
  async function stop() {
    // Save while still recording: ending it first makes the desktop drop the
    // keys it holds. A key the desktop cannot bind ends the recording rather
    // than trapping the member in it, and nothing is asked for.
    // One another action holds is refused here, before Home asks about a change
    // the desktop would turn down anyway.
    if (draft && !invalid) {
      const operation = { kind: "shortcut", action, binding: draft } as const;
      onAttempt(operation);
      if (ownerOf(draft)) setError("shortcut_duplicate");
      else await save(operation);
    }
    onRecording(null);
    edit.current?.focus();
  }
  function submit(operation: ShortcutOperation) {
    onAttempt(operation);
    void save(operation);
  }
  const warning = recordError
    ? "desktopSettings.failed"
    : invalid && recording
      ? "desktopSettings.invalid"
      : binding && !registration
        ? "desktopSettings.conflict"
        : null;
  // While recording, the chord so far; afterwards, the change that was refused.
  const contested = recording
    ? invalid || choosing
      ? null
      : draft
    : error === "shortcut_duplicate" && attempted
      ? requestedBinding(attempted)
      : null;
  const owner = ownerOf(contested);
  const duplicate =
    contested && owner
      ? t("desktopSettings.duplicateOf", {
          shortcut: desktopBindingLabel(contested),
          action: t(`desktopSettings.${owner}`)
        })
      : null;
  const failed = error !== "" && error !== "shortcut_pending";
  const alerting = Boolean(duplicate) || (!recording && failed);
  // Past the limit no other key is heard, so a chord that cannot be saved needs
  // a new recording: say so even beside the alert.
  const mustRetry = recording && expired && (invalid || Boolean(duplicate));
  const status = mustRetry
    ? `${warning && !duplicate ? `${t(warning)} ` : ""}${t("desktopSettings.recordingExpiredRetry")}`
    : alerting
      ? ""
      : warning
        ? t(warning)
        : recording
          ? t(expired ? "desktopSettings.recordingExpired" : "desktopSettings.recordingHint")
          : registration
            ? t("desktopSettings.active")
            : "";
  return (
    <div className={`desktop-shortcut-row ${recording ? "is-recording" : ""} ${alerting ? "has-error" : ""}`}>
      <div className="desktop-shortcut-description">
        <strong>{t(`desktopSettings.${action}`)}</strong>
        {action === "pushToTalk" || action === "pushToMute" ? (
          <button type="button" className="btn btn-ghost desktop-audio-button" onClick={onAudio}>
            {t("desktopSettings.editAudio")}
          </button>
        ) : null}
      </div>
      <div className="desktop-shortcut-controls">
        <div className="desktop-shortcut-binding">
          <input
            ref={input}
            className="input"
            aria-label={t(`desktopSettings.${action}`)}
            aria-invalid={alerting || undefined}
            aria-describedby={alerting ? alertId : undefined}
            readOnly
            value={
              recording
                ? draft
                  ? desktopBindingLabel(draft)
                  : t("desktopSettings.press")
                : binding
                  ? desktopBindingLabel(binding)
                  : t("desktopSettings.none")
            }
          />
          {binding && !recording ? (
            <button
              type="button"
              className="icon-btn"
              disabled={pending}
              aria-label={`${t("desktopSettings.clear")}: ${t(`desktopSettings.${action}`)}`}
              title={t("desktopSettings.clear")}
              onClick={() => submit({ kind: "shortcut", action, binding: null })}
            >
              <CloseIcon />
            </button>
          ) : null}
        </div>
        <div className="desktop-shortcut-actions">
          <button
            ref={edit}
            type="button"
            className="btn desktop-record-button"
            disabled={!snapshot || pending}
            aria-pressed={recording}
            onClick={() => {
              if (recording) void stop();
              else {
                setDraft(undefined);
                setInvalid(false);
                setChoosing(false);
                setRecordError(false);
                setExpired(false);
                setError("");
                onAttempt(null);
                onRecording(action);
              }
            }}
          >
            {t(recording ? "desktopSettings.stopRecording" : "desktopSettings.editKeybind")}
          </button>
          <button
            type="button"
            className="icon-btn desktop-shortcut-reset"
            disabled={!snapshot || pending || recording}
            title={t("desktopSettings.reset")}
            aria-label={`${t("desktopSettings.reset")}: ${t(`desktopSettings.${action}`)}`}
            onClick={() => submit({ kind: "resetShortcut", action })}
          >
            <RefreshIcon />
          </button>
        </div>
      </div>
      <p className={`desktop-shortcut-status small ${warning ? "error-text" : "muted"}`} role="status">
        {status}
      </p>
      <div id={alertId} className="desktop-shortcut-feedback">
        {duplicate ? (
          <p className="error-text small" role="alert">
            {duplicate}
          </p>
        ) : recording ? null : (
          <Feedback error={error} t={t} />
        )}
      </div>
    </div>
  );
}
export function DesktopShortcutSettings({ t, onAudio }: { t: Translate; onAudio: () => void }) {
  const settings = useDesktopSettings();
  const [recordingAction, setRecordingAction] = useState<DesktopAction | null>(null);
  // The change the current error is about: it is shown in its row, beside
  // the control the member just used, not at the end of the list.
  const [attempted, setAttempted] = useState<ShortcutOperation | null>(null);
  if (typeof window === "undefined" || !desktopSettingsAvailable(window)) return null;
  return (
    <section className="desktop-shortcut-settings">
      <p className="muted small">{t("desktopSettings.shortcutHint")}</p>
      <div className="desktop-shortcut-list">
        {desktopActions.map((action) => (
          <ShortcutRow
            key={action}
            action={action}
            settings={settings}
            attempted={attempted?.action === action ? attempted : null}
            onAttempt={setAttempted}
            t={t}
            recording={recordingAction === action}
            onRecording={setRecordingAction}
            onAudio={onAudio}
          />
        ))}
      </div>
      {attempted ? null : <Feedback error={settings.error} t={t} />}
    </section>
  );
}
