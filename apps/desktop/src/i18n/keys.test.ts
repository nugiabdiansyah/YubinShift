import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { en } from "./en";

const SRC = fileURLToPath(new URL("..", import.meta.url));

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) return n === "bindings" || n === "mock" ? [] : sources(p);
    return /\.tsx?$/.test(n) && !/\.test\./.test(n) ? [p] : [];
  });
}

const PLURAL = ["", "_one", "_other"];
const has = (key: string) => PLURAL.some((s) => `${key}${s}` in en);

describe("i18n", () => {
  const files = sources(SRC);

  it("setiap key literal t(\"…\") ada di teks EN", () => {
    const missing: string[] = [];
    for (const f of files) {
      for (const m of readFileSync(f, "utf8").matchAll(/\bt\(\s*"([a-zA-Z0-9_.]+)"/g)) {
        if (m[1] && !has(m[1])) missing.push(`${f.slice(SRC.length)}: ${m[1]}`);
      }
    }
    expect(missing).toEqual([]);
  });

  it("key dinamis (prefiks + nama) lengkap", () => {
    const groups: [string, string[]][] = [
      ["nav.step.", ["files", "preview", "options", "convert", "results"]],
      ["files.format.", ["unicode", "ansi"]],
      ["results.title.", ["finished", "problems", "cancelled", "stopped"]],
      ["options.summary.reason.", ["noEmail", "unreadable", "noFolders"]],
      ["preview.note.", ["date_missing", "sender_no_smtp", "recipient_no_smtp", "html_from_rtf", "text_from_rtf", "rtf_attached", "rtf_decompress_failed", "rtf_deencapsulation_failed", "embedded_too_deep", "attachment_by_reference"]],
      ["convert.status.", ["waiting", "converting", "done", "doneWithFailures", "failed", "cancelled", "notStarted"]],
    ];
    for (const [prefix, names] of groups) {
      for (const n of names) expect(has(`${prefix}${n}`), `${prefix}${n}`).toBe(true);
    }
    for (const k of ["meta", "emlOnly"]) {
      expect(has(`options.format.${k}.label`)).toBe(true);
      expect(has(`options.format.${k}.help`)).toBe(true);
    }
  });

  it("tidak ada key spesifikasi lama yang dihapus keputusan C1/C2 tertinggal", () => {
    expect("files.sameOutputName" in en).toBe(false);
    expect("preview.tree.lockedByParent" in en).toBe(false);
    expect(en["options.summary.output"]).toBe("→ {file}");
  });
});
