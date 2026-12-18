import { describe, expect, it } from "vitest";

import type { ConvertEvent } from "../bindings/ConvertEvent";
import type { JobReport } from "../bindings/JobReport";
import {
  addSubject,
  type BatchState,
  dateRangeInvalid,
  DEFAULT_OPTIONS,
  overallProgress,
  type PstRun,
  reduceConvertEvent,
  reportTotals,
  resultsTitle,
} from "./model";

const run = (name: string, expected = 10): PstRun => ({
  path: `/m/${name}.pst`,
  name: `${name}.pst`,
  stem: name,
  expected,
  status: "waiting",
  total: 0,
  done: 0,
  folder: null,
  report: null,
  code: null,
  finishedBeforeCancel: false,
});

const batch = (runs: PstRun[], over: Partial<BatchState> = {}): BatchState => ({
  runs,
  startedAt: 0,
  endedAt: null,
  outcome: null,
  cancelRequested: false,
  quitting: false,
  outDir: "/out",
  overwrite: false,
  existing: [],
  ...over,
});

function report(failed = 0, status: "completed" | "cancelled" = "completed"): JobReport {
  return {
    app_version: "0.0.0",
    source_name: "a.pst",
    source_bytes: 1,
    output_name: "a.tgz",
    format: "unicode",
    password_protected: false,
    meta: true,
    filter: null,
    status,
    duration_ms: 1000,
    folders: [
      { path: "Inbox", items: 10, read: 10, written: 6, skipped_out_of_scope: 1, skipped_filter: 2, failed, panics: 0, notes: {} },
      { path: "Sent", items: 3, read: 3, written: 3, skipped_out_of_scope: 0, skipped_filter: 0, failed: 0, panics: 0, notes: {} },
    ],
    empty_folder_metas: 0,
    skipped_folders: [],
    failures: [],
    failures_truncated: 0,
    log_written: true,
  };
}

const apply = (b: BatchState, evs: ConvertEvent[]) => evs.reduce((s, e) => reduceConvertEvent(s, e, 5), b);

describe("reducer batch", () => {
  it("progress per PST dan bar total", () => {
    let b = batch([run("a"), run("b", 20)]);
    expect(overallProgress(b.runs)).toEqual({ done: 0, total: 30 });
    b = apply(b, [
      { type: "progress", index: 0, progress: { kind: "started", total_items: 12 } },
      { type: "progress", index: 0, progress: { kind: "folder", path: "Inbox" } },
      { type: "progress", index: 0, progress: { kind: "items", done: 5, total: 12 } },
    ]);
    expect(b.runs[0]).toMatchObject({ status: "converting", folder: "Inbox", done: 5, total: 12 });
    expect(overallProgress(b.runs)).toEqual({ done: 5, total: 32 });
  });

  it("Ok setelah batal diminta tetap ok dan diberi catatan; Cancelled membawa laporan (C3)", () => {
    let b = batch([run("a"), run("b")], { cancelRequested: true });
    b = apply(b, [
      { type: "progress", index: 0, progress: { kind: "started", total_items: 3 } },
      { type: "pst_result", index: 0, result: { status: "ok", report: report() } },
      { type: "pst_result", index: 1, result: { status: "cancelled", report: report(0, "cancelled") } },
      { type: "batch_end", result: { outcome: "cancelled" } },
    ]);
    expect(b.runs[0]).toMatchObject({ status: "ok", finishedBeforeCancel: true });
    expect(b.runs[1]?.status).toBe("cancelled");
    expect(b.runs[1]?.report?.status).toBe("cancelled");
    expect(b.endedAt).toBe(5);
    expect(resultsTitle(b)).toBe("cancelled");
  });

  it("batal diminta tetapi PST terakhir sempat selesai → judul biasa", () => {
    const b = apply(batch([run("a")], { cancelRequested: true }), [
      { type: "pst_result", index: 0, result: { status: "ok", report: report() } },
      { type: "batch_end", result: { outcome: "completed" } },
    ]);
    expect(resultsTitle(b)).toBe("finished");
  });

  it("Write berhenti: sisa PST not_started, judul stopped", () => {
    const b = apply(batch([run("a"), run("b"), run("c")]), [
      { type: "pst_result", index: 0, result: { status: "ok", report: report() } },
      { type: "pst_result", index: 1, result: { status: "failed", code: "storage_full" } },
      { type: "pst_result", index: 2, result: { status: "not_started" } },
      { type: "batch_end", result: { outcome: "stopped", code: "storage_full" } },
    ]);
    expect(b.runs.map((r) => r.status)).toEqual(["ok", "failed", "not_started"]);
    expect(b.runs[1]?.code).toBe("storage_full");
    expect(resultsTitle(b)).toBe("stopped");
  });

  it("judul problems: PST gagal atau ada item gagal; finished bila bersih", () => {
    const failedPst = apply(batch([run("a")]), [
      { type: "pst_result", index: 0, result: { status: "failed", code: "output_exists" } },
      { type: "batch_end", result: { outcome: "completed" } },
    ]);
    expect(resultsTitle(failedPst)).toBe("problems");
    const failedItems = apply(batch([run("a")]), [
      { type: "pst_result", index: 0, result: { status: "ok", report: report(4) } },
      { type: "batch_end", result: { outcome: "completed" } },
    ]);
    expect(resultsTitle(failedItems)).toBe("problems");
    const clean = apply(batch([run("a")]), [
      { type: "pst_result", index: 0, result: { status: "ok", report: report() } },
      { type: "batch_end", result: { outcome: "completed" } },
    ]);
    expect(resultsTitle(clean)).toBe("finished");
  });

  it("indeks di luar daftar diabaikan", () => {
    const b = batch([run("a")]);
    expect(reduceConvertEvent(b, { type: "pst_result", index: 9, result: { status: "not_started" } }, 0)).toBe(b);
  });

  it("angka laporan dijumlahkan dari tabel folder", () => {
    expect(reportTotals(report(2))).toEqual({ written: 9, skippedFilter: 2, notEmail: 1, failed: 2 });
  });
});

describe("opsi", () => {
  it("kata kunci: dipangkas, kosong dan duplikat tak peka huruf diabaikan", () => {
    let l: string[] = [];
    l = addSubject(l, "  invoice ");
    l = addSubject(l, "INVOICE");
    l = addSubject(l, "   ");
    l = addSubject(l, "kontrak");
    expect(l).toEqual(["invoice", "kontrak"]);
  });

  it("tanggal To sebelum From tidak valid; salah satu kosong valid", () => {
    expect(dateRangeInvalid({ ...DEFAULT_OPTIONS, dateFrom: "2023-05-02", dateTo: "2023-05-01" })).toBe(true);
    expect(dateRangeInvalid({ ...DEFAULT_OPTIONS, dateFrom: "2023-05-01", dateTo: "2023-05-01" })).toBe(false);
    expect(dateRangeInvalid({ ...DEFAULT_OPTIONS, dateFrom: "2023-05-02" })).toBe(false);
  });
});
