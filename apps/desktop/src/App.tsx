import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { api, CommandError, onCloseRequested, pickDirectory, pickPstFiles } from "./api";
import type { ConvertEvent } from "./bindings/ConvertEvent";
import type { ConvertJob } from "./bindings/ConvertJob";
import { ConfirmDialog, Shell } from "./components/Shell";
import { errorKey } from "./lib/errors";
import { allConvertedIds, buildFilter, localDayStart, summarize } from "./lib/folders";
import { baseName } from "./lib/format";
import {
  type BatchState,
  DEFAULT_OPTIONS,
  isUsable,
  type OptionsState,
  type PstEntry,
  type PstRun,
  reduceConvertEvent,
  type Step,
} from "./lib/model";
import { ConvertScreen } from "./screens/ConvertScreen";
import { FilesScreen } from "./screens/FilesScreen";
import { type ExcludedFile, OptionsScreen, type SummaryRow } from "./screens/OptionsScreen";
import { PreviewScreen } from "./screens/PreviewScreen";
import { ResultsScreen } from "./screens/ResultsScreen";
import { type StartBanner, StartScreen } from "./screens/StartScreen";

const unique = <T,>(xs: readonly T[]) => [...new Set(xs)];
const codeOf = (e: unknown) => (e instanceof CommandError ? e.code : "internal");
const fallbackStem = (path: string) => baseName(path).replace(/\.pst$/i, "");

export default function App() {
  const { t } = useTranslation();
  const [step, setStep] = useState<Step>("files");
  const [entries, setEntries] = useState<PstEntry[]>([]);
  const [selection, setSelection] = useState<Map<string, Set<number>>>(new Map());
  const [previewPath, setPreviewPath] = useState<string | null>(null);
  const [startBanner, setStartBanner] = useState<StartBanner | null>(null);
  const [filesNote, setFilesNote] = useState<string | null>(null);
  const [options, setOptions] = useState<OptionsState>(DEFAULT_OPTIONS);
  const [stems, setStems] = useState<Record<string, string>>({});
  const [existing, setExisting] = useState<string[]>([]);
  const [batch, setBatch] = useState<BatchState | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [dialog, setDialog] = useState<null | "cancel" | "quit">(null);

  const entriesRef = useRef(entries);
  entriesRef.current = entries;
  const batchRef = useRef(batch);
  batchRef.current = batch;

  // Folder tujuan terakhir (D7).
  useEffect(() => {
    api.getLastOutDir().then(
      (dir) => dir && setOptions((o) => (o.outDir ? o : { ...o, outDir: dir })),
      () => undefined,
    );
  }, []);

  // Jendela diminta tutup saat konversi berjalan.
  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    onCloseRequested(() => {
      if (batchRef.current && batchRef.current.endedAt === null) setDialog("quit");
      else void api.quitAfterCancel().catch(() => undefined);
    }).then((u) => {
      if (alive) unlisten = u;
      else u();
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // Inspeksi PST satu per satu, berurutan (§4.2).
  const inspecting = useRef<string | null>(null);
  useEffect(() => {
    if (inspecting.current !== null) return;
    const next = entries.find((e) => e.status === "reading");
    if (!next) return;
    const path = next.path;
    inspecting.current = path;
    const settle = (patch: Partial<PstEntry>) => {
      inspecting.current = null;
      setEntries((prev) => prev.map((e) => (e.path === path ? { ...e, ...patch } : e)));
    };
    api.inspectPst(path).then(
      (report) => {
        setSelection((prev) => new Map(prev).set(path, allConvertedIds(report)));
        settle({ status: "ready", report });
      },
      (e: unknown) => settle({ status: "error", errorCode: codeOf(e) }),
    );
  }, [entries]);

  const addPaths = useCallback(
    (paths: string[]) => {
      const all = unique(paths);
      const have = new Set(entriesRef.current.map((e) => e.path));
      const fresh = all.filter((p) => !have.has(p));
      const dup = all.find((p) => have.has(p));
      setFilesNote(dup ? t("files.duplicatePath", { file: baseName(dup) }) : null);
      if (fresh.length === 0) return;
      setStartBanner(null);
      setEntries((prev) => [...prev, ...fresh.map((path): PstEntry => ({ path, status: "reading", report: null, errorCode: null }))]);
    },
    [t],
  );

  const onAddFiles = async () => {
    const picked = await pickPstFiles().catch(() => null);
    if (picked && picked.length > 0) addPaths(picked);
  };

  const onAddFolder = async () => {
    const dir = await pickDirectory().catch(() => null);
    if (!dir) return;
    const empty = entriesRef.current.length === 0;
    try {
      const found = await api.findPsts(dir);
      if (found.length === 0) {
        if (empty) setStartBanner({ kind: "noPst", folder: dir });
        else setFilesNote(t("start.noPst.body", { folder: dir }));
        return;
      }
      addPaths(found);
    } catch (e) {
      if (empty) setStartBanner({ kind: "error", code: codeOf(e) });
      else setFilesNote(t(errorKey(codeOf(e))));
    }
  };

  const onRemove = (path: string) => {
    setEntries((prev) => prev.filter((e) => e.path !== path));
    setSelection((prev) => {
      const next = new Map(prev);
      next.delete(path);
      return next;
    });
    setPreviewPath((p) => (p === path ? null : p));
    setFilesNote(null);
  };

  const usableFiles = useMemo(
    () => entries.filter(isUsable).map((e) => ({ path: e.path, report: e.report })),
    [entries],
  );
  const jobFiles = useMemo(
    () => usableFiles.filter((f) => summarize(f.report, selection.get(f.path) ?? new Set()).selected > 0),
    [usableFiles, selection],
  );
  const jobKey = jobFiles.map((f) => f.path).join("\n");

  // Nama keluaran per PST (K3) dan berkas yang sudah ada di tujuan.
  useEffect(() => {
    if (step !== "options" || jobFiles.length === 0) return;
    let alive = true;
    api.planOutputs(jobFiles.map((f) => f.path)).then(
      (list) => alive && setStems(Object.fromEntries(jobFiles.map((f, i) => [f.path, list[i] ?? fallbackStem(f.path)]))),
      () => alive && setStems(Object.fromEntries(jobFiles.map((f) => [f.path, fallbackStem(f.path)]))),
    );
    return () => {
      alive = false;
    };
  }, [step, jobKey]);

  const stemList = jobFiles.map((f) => stems[f.path] ?? "");
  const stemKey = stemList.join("\n");
  useEffect(() => {
    if (step !== "options" || !options.outDir || stemList.some((s) => s === "")) {
      setExisting([]);
      return;
    }
    let alive = true;
    api.checkExisting(options.outDir, stemList).then(
      (list) => alive && setExisting(list),
      () => alive && setExisting([]),
    );
    return () => {
      alive = false;
    };
  }, [step, options.outDir, stemKey]);

  const summaryRows: SummaryRow[] = jobFiles.map((f) => {
    const s = summarize(f.report, selection.get(f.path) ?? new Set());
    return { path: f.path, stem: stems[f.path] ?? fallbackStem(f.path), selected: s.selected, folders: s.folders, items: s.items };
  });
  const excluded: ExcludedFile[] = entries.flatMap((e): ExcludedFile[] => {
    if (jobFiles.some((f) => f.path === e.path)) return [];
    if (e.status === "error") return [{ path: e.path, reason: "unreadable" }];
    if (isUsable(e)) return [{ path: e.path, reason: "noFolders" }];
    return e.status === "ready" ? [{ path: e.path, reason: "noEmail" }] : [];
  });

  // Penjaga klik ganda: persiapan (`plan_outputs`, `check_existing`) berjalan sebelum pindah ke Convert.
  // Ref (bukan state) supaya klik kedua dalam frame yang sama sudah melihat nilainya.
  const starting = useRef(false);
  const [preparing, setPreparing] = useState(false);

  const startConversion = async () => {
    const outDir = options.outDir;
    if (!outDir || jobFiles.length === 0 || starting.current) return;
    starting.current = true;
    setPreparing(true);
    try {
      await prepareAndStart(outDir);
    } catch {
      // Gagal sebelum batch dibuat: lepas penjaga supaya tombol Start bisa dicoba lagi.
      starting.current = false;
      setPreparing(false);
    }
  };

  const prepareAndStart = async (outDir: string) => {
    let planned: string[];
    try {
      planned = await api.planOutputs(jobFiles.map((f) => f.path));
    } catch {
      planned = jobFiles.map((f) => stems[f.path] ?? fallbackStem(f.path));
    }
    const since = options.dateFrom ? localDayStart(options.dateFrom) : null;
    const until = options.dateTo ? localDayStart(options.dateTo, 1) : null;
    const jobs: ConvertJob[] = jobFiles.map((f, i) => ({
      path: f.path,
      stem: planned[i] ?? fallbackStem(f.path),
      filter: buildFilter(f.report, selection.get(f.path) ?? new Set(), { since, until, subjects: options.subjects }),
    }));
    const existingNow = await api.checkExisting(outDir, jobs.map((j) => j.stem)).catch(() => [] as string[]);
    const runs: PstRun[] = jobs.map((j, i) => ({
      path: j.path,
      name: baseName(j.path),
      stem: j.stem,
      expected: summaryRows[i]?.items ?? 0,
      status: "waiting",
      total: 0,
      done: 0,
      folder: null,
      report: null,
      code: null,
      finishedBeforeCancel: false,
    }));
    const startedAt = Date.now();
    setBatch({ runs, startedAt, endedAt: null, outcome: null, cancelRequested: false, quitting: false, outDir, overwrite: options.overwrite, existing: existingNow });
    setNow(startedAt);
    setStep("convert");
    setPreparing(false);
    api.setLastOutDir(outDir).catch(() => undefined);
    const onEvent = (ev: ConvertEvent) => setBatch((b) => (b ? reduceConvertEvent(b, ev, Date.now()) : b));
    try {
      await api.convertStart(jobs, outDir, options.meta, options.overwrite, onEvent);
    } catch (e) {
      // Batch tidak jalan sama sekali: tampil sebagai berhenti, tanpa angka.
      starting.current = false;
      setBatch((b) => b && reduceConvertEvent(b, { type: "batch_end", result: { outcome: "stopped", code: codeOf(e) } }, Date.now()));
    }
  };

  // Batch selesai karena alasan apa pun → Results.
  const ended = batch?.outcome != null;
  useEffect(() => {
    if (ended && step === "convert") {
      setDialog(null);
      setStep("results");
    }
  }, [ended, step]);

  // Waktu berlalu.
  const running = step === "convert" && batch !== null && batch.endedAt === null;
  useEffect(() => {
    if (!running) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [running]);

  const confirmCancel = () => {
    setDialog(null);
    setBatch((b) => b && { ...b, cancelRequested: true });
    api.convertCancel().catch(() => undefined);
  };

  const confirmQuit = () => {
    setBatch((b) => b && { ...b, cancelRequested: true, quitting: true });
    api.quitAfterCancel().catch(() => {
      setBatch((b) => b && { ...b, quitting: false });
      setDialog(null);
    });
  };

  const startOver = () => {
    starting.current = false;
    setEntries([]);
    setSelection(new Map());
    setPreviewPath(null);
    setStartBanner(null);
    setFilesNote(null);
    setBatch(null);
    setExisting([]);
    setStems({});
    setOptions((o) => ({ ...o, dateFrom: "", dateTo: "", subjects: [] }));
    setStep("files");
  };

  const patchOptions = (patch: Partial<OptionsState>) => setOptions((o) => ({ ...o, ...patch }));

  const noneSelected = jobFiles.length === 0;
  const currentPreview = previewPath ?? usableFiles[0]?.path ?? null;

  let dialogNode = null;
  if (dialog === "cancel") {
    dialogNode = (
      <ConfirmDialog
        title={t("convert.cancel.title")}
        body={t("convert.cancel.body")}
        safeLabel={t("convert.cancel.keep")}
        dangerLabel={t("convert.cancel.confirm")}
        busyLabel={null}
        onSafe={() => setDialog(null)}
        onDanger={confirmCancel}
      />
    );
  } else if (dialog === "quit") {
    const quitting = batch?.quitting === true;
    dialogNode = (
      <ConfirmDialog
        title={t("convert.quit.title")}
        body={quitting ? t("convert.cancelling") : t("convert.quit.body")}
        safeLabel={t("convert.cancel.keep")}
        dangerLabel={t("convert.quit.confirm")}
        busyLabel={quitting ? t("convert.quit.stopping") : null}
        onSafe={() => {
          if (!quitting) setDialog(null);
        }}
        onDanger={confirmQuit}
      />
    );
  }

  let screen;
  if (step === "files" && entries.length === 0) {
    screen = <StartScreen banner={startBanner} onAddFiles={() => void onAddFiles()} onAddFolder={() => void onAddFolder()} />;
  } else if (step === "files") {
    screen = (
      <FilesScreen
        entries={entries}
        note={filesNote}
        onAddFiles={() => void onAddFiles()}
        onAddFolder={() => void onAddFolder()}
        onRemove={onRemove}
        onPreview={(p) => {
          setPreviewPath(p);
          setStep("preview");
        }}
        onNext={() => {
          setPreviewPath(usableFiles[0]?.path ?? null);
          setStep("preview");
        }}
      />
    );
  } else if (step === "preview" && currentPreview) {
    screen = (
      <PreviewScreen
        files={usableFiles}
        path={currentPreview}
        onPath={setPreviewPath}
        selection={selection}
        onSelection={(p, next) => setSelection((prev) => new Map(prev).set(p, next))}
        noneSelected={noneSelected}
        onBack={() => setStep("files")}
        onNext={() => setStep("options")}
      />
    );
  } else if (step === "options") {
    screen = (
      <OptionsScreen
        options={options}
        onOptions={patchOptions}
        rows={summaryRows}
        excluded={excluded}
        existing={existing}
        onBack={() => setStep("preview")}
        busy={preparing}
        onStart={() => void startConversion()}
      />
    );
  } else if (step === "convert" && batch) {
    screen = <ConvertScreen batch={batch} elapsedMs={(batch.endedAt ?? now) - batch.startedAt} onCancel={() => setDialog("cancel")} />;
  } else if (step === "results" && batch) {
    screen = <ResultsScreen batch={batch} meta={options.meta} onStartOver={startOver} />;
  } else {
    screen = null;
  }

  return (
    <Shell step={step} locked={step === "convert" || preparing} onStep={setStep} dialog={dialogNode}>
      {screen}
    </Shell>
  );
}
