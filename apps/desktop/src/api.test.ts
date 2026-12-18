import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { COMMANDS, toUiError } from "./api";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");

describe("daftar command", () => {
  const sorted = (a: readonly string[]) => [...a].sort();

  it("sama dengan build.rs (app manifest)", () => {
    const build = read("../src-tauri/build.rs");
    const block = /commands\(&\[([^\]]*)\]\)/.exec(build);
    expect(block).not.toBeNull();
    const names = [...(block?.[1] ?? "").matchAll(/"([a-z_]+)"/g)].map((m) => m[1] ?? "");
    expect(sorted(names)).toEqual(sorted(COMMANDS));
  });

  it("sama dengan permission di capabilities/default.json", () => {
    const cap = JSON.parse(read("../src-tauri/capabilities/default.json")) as {
      permissions: string[];
    };
    const own = cap.permissions
      .filter((p) => p.startsWith("allow-"))
      .map((p) => p.slice("allow-".length).replaceAll("-", "_"));
    expect(sorted(own)).toEqual(sorted(COMMANDS));
  });

  it("sama dengan generate_handler! di lib.rs", () => {
    const lib = read("../src-tauri/src/lib.rs");
    const names = [...lib.matchAll(/commands::([a-z_]+),/g)].map((m) => m[1] ?? "");
    expect(sorted(names)).toEqual(sorted(COMMANDS));
  });
});

describe("capability minimum", () => {
  const cap = JSON.parse(read("../src-tauri/capabilities/default.json")) as {
    windows: string[];
    permissions: string[];
  };

  it("hanya jendela utama", () => {
    expect(cap.windows).toEqual(["main"]);
  });

  it("tanpa plugin shell/http/fs/updater/log dan tanpa opener/store di JS", () => {
    for (const p of cap.permissions) {
      expect(p).not.toMatch(/^(shell|http|fs|updater|log|opener|store|process):/);
    }
    expect(cap.permissions).not.toContain("core:default");
  });
});

describe("toUiError", () => {
  it("meneruskan kode snake_case", () => {
    expect(toUiError({ code: "storage_full" })).toEqual({ code: "storage_full" });
  });

  it("bentuk lain menjadi internal, teks bebas tidak ikut", () => {
    for (const bad of ["command denied", null, undefined, 42, { code: 1 }, { code: "Bad Code!" }, {}]) {
      expect(toUiError(bad)).toEqual({ code: "internal" });
    }
  });
});
