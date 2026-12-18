import { useTranslation } from "react-i18next";

import { Icon } from "../components/Icon";
import { useHeadingFocus } from "../components/hooks";
import { Footer } from "../components/Shell";
import { errorKey } from "../lib/errors";
import { formatDuration, formatNumber } from "../lib/format";
import { type BatchState, overallProgress, type PstRun, reportTotals } from "../lib/model";

interface Props {
  batch: BatchState;
  /** Milidetik sejak batch dimulai. */
  elapsedMs: number;
  onCancel: () => void;
}

function RunStatus({ run }: { run: PstRun }) {
  const { t, i18n } = useTranslation();
  const n = (v: number) => formatNumber(v, i18n.language);
  switch (run.status) {
    case "waiting":
      return (
        <span className="st muted">
          <Icon name="wait" />
          {t("convert.status.waiting")}
        </span>
      );
    case "converting":
      return (
        <span className="st">
          <span className="spin" aria-hidden="true" />
          {t("convert.status.converting")}
        </span>
      );
    case "ok": {
      const tot = run.report ? reportTotals(run.report) : { written: 0, failed: 0 };
      const failed = tot.failed > 0;
      return (
        <span className={`st ${failed ? "warn" : "ok"}`}>
          <Icon name={failed ? "warn" : "ok"} />
          {t(failed ? "convert.status.doneWithFailures" : "convert.status.done", {
            written: n(tot.written),
            failed: n(tot.failed),
          })}
          {run.finishedBeforeCancel && <span className="muted"> {t("results.finishedBeforeCancel")}</span>}
        </span>
      );
    }
    case "failed":
      return (
        <span className="st err">
          <Icon name="err" />
          {t("convert.status.failed", { reason: t(errorKey(run.code), { file: `${run.stem}.tgz` }) })}
        </span>
      );
    case "cancelled":
      return (
        <span className="st warn">
          <Icon name="stop" />
          {t("convert.status.cancelled")}
        </span>
      );
    case "not_started":
      return (
        <span className="st muted">
          <Icon name="wait" />
          {t("convert.status.notStarted")}
        </span>
      );
  }
}

/** Convert (§4.5): progress total, PST berjalan, dan status per PST. */
export function ConvertScreen({ batch, elapsedMs, onCancel }: Props) {
  const { t, i18n } = useTranslation();
  const loc = i18n.language;
  const h1 = useHeadingFocus();
  const { done, total } = overallProgress(batch.runs);
  const currentIdx = batch.runs.findIndex((r) => r.status === "converting");
  const current = currentIdx >= 0 ? batch.runs[currentIdx] : undefined;
  const finished = batch.runs.filter((r) => r.status !== "waiting" && r.status !== "converting").length;
  const position = Math.min(batch.runs.length, (current ? currentIdx : finished) + 1);
  const valueText = (d: number, tt: number) =>
    t("convert.progress.valueText", { done: formatNumber(d, loc), total: formatNumber(tt, loc) });

  return (
    <>
      <main>
        <div className="conv">
          <h1 tabIndex={-1} ref={h1}>
            {t("convert.title", { current: position, total: batch.runs.length })}
          </h1>
          <progress
            className="bar big"
            max={Math.max(total, 1)}
            value={done}
            aria-label={t("convert.progress.allFiles")}
            aria-valuetext={valueText(done, total)}
          />
          <div className="muted num">
            {t("convert.overall", {
              done: formatNumber(done, loc),
              total: formatNumber(total, loc),
              elapsed: formatDuration(elapsedMs, t),
            })}
          </div>
          {current && (
            <section className="curjob" aria-labelledby="cur-name">
              <h2 id="cur-name">{current.name}</h2>
              <div className="muted" style={{ marginTop: 4 }}>
                {current.folder !== null ? t("convert.folder", { path: current.folder }) : "\u00a0"}
              </div>
              <progress
                className="bar"
                max={Math.max(current.total, 1)}
                value={current.done}
                aria-label={current.name}
                aria-valuetext={valueText(current.done, current.total)}
              />
              <div className="muted num">
                {t("convert.items", { done: formatNumber(current.done, loc), total: formatNumber(current.total, loc) })}
              </div>
            </section>
          )}
          <ul className="plist">
            {batch.runs.map((r) => (
              <li key={r.path}>
                <span className="pn">{r.name}</span>
                <RunStatus run={r} />
              </li>
            ))}
          </ul>
          {/* Pengumuman hanya saat PST berganti, bukan per item. */}
          <div className="sr" aria-live="polite">
            {current ? t("convert.announce", { file: current.name }) : ""}
          </div>
        </div>
      </main>
      <Footer hint={batch.cancelRequested ? t("convert.cancelling") : t("convert.footer.hint")}>
        <button type="button" className="btn" onClick={onCancel} disabled={batch.cancelRequested}>
          {batch.cancelRequested ? t("convert.cancellingButton") : t("convert.cancel")}
        </button>
      </Footer>
    </>
  );
}
