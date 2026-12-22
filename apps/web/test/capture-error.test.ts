import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { captureErrorKey } from "../src/lib/captureError.js";
import { translate } from "../src/lib/i18n.js";

const failure = (name: string) => new DOMException("", name);
const microphone = (cause: unknown, desktop = false) =>
  captureErrorKey("microphone", cause, "voiceError.microphonePermissionRequired", desktop);
const camera = (cause: unknown, desktop = false) =>
  captureErrorKey("camera", cause, "voiceError.cameraPermissionDenied", desktop);

describe("capture failures", () => {
  it("blames permission only for a refusal", () => {
    assert.equal(microphone(failure("NotAllowedError")), "voiceError.microphonePermissionRequired");
    assert.equal(camera(failure("NotAllowedError")), "voiceError.cameraPermissionDenied");
    for (const desktop of [true, false]) {
      for (const name of ["NotFoundError", "OverconstrainedError"]) {
        assert.equal(microphone(failure(name), desktop), "voiceError.microphoneMissing");
        assert.equal(camera(failure(name), desktop), "voiceError.cameraMissing");
      }
      for (const cause of [failure("NotReadableError"), new Error("graph"), undefined]) {
        assert.equal(microphone(cause, desktop), "voiceError.microphoneUnavailable");
        assert.equal(camera(cause, desktop), "voiceError.camera");
      }
    }
  });

  it("sends a desktop refusal to Windows privacy settings and the matching reset", () => {
    for (const [key, reset] of [
      [microphone(failure("NotAllowedError"), true), "desktopSettings.microphoneReset"],
      [camera(failure("NotAllowedError"), true), "desktopSettings.cameraReset"]
    ] as const) {
      for (const language of ["en", "tr"] as const) {
        assert.match(translate(language, key), /Windows/);
        assert.ok(translate(language, key).includes(translate(language, reset)));
      }
    }
  });
});
