import { desktopSettingsAvailable } from "./desktopSettings.js";
import type { TranslationKey, VoiceErrorKey } from "./i18n.js";

/**
 * Says why a microphone or camera did not open. Only a refusal is about
 * permission: a missing or busy device must not send a member looking for one.
 *
 * The desktop grants its Installation both devices (ADR-0045), so a refusal
 * there comes from Windows, or from a block saved by an older shell.
 */
export function captureErrorKey<Refused extends TranslationKey>(
  device: "microphone" | "camera",
  cause: unknown,
  refused: Refused,
  desktop = typeof window !== "undefined" && desktopSettingsAvailable(window)
): Refused | VoiceErrorKey {
  const name = cause instanceof Error || cause instanceof DOMException ? cause.name : "";
  if (name === "NotAllowedError" || name === "SecurityError") {
    if (!desktop) return refused;
    return device === "microphone" ? "voiceError.microphoneBlockedDesktop" : "voiceError.cameraBlockedDesktop";
  }
  // An exact saved device that is no longer connected is overconstrained.
  if (name === "NotFoundError" || name === "OverconstrainedError") {
    return device === "microphone" ? "voiceError.microphoneMissing" : "voiceError.cameraMissing";
  }
  return device === "microphone" ? "voiceError.microphoneUnavailable" : "voiceError.cameraUnavailable";
}
