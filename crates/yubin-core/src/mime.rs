//! Pemetaan properti MAPI → MIME (`.eml`). Aturan: ADR 0001, bagian "Aturan pemetaan MAPI → MIME".
//!
//! Keluaran deterministik: boundary, `Message-ID`, dan `Date` tidak pernah bergantung pada
//! waktu, hostname, atau acak, supaya dua konversi menghasilkan byte (dan digest) yang sama.

use crate::model::{AttachData, Attachment, FileTime, MessageData, RecipientKind};
use crate::{model, rtf};
use mail_builder::{
    MessageBuilder,
    headers::{address::Address, content_type::ContentType, raw::Raw},
    mime::{BodyPart, MimePart},
};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, io};

/// Alamat pengganti bila pesan tidak punya alamat SMTP yang bisa dipakai (alamat EX tidak
/// pernah ditulis).
pub const PLACEHOLDER_ADDR: &str = "unknown@yubinshift.invalid";
const MAX_DEPTH: usize = crate::pst::MAX_DEPTH;

#[derive(Debug, Default)]
pub struct MimeOutput {
    pub eml: Vec<u8>,
    /// Jumlah lampiran biasa (bukan part inline); dasar flag `a` di `.meta`.
    pub regular_attachments: usize,
    /// Kejadian yang tidak menggagalkan pesan, hanya jenis tanpa isi (untuk log).
    pub notes: Vec<&'static str>,
}

/// Menyusun `.eml` dari satu pesan. `seed` (path folder + NID) memberi `Message-ID` dan
/// boundary yang stabil.
pub fn build_eml(msg: &MessageData, seed: &str) -> io::Result<MimeOutput> {
    let mut out = MimeOutput {
        notes: msg.notes.clone(),
        ..MimeOutput::default()
    };
    out.eml = build(msg, seed, 0, &mut out)?;
    Ok(out)
}

pub fn filetime_to_unix(ft: FileTime) -> i64 {
    ft / 10_000_000 - 11_644_473_600
}

/// Tanggal terima untuk `mtime` tar dan `.meta`: delivery → submit → creation → modification.
/// `None` bila tidak ada tanggal sama sekali.
pub fn received_unix(msg: &MessageData) -> Option<i64> {
    msg.delivery_time
        .or(msg.submit_time)
        .or(msg.creation_time)
        .or(msg.modification_time)
        .map(filetime_to_unix)
}

/// Tanggal terima seperti yang ditulis ke `date`/`mtime` di `.meta`: `received_unix`, dengan
/// nilai nol atau negatif menjadi 1. Dipakai juga oleh filter tanggal. `None` bila tidak ada
/// tanggal sama sekali.
pub fn meta_date_unix(msg: &MessageData) -> Option<i64> {
    received_unix(msg).map(|d| if d > 0 { d } else { 1 })
}

/// Tanggal header `Date`: submit → delivery → creation (ADR), lalu modification.
pub(crate) fn header_date_unix(msg: &MessageData) -> Option<i64> {
    msg.submit_time
        .or(msg.delivery_time)
        .or(msg.creation_time)
        .or(msg.modification_time)
        .map(filetime_to_unix)
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn digest_hex(seed: &[u8], chars: usize) -> String {
    let d = Sha256::digest(seed);
    hex(&d).chars().take(chars).collect()
}

fn boundary(seed: &str, n: usize) -> String {
    format!("=_yubin_{}_{n}", digest_hex(seed.as_bytes(), 16))
}

fn strip_angle(s: &str) -> &str {
    s.trim().trim_matches(['<', '>'])
}

/// Buang penanda prefiks subjek: `U+0001` diikuti satu karakter panjang prefiks.
pub fn clean_subject(s: &str) -> String {
    if s.starts_with('\u{1}') {
        s.chars().skip(2).collect()
    } else {
        s.to_string()
    }
}

fn smtp_address(
    smtp: &Option<String>,
    email: &Option<String>,
    addr_type: &Option<String>,
) -> Option<String> {
    if let Some(a) = smtp.as_deref().filter(|a| !a.is_empty()) {
        return Some(a.to_string());
    }
    let is_smtp = addr_type
        .as_deref()
        .is_some_and(|t| t.eq_ignore_ascii_case("SMTP"));
    email
        .as_deref()
        .filter(|a| is_smtp && !a.is_empty())
        .map(str::to_string)
}

/// Encode RFC 2047 untuk nilai header mentah yang berisi non-ASCII (header transport yang
/// sudah di-decode Outlook). Hanya rangkaian token non-ASCII yang di-encode.
fn encode_non_ascii(value: &str) -> String {
    use base64::Engine;
    if value.is_ascii() {
        return value.to_string();
    }
    let enc = |words: &[&str]| {
        let joined = words.join(" ");
        format!(
            "=?UTF-8?B?{}?=",
            base64::engine::general_purpose::STANDARD.encode(joined.as_bytes())
        )
    };
    let mut out: Vec<String> = Vec::new();
    let mut run: Vec<&str> = Vec::new();
    for tok in value.split(' ') {
        if tok.is_ascii() {
            if !run.is_empty() {
                out.push(enc(&run));
                run.clear();
            }
            out.push(tok.to_string());
        } else {
            run.push(tok);
        }
    }
    if !run.is_empty() {
        out.push(enc(&run));
    }
    out.join(" ")
}

/// Pecah blok header transport menjadi (nama, nilai tanpa lipatan baris).
fn parse_header_block(block: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in block.split(['\n']) {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            break;
        }
        if line.starts_with([' ', '\t']) {
            if let Some((_, v)) = out.last_mut() {
                v.push(' ');
                v.push_str(line.trim());
            }
        } else if let Some((name, value)) = line.split_once(':') {
            let name = name.trim();
            if !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic() && b != b':') {
                out.push((name.to_string(), value.trim().to_string()));
            }
        }
    }
    out
}

fn canonical_name(name: &str) -> String {
    if name.eq_ignore_ascii_case("date") {
        "Date".into()
    } else if name.eq_ignore_ascii_case("message-id") {
        "Message-ID".into()
    } else {
        name.to_string()
    }
}

/// Alamat satu pihak (`Nama <alamat>`), sebelum jadi header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mailbox {
    pub name: Option<String>,
    pub address: String,
}

impl Mailbox {
    fn new(name: Option<&str>, addr: &str) -> Self {
        Self {
            name: name.filter(|n| !n.is_empty()).map(str::to_string),
            address: addr.to_string(),
        }
    }

    fn to_address(&self) -> Address<'static> {
        Address::new_address(self.name.clone(), self.address.clone())
    }

    /// Teks tampilan `Nama <alamat>`.
    pub fn display(&self) -> String {
        match &self.name {
            Some(n) => format!("{n} <{}>", self.address),
            None => self.address.clone(),
        }
    }
}

fn to_addresses(list: &[Mailbox]) -> Address<'static> {
    Address::new_list(list.iter().map(Mailbox::to_address).collect())
}

/// Keputusan header satu pesan, dipakai bersama oleh `build_eml` (menulis header) dan preview
/// (menampilkan header yang sama), supaya aturan ADR 0001 hanya ada di satu tempat.
#[derive(Debug, Default)]
pub(crate) struct HeaderPlan {
    /// Header transport asli (nama, nilai) tanpa header struktur MIME. Bila ada, menggantikan
    /// `from`/`sender`/`to`/`cc`/`in_reply_to`/`references`.
    pub transport: Vec<(String, String)>,
    pub from: Option<Mailbox>,
    pub sender: Option<Mailbox>,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    /// Kosong bila `Bcc` sudah ada di header transport.
    pub bcc: Vec<Mailbox>,
    /// Subjek (prefiks sudah dibuang) bila `Subject` ditulis dari properti.
    pub subject: Option<String>,
    /// Epoch untuk `Date` bila ditulis dari properti.
    pub date: Option<i64>,
    pub message_id: Option<String>,
    pub importance: Option<i32>,
}

impl HeaderPlan {
    fn transport_has(&self, name: &str) -> bool {
        self.transport
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name))
    }

    /// Nilai header transport pertama dengan nama itu.
    pub fn transport_value(&self, name: &str) -> Option<&str> {
        self.transport
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) fn plan_headers(msg: &MessageData, seed: &str, out: &mut MimeOutput) -> HeaderPlan {
    let mut p = HeaderPlan::default();
    let from = resolve_from(msg, out);
    let bcc_list = recipients(msg, RecipientKind::Bcc, out);

    if let Some(block) = msg
        .transport_headers
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        // Header asli sebagai basis; header struktur MIME dibuang karena body disusun ulang.
        for (name, value) in parse_header_block(block) {
            let lower = name.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "content-type"
                    | "content-transfer-encoding"
                    | "content-disposition"
                    | "content-id"
                    | "mime-version"
            ) {
                continue;
            }
            p.transport.push((canonical_name(&name), value));
        }
    } else {
        p.sender = sender_differs(msg, &from);
        p.from = from;
        p.to = recipients(msg, RecipientKind::To, out);
        p.cc = recipients(msg, RecipientKind::Cc, out);
        p.in_reply_to = msg.in_reply_to.as_deref().map(|r| r.trim().to_string());
        p.references = msg.references.as_deref().map(|r| r.trim().to_string());
    }
    if !p.transport_has("Bcc") {
        p.bcc = bcc_list;
    }
    if !p.transport_has("Subject") {
        p.subject = msg.subject.as_deref().map(clean_subject);
    }
    if !p.transport_has("Date") {
        p.date = Some(match header_date_unix(msg) {
            Some(d) => d,
            None => {
                out.notes.push("date_missing");
                0
            }
        });
    }
    if !p.transport_has("Message-ID") {
        let id = match msg
            .message_id
            .as_deref()
            .map(strip_angle)
            .filter(|s| !s.is_empty())
        {
            Some(id) => id.to_string(),
            None => {
                let basis: &[u8] = match msg.search_key.as_deref() {
                    Some(k) if !k.is_empty() => k,
                    _ => seed.as_bytes(),
                };
                format!("yubin-{}@yubinshift.invalid", digest_hex(basis, 40))
            }
        };
        p.message_id = Some(id);
    }
    p.importance = msg.importance;
    p
}

/// Menulis `HeaderPlan` ke builder dengan urutan header yang tetap (keluaran deterministik).
fn apply_headers<'x>(mut b: MessageBuilder<'x>, p: &HeaderPlan) -> MessageBuilder<'x> {
    for (name, value) in &p.transport {
        b = b.header(name.clone(), Raw::new(encode_non_ascii(value)));
    }
    if let Some(f) = &p.from {
        b = b.from(f.to_address());
    }
    if let Some(s) = &p.sender {
        b = b.sender(s.to_address());
    }
    for (name, list) in [("To", &p.to), ("Cc", &p.cc)] {
        if !list.is_empty() {
            b = b.header(name, to_addresses(list));
        }
    }
    if let Some(r) = &p.in_reply_to {
        b = b.header("In-Reply-To", Raw::new(r.clone()));
    }
    if let Some(r) = &p.references {
        b = b.header("References", Raw::new(r.clone()));
    }
    if !p.bcc.is_empty() {
        b = b.header("Bcc", to_addresses(&p.bcc));
    }
    if let Some(s) = &p.subject {
        b = b.subject(s.clone());
    }
    if let Some(d) = p.date {
        b = b.date(d);
    }
    if let Some(id) = &p.message_id {
        b = b.message_id(id.clone());
    }
    match p.importance {
        Some(0) => {
            b = b
                .header("Importance", Raw::new("low"))
                .header("X-Priority", Raw::new("5"))
        }
        Some(2) => {
            b = b
                .header("Importance", Raw::new("high"))
                .header("X-Priority", Raw::new("1"))
        }
        _ => {}
    }
    b
}

fn build(msg: &MessageData, seed: &str, depth: usize, out: &mut MimeOutput) -> io::Result<Vec<u8>> {
    let plan = plan_headers(msg, seed, out);
    let b = apply_headers(MessageBuilder::new(), &plan);
    let body = build_body(msg, seed, depth, out)?;
    b.body(body).write_to_vec()
}

fn resolve_from(msg: &MessageData, out: &mut MimeOutput) -> Option<Mailbox> {
    let name = msg.sent_rep_name.as_deref().or(msg.sender_name.as_deref());
    let addr = smtp_address(
        &msg.sent_rep_smtp,
        &msg.sent_rep_email,
        &msg.sent_rep_addr_type,
    )
    .or_else(|| smtp_address(&msg.sender_smtp, &msg.sender_email, &msg.sender_addr_type));
    match (name, addr) {
        (None, None) => None,
        (n, Some(a)) => Some(Mailbox::new(n, &a)),
        (n, None) => {
            out.notes.push("sender_no_smtp");
            Some(Mailbox::new(n, PLACEHOLDER_ADDR))
        }
    }
}

/// Header `Sender` hanya bila pengirim berbeda dari sent-representing.
fn sender_differs(msg: &MessageData, from: &Option<Mailbox>) -> Option<Mailbox> {
    from.as_ref()?;
    let rep = smtp_address(
        &msg.sent_rep_smtp,
        &msg.sent_rep_email,
        &msg.sent_rep_addr_type,
    )?;
    let sender = smtp_address(&msg.sender_smtp, &msg.sender_email, &msg.sender_addr_type)?;
    if rep.eq_ignore_ascii_case(&sender) {
        None
    } else {
        Some(Mailbox::new(msg.sender_name.as_deref(), &sender))
    }
}

fn recipients(msg: &MessageData, kind: RecipientKind, out: &mut MimeOutput) -> Vec<Mailbox> {
    let mut list = Vec::new();
    for r in msg.recipients.iter().filter(|r| r.kind == Some(kind)) {
        let addr = smtp_address(
            &Some(r.smtp.clone()),
            &Some(r.email.clone()),
            &Some(r.addr_type.clone()),
        );
        match addr {
            Some(a) => list.push(Mailbox::new(Some(&r.name), &a)),
            None => {
                if !r.name.is_empty() {
                    out.notes.push("recipient_no_smtp");
                    list.push(Mailbox::new(Some(&r.name), PLACEHOLDER_ADDR));
                }
            }
        }
    }
    list
}

pub(crate) struct Html {
    pub bytes: Vec<u8>,
    pub charset: String,
}

/// Pemilihan body yang sama untuk `.eml` dan preview: (HTML, teks, RTF cadangan sebagai lampiran).
pub(crate) fn pick_html(
    msg: &MessageData,
    out: &mut MimeOutput,
) -> (Option<Html>, Option<String>, Option<Vec<u8>>) {
    let mut plain = msg.plain_body.clone().filter(|s| !s.is_empty());
    let mut html = msg
        .html_body
        .as_ref()
        .filter(|h| !h.is_empty())
        .map(|h| Html {
            bytes: h.clone(),
            charset: msg.html_charset.clone().unwrap_or_else(|| "utf-8".into()),
        });
    let mut rtf_attachment = None;
    if html.is_none()
        && let Some(c) = msg.rtf_compressed.as_deref().filter(|c| !c.is_empty())
    {
        match rtf::decompress(c) {
            Err(_) => out.notes.push("rtf_decompress_failed"),
            Ok(raw) => match rtf::kind(&raw) {
                rtf::RtfKind::FromHtml => match rtf::deencapsulate_html(&raw) {
                    Some(h) => {
                        let cs = rtf::ansi_codepage(&raw)
                            .and_then(codepage::to_encoding)
                            .unwrap_or(encoding_rs::WINDOWS_1252);
                        html = Some(Html {
                            bytes: h,
                            charset: cs.name().to_string(),
                        });
                        out.notes.push("html_from_rtf");
                    }
                    None => out.notes.push("rtf_deencapsulation_failed"),
                },
                // \fromtext dan RTF asli: PR_BODY jadi sumber; RTF hanya cadangan.
                _ if plain.is_none() => {
                    match rtf::plain_text(&raw).filter(|t| !t.trim().is_empty()) {
                        Some(t) => {
                            plain = Some(t);
                            out.notes.push("text_from_rtf");
                        }
                        None => {
                            rtf_attachment = Some(raw);
                            out.notes.push("rtf_attached");
                        }
                    }
                }
                _ => {}
            },
        }
    }
    (html, plain, rtf_attachment)
}

fn guess_mime(filename: &str) -> &'static str {
    let ext = filename
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    match ext.as_str() {
        "txt" | "log" => "text/plain",
        "htm" | "html" => "text/html",
        "csv" => "text/csv",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "eml" => "message/rfc822",
        _ => "application/octet-stream",
    }
}

fn valid_mime(m: &str) -> bool {
    let mut parts = m.split('/');
    let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"+-._".contains(&c))
    };
    ok(a) && ok(b)
}

fn clean_filename(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .collect()
}

fn attachment_name(a: &Attachment, index: usize) -> String {
    let raw = a
        .long_filename
        .as_deref()
        .or(a.short_filename.as_deref())
        .or(a.display_name.as_deref())
        .filter(|s| !s.trim().is_empty());
    match raw {
        Some(n) => clean_filename(n),
        None => format!("attachment-{index}.bin"),
    }
}

/// Nama, tipe, `Content-ID`, dan status inline satu lampiran. Dipakai bersama oleh `.eml` dan
/// preview, supaya aturan nama dan tipe (ADR 0001) tidak diduplikasi.
pub(crate) struct AttachDescriptor<'a> {
    pub filename: String,
    pub content_type: String,
    pub cid: Option<&'a str>,
    pub inline: bool,
}

/// `html_lower`: HTML terpilih dalam huruf kecil, untuk mencari rujukan `cid:`.
pub(crate) fn describe_attachment<'a>(
    a: &'a Attachment,
    index: usize,
    embedded: bool,
    html_lower: Option<&str>,
) -> AttachDescriptor<'a> {
    let name = attachment_name(a, index);
    let content_type = if embedded {
        "message/rfc822".to_string()
    } else {
        a.mime_tag
            .as_deref()
            .filter(|m| valid_mime(m))
            .map_or_else(|| guess_mime(&name).to_string(), str::to_ascii_lowercase)
    };
    let filename = if embedded && !name.to_ascii_lowercase().ends_with(".eml") {
        format!("{name}.eml")
    } else {
        name
    };
    let cid = a
        .content_id
        .as_deref()
        .map(strip_angle)
        .filter(|c| !c.is_empty());
    let inline = match (cid, html_lower) {
        (Some(c), Some(h)) => {
            (a.hidden || a.flags & 0x4 != 0)
                && h.contains(&format!("cid:{}", c.to_ascii_lowercase()))
        }
        _ => false,
    };
    AttachDescriptor {
        filename,
        content_type,
        cid,
        inline,
    }
}

fn build_body<'x>(
    msg: &'x MessageData,
    seed: &str,
    depth: usize,
    out: &mut MimeOutput,
) -> io::Result<MimePart<'x>> {
    let mut counter = 0usize;
    let mut next_boundary = |seed: &str| {
        counter += 1;
        boundary(seed, counter)
    };
    let (html, plain, rtf_attachment) = pick_html(msg, out);
    let html_lower = html
        .as_ref()
        .map(|h| String::from_utf8_lossy(&h.bytes).to_ascii_lowercase());

    let mut alt: Vec<MimePart> = Vec::new();
    if let Some(p) = plain {
        alt.push(MimePart::new("text/plain", p));
    }
    if let Some(h) = html {
        let ct = ContentType::new("text/html").attribute("charset", h.charset);
        alt.push(MimePart::new(ct, BodyPart::Binary(h.bytes.into())));
    }
    if alt.is_empty() {
        alt.push(MimePart::new("text/plain", String::new()));
    }

    let mut inline: Vec<MimePart> = Vec::new();
    let mut attached: Vec<MimePart> = Vec::new();
    for (i, a) in msg.attachments.iter().enumerate() {
        let index = i + 1;
        let data: Cow<'x, [u8]> = match &a.data {
            // Dipinjam dari pesan: tidak ada salinan tambahan lampiran (ADR 0001, syarat 7).
            AttachData::Binary(d) => Cow::Borrowed(d.as_slice()),
            AttachData::Message(inner) => {
                if depth + 1 >= MAX_DEPTH {
                    out.notes.push("embedded_too_deep");
                    continue;
                }
                let inner_seed = format!("{seed}/att{index}");
                let mut inner_out = MimeOutput {
                    notes: inner.notes.clone(),
                    ..MimeOutput::default()
                };
                let eml = build(inner, &inner_seed, depth + 1, &mut inner_out)?;
                out.notes.append(&mut inner_out.notes);
                Cow::Owned(eml)
            }
            AttachData::Missing(reason) => {
                out.notes.push(reason);
                continue;
            }
        };
        let is_embedded = matches!(a.data, AttachData::Message(_));
        let d = describe_attachment(a, index, is_embedded, html_lower.as_deref());
        let (filename, cid, is_inline) = (d.filename, d.cid, d.inline);
        let part = MimePart::new(d.content_type, BodyPart::Binary(data));
        match (cid, is_inline) {
            (Some(c), true) => inline.push(part.inline().cid(c.to_string())),
            (Some(c), false) => {
                out.regular_attachments += 1;
                attached.push(part.attachment(filename).cid(c.to_string()));
            }
            (None, _) => {
                out.regular_attachments += 1;
                attached.push(part.attachment(filename));
            }
        }
    }
    if let Some(raw) = rtf_attachment {
        out.regular_attachments += 1;
        attached.push(
            MimePart::new("application/rtf", BodyPart::Binary(raw.into())).attachment("body.rtf"),
        );
    }

    let multipart = |kind: &str, parts: Vec<MimePart<'x>>, bnd: String| {
        MimePart::new(
            ContentType::new(kind.to_string()).attribute("boundary", bnd),
            parts,
        )
    };
    let mut body = if alt.len() == 1 {
        alt.remove(0)
    } else {
        multipart("multipart/alternative", alt, next_boundary(seed))
    };
    if !inline.is_empty() {
        let mut parts = vec![body];
        parts.extend(inline);
        body = multipart("multipart/related", parts, next_boundary(seed));
    }
    if !attached.is_empty() {
        let mut parts = vec![body];
        parts.extend(attached);
        body = multipart("multipart/mixed", parts, next_boundary(seed));
    }
    Ok(body)
}

/// Dipakai `convert` untuk flag `.meta`.
pub fn is_unread(msg: &model::MessageData) -> bool {
    msg.message_flags & model::MSGFLAG_READ == 0
}
