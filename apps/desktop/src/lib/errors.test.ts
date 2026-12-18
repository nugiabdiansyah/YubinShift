import { describe, expect, it } from "vitest";

import { en } from "../i18n/en";
import { errorKey, previewMessageKey } from "./errors";

describe("pemetaan kode error → key i18n (§5.3, C5)", () => {
  const cases: [string, string][] = [
    ["open", "error.open"],
    ["not_pst", "error.notPst"],
    ["pst", "error.pst"],
    ["panicked", "error.panicked"],
    ["write", "error.write"],
    ["storage_full", "error.diskFull"],
    ["output_exists", "error.outputExists"],
    ["unknown_folder", "error.unknownFolder"],
    ["session_closed", "error.sessionClosed"],
    ["item", "preview.message.error"],
    ["unknown_message", "preview.message.error"],
    ["invalid_request", "error.internal"],
    ["folder_filter_in_batch", "error.internal"],
    ["internal", "error.internal"],
    ["batch_running", "error.internal"],
    ["open_failed", "error.internal"],
    ["store", "error.internal"],
  ];
  it.each(cases)("%s → %s", (code, key) => {
    expect(errorKey(code)).toBe(key);
  });

  it("kode tak dikenal, kosong, dan nama properti prototipe → error.internal", () => {
    for (const c of ["something_new", "", null, undefined, "constructor", "__proto__", "toString"]) {
      expect(errorKey(c)).toBe("error.internal");
    }
  });

  it("setiap key hasil pemetaan ada di teks EN", () => {
    for (const [, key] of cases) expect(en[key], key).toBeTruthy();
  });
});

describe("kegagalan satu pesan di preview", () => {
  it("item, unknown_message, panicked, dan kode lain → preview.message.error", () => {
    for (const c of ["item", "unknown_message", "panicked", "internal", "zzz"]) {
      expect(previewMessageKey(c)).toBe("preview.message.error");
    }
  });
  it("sesi tertutup dan folder berubah punya teks sendiri", () => {
    expect(previewMessageKey("session_closed")).toBe("error.sessionClosed");
    expect(previewMessageKey("unknown_folder")).toBe("error.unknownFolder");
  });
});
