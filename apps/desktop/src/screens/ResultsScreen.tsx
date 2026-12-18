import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { api } from "../api";
import { Icon, type IconName } from "../components/Icon";
import { useHeadingFocus } from "../components/hooks";
import { Footer } from "../components/Shell";
import { copyText } from "../lib/clipboard";
import { errorKey } from "../lib/errors";
import { kindKey } from "../lib/folders";
import { formatDuration, formatNumber } from "../lib/format";
import { type BatchState, type PstRun, reportTotals, resultsTitle } from "../lib/model";
import { importCommand } from "../lib/shell";

interface Props {
  batch: BatchState;
  /** Format yang dipilih di Options (`meta`). */
  meta: boolean;
  onStartOver: () => void;
}

const TITLE_ICON: Record<ReturnType<typeof resultsTitle>, { icon: IconName; cls: string }> = {
  finished: { icon: "ok", cls: "ok" },
  problems: { icon: "warn", cls: "warn" },
  cancelled: { icon: "stop", cls: "warn" },
  stopped: { icon: "stop", cls: "err" },
};

function FoldersDisclosure({ run }: { run: PstRun }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const report = run.report;
  if (!report) return null;
  const n = (v: number) => formatNumber(v, i18n.language);
  const id = `folders-${run.stem}`;
  return (
    <div className="fold">
      <button type="button" className="disc" aria-expanded={open} aria-controls={id} onClick={() => setOpen((o) => !o)}>
        <Icon name={open ? "down" : "right"} />
        {t("results.folders", { count: report.folders.length })}
      </button>
      {open && (
        <div id={id}>
          <table className="fold-table">
            <thead>
              <tr>
                <th>{t("results.folders.col.folder")}</th>
                <th className="r">{t("results.folders.col.items")}</th>
                <th className="r">{t("results.written")}</th>
                <th className="r">{t("results.skippedFilter")}</th>
                <th className="r">{t("results.skippedNotEmail")}</th>
                <th className="r">{t("results.failed")}</th>
              </tr>
            </thead>
            <tbody>
              {report.folders.map((f) => (
                <tr key={f.path}>
                  <td>{f.path}</td>
                  <td className="r num">{n(f.items)}</td>
                  <td className="r num">{n(f.written)}</td>
                  <td className="r num">{n(f.skipped_filter)}</td>
                  <td className="r num">{n(f.skipped_out_of_scope)}</td>
                  <td className="r num">{n(f.failed)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {report.skipped_folders.length > 0 && (
            <ul className="skipf">
              {/* Hanya jenis terstruktur; `reason` core (teks Indonesia untuk log) tidak ditampilkan. */}
              {report.skipped_folders.map((s) => (
                <li key={s.folder}>
                  {t("results.notConvertedFolderKind", {
                    folder: s.folder,
                    kind: s.kind === "unreadable" ? t("preview.tree.unreadable") : t(kindKey(s.container_class)),
                  })}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </div>
  );
}

/** Results (§4.6): judul, kartu per PST, dan panduan import Zimbra. */
export function ResultsScreen({ batch, meta, onStartOver }: Props) {
  const { t, i18n } = useTranslation();
  const loc = i18n.language;
  const h1 = useHeadingFocus();
  const title = resultsTitle(batch);
  const [actionError, setActionError] = useState(false);
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(copyTimer.current), []);

  const count = (s: PstRun["status"]) => batch.runs.filter((r) => r.status === s).length;
  const counts = {
    converted: count("ok"),
    failed: count("failed"),
    cancelled: count("cancelled"),
    notStarted: count("not_started"),
    folder: batch.outDir,
  };
  const firstOk = batch.runs.find((r) => r.status === "ok" && r.report);
  const command = importCommand(firstOk?.report?.output_name ?? null);
  const emlOnly = firstOk?.report ? !firstOk.report.meta : !meta;
  const stopCode = batch.outcome?.outcome === "stopped" ? batch.outcome.code : null;
  const n = (v: number) => formatNumber(v, loc);

  const run = (p: Promise<unknown>) => {
    setActionError(false);
    p.catch(() => setActionError(true));
  };

  const copy = async () => {
    if (await copyText(command)) {
      setCopied(true);
      window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 2000);
    }
  };

  const ti = TITLE_ICON[title];

  return (
    <>
      <main>
        <div className="res">
          <div className="left">
            <div className="rhead">
              <span className={`st ${ti.cls}`}>
                <Icon name={ti.icon} />
              </span>
              <h1 tabIndex={-1} ref={h1}>
                {t(`results.title.${title}`)}
              </h1>
            </div>
            {title === "stopped" && (
              <div className="banner err" style={{ marginTop: 10 }}>
                <Icon name="err" />
                <div>
                  <b>{t(errorKey(stopCode))}</b>
                  {t("results.stopped.body")}
                </div>
              </div>
            )}
            <div className="dest num">
              {t(title === "cancelled" ? "results.summaryCancelled" : "results.summary", counts)}
              <button type="button" className="btn sm" onClick={() => run(api.openOutDir(batch.outDir))}>
                <Icon name="folder" />
                {t("results.openFolder")}
              </button>
            </div>

            {batch.runs.map((r) => {
              const tot = r.report ? reportTotals(r.report) : null;
              const logShown = r.report?.log_written === true && (r.status === "ok" || r.status === "cancelled");
              const failedItems = tot?.failed ?? 0;
              const icon: IconName =
                r.status === "ok" ? (failedItems > 0 ? "warn" : "ok") : r.status === "failed" ? "err" : r.status === "cancelled" ? "stop" : "wait";
              const cls = r.status === "ok" ? (failedItems > 0 ? "warn" : "ok") : r.status === "failed" ? "err" : r.status === "cancelled" ? "warn" : "muted";
              const label =
                r.status === "ok"
                  ? t(failedItems > 0 ? "convert.status.doneWithFailures" : "convert.status.done", { written: n(tot?.written ?? 0), failed: n(failedItems) })
                  : t(`convert.status.${r.status === "not_started" ? "notStarted" : r.status}`, {
                      reason: r.code ? t(errorKey(r.code), { file: `${r.stem}.tgz` }) : "",
                    });
              return (
                <section key={r.path} className="pcard" aria-label={r.name}>
                  <div className="t">
                    <span className={`st ${cls}`}>
                      <Icon name={icon} />
                      <span className="sr">{label}</span>
                    </span>
                    <span className="nm">
                      {r.status === "ok" && r.report ? `${r.report.source_name} → ${r.report.output_name}` : r.name}
                    </span>
                    {r.status === "not_started" && <span className="muted">{t("results.notStarted")}</span>}
                    {logShown && (
                      <button
                        type="button"
                        className="btn sm"
                        aria-label={t("results.openLogFor", { file: r.name })}
                        onClick={() => run(api.openLog(batch.outDir, r.stem))}
                      >
                        <Icon name="log" />
                        {t("results.openLog")}
                      </button>
                    )}
                  </div>
                  {r.status === "failed" && (
                    <p className="st err note-line">
                      {t("convert.status.failed", { reason: t(errorKey(r.code), { file: `${r.stem}.tgz` }) })}
                    </p>
                  )}
                  {r.status === "cancelled" && (
                    <>
                      <p className="st warn note-line">{t("results.cancelled.item")}</p>
                      {batch.overwrite && batch.existing.includes(r.stem) && (
                        <p className="note-line muted">{t("results.cancelled.kept", { file: `${r.stem}.tgz` })}</p>
                      )}
                    </>
                  )}
                  {r.report && tot && (r.status === "ok" || r.status === "cancelled") && (
                    <>
                      <div className="stats num">
                        <div>
                          <b>{n(tot.written)}</b>
                          <span className="k">{t("results.written")}</span>
                        </div>
                        <div>
                          <b>{n(tot.skippedFilter)}</b>
                          <span className="k">{t("results.skippedFilter")}</span>
                        </div>
                        <div>
                          <b>{n(tot.notEmail)}</b>
                          <span className="k">{t("results.skippedNotEmail")}</span>
                        </div>
                        <div>
                          <b>{n(tot.failed)}</b>
                          <span className="k">{t("results.failed")}</span>
                        </div>
                      </div>
                      <p className="note-line muted num">
                        {t("results.duration", { duration: formatDuration(r.report.duration_ms, t) })}
                      </p>
                      {tot.failed > 0 && <p className="st warn note-line">{t("results.failedHelp", { count: tot.failed, n: n(tot.failed) })}</p>}
                      {r.finishedBeforeCancel && <p className="note-line muted">{t("results.finishedBeforeCancel")}</p>}
                      <FoldersDisclosure run={r} />
                    </>
                  )}
                </section>
              );
            })}
          </div>

          <aside className="guide" aria-labelledby="import-h">
            <h2 id="import-h">{t("results.import.title")}</h2>
            <ol>
              <li>{t("results.import.step1")}</li>
              <li>
                {t("results.import.step2")}
                <pre className="code">{command}</pre>
                <button type="button" className="btn sm" onClick={() => void copy()}>
                  <Icon name="copy" />
                  {copied ? t("results.import.copied") : t("results.import.copy")}
                </button>
                <span className="sr" aria-live="polite">
                  {copied ? t("results.copyAnnounce") : ""}
                </span>
                <div className="help">{t("results.import.step2.rest")}</div>
              </li>
              <li>{t("results.import.step3")}</li>
            </ol>
            <div className="banner warn gnote">
              <Icon name="warn" />
              <div>{t("results.import.largeWarning")}</div>
            </div>
            <p className="help gnote">{t(emlOnly ? "results.import.emlOnlyWarning" : "results.import.metaNote")}</p>
          </aside>
        </div>
      </main>
      <Footer hint={actionError ? t("error.internal") : undefined}>
        <button type="button" className="btn" onClick={onStartOver}>
          {t("results.startOver")}
        </button>
      </Footer>
    </>
  );
}
