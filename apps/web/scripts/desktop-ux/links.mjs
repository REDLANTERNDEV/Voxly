// Only protocol navigation is replaced; no real app or account is opened.
export const desktopOpenLink = (_origin, desktop = false) => (desktop ? null : "#");
export const desktopLaunchFromSearch = () => undefined;
export const desktopLaunchId = () => false;
export function desktopAppMayBeInstalled() {
  return window.__VOXLY_DESKTOP_V1__?.version !== 1 && /Windows/.test(navigator.userAgent);
}
