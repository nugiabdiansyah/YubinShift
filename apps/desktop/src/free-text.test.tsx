// @vitest-environment jsdom
// Teks bebas dari core (`FolderReport.error`, `Failure.reason`, `SkippedFolder.reason`) tidak boleh
// muncul di DOM maupun di console (temuan QA APIN-504, keputusan Tech Lead APIN-503).
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { FolderReport } from "./bindings/FolderReport";
import type { InspectReport } from "./bindings/InspectReport";
import type { JobReport } from "./bindings/JobReport";
import "./i18n";
import type { BatchState } from "./lib/model";
import { PreviewScreen } from "./screens/PreviewScreen";
import { ResultsScreen } from "./screens/ResultsScreen";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const MARK = "RAHASIA-PENANDA-7f3a";

let host: HTMLDivElement;
let root: Root;
const spies: ReturnType<typeof vi.spyOn>[] = [];

beforeEach(() => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  for (const m of ["log", "info", "warn", "error", "debug"] as const) {
    spies.push(vi.spyOn(console, m).mockImplementation(() => undefined));
  }
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
  clearMocks();
  for (const s of spies.splice(0)) s.mockRestore();
});

const consoleText = () => spies.flatMap((s) => s.mock.calls.flat()).map(String).join("\n");

function jobReport(): JobReport {
  return {
    app_version: "0.0.0",
    source_name: "a.pst",
    source_bytes: 1,
    output_name: "a.tgz",
    format: "unicode",
    password_protected: false,
    meta: true,
    filter: null,
    status: "completed",
    duration_ms: 1000,
    folders: [
      { path: "Inbox", items: 3, read: 3, written: 1, skipped_out_of_scope: 0, skipped_filter: 0, failed: 2, panics: 0, notes: {} },
    ],
    empty_folder_metas: 0,
    skipped_folders: [
      { folder: "Calendar", kind: "non_mail", container_class: "IPF.Appointment", reason: MARK },
      { folder: "Rusak", kind: "unreadable", container_class: null, reason: MARK },
    ],
    failures: [{ folder: "Inbox", item: 7, kind: "read", reason: MARK }],
    failures_truncated: 0,
    log_written: true,
  };
}

describe("Results", () => {
  it("tidak menampilkan reason core, dan tabel folder menampilkan jenis terstruktur", () => {
    const batch: BatchState = {
      runs: [
        {
          path: "/m/a.pst",
          name: "a.pst",
          stem: "a",
          expected: 3,
          status: "ok",
          total: 3,
          done: 3,
          folder: null,
          report: jobReport(),
          code: null,
          finishedBeforeCancel: false,
        },
      ],
      startedAt: 0,
      endedAt: 1,
      outcome: { outcome: "completed" },
      cancelRequested: false,
      quitting: false,
      outDir: "/out",
      overwrite: false,
      existing: [],
    };
    act(() => root.render(<ResultsScreen batch={batch} meta onStartOver={() => undefined} />));
    const toggle = host.querySelector<HTMLButtonElement>("button.disc");
    expect(toggle).not.toBeNull();
    act(() => toggle?.click());
    const text = host.textContent ?? "";
    expect(text).toContain("Not converted: Calendar (Calendar)");
    expect(text).toContain("Not converted: Rusak (Can't be read)");
    expect(text).not.toContain(MARK);
    expect(host.innerHTML).not.toContain(MARK);
    expect(consoleText()).not.toContain(MARK);
  });
});

describe("Preview", () => {
  const folder = (over: Partial<FolderReport>): FolderReport => ({
    id: 1,
    name: "Inbox",
    items: 2,
    zimbra_path: "Inbox",
    container_class: "IPF.Note",
    converted: true,
    error: null,
    children: [],
    ...over,
  });
  const report: InspectReport = {
    file: "/m/a.pst",
    size_bytes: 10,
    format: "unicode",
    password_protected: false,
    total_items: 2,
    folders: [folder({}), folder({ id: 2, name: "Arsip lama", items: 0, zimbra_path: null, converted: false, error: MARK })],
  };

  it("folder tak terbaca hanya berlabel; teks error core dan error IPC tidak dirender", async () => {
    mockIPC((cmd) => {
      if (cmd === "session_open") return null;
      if (cmd === "session_list") return Promise.reject({ code: "pst", message: MARK });
      return null;
    });
    await act(async () => {
      root.render(
        <PreviewScreen
          files={[{ path: "/m/a.pst", report }]}
          path="/m/a.pst"
          onPath={() => undefined}
          selection={new Map([["/m/a.pst", new Set([1])]])}
          onSelection={() => undefined}
          noneSelected={false}
          onBack={() => undefined}
          onNext={() => undefined}
        />,
      );
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    const text = host.textContent ?? "";
    expect(text).toContain("Can't be read");
    expect(text).toContain("Couldn't read the messages in this folder.");
    expect(text).not.toContain(MARK);
    expect(host.innerHTML).not.toContain(MARK);
    expect(consoleText()).not.toContain(MARK);
  });
});
