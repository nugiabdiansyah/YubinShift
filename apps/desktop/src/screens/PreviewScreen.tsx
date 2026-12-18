import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { api, CommandError } from "../api";
import type { FolderReport } from "../bindings/FolderReport";
import type { InspectReport } from "../bindings/InspectReport";
import type { MessagePage } from "../bindings/MessagePage";
import type { MessagePreview } from "../bindings/MessagePreview";
import { FolderTree } from "../components/FolderTree";
import { Icon } from "../components/Icon";
import { useHeadingFocus } from "../components/hooks";
import { MessageDetail } from "../components/MessageDetail";
import { MessageList } from "../components/MessageList";
import { Footer } from "../components/Shell";
import { errorKey, previewMessageKey } from "../lib/errors";
import { findFolder, firstFolderToShow, kindKey, summarize, toggleNode } from "../lib/folders";
import { baseName, formatBytes, formatNumber } from "../lib/format";
import { closeSession, enqueue, openSession } from "../lib/session";

const PAGE_SIZE = 100;
const DETAIL_DELAY_MS = 150;

interface Props {
  /** PST yang bisa dikonversi, urutan Files. */
  files: { path: string; report: InspectReport }[];
  path: string;
  onPath: (path: string) => void;
  selection: ReadonlyMap<string, ReadonlySet<number>>;
  onSelection: (path: string, next: Set<number>) => void;
  noneSelected: boolean;
  onBack: () => void;
  onNext: () => void;
}

export function PreviewScreen({ files, path, onPath, selection, onSelection, noneSelected, onBack, onNext }: Props) {
  const { t, i18n } = useTranslation();
  const h1 = useHeadingFocus();
  const entry = files.find((f) => f.path === path) ?? files[0];
  if (!entry) return null;
  const { report } = entry;
  const checked = selection.get(entry.path) ?? new Set<number>();
  const sum = summarize(report, checked);
  const loc = i18n.language;

  return (
    <>
      <main>
        <div className="pvhead">
          <h1 className="sr" tabIndex={-1} ref={h1}>
            {t("preview.title")}
          </h1>
          {files.length > 1 ? (
            <>
              <label className="sr" htmlFor="pv-file">
                {t("preview.fileSelect.label")}
              </label>
              <select id="pv-file" value={entry.path} onChange={(e) => onPath(e.target.value)}>
                {files.map((f) => (
                  <option key={f.path} value={f.path}>
                    {baseName(f.path)}
                  </option>
                ))}
              </select>
            </>
          ) : (
            <strong>{baseName(entry.path)}</strong>
          )}
          <div className="pvmeta num">
            <span>{t(`files.format.${report.format === "ansi" ? "ansi" : "unicode"}`)}</span>·
            <span>{formatBytes(report.size_bytes, loc)}</span>·
            <span>{t("preview.list.items", { count: report.total_items, n: formatNumber(report.total_items, loc) })}</span>
            {report.password_protected && (
              <span className="badge">
                <Icon name="lock" />
                {t("files.note.password")}
              </span>
            )}
          </div>
          <div className="pvsel num">
            {t("preview.selection", {
              selected: formatNumber(sum.selected, loc),
              folders: formatNumber(sum.folders, loc),
              items: formatNumber(sum.items, loc),
            })}
          </div>
        </div>
        <PreviewBody
          key={entry.path}
          path={entry.path}
          report={report}
          checked={checked}
          onChecked={(next) => onSelection(entry.path, next)}
          onBack={onBack}
        />
      </main>
      <Footer hint={noneSelected ? t("preview.footer.noneSelected") : t("preview.footer.hint")}>
        <button type="button" className="btn" onClick={onBack}>
          {t("common.back")}
        </button>
        <button type="button" className="btn primary" onClick={onNext} disabled={noneSelected}>
          {t("common.next")}
        </button>
      </Footer>
    </>
  );
}

type ListState =
  | { status: "loading" }
  | { status: "ready"; page: MessagePage }
  | { status: "error"; code: string };

type DetailState =
  | { status: "none" }
  | { status: "loading" }
  | { status: "ready"; msg: MessagePreview }
  | { status: "error"; code: string };

interface BodyProps {
  path: string;
  report: InspectReport;
  checked: ReadonlySet<number>;
  onChecked: (next: Set<number>) => void;
  onBack: () => void;
}

/** Tiga panel untuk satu PST. Sesi dibuka saat muncul dan ditutup saat PST berganti atau layar ditinggalkan. */
function PreviewBody({ path, report, checked, onChecked }: BodyProps) {
  const { t, i18n } = useTranslation();
  const loc = i18n.language;
  const [session, setSession] = useState<{ status: "opening" } | { status: "ready" } | { status: "error"; code: string }>({
    status: "opening",
  });
  const [folderId, setFolderId] = useState<number | null>(() => firstFolderToShow(report)?.id ?? null);
  const [offset, setOffset] = useState(0);
  const [list, setList] = useState<ListState>({ status: "loading" });
  const [reloadTick, setReloadTick] = useState(0);
  const [selId, setSelId] = useState<number | null>(null);
  const [detail, setDetail] = useState<DetailState>({ status: "none" });
  const [ansiDismissed, setAnsiDismissed] = useState(false);

  useEffect(() => {
    let alive = true;
    openSession(path).then(
      () => alive && setSession({ status: "ready" }),
      (e: unknown) => alive && setSession({ status: "error", code: e instanceof CommandError ? e.code : "internal" }),
    );
    return () => {
      alive = false;
      closeSession().catch(() => undefined);
    };
  }, [path]);

  /** `SessionClosed`: buka ulang sekali, lalu ulangi permintaan. */
  const withReopen = useCallback(
    async <T,>(fn: () => Promise<T>): Promise<T> => {
      try {
        return await fn();
      } catch (e) {
        if (e instanceof CommandError && e.code === "session_closed") {
          await enqueue(() => api.sessionOpen(path));
          return fn();
        }
        throw e;
      }
    },
    [path],
  );

  useEffect(() => {
    if (session.status !== "ready" || folderId === null) return;
    let alive = true;
    setList({ status: "loading" });
    withReopen(() => api.sessionList(folderId, offset, PAGE_SIZE)).then(
      (page) => alive && setList({ status: "ready", page }),
      (e: unknown) => alive && setList({ status: "error", code: e instanceof CommandError ? e.code : "internal" }),
    );
    return () => {
      alive = false;
    };
  }, [session.status, folderId, offset, reloadTick, withReopen]);

  useEffect(() => {
    if (selId === null) {
      setDetail({ status: "none" });
      return;
    }
    let alive = true;
    setDetail({ status: "loading" });
    const timer = window.setTimeout(() => {
      withReopen(() => api.sessionPreview(selId)).then(
        (msg) => alive && setDetail({ status: "ready", msg }),
        (e: unknown) => alive && setDetail({ status: "error", code: e instanceof CommandError ? e.code : "internal" }),
      );
    }, DETAIL_DELAY_MS);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [selId, withReopen]);

  const folder: FolderReport | null = useMemo(
    () => (folderId === null ? null : findFolder(report.folders, folderId)),
    [report.folders, folderId],
  );

  const showFolder = (id: number) => {
    if (id === folderId) return;
    setFolderId(id);
    setOffset(0);
    setSelId(null);
  };

  if (session.status === "error") {
    return (
      <div className="panes-error">
        <div className="banner err" role="alert">
          <Icon name="err" />
          <div>{t(errorKey(session.code))}</div>
        </div>
      </div>
    );
  }

  const total = list.status === "ready" ? list.page.total : (folder?.items ?? 0);
  const from = total === 0 ? 0 : offset + 1;
  const to = Math.min(offset + PAGE_SIZE, total);

  return (
    <div className="panes">
      <div className="pane">
        <div className="panehead">
          <h3>{t("preview.tree.label")}</h3>
        </div>
        <div className="scroll">
          <FolderTree
            folders={report.folders}
            checked={checked}
            shownId={folderId}
            onShow={showFolder}
            onToggle={(node) => onChecked(toggleNode(node, checked))}
          />
        </div>
      </div>

      <div className="pane" aria-busy={list.status === "loading"}>
        {folder && (
          <div className="panehead">
            <h2 className="num">
              {folder.name}{" "}
              <span className="muted" style={{ fontWeight: 400 }}>
                {formatNumber(folder.items, loc)}
              </span>
            </h2>
            <div className="note">
              {folder.zimbra_path !== null
                ? t("preview.list.zimbraPath", { path: folder.zimbra_path })
                : t("preview.list.notConverted", { kind: t(kindKey(folder.container_class)) })}
            </div>
            <div className="note">{t("preview.list.unfiltered")}</div>
          </div>
        )}
        {report.format === "ansi" && !ansiDismissed && (
          <div style={{ padding: "10px 12px 0" }}>
            <div className="banner" style={{ fontSize: "12.5px" }}>
              <Icon name="info" />
              <div style={{ flex: 1 }}>{t("preview.list.ansiNotice")}</div>
              <button type="button" className="iconbtn" aria-label={t("common.dismiss")} onClick={() => setAnsiDismissed(true)}>
                <Icon name="x" />
              </button>
            </div>
          </div>
        )}
        {session.status === "opening" || list.status === "loading" ? (
          <div style={{ padding: "12px 14px" }} className="muted">
            <span className="spin" aria-hidden="true" /> {t("preview.list.loading")}
            <div style={{ marginTop: 12 }} aria-hidden="true">
              {[70, 90, 60, 85, 65, 80].map((w, i) => (
                <div key={i} className="skel" style={{ width: `${w}%`, marginTop: i % 2 === 0 && i > 0 ? 16 : undefined }} />
              ))}
            </div>
          </div>
        ) : list.status === "error" ? (
          <div className="empty">
            <div>
              <p>{t("preview.list.error")}</p>
              <button type="button" className="btn sm" onClick={() => setReloadTick((n) => n + 1)}>
                {t("common.tryAgain")}
              </button>
            </div>
          </div>
        ) : list.page.total === 0 ? (
          <div className="empty">{t("preview.list.empty")}</div>
        ) : (
          <MessageList folderName={folder?.name ?? ""} page={list.page} selectedId={selId} onSelect={setSelId} />
        )}
        <div className="pager">
          <span className="num">
            {t("preview.list.range", {
              from: formatNumber(from, loc),
              to: formatNumber(to, loc),
              total: formatNumber(total, loc),
            })}
          </span>
          <button
            type="button"
            className="iconbtn"
            aria-label={t("preview.list.prevPage")}
            disabled={offset === 0 || list.status === "loading"}
            onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}
          >
            <Icon name="left" />
          </button>
          <button
            type="button"
            className="iconbtn"
            aria-label={t("preview.list.nextPage")}
            disabled={offset + PAGE_SIZE >= total || list.status === "loading"}
            onClick={() => setOffset(offset + PAGE_SIZE)}
          >
            <Icon name="right" />
          </button>
        </div>
      </div>

      <div className="pane pane-msg" aria-busy={detail.status === "loading"} role="region" aria-labelledby={detail.status === "ready" ? "message-heading" : undefined}>
        {detail.status === "ready" ? (
          <div className="scroll">
            <MessageDetail msg={detail.msg} />
          </div>
        ) : (
          <div className="empty">
            {detail.status === "loading" ? (
              <div>
                <span className="spin" aria-hidden="true" /> {t("preview.message.loading")}
              </div>
            ) : detail.status === "error" ? (
              <div role="alert">{t(previewMessageKey(detail.code))}</div>
            ) : (
              t("preview.message.placeholder")
            )}
          </div>
        )}
      </div>
    </div>
  );
}
