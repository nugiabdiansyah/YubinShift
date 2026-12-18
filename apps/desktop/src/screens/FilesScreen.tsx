import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { Icon } from "../components/Icon";
import { useHeadingFocus } from "../components/hooks";
import { Footer } from "../components/Shell";
import { errorKey } from "../lib/errors";
import { emailItems } from "../lib/folders";
import { baseName, formatBytes, formatNumber, parentDir } from "../lib/format";
import { isUsable, type PstEntry } from "../lib/model";

interface Props {
  entries: readonly PstEntry[];
  /** Pesan sementara di footer (duplikat, folder tanpa PST); null bila tidak ada. */
  note: string | null;
  onAddFiles: () => void;
  onAddFolder: () => void;
  onRemove: (path: string) => void;
  onPreview: (path: string) => void;
  onNext: () => void;
}

/** Files: daftar PST (§4.2). */
export function FilesScreen({ entries, note, onAddFiles, onAddFolder, onRemove, onPreview, onNext }: Props) {
  const { t, i18n } = useTranslation();
  const loc = i18n.language;
  const h1 = useHeadingFocus();
  const usable = entries.filter(isUsable).length;
  const reading = entries.some((e) => e.status === "reading");
  const table = useRef<HTMLTableElement>(null);
  const afterRemove = useRef<number | null>(null);

  // Setelah Remove, fokus ke tombol Remove baris berikutnya, atau sebelumnya bila yang dihapus baris terakhir.
  useEffect(() => {
    const i = afterRemove.current;
    if (i === null) return;
    afterRemove.current = null;
    const buttons = table.current?.querySelectorAll<HTMLElement>("[data-remove]");
    buttons?.[Math.min(i, buttons.length - 1)]?.focus();
  }, [entries]);

  const hint = note ?? (usable === 0 && !reading ? t("files.noneUsable") : t("files.footer.hint"));

  return (
    <>
      <main className="pad" style={{ overflow: "auto" }}>
        <div className="headrow">
          <div className="grow">
            <h1 tabIndex={-1} ref={h1}>
              {t("files.title")}
            </h1>
            <p className="lead">{t("files.count", { usable, total: entries.length })}</p>
          </div>
          <button type="button" className="btn sm" onClick={onAddFiles}>
            <Icon name="plus" />
            {t("files.addFiles")}
          </button>
          <button type="button" className="btn sm" onClick={onAddFolder}>
            <Icon name="plus" />
            {t("files.addFolder")}
          </button>
        </div>
        <div className="tablewrap">
          <table ref={table}>
            <thead>
              <tr>
                <th className="col-file">{t("files.col.file")}</th>
                <th>{t("files.col.format")}</th>
                <th className="r">{t("files.col.size")}</th>
                <th className="r">{t("files.col.items")}</th>
                <th>{t("files.col.notes")}</th>
                <th className="r">
                  <span className="sr">{t("files.col.actions")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {entries.map((e, i) => {
                const name = baseName(e.path);
                const ok = isUsable(e);
                const rep = e.report;
                const items = rep ? emailItems(rep) : null;
                const remove = (
                  <button
                    type="button"
                    className="iconbtn"
                    data-remove
                    aria-label={t("files.removeAria", { file: name })}
                    onClick={() => {
                      afterRemove.current = i;
                      onRemove(e.path);
                    }}
                  >
                    <Icon name="x" />
                  </button>
                );
                return (
                  <tr key={e.path} className={ok || e.status === "reading" ? undefined : "bad"}>
                    <td>
                      <div className="fname">{name}</div>
                      <div className="fpath">{parentDir(e.path)}</div>
                    </td>
                    {e.status === "reading" ? (
                      <td colSpan={4} className="muted">
                        <span className="spin" aria-hidden="true" /> {t("files.reading")}
                      </td>
                    ) : e.status === "error" ? (
                      <>
                        <td className="muted">{t("common.none")}</td>
                        <td className="r muted">{t("common.none")}</td>
                        <td className="r muted">{t("common.none")}</td>
                        <td>
                          <div className="notes">
                            <span className="badge err err-badge">
                              <Icon name="err" />
                              {t(errorKey(e.errorCode), { file: name })}
                            </span>
                          </div>
                        </td>
                      </>
                    ) : (
                      rep && (
                        <>
                          <td>
                            <span className="badge plain">{t(`files.format.${rep.format === "ansi" ? "ansi" : "unicode"}`)}</span>
                          </td>
                          <td className="r num">{formatBytes(rep.size_bytes, loc)}</td>
                          <td className="r num" title={t("files.items.tooltip", { total: formatNumber(rep.total_items, loc) })}>
                            {formatNumber(items ?? 0, loc)}
                          </td>
                          <td>
                            <div className="notes">
                              {rep.password_protected && (
                                <span className="badge" title={t("files.note.password.help")}>
                                  <Icon name="lock" />
                                  {t("files.note.password")}
                                  <span className="sr">. {t("files.note.password.help")}</span>
                                </span>
                              )}
                              {rep.format === "ansi" && (
                                <span className="badge warn" title={t("files.note.ansi.help")}>
                                  <Icon name="info" />
                                  {t("files.note.ansi")}
                                  <span className="sr">. {t("files.note.ansi.help")}</span>
                                </span>
                              )}
                              {items === 0 && (
                                <span className="badge plain" title={t("files.note.noEmail.help")}>
                                  <Icon name="info" />
                                  {t("files.note.noEmail")}
                                  <span className="sr">. {t("files.note.noEmail.help")}</span>
                                </span>
                              )}
                            </div>
                          </td>
                        </>
                      )
                    )}
                    <td>
                      <div className="rowact">
                        {ok && (
                          <button type="button" className="btn sm" aria-label={t("files.previewFile", { file: name })} onClick={() => onPreview(e.path)}>
                            {t("files.preview")}
                          </button>
                        )}
                        {remove}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </main>
      <Footer hint={hint}>
        <button type="button" className="btn primary" onClick={onNext} disabled={usable === 0 || reading}>
          {t("common.next")}
        </button>
      </Footer>
    </>
  );
}
