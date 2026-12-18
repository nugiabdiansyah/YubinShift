// Mock IPC untuk dev server dan screenshot (`VITE_MOCK_IPC=1`). Tidak ikut bundle produksi.
// Skenario dipilih lewat `?mock=a,b`: reading, nopst, unreadable, samename, slow, nodest, diskfull, cancel.
import type { Channel } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";

import { CLOSE_REQUESTED_EVENT, COMMANDS } from "../api";
import type { ConvertEvent } from "../bindings/ConvertEvent";
import type { ConvertJob } from "../bindings/ConvertJob";
import type { FolderReport } from "../bindings/FolderReport";
import type { FolderStat } from "../bindings/FolderStat";
import type { InspectReport } from "../bindings/InspectReport";
import type { JobReport } from "../bindings/JobReport";
import { baseName } from "../lib/format";
import { DAMAGED, FIXTURES, FOLDER_PSTS, listMessages, MAIL_DIR, previewMessage, SLOW } from "./data";

type Args = Record<string, unknown>;

const reject = (code: string) => Promise.reject({ code });
const never = () => new Promise<never>(() => undefined);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const flat = (fs: readonly FolderReport[]): FolderReport[] => fs.flatMap((f) => [f, ...flat(f.children)]);

export function installMock(): void {
  const params = new URLSearchParams(window.location.search);
  const flags = new Set((params.get("mock") ?? "").split(",").filter(Boolean));
  const theme = params.get("theme");
  if (theme === "dark" || theme === "light") document.documentElement.setAttribute("data-theme", theme);

  let current: InspectReport | null = null;
  let cancelled = false;

  const planOutputs = (paths: string[]): string[] => {
    const used = new Set<string>();
    return paths.map((p) => {
      const base = baseName(p).replace(/\.pst$/i, "");
      let stem = base;
      for (let n = 2; used.has(stem.toLowerCase()); n += 1) stem = `${base}-${n}`;
      used.add(stem.toLowerCase());
      return stem;
    });
  };

  const buildReport = (job: ConvertJob, rep: InspectReport, status: "completed" | "cancelled", ratio: number): JobReport => {
    const all = flat(rep.folders).filter((f) => f.converted);
    const chosen = job.filter.folders_exact.length > 0 ? all.filter((f) => job.filter.folders_exact.includes(f.id)) : all;
    const filtered = job.filter.since !== null || job.filter.until !== null || job.filter.subjects.length > 0;
    const folders: FolderStat[] = chosen.map((f) => {
      const items = Math.round(f.items * ratio);
      const failed = rep.format === "ansi" && f.name === "Inbox" ? 19 : 0;
      const outOfScope = Math.min(items, items > 100 ? 12 : 0);
      const skipFilter = filtered ? Math.floor((items - failed - outOfScope) * 0.6) : 0;
      return {
        path: f.zimbra_path ?? f.name,
        items,
        read: items,
        written: items - failed - outOfScope - skipFilter,
        skipped_out_of_scope: outOfScope,
        skipped_filter: skipFilter,
        failed,
        panics: 0,
        notes: {},
      };
    });
    return {
      app_version: "0.1.0",
      source_name: baseName(job.path),
      source_bytes: rep.size_bytes,
      output_name: `${job.stem}.tgz`,
      format: rep.format,
      password_protected: rep.password_protected,
      meta: true,
      filter: null,
      status,
      duration_ms: 362_000 + chosen.length * 1000,
      folders,
      empty_folder_metas: 0,
      skipped_folders: flat(rep.folders)
        .filter((f) => !f.converted)
        .map((f) => ({
          folder: f.name,
          kind: f.error !== null ? ("unreadable" as const) : ("non_mail" as const),
          container_class: f.error !== null ? null : f.container_class,
          reason: "penanda-teks-core-tidak-boleh-tampil",
        })),
      failures: [],
      failures_truncated: 0,
      log_written: status === "completed",
    };
  };

  const runBatch = async (jobs: ConvertJob[], overwrite: boolean, ch: Channel<ConvertEvent>) => {
    cancelled = false;
    const send = (ev: ConvertEvent) => ch.onmessage(ev);
    const tick = flags.has("cancel") ? 450 : 25;
    let stop: string | null = null;
    for (let i = 0; i < jobs.length; i += 1) {
      const job = jobs[i];
      const rep = FIXTURES[job?.path ?? ""]?.();
      if (!job || !rep) continue;
      if (cancelled) {
        send({ type: "pst_result", index: i, result: { status: "not_started" } });
        continue;
      }
      if (stop !== null) {
        send({ type: "pst_result", index: i, result: { status: "not_started" } });
        continue;
      }
      if (!overwrite && job.stem === "Proyek") {
        send({ type: "pst_result", index: i, result: { status: "failed", code: "output_exists" } });
        continue;
      }
      if (flags.has("diskfull") && i === 1) {
        stop = "storage_full";
        send({ type: "pst_result", index: i, result: { status: "failed", code: "storage_full" } });
        continue;
      }
      const all = flat(rep.folders).filter((f) => f.converted);
      const chosen = job.filter.folders_exact.length > 0 ? all.filter((f) => job.filter.folders_exact.includes(f.id)) : all;
      const total = chosen.reduce((n, f) => n + f.items, 0);
      send({ type: "progress", index: i, progress: { kind: "started", total_items: total } });
      const steps = 20;
      let aborted = false;
      for (let s = 1; s <= steps; s += 1) {
        await sleep(tick);
        if (cancelled) {
          aborted = true;
          const ratio = (s - 1) / steps;
          send({ type: "pst_result", index: i, result: { status: "cancelled", report: buildReport(job, rep, "cancelled", ratio) } });
          break;
        }
        const folder = chosen[Math.min(chosen.length - 1, Math.floor(((s - 1) / steps) * chosen.length))];
        if (folder) send({ type: "progress", index: i, progress: { kind: "folder", path: folder.zimbra_path ?? folder.name } });
        send({ type: "progress", index: i, progress: { kind: "items", done: Math.round((total * s) / steps), total } });
      }
      if (aborted) continue;
      const report = buildReport(job, rep, "completed", 1);
      const written = report.folders.reduce((n, f) => n + f.written, 0);
      const failed = report.folders.reduce((n, f) => n + f.failed, 0);
      send({ type: "progress", index: i, progress: { kind: "finished", written, failed } });
      send({ type: "pst_result", index: i, result: { status: "ok", report } });
    }
    const unfinished = jobs.length > 0 && cancelled;
    send({
      type: "batch_end",
      result: stop !== null ? { outcome: "stopped", code: stop } : unfinished ? { outcome: "cancelled" } : { outcome: "completed" },
    });
  };

  mockIPC(
    (cmd: string, payload?: unknown) => {
      const a = (payload ?? {}) as Args;
      if (cmd === "plugin:dialog|open") {
        const o = (a.options ?? {}) as { directory?: boolean };
        if (o.directory) return flags.has("nopst") ? "/home/user/Empty" : flags.has("unreadable") ? "/home/user/Locked" : MAIL_DIR;
        const files = [...FOLDER_PSTS];
        if (flags.has("reading")) files.push(SLOW);
        if (flags.has("samename")) files.push("/mnt/offsite/Proyek.pst");
        return files;
      }
      if (!(COMMANDS as readonly string[]).includes(cmd)) return reject("internal");
      switch (cmd) {
        case "find_psts":
          if (flags.has("unreadable")) return reject("open");
          if (flags.has("nopst")) return [];
          return [...FOLDER_PSTS];
        case "inspect_pst": {
          const path = String(a.path);
          if (path === SLOW) return never();
          if (path === DAMAGED) return sleep(150).then(() => reject("pst"));
          const make = FIXTURES[path];
          return make ? sleep(120).then(make) : reject("open");
        }
        case "plan_outputs":
          return planOutputs(a.paths as string[]);
        case "session_open": {
          const make = FIXTURES[String(a.path)];
          if (!make) return reject("open");
          current = make();
          return sleep(60).then(() => current);
        }
        case "session_close":
          current = null;
          return null;
        case "session_list": {
          if (flags.has("slow")) return never();
          return current ? sleep(80).then(() => listMessages(current?.folders ?? [], Number(a.folder_id), Number(a.offset), Number(a.limit))) : reject("session_closed");
        }
        case "session_preview": {
          if (flags.has("slow")) return never();
          const m = previewMessage(Number(a.message_id));
          return m === "error" ? reject("item") : sleep(60).then(() => m);
        }
        case "check_existing":
          return (a.stems as string[]).filter((s) => s === "Proyek");
        case "convert_start": {
          void runBatch(a.jobs as ConvertJob[], a.overwrite === true, a.on_event as Channel<ConvertEvent>);
          return null;
        }
        case "convert_cancel":
        case "quit_after_cancel":
          cancelled = true;
          return null;
        case "get_last_out_dir":
          return flags.has("nodest") ? null : "/home/user/Export/Zimbra";
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );

  // Pemicu event jendela-tutup untuk screenshot dan uji manual.
  (window as unknown as { __yubinMock: unknown }).__yubinMock = {
    closeRequested: () => emit(CLOSE_REQUESTED_EVENT),
  };
}
