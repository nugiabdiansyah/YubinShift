// Tipe dan fungsi murni untuk status wizard. Tidak ada React di sini supaya bisa dites langsung.
import type { BatchOutcome } from "../bindings/BatchOutcome";
import type { ConvertEvent } from "../bindings/ConvertEvent";
import type { InspectReport } from "../bindings/InspectReport";
import type { JobReport } from "../bindings/JobReport";
import { emailItems } from "./folders";

export type Step = "files" | "preview" | "options" | "convert" | "results";
export const STEPS: readonly Step[] = ["files", "preview", "options", "convert", "results"];

export interface PstEntry {
  path: string;
  status: "reading" | "ready" | "error";
  report: InspectReport | null;
  errorCode: string | null;
}

/** Bisa dikonversi: terbaca dan punya item di folder email (D5). */
export function isUsable(e: PstEntry): e is PstEntry & { report: InspectReport } {
  return e.status === "ready" && e.report !== null && emailItems(e.report) > 0;
}

export interface OptionsState {
  outDir: string | null;
  overwrite: boolean;
  meta: boolean;
  /** `YYYY-MM-DD` dari `<input type="date">`, atau kosong. */
  dateFrom: string;
  dateTo: string;
  subjects: string[];
}

export const DEFAULT_OPTIONS: OptionsState = {
  outDir: null,
  overwrite: false,
  meta: true,
  dateFrom: "",
  dateTo: "",
  subjects: [],
};

export function hasActiveFilter(o: OptionsState): boolean {
  return o.dateFrom !== "" || o.dateTo !== "" || o.subjects.length > 0;
}

export function dateRangeInvalid(o: OptionsState): boolean {
  return o.dateFrom !== "" && o.dateTo !== "" && o.dateTo < o.dateFrom;
}

/** Tambah kata kunci: dipangkas, kosong dan duplikat (tak peka huruf) diabaikan. */
export function addSubject(list: readonly string[], raw: string): string[] {
  const word = raw.trim();
  if (word === "") return [...list];
  if (list.some((w) => w.toLowerCase() === word.toLowerCase())) return [...list];
  return [...list, word];
}

export type RunStatus = "waiting" | "converting" | "ok" | "failed" | "cancelled" | "not_started";

export interface PstRun {
  path: string;
  name: string;
  stem: string;
  /** Angka ringkasan Options ("up to N items") sampai `started` memberi angka pasti. */
  expected: number;
  status: RunStatus;
  total: number;
  done: number;
  folder: string | null;
  report: JobReport | null;
  code: string | null;
  /** `Ok` yang datang setelah batal diminta: `.tgz` dan `.log` sudah terbit. */
  finishedBeforeCancel: boolean;
}

export interface BatchState {
  runs: PstRun[];
  startedAt: number;
  endedAt: number | null;
  outcome: BatchOutcome | null;
  cancelRequested: boolean;
  quitting: boolean;
  outDir: string;
  overwrite: boolean;
  /** Stem yang `.tgz`-nya sudah ada di tujuan saat batch dimulai. */
  existing: string[];
}

export function reduceConvertEvent(b: BatchState, ev: ConvertEvent, now: number): BatchState {
  switch (ev.type) {
    case "progress": {
      return withRun(b, ev.index, (r) => {
        const p = ev.progress;
        switch (p.kind) {
          case "started":
            return { ...r, status: "converting", total: p.total_items, done: 0 };
          case "folder":
            return { ...r, folder: p.path };
          case "items":
            return { ...r, done: p.done, total: p.total };
          case "finished":
            return { ...r, done: r.total };
        }
      });
    }
    case "pst_result": {
      return withRun(b, ev.index, (r) => {
        const res = ev.result;
        switch (res.status) {
          case "ok":
            return { ...r, status: "ok", report: res.report, done: r.total, finishedBeforeCancel: b.cancelRequested };
          case "cancelled":
            return { ...r, status: "cancelled", report: res.report };
          case "failed":
            return { ...r, status: "failed", code: res.code };
          case "not_started":
            return { ...r, status: "not_started" };
        }
      });
    }
    case "batch_end":
      return {
        ...b,
        outcome: ev.result,
        endedAt: now,
        runs: b.runs.map((r) =>
          r.status === "waiting" || r.status === "converting" ? { ...r, status: "not_started" as const } : r,
        ),
      };
  }
}

function withRun(b: BatchState, index: number, f: (r: PstRun) => PstRun): BatchState {
  if (index < 0 || index >= b.runs.length) return b;
  return { ...b, runs: b.runs.map((r, i) => (i === index ? f(r) : r)) };
}

/** Item selesai dan total untuk bar "All files". */
export function overallProgress(runs: readonly PstRun[]): { done: number; total: number } {
  let done = 0;
  let total = 0;
  for (const r of runs) {
    const t = r.status === "waiting" || r.total === 0 ? Math.max(r.total, r.expected) : r.total;
    total += t;
    done += Math.min(r.done, t);
  }
  return { done, total };
}

export interface ReportTotals {
  written: number;
  skippedFilter: number;
  notEmail: number;
  failed: number;
}

export function reportTotals(r: JobReport): ReportTotals {
  return r.folders.reduce<ReportTotals>(
    (a, f) => ({
      written: a.written + f.written,
      skippedFilter: a.skippedFilter + f.skipped_filter,
      notEmail: a.notEmail + f.skipped_out_of_scope,
      failed: a.failed + f.failed,
    }),
    { written: 0, skippedFilter: 0, notEmail: 0, failed: 0 },
  );
}

export type ResultsTitle = "finished" | "problems" | "cancelled" | "stopped";

export function resultsTitle(b: BatchState): ResultsTitle {
  if (b.outcome?.outcome === "stopped") return "stopped";
  const unfinished = b.runs.some((r) => r.status === "cancelled" || r.status === "not_started");
  if (b.cancelRequested && unfinished) return "cancelled";
  const problems = b.runs.some(
    (r) => r.status === "failed" || (r.report !== null && reportTotals(r.report).failed > 0),
  );
  return problems || unfinished ? "problems" : "finished";
}
