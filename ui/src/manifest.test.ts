import { describe, expect, it } from "vitest";
import raw from "../public/manifest.webmanifest?raw";

const manifest = JSON.parse(raw);

describe("web app manifest", () => {
  it("uses the agreed identity, scope, display, and colors", () => {
    expect(manifest).toMatchObject({
      name: "Oxide Reader",
      short_name: "Oxide",
      start_url: "/",
      scope: "/",
      display: "standalone",
      theme_color: "#ffffff",
      background_color: "#1447e6",
    });
  });

  it("lists the 192, 512, and maskable 512 icons", () => {
    expect(manifest.icons).toEqual([
      { src: "/icon-192.png", sizes: "192x192", type: "image/png" },
      { src: "/icon-512.png", sizes: "512x512", type: "image/png" },
      {
        src: "/icon-maskable-512.png",
        sizes: "512x512",
        type: "image/png",
        purpose: "maskable",
      },
    ]);
  });
});
