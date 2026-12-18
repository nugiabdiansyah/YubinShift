import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import type { AttachmentInfo } from "../bindings/AttachmentInfo";
import type { MessagePreview } from "../bindings/MessagePreview";
import { formatBytes, formatDateTime } from "../lib/format";
import { buildSrcdoc } from "../lib/sanitize";
import { Icon } from "./Icon";

const KNOWN_NOTES = new Set([
  "date_missing",
  "sender_no_smtp",
  "recipient_no_smtp",
  "html_from_rtf",
  "text_from_rtf",
  "rtf_attached",
  "rtf_decompress_failed",
  "rtf_deencapsulation_failed",
  "embedded_too_deep",
  "attachment_by_reference",
]);

function attachmentLabel(a: AttachmentInfo, t: (k: string) => string): string | null {
  if (a.skipped === "attachment_by_reference") return t("preview.message.att.byReference");
  if (a.skipped !== null) return t("preview.message.att.skipped");
  if (a.embedded_message) return t("preview.message.att.embedded");
  if (a.inline) return t("preview.message.att.inline");
  return null;
}

/** Isi satu pesan (§4.3): header, body (HTML dinetralkan di iframe sandbox), lampiran, catatan. */
export function MessageDetail({ msg }: { msg: MessagePreview }) {
  const { t, i18n } = useTranslation();
  const [notesOpen, setNotesOpen] = useState(false);
  const loc = i18n.language;
  const dash = t("common.none");
  const h = msg.headers;

  const srcdoc = useMemo(() => {
    if (msg.body_html === null) return null;
    try {
      return buildSrcdoc(msg.body_html, t("preview.message.inlineImage"));
    } catch {
      return "";
    }
  }, [msg.body_html, t]);

  const row = (label: string, value: React.ReactNode) => (
    <>
      <dt>{label}</dt>
      <dd>{value}</dd>
    </>
  );

  return (
    <>
      <div className="mhead">
        <h2 id="message-heading">{h.subject ?? t("preview.list.noSubject")}</h2>
        <dl className="hdr">
          {row(t("preview.message.from"), h.from ?? dash)}
          {row(t("preview.message.to"), h.to ?? dash)}
          {h.cc !== null && row(t("preview.message.cc"), h.cc)}
          {h.bcc !== null && row(t("preview.message.bcc"), h.bcc)}
          {row(t("preview.message.date"), <span className="num">{h.date !== null ? formatDateTime(h.date, loc) : dash}</span>)}
          {row(
            t("preview.message.received"),
            <>
              <span className="num">{msg.received !== null ? formatDateTime(msg.received, loc) : dash}</span>
              {msg.unread && (
                <span className="badge plain" style={{ marginLeft: 6 }}>
                  {t("preview.message.unread")}
                </span>
              )}
            </>,
          )}
        </dl>
      </div>
      <div className="mbody">
        {msg.body_html !== null && (
          <div className="banner">
            <Icon name="shield" />
            <div>{t("preview.message.externalBlocked")}</div>
          </div>
        )}
        {srcdoc === "" ? (
          <p className="note-line muted">{t("preview.message.error")}</p>
        ) : srcdoc !== null ? (
          <iframe
            className="body-frame"
            title={t("preview.message.bodyFrame")}
            sandbox=""
            referrerPolicy="no-referrer"
            srcDoc={srcdoc}
          />
        ) : msg.body_text !== null ? (
          <pre className="text-body">{msg.body_text}</pre>
        ) : (
          <p className="note-line muted">{t("preview.message.noBody")}</p>
        )}
        {msg.attachments.length > 0 && (
          <section aria-labelledby="att-h">
            <h3 id="att-h" style={{ marginTop: 14 }}>
              {t("preview.message.attachments", { count: msg.attachments.length })}
            </h3>
            <ul className="atts">
              {msg.attachments.map((a) => {
                const label = attachmentLabel(a, t);
                return (
                  <li key={a.index}>
                    <Icon name={a.mime_type.startsWith("image/") ? "img" : "clip"} />
                    <span className="an">{a.name}</span>
                    <span className="muted num">{a.size !== null ? formatBytes(a.size, loc) : dash}</span>
                    <span className="muted">{a.mime_type}</span>
                    {label && <span className="badge plain">{label}</span>}
                  </li>
                );
              })}
            </ul>
          </section>
        )}
        {msg.notes.length > 0 && (
          <div>
            <button
              type="button"
              className="disc"
              aria-expanded={notesOpen}
              aria-controls="conv-notes"
              onClick={() => setNotesOpen((o) => !o)}
            >
              <Icon name={notesOpen ? "down" : "right"} />
              {t("preview.message.notes", { count: msg.notes.length })}
            </button>
            {notesOpen && (
              <ul className="notes-list" id="conv-notes">
                {msg.notes.map((n) => (
                  <li key={n}>{KNOWN_NOTES.has(n) ? t(`preview.note.${n}`) : t("preview.note.other", { key: n })}</li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </>
  );
}
