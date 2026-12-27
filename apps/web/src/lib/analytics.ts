/**
 * Optional analytics.
 *
 * Nothing loads unless the deployment configured a provider (see
 * `apps/server/src/analytics.ts`); a default self-hosted Voxly contacts no
 * analytics host at all. Once configured, the script is fetched while the public
 * landing page is mounted, and for signed-in members only when the operator also
 * turned on app opens. Automatic route tracking stays off so authenticated
 * in-app paths — which contain server and room IDs — are never reported.
 */

export interface AnalyticsSettings {
  provider: "umami" | "google";
  scriptUrl: string;
  websiteId: string;
  /**
   * Where events go, when that is not the provider's own endpoint. Each tag
   * takes it differently — Umami as an attribute, gtag as a config option — so
   * the value is passed through and the shape is decided per provider below.
   */
  hostUrl?: string;
  /** Present when the operator also counts signed-in app opens. */
  trackApp?: true;
}

type UmamiPayload = Record<string, unknown>;

interface UmamiApi {
  track(change: (payload: UmamiPayload) => UmamiPayload): void;
}

declare global {
  interface Window {
    umami?: UmamiApi;
    dataLayer?: unknown[];
  }
}

let providerScript: Promise<void> | null = null;
let loadedScriptUrl: string | null = null;

function loadScript(settings: AnalyticsSettings) {
  if (providerScript && loadedScriptUrl === settings.scriptUrl) {
    return providerScript;
  }

  loadedScriptUrl = settings.scriptUrl;
  providerScript = new Promise<void>((resolve, reject) => {
    const script = document.createElement("script");
    script.src = settings.scriptUrl;
    script.defer = true;
    if (settings.provider === "umami") {
      script.dataset.websiteId = settings.websiteId;
      // Umami otherwise patches history and would report every in-app path.
      script.dataset.autoTrack = "false";
      // Left unset, the tracker guesses its endpoint from its own URL; this
      // pins it to the origin the policy was actually built around.
      if (settings.hostUrl) script.dataset.hostUrl = settings.hostUrl;
    }
    script.onload = () => resolve();
    script.onerror = () => reject(new Error("analytics_load_failed"));
    document.head.append(script);
  }).catch((error: unknown) => {
    providerScript = null;
    loadedScriptUrl = null;
    throw error;
  });

  return providerScript;
}

/**
 * gtag's bootstrap lives in the bundle rather than an inline `<script>`, so the
 * strict `script-src` policy needs no `'unsafe-inline'`. gtag.js identifies
 * commands by the `arguments` object the canonical snippet pushes, so forward
 * that rather than a plain array.
 */
const gtag = function () {
  // eslint-disable-next-line prefer-rest-params -- gtag.js expects an Arguments object, not an array.
  (window.dataLayer ??= []).push(arguments);
} as (...params: unknown[]) => void;

/**
 * Reports one Umami view under an address Voxly chose.
 *
 * The tag reads the page address and referrer once, when it loads, and keeps
 * them. It may have loaded in a room or on an access link, so what it holds must
 * never be sent, not even from a later page (ADR-0048).
 *
 * A blocked, misconfigured, or unreachable analytics host is not an application
 * error, so failures are swallowed.
 */
function reportUmamiView(settings: AnalyticsSettings, view: { url: string; title?: string; referrer: string }) {
  void loadScript(settings)
    .then(() => window.umami?.track((payload) => ({ ...payload, ...view })))
    .catch(() => undefined);
}

/** Records one landing-page view, keeping campaign parameters and an outside referrer. */
export function trackLandingView(settings: AnalyticsSettings | null) {
  if (!settings) return;

  if (settings.provider === "google") {
    // Queue before loading, as Google's snippet does: gtag.js drains the
    // existing dataLayer on load. `config` sends the single page view; gtag
    // does not follow SPA navigation on its own.
    gtag("js", new Date());
    // `transport_url` is how gtag reaches a server-side tagging container; the
    // policy only allows that origin because the server resolved it too.
    gtag("config", settings.websiteId, settings.hostUrl ? { transport_url: settings.hostUrl } : {});
    void loadScript(settings).catch(() => undefined);
    return;
  }

  const { origin, search } = window.location;
  const cameFromVoxly = document.referrer.startsWith(`${origin}/`);
  reportUmamiView(settings, { url: `/${search}`, referrer: cameFromVoxly ? "" : document.referrer });
}

let lastAppOpenDay: string | null = null;

/**
 * Counts a signed-in member opening Voxly: once per page load, and again when
 * they return to a page that stayed open into another day. A hidden page has
 * not been opened by anyone, so it waits until it is seen.
 *
 * A blocked script still uses up the day. Trying again on every return would
 * send a member with an ad blocker dozens of requests.
 */
export function trackAppOpens(settings: AnalyticsSettings | null) {
  if (!settings?.trackApp || settings.provider !== "umami") return;

  const report = () => {
    const today = new Date().toDateString();
    if (document.visibilityState !== "visible" || lastAppOpenDay === today) return;
    lastAppOpenDay = today;
    reportUmamiView(settings, { url: "/app", title: "Voxly", referrer: "" });
  };

  report();
  document.addEventListener("visibilitychange", report);
  window.addEventListener("focus", report);
  return () => {
    document.removeEventListener("visibilitychange", report);
    window.removeEventListener("focus", report);
  };
}
