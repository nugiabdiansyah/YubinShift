//! Preview: daftar pesan per folder (dari contents table) dan isi satu pesan. Semua tipe publik
//! `Serialize` dengan nama field `snake_case`; waktu berupa epoch UTC detik.
//!
//! Header, pilihan body, dan nama/tipe lampiran memakai fungsi yang sama dengan `.eml`
//! (`mime::plan_headers`, `mime::pick_html`, `mime::describe_attachment`). Core tidak
//! merender atau membersihkan HTML; `body_html` adalah HTML mentah yang di-decode dengan
//! charset-nya. Output hanya untuk dibaca lokal: isinya tidak boleh masuk log atau pesan error.

use crate::mime::{self, MimeOutput};
use crate::model::MSGFLAG_READ;
use crate::pst::{ContentsPage, ContentsRow, PreviewRead};
use crate::timefmt::parse_rfc2822;
use base64::{
    Engine,
    alphabet::STANDARD as ALPHABET,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use serde::Serialize;

/// `PR_MESSAGE_FLAGS` bit `MSGFLAG_HASATTACH`.
const MSGFLAG_HASATTACH: i32 = 0x10;

/// Ringkasan satu pesan di daftar. Diambil dari kolom contents table tanpa membuka pesan.
///
/// `received` adalah `PR_MESSAGE_DELIVERY_TIME` baris itu dan hanya untuk tampilan. Tanggal
/// yang dipakai filter dan `.meta` adalah `mime::meta_date_unix` (delivery → submit →
/// creation → modification), sehingga pada pesan tanpa delivery time nilainya bisa berbeda.
///
/// Batasan PST ANSI: kolom teks contents table (`subject`, `sender`) di-decode sebagai
/// Windows-1252 karena codepage pesan (`PR_MESSAGE_CODEPAGE`) hanya bisa dibaca dengan membuka
/// pesan. Teks non-Latin di daftar PST ANSI bisa tampil rusak; `message_preview` dan `.eml`
/// memakai rantai codepage ADR dan tidak terpengaruh. PST Unicode tidak terkena batasan ini.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MessageSummary {
    /// NID pesan; dipakai `message_preview`.
    pub id: u32,
    /// Subjek, prefiks sudah dibuang.
    pub subject: Option<String>,
    pub sender: Option<String>,
    pub received: Option<i64>,
    pub unread: bool,
    pub has_attachments: bool,
    /// `PR_MESSAGE_SIZE` dalam byte.
    pub size: Option<u64>,
    /// `PR_MESSAGE_CLASS`, misalnya `IPM.Note`.
    pub class: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MessagePage {
    /// Jumlah baris contents table folder (sama dengan `items` di `inspect`).
    pub total: u64,
    pub offset: u64,
    pub items: Vec<MessageSummary>,
    /// Kolom contents table yang tidak ada di folder ini (ID properti MAPI); kosong normalnya.
    pub missing_columns: Vec<u16>,
}

pub(crate) fn summarize(row: ContentsRow) -> MessageSummary {
    MessageSummary {
        id: row.nid,
        subject: row.subject.as_deref().map(mime::clean_subject),
        sender: row.sender,
        received: row.delivery_time.map(mime::filetime_to_unix),
        unread: row.flags & MSGFLAG_READ == 0,
        has_attachments: row.flags & MSGFLAG_HASATTACH != 0,
        size: row.size,
        class: row.class,
    }
}

pub(crate) fn page(offset: u64, p: ContentsPage) -> MessagePage {
    MessagePage {
        total: p.total,
        offset,
        items: p.rows.into_iter().map(summarize).collect(),
        missing_columns: p.missing_columns,
    }
}

/// Header yang sama dengan `.eml`, sebagai teks tampilan (RFC 2047 sudah di-decode).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PreviewHeaders {
    pub from: Option<String>,
    pub to: Option<String>,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    /// Epoch UTC dari header `Date` di `.eml`.
    pub date: Option<i64>,
    pub subject: Option<String>,
}

/// Metadata satu lampiran; data lampiran tidak pernah ada di sini.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AttachmentInfo {
    /// Nomor urut (mulai 1) di daftar lampiran pesan.
    pub index: usize,
    /// Nama sesuai aturan nama ADR (sama dengan nama di `.eml`).
    pub name: String,
    /// Ukuran data lampiran dalam byte (sama dengan isi part di `.eml`). Untuk pesan tersemat
    /// dan lampiran tanpa data, `PR_ATTACH_SIZE`, yang termasuk overhead objek lampiran.
    pub size: Option<u64>,
    pub mime_type: String,
    /// Part inline yang dirujuk `cid:` di HTML.
    pub inline: bool,
    /// Pesan tersemat (`message/rfc822`).
    pub embedded_message: bool,
    /// Alasan lampiran ini tidak akan ikut ke `.eml` (jenis saja), misalnya
    /// `attachment_by_reference`.
    pub skipped: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MessagePreview {
    pub id: u32,
    pub class: String,
    pub headers: PreviewHeaders,
    /// Tanggal terima seperti di `.meta` (`mime::meta_date_unix`).
    pub received: Option<i64>,
    pub unread: bool,
    pub body_text: Option<String>,
    /// HTML mentah (tidak disanitasi), sudah di-decode dengan charset-nya.
    pub body_html: Option<String>,
    pub attachments: Vec<AttachmentInfo>,
    /// Kejadian non-fatal per jenis (sama dengan catatan di log konversi).
    pub notes: Vec<String>,
}

fn join(list: &[mime::Mailbox]) -> Option<String> {
    if list.is_empty() {
        None
    } else {
        Some(
            list.iter()
                .map(mime::Mailbox::display)
                .collect::<Vec<_>>()
                .join(", "),
        )
    }
}

pub(crate) fn build_preview(id: u32, read: PreviewRead) -> MessagePreview {
    let PreviewRead {
        message: m,
        attachments,
    } = read;
    let mut out = MimeOutput {
        notes: m.notes.clone(),
        ..MimeOutput::default()
    };
    let hp = mime::plan_headers(&m, "preview", &mut out);
    let tv = |name: &str| hp.transport_value(name).map(decode_rfc2047);
    let headers = PreviewHeaders {
        from: tv("From").or_else(|| hp.from.as_ref().map(mime::Mailbox::display)),
        to: tv("To").or_else(|| join(&hp.to)),
        cc: tv("Cc").or_else(|| join(&hp.cc)),
        bcc: tv("Bcc").or_else(|| join(&hp.bcc)),
        date: hp
            .transport_value("Date")
            .and_then(parse_rfc2822)
            .or(hp.date)
            .or_else(|| mime::header_date_unix(&m)),
        subject: tv("Subject").or_else(|| hp.subject.clone()),
    };
    let (html, plain, _rtf) = mime::pick_html(&m, &mut out);
    let html_lower = html
        .as_ref()
        .map(|h| String::from_utf8_lossy(&h.bytes).to_ascii_lowercase());
    let body_html = html.map(|h| {
        encoding_rs::Encoding::for_label(h.charset.as_bytes())
            .unwrap_or(encoding_rs::UTF_8)
            .decode(&h.bytes)
            .0
            .into_owned()
    });
    let attachments = attachments
        .iter()
        .map(|a| {
            let d = mime::describe_attachment(&a.meta, a.index, a.embedded, html_lower.as_deref());
            AttachmentInfo {
                index: a.index,
                name: d.filename,
                size: a.size,
                mime_type: d.content_type,
                inline: d.inline,
                embedded_message: a.embedded,
                skipped: a.skipped.map(str::to_string),
            }
        })
        .collect();
    let mut notes: Vec<String> = out.notes.iter().map(|n| (*n).to_string()).collect();
    notes.sort();
    notes.dedup();
    MessagePreview {
        id,
        class: m.class.clone(),
        headers,
        received: mime::meta_date_unix(&m),
        unread: mime::is_unread(&m),
        body_text: plain,
        body_html,
        attachments,
        notes,
    }
}

// ---- RFC 2047 ---------------------------------------------------------------------------

fn parse_word(t: &str) -> Option<(String, usize)> {
    let body = t.strip_prefix("=?")?;
    let mut parts = body.splitn(3, '?');
    let charset = parts.next()?;
    let enc = parts.next()?;
    let rest = parts.next()?;
    let end = rest.find("?=")?;
    let text = &rest[..end];
    let used = 2 + charset.len() + 1 + enc.len() + 1 + end + 2;
    let bytes = match enc {
        "B" | "b" => GeneralPurpose::new(
            &ALPHABET,
            GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
        )
        .decode(text)
        .ok()?,
        "Q" | "q" => {
            let src = text.as_bytes();
            let mut out = Vec::with_capacity(src.len());
            let mut i = 0;
            while i < src.len() {
                match src[i] {
                    b'_' => out.push(b' '),
                    b'=' if i + 2 < src.len() => {
                        let hex = std::str::from_utf8(&src[i + 1..i + 3]).ok()?;
                        out.push(u8::from_str_radix(hex, 16).ok()?);
                        i += 2;
                    }
                    c => out.push(c),
                }
                i += 1;
            }
            out
        }
        _ => return None,
    };
    let label = charset.split('*').next().unwrap_or(charset);
    let e = encoding_rs::Encoding::for_label(label.as_bytes())?;
    Some((e.decode(&bytes).0.into_owned(), used))
}

/// Decode `=?charset?B|Q?...?=`; spasi di antara dua encoded-word berurutan dibuang (RFC 2047).
pub(crate) fn decode_rfc2047(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    let mut prev_encoded = false;
    while let Some(start) = rest.find("=?") {
        let (before, tail) = rest.split_at(start);
        match parse_word(tail) {
            Some((decoded, used)) => {
                if !(prev_encoded && before.trim().is_empty()) {
                    out.push_str(before);
                }
                out.push_str(&decoded);
                rest = &tail[used..];
                prev_encoded = true;
            }
            None => {
                out.push_str(before);
                out.push_str("=?");
                rest = &tail[2..];
                prev_encoded = false;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_encoded_words() {
        assert_eq!(
            decode_rfc2047("=?UTF-8?B?QmFsYXNhbjogaGVhZGVyIGFzbGk=?="),
            "Balasan: header asli"
        );
        assert_eq!(
            decode_rfc2047("=?utf-8?Q?caf=C3=A9_au_lait?="),
            "café au lait"
        );
        assert_eq!(
            decode_rfc2047("=?UTF-8?Q?a?= =?UTF-8?Q?b?= tengah =?ISO-8859-1?Q?=E9?="),
            "ab tengah é"
        );
        assert_eq!(decode_rfc2047("polos =? bukan kata"), "polos =? bukan kata");
        assert_eq!(decode_rfc2047("=?UTF-8?X?zz?="), "=?UTF-8?X?zz?=");
        assert_eq!(decode_rfc2047(""), "");
    }
}
