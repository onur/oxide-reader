// @vitest-environment jsdom

import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "./App.tsx";
import { mockGets } from "./test/api";
import { render } from "./test/render";

vi.mock("@/src/api", () => ({
  api: {
    GET: vi.fn(),
    POST: vi.fn(),
    PATCH: vi.fn(),
    DELETE: vi.fn(),
  },
}));

function mockSystemTheme(initialDark: boolean) {
  const listeners = new Set<() => void>();
  const query = {
    matches: initialDark,
    media: "(prefers-color-scheme: dark)",
    onchange: null,
    addListener: (listener: () => void) => listeners.add(listener),
    removeListener: (listener: () => void) => listeners.delete(listener),
    addEventListener: (_event: string, listener: () => void) => listeners.add(listener),
    removeEventListener: (_event: string, listener: () => void) => listeners.delete(listener),
    dispatchEvent: () => false,
  };

  window.matchMedia = vi.fn(() => query as unknown as MediaQueryList);

  return {
    setDark(dark: boolean) {
      query.matches = dark;
      for (const listener of listeners) {
        listener();
      }
    },
  };
}

function themeItems() {
  return [...document.querySelectorAll<HTMLElement>('[data-slot="dropdown-menu-radio-item"]')];
}

async function chooseTheme(label: string) {
  if (themeItems().length === 0) {
    const trigger = [...document.querySelectorAll<HTMLButtonElement>("button")].find((button) =>
      button.textContent?.includes("Theme"),
    );
    expect(trigger).not.toBeUndefined();

    await act(async () => {
      trigger?.click();
    });
  }

  const item = themeItems().find((candidate) => candidate.textContent?.includes(label));
  expect(item).not.toBeUndefined();

  await act(async () => {
    item?.click();
  });
}

function mockThemeColorMeta() {
  const meta = document.createElement("meta");
  meta.name = "theme-color";
  meta.content = "#ffffff";
  document.head.append(meta);
  return meta;
}

afterEach(() => {
  document.documentElement.classList.remove("dark");
  document.documentElement.style.colorScheme = "";
  document.head.querySelector('meta[name="theme-color"]')?.remove();
});

describe("theme", () => {
  it("uses the system theme by default and follows system changes", async () => {
    mockGets({ entries: [] });
    const system = mockSystemTheme(true);
    const meta = mockThemeColorMeta();

    await render(<App />);

    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(meta.content).toBe("#0a0a0a");
    expect(localStorage.getItem("theme")).toBeNull();

    await act(async () => {
      system.setDark(false);
    });

    expect(document.documentElement.classList.contains("dark")).toBe(false);
    expect(meta.content).toBe("#ffffff");
  });

  it("switches theme from the sidebar and remembers the choice", async () => {
    mockGets({ entries: [] });
    mockSystemTheme(true);
    const meta = mockThemeColorMeta();

    await render(<App />);
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(meta.content).toBe("#0a0a0a");

    await chooseTheme("Light");
    expect(document.documentElement.classList.contains("dark")).toBe(false);
    expect(meta.content).toBe("#ffffff");
    expect(localStorage.getItem("theme")).toBe("light");

    await chooseTheme("Dark");
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(meta.content).toBe("#0a0a0a");
    expect(localStorage.getItem("theme")).toBe("dark");

    await chooseTheme("System");
    expect(document.documentElement.classList.contains("dark")).toBe(true);
    expect(localStorage.getItem("theme")).toBe("system");

    mockSystemTheme(true);
    const second = await render(<App />);
    await chooseTheme("Light");
    expect(document.documentElement.classList.contains("dark")).toBe(false);

    second.unmount();

    mockSystemTheme(true);
    const third = await render(<App />);
    expect(document.documentElement.classList.contains("dark")).toBe(false);

    third.unmount();
  });

  it("opens the theme menu inside the mobile sidebar", async () => {
    mockGets({ entries: [] });
    mockSystemTheme(false);
    const originalWidth = window.innerWidth;
    Object.defineProperty(window, "innerWidth", { configurable: true, writable: true, value: 375 });

    try {
      await render(<App />);

      const toggle = document.querySelector<HTMLButtonElement>('[data-slot="sidebar-trigger"]');
      expect(toggle).not.toBeNull();
      await act(async () => {
        toggle?.click();
      });

      const trigger = [...document.querySelectorAll<HTMLButtonElement>("button")].find((button) =>
        button.textContent?.includes("Theme"),
      );
      expect(trigger).not.toBeUndefined();
      await act(async () => {
        trigger?.click();
      });

      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0));
      });

      const content = document.querySelector('[data-slot="dropdown-menu-content"]');
      expect(content?.getAttribute("data-side")).toBe("top");
      expect(document.documentElement.style.overflowY).not.toBe("hidden");
    } finally {
      Object.defineProperty(window, "innerWidth", {
        configurable: true,
        writable: true,
        value: originalWidth,
      });
    }
  });
});
