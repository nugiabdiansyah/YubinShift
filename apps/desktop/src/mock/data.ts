// Data sintetis untuk mock IPC (dev server dan screenshot). Semua alamat memakai `@example.invalid`.
import type { AttachmentInfo } from "../bindings/AttachmentInfo";
import type { FolderReport } from "../bindings/FolderReport";
import type { InspectReport } from "../bindings/InspectReport";
import type { MessagePage } from "../bindings/MessagePage";
import type { MessagePreview } from "../bindings/MessagePreview";
import type { MessageSummary } from "../bindings/MessageSummary";

export const MAIL_DIR = "/home/user/Mail";

function folder(
  id: number,
  name: string,
  items: number,
  path: string | null,
  children: FolderReport[] = [],
  extra: Partial<FolderReport> = {},
): FolderReport {
  return {
    id,
    name,
    items,
    zimbra_path: path,
    container_class: "IPF.Note",
    converted: path !== null,
    error: null,
    children,
    ...extra,
  };
}

function arsip(): FolderReport[] {
  return [
    folder(1, "Inbox", 1204, "Inbox", [
      folder(2, "Proyek 2026", 310, "Inbox/Proyek 2026"),
      folder(3, "Newsletter", 2644, "Inbox/Newsletter"),
      folder(4, "Vendor", 418, "Inbox/Vendor"),
      folder(5, "Keuangan", 502, "Inbox/Keuangan"),
    ]),
    folder(6, "Sent Items", 5912, "Sent Items", [
      folder(7, "2024", 2210, "Sent Items/2024"),
      folder(8, "2025", 1890, "Sent Items/2025"),
    ]),
    folder(9, "Drafts", 14, "Drafts"),
    folder(10, "Deleted Items", 7702, "Deleted Items"),
    folder(11, "Arsip", 0, "Arsip", [folder(12, "2022", 640, "Arsip/2022"), folder(13, "2023", 410, "Arsip/2023")]),
    folder(14, "Calendar", 36, null, [], { container_class: "IPF.Appointment" }),
    folder(15, "Contacts", 0, null, [], { container_class: "IPF.Contact" }),
  ];
}

function kantor(): FolderReport[] {
  return [
    folder(101, "Inbox", 3120, "Inbox", [folder(102, "Proyek", 480, "Inbox/Proyek")]),
    folder(103, "Sent Items", 2880, "Sent Items"),
    folder(104, "Deleted Items", 930, "Deleted Items"),
    folder(105, "Calendar", 81, null, [], { container_class: "IPF.Appointment" }),
    folder(106, "Arsip lama", 0, null, [], { container_class: null, error: "penanda-teks-core-tidak-boleh-tampil" }),
  ];
}

function proyek(): FolderReport[] {
  return [
    folder(201, "Inbox", 1020, "Inbox"),
    folder(202, "Sent Items", 184, "Sent Items"),
    folder(203, "Arsip Kosong", 0, "Arsip Kosong"),
  ];
}

function kalender(): FolderReport[] {
  return [folder(301, "Calendar", 3, null, [], { container_class: "IPF.Appointment" })];
}

const flat = (fs: FolderReport[]): FolderReport[] => fs.flatMap((f) => [f, ...flat(f.children)]);
const sum = (fs: FolderReport[]) => flat(fs).reduce((n, f) => n + f.items, 0);

function report(file: string, bytes: number, format: "unicode" | "ansi", folders: FolderReport[], password = false): InspectReport {
  return { file, size_bytes: bytes, format, password_protected: password, total_items: sum(folders), folders };
}

const GB = 1024 ** 3;
const MB = 1024 ** 2;

export const FIXTURES: Record<string, () => InspectReport> = {
  [`${MAIL_DIR}/Arsip-2023.pst`]: () => report(`${MAIL_DIR}/Arsip-2023.pst`, 2.4 * GB, "unicode", arsip(), true),
  [`${MAIL_DIR}/Kantor-lama.pst`]: () => report(`${MAIL_DIR}/Kantor-lama.pst`, 812 * MB, "ansi", kantor()),
  [`${MAIL_DIR}/Proyek.pst`]: () => report(`${MAIL_DIR}/Proyek.pst`, 96 * MB, "unicode", proyek()),
  [`${MAIL_DIR}/Kalender.pst`]: () => report(`${MAIL_DIR}/Kalender.pst`, 3 * MB, "unicode", kalender()),
  "/mnt/offsite/Proyek.pst": () => report("/mnt/offsite/Proyek.pst", 40 * MB, "unicode", proyek()),
};

/** Dibaca tapi gagal: kode `pst`. */
export const DAMAGED = `${MAIL_DIR}/Rusak.pst`;
/** Tidak pernah selesai dibaca (baris "Reading folders…"). */
export const SLOW = `${MAIL_DIR}/Besar-2019.pst`;

export const FOLDER_PSTS = [
  `${MAIL_DIR}/Arsip-2023.pst`,
  `${MAIL_DIR}/Kantor-lama.pst`,
  `${MAIL_DIR}/Proyek.pst`,
  `${MAIL_DIR}/Kalender.pst`,
  DAMAGED,
];

const NAMES = ["Rina Hartono", "Budi Santoso", "Sari Wulandari", "Admin Gedung", "Dewi Kartika", "Tim Keuangan"];
const SUBJECTS = [
  "Quarterly report draft",
  "Re: Vendor list for April",
  "Meeting notes 11 March",
  "Parking access card renewal",
  "Team lunch Friday",
  "Weekly sync agenda",
  "Invoice 2024-031",
  "Rapat bulanan",
];

/** ID pesan: `folderId * 1_000_000 + indeks`. */
const msgId = (folderId: number, idx: number) => folderId * 1_000_000 + idx;
const splitId = (id: number) => ({ folderId: Math.floor(id / 1_000_000), idx: id % 1_000_000 });

export function listMessages(folders: FolderReport[], folderId: number, offset: number, limit: number): MessagePage {
  const f = flat(folders).find((x) => x.id === folderId);
  const total = f?.items ?? 0;
  const nonMail = f?.container_class === "IPF.Appointment";
  const items: MessageSummary[] = [];
  for (let i = offset; i < Math.min(total, offset + limit); i += 1) {
    items.push({
      id: msgId(folderId, i),
      subject: i % 23 === 3 ? null : SUBJECTS[i % SUBJECTS.length] ?? null,
      sender: i % 23 === 3 ? null : NAMES[i % NAMES.length] ?? null,
      received: i % 19 === 5 ? null : 1_710_234_840 - i * 41_000,
      unread: i % 7 === 0 || i === 2,
      has_attachments: i % 3 === 0,
      size: (i * 7919) % 220_000 + 3000,
      class: nonMail ? "IPM.Appointment" : i % 29 === 6 ? "IPM.Appointment" : "IPM.Note",
    });
  }
  return { total, offset, items, missing_columns: [] };
}

const HTML_BODY = `<html><head><style>.sig{color:#555;font-size:12px}</style></head><body>
<p>Hi all,</p>
<p>Attached is the first draft of the Q1 report. Please send comments by Thursday.
See the <a href="http://reports.example.invalid/q1">report page</a> for the figures.</p>
<p><img src="cid:logo@example.invalid" alt="logo"></p>
<p><img src="http://pixel.example.invalid/open.gif" width="1" height="1" alt=""></p>
<p class="sig">Thanks,<br>Rina</p>
</body></html>`;

const ATT: AttachmentInfo[] = [
  { index: 1, name: "report-q1-draft.xlsx", size: 49_152, mime_type: "application/vnd.ms-excel", inline: false, embedded_message: false, skipped: null },
  { index: 2, name: "chart.png", size: 12_288, mime_type: "image/png", inline: true, embedded_message: false, skipped: null },
  { index: 3, name: "shared-folder.lnk", size: null, mime_type: "application/octet-stream", inline: false, embedded_message: false, skipped: "attachment_by_reference" },
];

export function previewMessage(messageId: number): MessagePreview | "error" {
  const { idx } = splitId(messageId);
  if (idx === 3) return "error";
  const base = {
    id: messageId,
    class: "IPM.Note",
    headers: {
      from: "Rina Hartono <rina@example.invalid>",
      to: "Tim Keuangan <keuangan@example.invalid>",
      cc: "budi@example.invalid",
      bcc: null,
      date: 1_710_237_240,
      subject: SUBJECTS[idx % SUBJECTS.length] ?? null,
    },
    received: 1_710_237_300,
    unread: idx % 7 === 0,
    body_text: null,
    body_html: null,
    attachments: [],
    notes: [],
  } satisfies MessagePreview;
  if (idx % 5 === 0) {
    return { ...base, body_html: HTML_BODY, attachments: ATT, notes: ["attachment_by_reference", "html_from_rtf"] };
  }
  if (idx % 5 === 2) return { ...base, headers: { ...base.headers, cc: null, subject: null } };
  return {
    ...base,
    headers: { ...base.headers, cc: null },
    body_text: "Hi,\n\nThe meeting notes are below.\n\n- Budget approved\n- Next review on Friday\n\nBest,\nBudi",
    notes: idx % 5 === 1 ? ["some_new_note"] : [],
  };
}
