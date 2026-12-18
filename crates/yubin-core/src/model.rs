//! Model data internal: satu pesan PST setelah dibaca dari parser, bebas dari tipe library.
//! Aturan pemetaan ke MIME ada di `mime.rs` dan hanya bergantung pada struct ini.

/// Waktu MAPI: FILETIME (100 ns sejak 1601-01-01 UTC).
pub type FileTime = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientKind {
    To,
    Cc,
    Bcc,
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct Recipient {
    pub kind: Option<RecipientKind>,
    pub name: String,
    /// `PR_ADDRTYPE` (0x3002), misalnya `SMTP` atau `EX`.
    pub addr_type: String,
    /// `PR_EMAIL_ADDRESS` (0x3003).
    pub email: String,
    /// `PR_SMTP_ADDRESS` (0x39FE).
    pub smtp: String,
}

#[derive(Debug, Clone)]
pub enum AttachData {
    Binary(Vec<u8>),
    Message(Box<MessageData>),
    /// Tidak membawa data yang bisa ditulis (by-reference dan sejenisnya); alasan untuk log.
    Missing(&'static str),
}

#[derive(Debug, Clone)]
pub struct Attachment {
    /// `PR_ATTACH_METHOD` (0x3705).
    pub method: i32,
    pub long_filename: Option<String>,
    pub short_filename: Option<String>,
    pub display_name: Option<String>,
    pub mime_tag: Option<String>,
    pub content_id: Option<String>,
    /// `PR_ATTACHMENT_HIDDEN` (0x7FFE).
    pub hidden: bool,
    /// `PR_ATTACH_FLAGS` (0x3714).
    pub flags: i32,
    pub data: AttachData,
}

/// Properti MAPI mentah satu pesan. String sudah di-decode ke UTF-8.
#[derive(Debug, Clone, Default)]
pub struct MessageData {
    pub class: String,
    pub subject: Option<String>,
    pub transport_headers: Option<String>,
    pub sent_rep_name: Option<String>,
    pub sent_rep_addr_type: Option<String>,
    pub sent_rep_email: Option<String>,
    pub sent_rep_smtp: Option<String>,
    pub sender_name: Option<String>,
    pub sender_addr_type: Option<String>,
    pub sender_email: Option<String>,
    pub sender_smtp: Option<String>,
    pub recipients: Vec<Recipient>,
    pub submit_time: Option<FileTime>,
    pub delivery_time: Option<FileTime>,
    pub creation_time: Option<FileTime>,
    pub modification_time: Option<FileTime>,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub importance: Option<i32>,
    pub message_flags: i32,
    pub flag_status: Option<i32>,
    pub last_verb: Option<i32>,
    pub search_key: Option<Vec<u8>>,
    pub plain_body: Option<String>,
    pub html_body: Option<Vec<u8>>,
    /// Nama charset untuk `html_body` (dari `PR_INTERNET_CPID`), `None` berarti UTF-8.
    pub html_charset: Option<String>,
    pub rtf_compressed: Option<Vec<u8>>,
    pub attachments: Vec<Attachment>,
    /// Hal yang tidak bisa dibaca tetapi tidak menggagalkan pesan (hanya jenis, tanpa isi).
    pub notes: Vec<&'static str>,
}

pub const MSGFLAG_READ: i32 = 0x1;
pub const MSGFLAG_UNSENT: i32 = 0x8;
pub const MSGFLAG_FROMME: i32 = 0x20;
