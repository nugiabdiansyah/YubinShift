import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import type { MessagePage } from "../bindings/MessagePage";
import { classIsEmail } from "../lib/folders";
import { formatBytes, formatShortDate } from "../lib/format";
import { Icon } from "./Icon";

// ID properti MAPI kolom contents table yang bisa hilang (docs: `missing_columns`).
const PR_SUBJECT = 0x0037;
const PR_SENT_REPRESENTING_NAME = 0x0042; // kolom pengirim di daftar
const PR_MESSAGE_DELIVERY_TIME = 0x0e06;
const PR_MESSAGE_SIZE = 0x0e08;

interface Props {
  folderName: string;
  page: MessagePage;
  selectedId: number | null;
  onSelect: (id: number) => void;
}

/** Daftar pesan satu halaman (`role="listbox"`, roving tabindex, §4.3). */
export function MessageList({ folderName, page, selectedId, onSelect }: Props) {
  const { t, i18n } = useTranslation();
  const loc = i18n.language;
  const missing = new Set(page.missing_columns);
  const noSubjectCol = missing.has(PR_SUBJECT);
  const noSenderCol = missing.has(PR_SENT_REPRESENTING_NAME);
  const noDateCol = missing.has(PR_MESSAGE_DELIVERY_TIME);
  const noSizeCol = missing.has(PR_MESSAGE_SIZE);
  const dash = t("common.none");
  const list = useRef<HTMLUListElement>(null);

  const focusIndex = (i: number) => {
    const item = page.items[Math.max(0, Math.min(page.items.length - 1, i))];
    if (!item) return;
    onSelect(item.id);
    list.current?.querySelector<HTMLElement>(`[data-msg-id="${item.id}"]`)?.focus();
  };

  // Hanya satu opsi dalam urutan Tab: yang dipilih, atau yang pertama.
  const tabId = selectedId !== null && page.items.some((m) => m.id === selectedId) ? selectedId : (page.items[0]?.id ?? null);

  useEffect(() => {
    if (list.current) list.current.scrollTop = 0;
  }, [page.offset]);

  return (
    <ul className="msgs scroll" role="listbox" aria-label={t("preview.list.label", { folder: folderName })} ref={list}>
      {page.items.map((m, i) => {
        const email = classIsEmail(m.class);
        return (
          <li
            key={m.id}
            className={`msg${m.unread ? " unread" : ""}${m.id === selectedId ? " sel" : ""}`}
            role="option"
            data-msg-id={m.id}
            tabIndex={m.id === tabId ? 0 : -1}
            aria-selected={m.id === selectedId}
            onClick={() => onSelect(m.id)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") focusIndex(i + 1);
              else if (e.key === "ArrowUp") focusIndex(i - 1);
              else if (e.key === "Home") focusIndex(0);
              else if (e.key === "End") focusIndex(page.items.length - 1);
              else if (e.key === "Enter" || e.key === " ") onSelect(m.id);
              else return;
              e.preventDefault();
            }}
          >
            <div className="l1">
              {m.unread && <span className="sr">{t("preview.list.unread")}</span>}
              <span className="who">{noSenderCol ? dash : (m.sender ?? t("preview.list.noSender"))}</span>
              <span className="when num">
                {noDateCol || m.received === null ? dash : formatShortDate(m.received, loc)}
              </span>
            </div>
            <div className="l2">
              <span className="subj">{noSubjectCol ? dash : (m.subject ?? t("preview.list.noSubject"))}</span>
              {m.has_attachments && (
                <span role="img" aria-label={t("preview.list.hasAttachments")}>
                  <Icon name="clip" />
                </span>
              )}
              {email ? (
                <span className="num">{noSizeCol || m.size === null ? dash : formatBytes(m.size, loc)}</span>
              ) : (
                <span className="badge plain">{t("preview.list.notConvertedItem")}</span>
              )}
            </div>
          </li>
        );
      })}
    </ul>
  );
}
