import { afterEach, vi } from "vitest";
import { cleanup } from "./cleanup";

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  if (typeof window !== "undefined") {
    document.body.innerHTML = "";
    window.localStorage.clear();
  }
});

// React's act() requires this flag when tests render with createRoot directly.
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

// jsdom does not implement matchMedia, which the theme provider and sidebar use.
if (typeof window !== "undefined" && !window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    }) as MediaQueryList;
}
