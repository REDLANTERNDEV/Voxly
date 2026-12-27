import assert from "node:assert/strict";
import { describe, it, mock } from "node:test";
import { trackAppOpens, trackLandingView } from "../src/lib/analytics.js";

interface FakeScript {
  src: string;
  defer: boolean;
  dataset: Record<string, string>;
  onload: (() => void) | null;
  onerror: (() => void) | null;
}

type Payload = Record<string, unknown>;

interface FakeWindow {
  location: { origin: string; pathname: string; search: string; hash: string };
  umami?: { track(change?: (payload: Payload) => Payload): void };
  dataLayer?: unknown[];
  addEventListener?: (type: string, listener: () => void) => void;
  removeEventListener?: (type: string, listener: () => void) => void;
}

/**
 * The web workspace has no DOM in tests, so this installs the minimal script
 * and head surface the loader touches.
 */
function installDom() {
  const scripts: FakeScript[] = [];
  const window: FakeWindow = { location: { origin: "https://voxly.test", pathname: "/", search: "", hash: "" } };
  const globals = globalThis as unknown as Record<string, unknown>;
  globals.window = window;
  globals.document = {
    referrer: "",
    createElement: (): FakeScript => ({ src: "", defer: false, dataset: {}, onload: null, onerror: null }),
    head: { append: (script: FakeScript) => scripts.push(script) }
  };
  return { scripts, window };
}

/**
 * Umami's tag with auto-track off: it reads the address and referrer once, when
 * it loads, and keeps sending those however far the page has moved since.
 */
function loadUmamiTag(window: FakeWindow, script: FakeScript, sent: Payload[]) {
  const { origin, pathname, search, hash } = window.location;
  const loaded = {
    website: script.dataset.websiteId,
    url: origin + pathname + search + hash,
    title: "Voxly | Private chat, self-hosted",
    referrer: (globalThis as unknown as { document: { referrer: string } }).document.referrer
  };
  window.umami = { track: (change) => void sent.push(change ? change({ ...loaded }) : loaded) };
  script.onload?.();
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("landing analytics", () => {
  it("loads nothing when the deployment configured no provider", async () => {
    const dom = installDom();

    trackLandingView(null);
    await settled();

    assert.equal(dom.scripts.length, 0);
  });

  it("loads a Umami tag with automatic route tracking disabled and reports one view", async () => {
    const dom = installDom();
    let views = 0;

    trackLandingView({
      provider: "umami",
      scriptUrl: "https://analytics.example.com/umami-one.js",
      websiteId: "site-1"
    });
    assert.equal(dom.scripts.length, 1);
    const script = dom.scripts[0];
    assert.equal(script.src, "https://analytics.example.com/umami-one.js");
    assert.equal(script.defer, true);
    assert.equal(script.dataset.websiteId, "site-1");
    // Auto tracking would report authenticated in-app paths once loaded.
    assert.equal(script.dataset.autoTrack, "false");
    // Unset, so the tracker keeps deriving the endpoint from its own URL.
    assert.equal(script.dataset.hostUrl, undefined);

    dom.window.umami = {
      track: () => {
        views += 1;
      }
    };
    script.onload?.();
    await settled();

    assert.equal(views, 1);
  });

  it("reports the landing page with its campaign, and drops a referrer from inside Voxly", async () => {
    const settings = {
      provider: "umami",
      scriptUrl: "https://analytics.example.com/umami-four.js",
      websiteId: "site-4"
    } as const;
    const dom = installDom();
    const page = (globalThis as unknown as { document: { referrer: string } }).document;
    const sent: Payload[] = [];

    dom.window.location.search = "?utm_source=friends";
    page.referrer = "https://example.com/post";
    trackLandingView(settings);
    loadUmamiTag(dom.window, dom.scripts[0], sent);
    await settled();

    dom.window.location.search = "";
    page.referrer = "https://voxly.test/app/server/s1/text/r1";
    trackLandingView(settings);
    await settled();

    assert.deepEqual(
      sent.map(({ url, referrer }) => ({ url, referrer })),
      [
        { url: "/?utm_source=friends", referrer: "https://example.com/post" },
        { url: "/", referrer: "" }
      ]
    );
  });

  it("pins the Umami endpoint when the deployment reports one", () => {
    const dom = installDom();

    trackLandingView({
      provider: "umami",
      scriptUrl: "https://cloud.umami.is/umami-three.js",
      websiteId: "site-3",
      hostUrl: "https://gateway.umami.is"
    });

    // Otherwise the tracker picks its own endpoint and can miss the one the
    // Content-Security-Policy allows, which drops every event silently.
    assert.equal(dom.scripts[0].dataset.hostUrl, "https://gateway.umami.is");
  });

  it("survives a blocked or unreachable analytics host", async () => {
    const dom = installDom();

    trackLandingView({
      provider: "umami",
      scriptUrl: "https://analytics.example.com/umami-two.js",
      websiteId: "site-2"
    });
    dom.scripts[0].onerror?.();
    await settled();
  });

  it("queues the Google page view before gtag.js loads and adds no inline snippet", async () => {
    const dom = installDom();

    trackLandingView({
      provider: "google",
      scriptUrl: "https://www.googletagmanager.com/gtag/js?id=G-TEST123",
      websiteId: "G-TEST123"
    });

    const queued = (dom.window.dataLayer ?? []).map((entry) => Array.from(entry as IArguments));
    assert.equal(queued.length, 2);
    assert.equal(queued[0][0], "js");
    assert.deepEqual(queued[1], ["config", "G-TEST123", {}]);
    assert.equal(dom.scripts[0].src, "https://www.googletagmanager.com/gtag/js?id=G-TEST123");
    assert.equal(dom.scripts[0].dataset.websiteId, undefined);
  });

  it("points Google at a server-side tagging container when the deployment has one", () => {
    const dom = installDom();

    trackLandingView({
      provider: "google",
      scriptUrl: "https://www.googletagmanager.com/gtag/js?id=G-TEST123",
      websiteId: "G-TEST123",
      hostUrl: "https://gtm.example.com"
    });

    const queued = (dom.window.dataLayer ?? []).map((entry) => Array.from(entry as IArguments));
    assert.deepEqual(queued[1], ["config", "G-TEST123", { transport_url: "https://gtm.example.com" }]);
  });
});

describe("app open analytics", () => {
  const settings = {
    provider: "umami",
    scriptUrl: "https://analytics.example.com/app.js",
    websiteId: "site-app",
    trackApp: true
  } as const;
  const opened = { website: "site-app", url: "/app", title: "Voxly", referrer: "" };

  function installPage() {
    const dom = installDom();
    const listeners = new Set<() => void>();
    const target = {
      addEventListener: (_type: string, listener: () => void) => void listeners.add(listener),
      removeEventListener: (_type: string, listener: () => void) => void listeners.delete(listener)
    };
    const page = Object.assign((globalThis as unknown as { document: { referrer: string } }).document, target, {
      visibilityState: "visible"
    });
    Object.assign(dom.window, target);
    return { ...dom, page, listeners, wake: () => listeners.forEach((listener) => listener()) };
  }

  it("loads nothing for signed-in members unless the operator turned it on", () => {
    const dom = installPage();

    trackAppOpens(null);
    trackAppOpens({ ...settings, trackApp: undefined });
    trackAppOpens({ ...settings, provider: "google" });

    assert.equal(dom.scripts.length, 0);
    assert.equal(dom.listeners.size, 0);
  });

  it("never sends the address the tag loaded on, even after a sign-out to the landing page", async () => {
    mock.timers.enable({ apis: ["Date"], now: new Date(2025, 11, 1, 12) });
    try {
      const dom = installPage();
      const sent: Payload[] = [];

      // A tag that loaded on an access link holds a one-time token.
      Object.assign(dom.window.location, { pathname: "/access/claim", hash: "#one-time-token" });
      dom.page.referrer = "https://voxly.test/app/server/s1/text/r1";
      const stop = trackAppOpens(settings);
      loadUmamiTag(dom.window, dom.scripts[0], sent);
      await settled();

      // Signed out from another device: the page moves on without reloading.
      stop?.();
      Object.assign(dom.window.location, { pathname: "/", hash: "" });
      trackLandingView(settings);
      await settled();

      assert.equal(dom.scripts.length, 1);
      assert.deepEqual(
        sent.map(({ url, referrer }) => ({ url, referrer })),
        [
          { url: "/app", referrer: "" },
          { url: "/", referrer: "" }
        ]
      );
      assert.doesNotMatch(JSON.stringify(sent), /server|token/);
    } finally {
      mock.timers.reset();
    }
  });

  it("counts one anonymous open per day once the page is seen, and leaves a blocked script alone", async () => {
    mock.timers.enable({ apis: ["Date"], now: new Date(2026, 0, 1, 12) });
    try {
      // The tag from an earlier test is cached by address, so this one is its own.
      const own = { ...settings, scriptUrl: "https://analytics.example.com/app-two.js" };
      const dom = installPage();
      const sent: Payload[] = [];
      Object.assign(dom.window.location, { pathname: "/app/server/s1/text/r1" });

      dom.page.visibilityState = "hidden";
      const stop = trackAppOpens(own);
      assert.equal(dom.scripts.length, 0);

      dom.page.visibilityState = "visible";
      dom.wake();
      assert.equal(dom.scripts.length, 1);
      assert.equal(dom.scripts[0].dataset.autoTrack, "false");
      dom.scripts[0].onerror?.();
      await settled();

      for (let returns = 0; returns < 10; returns += 1) {
        dom.wake();
        await settled();
      }
      assert.equal(dom.scripts.length, 1);

      mock.timers.setTime(new Date(2026, 0, 2, 9).getTime());
      dom.wake();
      assert.equal(dom.scripts.length, 2);
      loadUmamiTag(dom.window, dom.scripts[1], sent);
      await settled();
      dom.wake();
      await settled();
      assert.deepEqual(sent, [opened]);

      mock.timers.setTime(new Date(2026, 0, 3, 9).getTime());
      dom.wake();
      await settled();
      assert.deepEqual(sent, [opened, opened]);

      stop?.();
      assert.equal(dom.listeners.size, 0);
    } finally {
      mock.timers.reset();
    }
  });
});
