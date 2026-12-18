import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { pickDirectory } from "../api";
import { Icon } from "../components/Icon";
import { useHeadingFocus } from "../components/hooks";
import { Footer } from "../components/Shell";
import { baseName, formatNumber } from "../lib/format";
import { addSubject, dateRangeInvalid, hasActiveFilter, type OptionsState } from "../lib/model";

export interface SummaryRow {
  path: string;
  stem: string;
  selected: number;
  folders: number;
  items: number;
}

export interface ExcludedFile {
  path: string;
  reason: "noEmail" | "unreadable" | "noFolders";
}

interface Props {
  options: OptionsState;
  onOptions: (patch: Partial<OptionsState>) => void;
  rows: readonly SummaryRow[];
  excluded: readonly ExcludedFile[];
  /** Stem yang `.tgz`-nya sudah ada di tujuan. */
  existing: readonly string[];
  onBack: () => void;
  onStart: () => void;
  busy: boolean;
}

/** Options (§4.4): tujuan, format, filter, dan ringkasan. */
export function OptionsScreen({ options, onOptions, rows, excluded, existing, onBack, onStart, busy }: Props) {
  const { t, i18n } = useTranslation();
  const loc = i18n.language;
  const h1 = useHeadingFocus();
  const [destError, setDestError] = useState(false);
  const [dateTouched, setDateTouched] = useState(false);
  const [draft, setDraft] = useState("");
  const dest = useRef<HTMLInputElement>(null);
  const from = useRef<HTMLInputElement>(null);

  const dateInvalid = dateRangeInvalid(options);
  const showDateError = dateInvalid && dateTouched;
  const total = rows.reduce((n, r) => n + r.items, 0);
  const existingFiles = existing.map((s) => `${s}.tgz`);

  const choose = async () => {
    const dir = await pickDirectory();
    if (dir !== null) {
      onOptions({ outDir: dir });
      setDestError(false);
    }
    dest.current?.focus();
  };

  const start = () => {
    const noDest = options.outDir === null || options.outDir === "";
    setDestError(noDest);
    setDateTouched(true);
    if (noDest) {
      dest.current?.focus();
      return;
    }
    if (dateInvalid) {
      from.current?.focus();
      return;
    }
    onStart();
  };

  const excludedText = excluded
    .map((x) => `${baseName(x.path)} (${t(`options.summary.reason.${x.reason}`)})`)
    .join(", ");

  return (
    <>
      <main>
        <div className="pad" style={{ padding: "18px 28px 0" }}>
          <h1 tabIndex={-1} ref={h1}>
            {t("options.title")}
          </h1>
        </div>
        <div className="opts">
          <div>
            <section className="box" aria-labelledby="opt-dest">
              <h2 id="opt-dest">{t("options.destination.title")}</h2>
              <label className="lbl" htmlFor="dst">
                {t("options.destination.label")}
              </label>
              <div className="field">
                <div className={`input ro${destError ? " invalid" : ""}`}>
                  <input
                    id="dst"
                    ref={dest}
                    readOnly
                    value={options.outDir ?? ""}
                    placeholder={t("options.destination.empty")}
                    aria-invalid={destError}
                    aria-describedby={destError ? "dst-err" : undefined}
                  />
                </div>
                <button type="button" className="btn" onClick={() => void choose()}>
                  {t("options.destination.choose")}
                </button>
              </div>
              {destError && (
                <div className="fielderr" id="dst-err">
                  <Icon name="err" />
                  {t("options.destination.required")}
                </div>
              )}
              {existingFiles.length > 0 && !options.overwrite && (
                <div className="banner warn" style={{ marginTop: 10, fontSize: 13 }}>
                  <Icon name="warn" />
                  <div>
                    <b>{t("options.destination.exists", { files: existingFiles.join(", ") })}</b>
                    {t("options.destination.existsHelp")}
                  </div>
                </div>
              )}
              <label className="check">
                <input
                  type="checkbox"
                  checked={options.overwrite}
                  onChange={(e) => onOptions({ overwrite: e.target.checked })}
                />
                <span className={`cb${options.overwrite ? " on" : ""}`} aria-hidden="true">
                  {options.overwrite && <Icon name="check" />}
                </span>
                {t("options.overwrite.label")}
              </label>
            </section>

            <section className="box" role="radiogroup" aria-labelledby="opt-fmt">
              <h2 id="opt-fmt">{t("options.format.title")}</h2>
              {[true, false].map((meta) => {
                const k = meta ? "meta" : "emlOnly";
                return (
                  <label key={k} className={`radio${options.meta === meta ? " on" : ""}`}>
                    <input
                      type="radio"
                      name="fmt"
                      checked={options.meta === meta}
                      onChange={() => onOptions({ meta })}
                    />
                    <span className={`rd${options.meta === meta ? " on" : ""}`} aria-hidden="true" />
                    <div>
                      <div style={{ fontWeight: 600 }}>{t(`options.format.${k}.label`)}</div>
                      <div className="help">{t(`options.format.${k}.help`)}</div>
                    </div>
                  </label>
                );
              })}
            </section>
          </div>

          <div>
            <section className="box" aria-labelledby="opt-filter">
              <h2 id="opt-filter">{t("options.filter.title")}</h2>
              <fieldset style={{ border: 0, padding: 0, margin: 0 }}>
                <legend className="lbl" style={{ padding: 0 }}>
                  {t("options.filter.date.label")}
                </legend>
                <div className="dates">
                  <div>
                    <label className="help" style={{ margin: "0 0 3px", display: "block" }} htmlFor="date-from">
                      {t("options.filter.date.from")}
                    </label>
                    <div className={`input num${showDateError ? " invalid" : ""}`}>
                      <input
                        id="date-from"
                        ref={from}
                        type="date"
                        value={options.dateFrom}
                        aria-invalid={showDateError}
                        aria-describedby={showDateError ? "date-err" : "date-help"}
                        onChange={(e) => onOptions({ dateFrom: e.target.value })}
                        onBlur={() => setDateTouched(true)}
                      />
                    </div>
                  </div>
                  <div>
                    <label className="help" style={{ margin: "0 0 3px", display: "block" }} htmlFor="date-to">
                      {t("options.filter.date.to")}
                    </label>
                    <div className={`input num${showDateError ? " invalid" : ""}`}>
                      <input
                        id="date-to"
                        type="date"
                        value={options.dateTo}
                        aria-invalid={showDateError}
                        aria-describedby={showDateError ? "date-err" : "date-help"}
                        onChange={(e) => onOptions({ dateTo: e.target.value })}
                        onBlur={() => setDateTouched(true)}
                      />
                    </div>
                  </div>
                </div>
                {showDateError && (
                  <div className="fielderr" id="date-err">
                    <Icon name="err" />
                    {t("options.filter.date.invalid")}
                  </div>
                )}
                <div className="help" id="date-help">
                  {t("options.filter.date.help")}
                </div>
              </fieldset>

              <label className="lbl" style={{ marginTop: 14 }} htmlFor="subj">
                {t("options.filter.subject.label")}
              </label>
              <div className="tokens">
                {options.subjects.map((w) => (
                  <span key={w} className="tok">
                    {w}
                    <button
                      type="button"
                      aria-label={t("options.filter.subject.remove", { word: w })}
                      onClick={() => onOptions({ subjects: options.subjects.filter((x) => x !== w) })}
                    >
                      <Icon name="x" />
                    </button>
                  </span>
                ))}
                <input
                  id="subj"
                  value={draft}
                  placeholder={options.subjects.length === 0 ? t("options.filter.subject.placeholder") : undefined}
                  aria-describedby="subj-help"
                  onChange={(e) => setDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      onOptions({ subjects: addSubject(options.subjects, draft) });
                      setDraft("");
                    } else if (e.key === "Backspace" && draft === "" && options.subjects.length > 0) {
                      onOptions({ subjects: options.subjects.slice(0, -1) });
                    }
                  }}
                />
              </div>
              <div className="help" id="subj-help">
                {t("options.filter.subject.help")}
              </div>
              {hasActiveFilter(options) && (
                <button
                  type="button"
                  className="btn ghost sm"
                  style={{ marginTop: 6, marginLeft: -8 }}
                  onClick={() => {
                    onOptions({ dateFrom: "", dateTo: "", subjects: [] });
                    setDraft("");
                    setDateTouched(false);
                  }}
                >
                  {t("options.filter.clear")}
                </button>
              )}
            </section>

            <section className="box" aria-labelledby="opt-sum">
              <h2 id="opt-sum">{t("options.summary.title")}</h2>
              <table className="sum">
                <tbody>
                  {rows.map((r) => (
                    <tr key={r.path}>
                      <td>
                        {baseName(r.path)}
                        <div className="fpath">{t("options.summary.output", { file: `${r.stem}.tgz` })}</div>
                      </td>
                      <td className="muted num">
                        {t("options.summary.folders", {
                          selected: formatNumber(r.selected, loc),
                          folders: formatNumber(r.folders, loc),
                        })}
                      </td>
                      <td className="r num">{t("options.summary.items", { items: formatNumber(r.items, loc) })}</td>
                    </tr>
                  ))}
                  <tr className="tot">
                    <td>{t("options.summary.total")}</td>
                    <td />
                    <td className="r num">{t("options.summary.items", { items: formatNumber(total, loc) })}</td>
                  </tr>
                </tbody>
              </table>
              {hasActiveFilter(options) && (
                <p className="help" style={{ marginTop: 8 }}>
                  {t("options.summary.filterNote")}
                </p>
              )}
              {excluded.length > 0 && <p className="help">{t("options.summary.excluded", { files: excludedText })}</p>}
              {options.overwrite && existingFiles.length > 0 && (
                <p className="help">{t("options.summary.replacing", { count: existingFiles.length, n: formatNumber(existingFiles.length, loc) })}</p>
              )}
            </section>
          </div>
        </div>
      </main>
      <Footer>
        <button type="button" className="btn" onClick={onBack} disabled={busy} aria-busy={busy}>
          {t("common.back")}
        </button>
        <button type="button" className="btn primary" onClick={start} disabled={busy} aria-busy={busy}>
          {t("options.start")}
        </button>
      </Footer>
    </>
  );
}
