//! Adapter parser PST. Hanya modul ini yang mengenal `pstsmith` (ADR 0001, syarat 1): kalau
//! parser diganti, cukup file ini yang berubah.
//!
//! - PST dibuka read-only lewat `read_from` setelah `wVer` dibaca dari header (syarat 2).
//! - Tipe library memakai `Rc` (bukan `Send`): satu job memakai satu thread dan satu `PstReader`
//!   (syarat 6).
//! - Pemanggil membungkus `read_message` dengan `catch_unwind` (syarat 3).

use crate::error::{Error, Result, io_error_kind};
use crate::filter::FilterReason;
use crate::model::{AttachData, Attachment, FileTime, MessageData, Recipient, RecipientKind};
use pstsmith::{
    AnsiPstFile, UnicodePstFile,
    ltp::{prop_context::PropertyValue, table_context::TableContext},
    messaging::{
        attachment::{AnsiAttachment, Attachment as _, AttachmentData, UnicodeAttachment},
        folder::Folder,
        message::{AnsiMessage, Message, UnicodeMessage},
        store::{AnsiStore, Store, UnicodeStore},
    },
    ndb::node_id::{NodeId, NodeIdType},
};
#[cfg(test)]
use std::collections::HashMap;
use std::{
    cell::RefCell,
    collections::HashSet,
    fs::File,
    io::{self, BufReader, Read},
    path::Path,
    rc::Rc,
};

/// Kedalaman maksimum pesan tersemat dan pohon folder (melindungi dari siklus pada file rusak).
pub const MAX_DEPTH: usize = 10;
const MAX_FOLDER_DEPTH: usize = 64;

/// Satu folder di pohon PST (metadata saja, tanpa isi item).
#[derive(Debug, Clone)]
pub struct FolderNode {
    pub nid: u32,
    pub name: String,
    /// `PR_CONTAINER_CLASS` (0x3613), misalnya `IPF.Note` atau `IPF.Contact`.
    pub container_class: Option<String>,
    /// Jumlah baris contents table.
    pub item_count: u64,
    pub children: Vec<FolderNode>,
    /// Jenis error bila folder ini tidak bisa dibuka (tanpa teks bebas).
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct StoreInfo {
    pub ansi: bool,
    /// `PR_PST_PASSWORD` (0x67FF) bukan nol. Password PST hanya CRC; data tidak dienkripsi.
    pub password_protected: bool,
    pub wastebasket_nid: Option<u32>,
}

// Titik injeksi tes: NID folder yang `folder_items`-nya dipaksa gagal (per thread tes).
#[cfg(test)]
thread_local! {
    pub(crate) static FAIL_FOLDER_ITEMS: RefCell<HashSet<u32>> = RefCell::default();
}

// Titik injeksi tes: kelas kontainer yang dipaksakan per NID folder. Penulis fixture selalu
// menulis `IPF.Note`, jadi folder non-email hanya bisa dibuat lewat sini.
#[cfg(test)]
thread_local! {
    pub(crate) static FORCE_FOLDER_CLASS: RefCell<HashMap<u32, String>> = RefCell::default();
}

#[cfg(test)]
fn force_classes(n: &mut FolderNode, forced: &HashMap<u32, String>) {
    if let Some(c) = forced.get(&n.nid) {
        n.container_class = Some(c.clone());
    }
    for c in &mut n.children {
        force_classes(c, forced);
    }
}

/// Hasil `read_message`.
pub enum ReadOutcome {
    Message(Box<MessageData>),
    /// Kelas item di luar lingkup (kalender, kontak, tugas, dan sebagainya).
    OutOfScope(String),
    /// Dibuang filter tanggal/subjek setelah properti dibaca; lampiran tidak dibaca.
    Filtered(FilterReason),
}

/// Satu baris contents table folder: hanya kolom yang sudah ada di tabel, tanpa membuka pesan.
/// Nilai untuk tampilan daftar; `delivery_time` bukan sumber tanggal filter (lihat `filter.rs`).
#[derive(Debug, Clone, Default)]
pub struct ContentsRow {
    pub nid: u32,
    /// `PR_MESSAGE_CLASS` (0x001A).
    pub class: String,
    /// `PR_SUBJECT` (0x0037), masih dengan penanda prefiks.
    pub subject: Option<String>,
    /// `PR_SENT_REPRESENTING_NAME` (0x0042).
    pub sender: Option<String>,
    /// `PR_MESSAGE_DELIVERY_TIME` (0x0E06).
    pub delivery_time: Option<FileTime>,
    /// `PR_MESSAGE_FLAGS` (0x0E07).
    pub flags: i32,
    /// `PR_MESSAGE_SIZE` (0x0E08).
    pub size: Option<u64>,
}

/// Satu halaman baris contents table.
#[derive(Debug, Clone, Default)]
pub struct ContentsPage {
    pub total: u64,
    pub rows: Vec<ContentsRow>,
    /// ID kolom yang diharapkan tetapi tidak ada di contents table folder ini (nilainya `None`
    /// atau bawaan di setiap baris).
    pub missing_columns: Vec<u16>,
}

/// Lampiran untuk preview: metadata saja. Data lampiran tidak disalin (`.to_vec()`); pstsmith
/// sendiri memuat data lampiran saat attachment dibuka, dan itu dilepas begitu lampiran
/// berikutnya dibaca.
#[derive(Debug, Clone)]
pub struct PreviewAttachment {
    /// Properti nama/tipe/CID; `data` selalu `Missing`.
    pub meta: Attachment,
    /// Panjang data lampiran (byte); untuk pesan tersemat atau data yang tidak ada,
    /// `PR_ATTACH_SIZE` (0x0E20).
    pub size: Option<u64>,
    pub embedded: bool,
    /// Alasan lampiran ini tidak ikut ke `.eml` (jenis saja).
    pub skipped: Option<&'static str>,
    /// Posisi (1-based) di daftar lampiran pesan, sama dengan yang dipakai nama otomatis `.eml`.
    pub index: usize,
}

/// Pesan untuk preview: properti pesan (tanpa lampiran) dan metadata lampiran.
#[derive(Debug, Clone)]
pub struct PreviewRead {
    pub message: MessageData,
    pub attachments: Vec<PreviewAttachment>,
}

/// `NodeId` bertipe folder biasa atau pesan biasa.
fn nid_type(nid: u32) -> Option<NodeIdType> {
    NodeId::from(nid).id_type().ok()
}

pub fn is_folder_nid(nid: u32) -> bool {
    matches!(
        nid_type(nid),
        Some(NodeIdType::NormalFolder | NodeIdType::SearchFolder)
    )
}

pub fn is_message_nid(nid: u32) -> bool {
    matches!(
        nid_type(nid),
        Some(NodeIdType::NormalMessage | NodeIdType::AssociatedMessage)
    )
}

enum Inner {
    Unicode(Rc<UnicodeStore>),
    Ansi(Rc<AnsiStore>),
}

pub struct PstReader {
    inner: Inner,
    info: StoreInfo,
    /// Folder yang terakhir dibuka untuk daftar pesan: halaman berikutnya tidak membaca ulang
    /// contents table. Satu folder saja, jadi memorinya terbatas pada satu tabel.
    last_folder: RefCell<Option<(u32, Rc<dyn Folder>)>>,
}

impl PstReader {
    pub fn open(path: &Path) -> Result<Self> {
        let open_err = |source| Error::Open {
            path: path.to_path_buf(),
            source,
        };
        let mut head = [0u8; 12];
        File::open(path)
            .and_then(|mut f| f.read_exact(&mut head))
            .map_err(|e| {
                if e.kind() == io::ErrorKind::UnexpectedEof {
                    Error::NotPst {
                        path: path.to_path_buf(),
                        reason: "file terlalu kecil",
                    }
                } else {
                    open_err(e)
                }
            })?;
        if &head[..4] != b"!BDN" {
            return Err(Error::NotPst {
                path: path.to_path_buf(),
                reason: "tanda file tidak cocok",
            });
        }
        let ver = u16::from_le_bytes([head[10], head[11]]);
        let reader = || -> Result<Box<BufReader<File>>> {
            let f = File::open(path).map_err(open_err)?;
            Ok(Box::new(BufReader::with_capacity(64 * 1024, f)))
        };
        let pst_err = |e: io::Error| Error::Pst(io_error_kind(&e));
        match ver {
            14 | 15 => {
                let f = AnsiPstFile::read_from(reader()?).map_err(pst_err)?;
                let store = AnsiStore::read(Rc::new(f)).map_err(pst_err)?;
                let info = store_info(true, &*store);
                Ok(Self {
                    inner: Inner::Ansi(store),
                    info,
                    last_folder: RefCell::default(),
                })
            }
            21..=23 => {
                let f = UnicodePstFile::read_from(reader()?).map_err(pst_err)?;
                let store = UnicodeStore::read(Rc::new(f)).map_err(pst_err)?;
                let info = store_info(false, &*store);
                Ok(Self {
                    inner: Inner::Unicode(store),
                    info,
                    last_folder: RefCell::default(),
                })
            }
            _ => Err(Error::NotPst {
                path: path.to_path_buf(),
                reason: "versi format PST tidak didukung",
            }),
        }
    }

    pub fn info(&self) -> StoreInfo {
        self.info
    }

    /// Pohon folder dari akar IPM subtree (akar sendiri tidak ditulis ke arsip).
    pub fn folder_tree(&self) -> Result<FolderNode> {
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut tree = match &self.inner {
            Inner::Unicode(s) => uni::folder_tree(s),
            Inner::Ansi(s) => ansi::folder_tree(s),
        }?;
        #[cfg(test)]
        FORCE_FOLDER_CLASS.with(|m| force_classes(&mut tree, &m.borrow()));
        Ok(tree)
    }

    /// NID item di contents table sebuah folder.
    pub fn folder_items(&self, folder_nid: u32) -> Result<Vec<u32>> {
        #[cfg(test)]
        if FAIL_FOLDER_ITEMS.with(|f| f.borrow().contains(&folder_nid)) {
            return Err(Error::Pst("InjectedFailure".into()));
        }
        match &self.inner {
            Inner::Unicode(s) => uni::folder_items(s, folder_nid),
            Inner::Ansi(s) => ansi::folder_items(s, folder_nid),
        }
    }

    /// Membaca satu item. `in_scope` memutuskan dari kelas pesan apakah item perlu dibaca utuh;
    /// `accept` (filter tanggal/subjek) dievaluasi setelah properti pesan dibaca dan sebelum
    /// lampiran dibaca.
    pub fn read_message(
        &self,
        nid: u32,
        in_scope: &dyn Fn(&str) -> bool,
        accept: &dyn Fn(&MessageData) -> Option<FilterReason>,
    ) -> io::Result<ReadOutcome> {
        match &self.inner {
            Inner::Unicode(s) => uni::read_message(s, nid, in_scope, accept),
            Inner::Ansi(s) => ansi::read_message(s, nid, in_scope, accept),
        }
    }

    /// Membaca satu pesan untuk preview: properti dan metadata lampiran, tanpa menyalin data.
    pub fn read_preview(&self, nid: u32) -> io::Result<PreviewRead> {
        match &self.inner {
            Inner::Unicode(s) => uni::read_preview(s, nid),
            Inner::Ansi(s) => ansi::read_preview(s, nid),
        }
    }

    fn open_folder_cached(&self, nid: u32) -> io::Result<Rc<dyn Folder>> {
        if let Some((n, f)) = &*self.last_folder.borrow()
            && *n == nid
        {
            return Ok(f.clone());
        }
        let f = match &self.inner {
            Inner::Unicode(s) => uni::open_folder(s, nid),
            Inner::Ansi(s) => ansi::open_folder(s, nid),
        }?;
        *self.last_folder.borrow_mut() = Some((nid, f.clone()));
        Ok(f)
    }

    /// Halaman baris contents table (`offset..offset+limit`), dibaca dari kolom tabel tanpa
    /// membuka pesan satu per satu. Hanya jendela yang diminta yang di-decode.
    pub fn contents_page(
        &self,
        folder_nid: u32,
        offset: u64,
        limit: u32,
    ) -> io::Result<ContentsPage> {
        let f = self.open_folder_cached(folder_nid)?;
        let Some(t) = f.contents_table() else {
            return Ok(ContentsPage::default());
        };
        let total = t.rows_matrix().count() as u64;
        let ctx = t.context();
        let cols = ctx.columns();
        let col = |id: u16| cols.iter().find(|c| c.prop_id() == id);
        let missing_columns: Vec<u16> = [0x001A, 0x0037, 0x0042, 0x0E06, 0x0E07, 0x0E08]
            .into_iter()
            .filter(|id| col(*id).is_none())
            .collect();
        // Tabel ANSI memakai codepage store yang tidak dibaca di sini; hanya untuk tampilan.
        let enc = encoding_rs::WINDOWS_1252;
        let skip = usize::try_from(offset).unwrap_or(usize::MAX);
        let mut rows = Vec::new();
        for row in t.rows_matrix().skip(skip).take(limit as usize) {
            let cell = |id: u16| -> Option<PropertyValue> {
                let c = col(id)?;
                let v = row.column_value(ctx, c).ok()??;
                t.read_column(&v, c.prop_type()).ok()
            };
            rows.push(ContentsRow {
                nid: u32::from(row.id()),
                class: text_of(cell(0x001A).as_ref(), enc).unwrap_or_default(),
                subject: text_of(cell(0x0037).as_ref(), enc),
                sender: nonempty(text_of(cell(0x0042).as_ref(), enc)),
                delivery_time: time_of(cell(0x0E06).as_ref()),
                flags: int32_of(cell(0x0E07).as_ref()).unwrap_or(0),
                size: int_of(cell(0x0E08).as_ref()).and_then(|v| u64::try_from(v).ok()),
            });
        }
        Ok(ContentsPage {
            total,
            rows,
            missing_columns,
        })
    }
}

fn store_info<S: Store + ?Sized>(ansi: bool, store: &S) -> StoreInfo {
    let props = store.properties();
    let password_protected = props
        .get(0x67FF)
        .and_then(|v| int_of(Some(v)))
        .is_some_and(|v| v != 0);
    let wastebasket_nid = props
        .ipm_wastebasket_entry_id()
        .ok()
        .map(|e| u32::from(e.node_id()));
    StoreInfo {
        ansi,
        password_protected,
        wastebasket_nid,
    }
}

// ---- decoding helpers -------------------------------------------------------------------

fn int_of(v: Option<&PropertyValue>) -> Option<i64> {
    match v? {
        PropertyValue::Integer32(i) => Some(i64::from(*i)),
        PropertyValue::Integer16(i) => Some(i64::from(*i)),
        PropertyValue::Integer64(i) => Some(*i),
        PropertyValue::Time(t) => Some(*t),
        PropertyValue::Boolean(b) => Some(i64::from(*b)),
        _ => None,
    }
}

fn int32_of(v: Option<&PropertyValue>) -> Option<i32> {
    int_of(v).and_then(|i| i32::try_from(i).ok())
}

fn time_of(v: Option<&PropertyValue>) -> Option<FileTime> {
    match v? {
        PropertyValue::Time(t) => Some(*t),
        _ => None,
    }
}

fn bool_of(v: Option<&PropertyValue>) -> bool {
    matches!(v, Some(PropertyValue::Boolean(true)))
}

fn bytes_of(v: Option<&PropertyValue>) -> Option<&[u8]> {
    match v? {
        PropertyValue::Binary(b) => Some(b.buffer()),
        PropertyValue::String8(s) => Some(s.buffer()),
        _ => None,
    }
}

/// Teks UTF-8 dari `PtypString` (UTF-16LE) atau `PtypString8` (codepage), NUL di akhir dibuang.
fn text_of(v: Option<&PropertyValue>, enc: &'static encoding_rs::Encoding) -> Option<String> {
    let s = match v? {
        PropertyValue::Unicode(u) => String::from_utf16_lossy(u.buffer()),
        PropertyValue::String8(s) => enc.decode(s.buffer()).0.into_owned(),
        _ => return None,
    };
    Some(s.trim_end_matches('\0').to_string())
}

fn nonempty(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.is_empty())
}

fn read_recipients(
    t: &Rc<dyn TableContext>,
    enc: &'static encoding_rs::Encoding,
) -> Vec<Recipient> {
    let ctx = t.context();
    let mut out = Vec::new();
    for row in t.rows_matrix() {
        let Ok(cols) = row.columns(ctx) else { continue };
        let mut r = Recipient::default();
        let mut rt = 0;
        for (col, v) in ctx.columns().iter().zip(cols.iter()) {
            let Some(v) = v else { continue };
            let Ok(v) = t.read_column(v, col.prop_type()) else {
                continue;
            };
            match col.prop_id() {
                0x0C15 => rt = int_of(Some(&v)).unwrap_or(0),
                0x3001 => r.name = text_of(Some(&v), enc).unwrap_or_default(),
                0x3002 => r.addr_type = text_of(Some(&v), enc).unwrap_or_default(),
                0x3003 => r.email = text_of(Some(&v), enc).unwrap_or_default(),
                0x39FE => r.smtp = text_of(Some(&v), enc).unwrap_or_default(),
                _ => {}
            }
        }
        r.kind = Some(match rt {
            1 => RecipientKind::To,
            2 => RecipientKind::Cc,
            3 => RecipientKind::Bcc,
            _ => RecipientKind::Other,
        });
        out.push(r);
    }
    out
}

/// Kelas di luar lingkup v1 (ADR 0001, syarat 8): kalender, kontak, daftar distribusi, tugas,
/// catatan, dan jurnal. Kelas yang tidak dikenal diperlakukan sebagai email.
pub fn class_is_email(class: &str) -> bool {
    const SKIP: [&str; 6] = [
        "IPM.Appointment",
        "IPM.Contact",
        "IPM.DistList",
        "IPM.Task",
        "IPM.StickyNote",
        "IPM.Activity",
    ];
    !SKIP.iter().any(|p| {
        class
            .get(..p.len())
            .is_some_and(|h| h.eq_ignore_ascii_case(p))
    })
}

/// Properti pesan yang sama untuk pesan tingkat atas dan pesan tersemat.
fn fill_props<'a>(
    p: &dyn Fn(u16) -> Option<&'a PropertyValue>,
    recipients: Option<Rc<dyn TableContext>>,
    class: String,
) -> MessageData {
    // ADR: PR_MESSAGE_CODEPAGE (0x3FFD) → PR_INTERNET_CPID (0x3FDE) → windows-1252.
    let codepage = |id| {
        int_of(p(id))
            .and_then(|c| u16::try_from(c).ok())
            .and_then(codepage::to_encoding)
    };
    let enc = codepage(0x3FFD)
        .or_else(|| codepage(0x3FDE))
        .unwrap_or(encoding_rs::WINDOWS_1252);
    let txt = |id| nonempty(text_of(p(id), enc));
    let mut m = MessageData {
        class,
        subject: text_of(p(0x0037), enc),
        transport_headers: txt(0x007D),
        sent_rep_name: txt(0x0042),
        sent_rep_addr_type: txt(0x0064),
        sent_rep_email: txt(0x0065),
        sent_rep_smtp: txt(0x5D02),
        sender_name: txt(0x0C1A),
        sender_addr_type: txt(0x0C1E),
        sender_email: txt(0x0C1F),
        sender_smtp: txt(0x5D01),
        submit_time: time_of(p(0x0039)),
        delivery_time: time_of(p(0x0E06)),
        creation_time: time_of(p(0x3007)),
        modification_time: time_of(p(0x3008)),
        message_id: txt(0x1035),
        in_reply_to: txt(0x1042),
        references: txt(0x1039),
        importance: int32_of(p(0x0017)),
        message_flags: int32_of(p(0x0E07)).unwrap_or(0),
        flag_status: int32_of(p(0x1090)),
        last_verb: int32_of(p(0x1081)),
        search_key: bytes_of(p(0x300B)).map(<[u8]>::to_vec),
        plain_body: text_of(p(0x1000), enc),
        rtf_compressed: bytes_of(p(0x1009)).map(<[u8]>::to_vec),
        ..MessageData::default()
    };
    match p(0x1013) {
        Some(PropertyValue::Unicode(u)) => {
            m.html_body = Some(String::from_utf16_lossy(u.buffer()).into_bytes());
        }
        other => {
            m.html_body = bytes_of(other).map(<[u8]>::to_vec);
            m.html_charset = codepage(0x3FDE).map(|e| e.name().to_string());
        }
    }
    if let Some(t) = recipients {
        m.recipients = read_recipients(&t, enc);
    }
    m
}

fn fill_attachment<'a>(
    p: &dyn Fn(u16) -> Option<&'a PropertyValue>,
    method: i32,
    data: AttachData,
) -> Attachment {
    let txt = |id| nonempty(text_of(p(id), encoding_rs::WINDOWS_1252));
    Attachment {
        method,
        long_filename: txt(0x3707),
        short_filename: txt(0x3704),
        display_name: txt(0x3001),
        mime_tag: txt(0x370E),
        content_id: txt(0x3712),
        hidden: bool_of(p(0x7FFE)),
        flags: int32_of(p(0x3714)).unwrap_or(0),
        data,
    }
}

trait Embedded<M> {
    fn embedded(&self) -> Option<Rc<M>>;
}
impl Embedded<UnicodeMessage> for UnicodeAttachment {
    fn embedded(&self) -> Option<Rc<UnicodeMessage>> {
        self.attached_message()
    }
}
impl Embedded<AnsiMessage> for AnsiAttachment {
    /// `pstsmith` 0.1.0 tidak punya `AnsiAttachment::attached_message` (ADR 0001, Unknown).
    fn embedded(&self) -> Option<Rc<AnsiMessage>> {
        None
    }
}

macro_rules! variant {
    ($modname:ident, $File:ty, $Store:ty, $Msg:ty, $Att:ty) => {
        mod $modname {
            use super::*;

            pub(super) fn open_folder(store: &Rc<$Store>, nid: u32) -> io::Result<Rc<dyn Folder>> {
                let eid = store.properties().make_entry_id(NodeId::from(nid))?;
                store.open_folder(&eid)
            }

            fn node(
                store: &Rc<$Store>,
                nid: u32,
                depth: usize,
                seen: &mut HashSet<u32>,
            ) -> FolderNode {
                let mut n = FolderNode {
                    nid,
                    name: String::new(),
                    container_class: None,
                    item_count: 0,
                    children: Vec::new(),
                    error: None,
                };
                if depth > MAX_FOLDER_DEPTH || !seen.insert(nid) {
                    n.error = Some("FolderCycleOrTooDeep".into());
                    return n;
                }
                let f = match open_folder(store, nid) {
                    Ok(f) => f,
                    Err(e) => {
                        n.error = Some(io_error_kind(&e));
                        return n;
                    }
                };
                n.name = f.properties().display_name().unwrap_or_default();
                n.container_class = nonempty(text_of(
                    f.properties().get(0x3613),
                    encoding_rs::WINDOWS_1252,
                ));
                n.item_count = f
                    .contents_table()
                    .map_or(0, |t| t.rows_matrix().count() as u64);
                if let Some(ht) = f.hierarchy_table() {
                    let ids: Vec<u32> = ht.rows_matrix().map(|r| u32::from(r.id())).collect();
                    for id in ids {
                        n.children.push(node(store, id, depth + 1, seen));
                    }
                }
                n
            }

            pub(super) fn folder_tree(store: &Rc<$Store>) -> Result<FolderNode> {
                let root = store
                    .properties()
                    .ipm_sub_tree_entry_id()
                    .map_err(|e| Error::Pst(io_error_kind(&e)))?;
                let mut seen = HashSet::new();
                Ok(node(store, u32::from(root.node_id()), 0, &mut seen))
            }

            pub(super) fn folder_items(store: &Rc<$Store>, nid: u32) -> Result<Vec<u32>> {
                let f = open_folder(store, nid).map_err(|e| Error::Pst(io_error_kind(&e)))?;
                Ok(f.contents_table()
                    .map(|t| t.rows_matrix().map(|r| u32::from(r.id())).collect())
                    .unwrap_or_default())
            }

            fn message(
                store: &Rc<$Store>,
                msg: Rc<$Msg>,
                depth: usize,
                in_scope: &dyn Fn(&str) -> bool,
                accept: &dyn Fn(&MessageData) -> Option<FilterReason>,
            ) -> io::Result<ReadOutcome> {
                let class = msg.properties().message_class().unwrap_or_default();
                if !in_scope(&class) {
                    return Ok(ReadOutcome::OutOfScope(class));
                }
                let p = |id| msg.properties().get(id);
                let mut data = fill_props(&p, msg.recipient_table().cloned(), class);
                if let Some(reason) = accept(&data) {
                    return Ok(ReadOutcome::Filtered(reason));
                }
                let Some(table) = msg.attachment_table() else {
                    return Ok(ReadOutcome::Message(Box::new(data)));
                };
                let rows: Vec<u32> = table.rows_matrix().map(|r| u32::from(r.id())).collect();
                for id in rows {
                    let att = match <$Att>::read(msg.clone(), NodeId::from(id), None) {
                        Ok(a) => a,
                        Err(_) => {
                            data.notes.push("attachment_open_failed");
                            continue;
                        }
                    };
                    let ap = att.properties();
                    let ap_get = |pid| ap.get(pid);
                    let method = ap.attachment_method().unwrap_or(-1);
                    let content = match att.data() {
                        Some(AttachmentData::Binary(b)) => AttachData::Binary(b.buffer().to_vec()),
                        Some(AttachmentData::Message(_)) if depth + 1 >= MAX_DEPTH => {
                            AttachData::Missing("embedded_too_deep")
                        }
                        Some(AttachmentData::Message(_)) => match Embedded::embedded(&*att) {
                            Some(inner) => {
                                match message(store, inner, depth + 1, &|_| true, &|_| None) {
                                    Ok(ReadOutcome::Message(m)) => AttachData::Message(m),
                                    Ok(ReadOutcome::OutOfScope(_) | ReadOutcome::Filtered(_)) => {
                                        AttachData::Missing("embedded_out_of_scope")
                                    }
                                    Err(_) => AttachData::Missing("embedded_read_failed"),
                                }
                            }
                            None => AttachData::Missing("embedded_unsupported_ansi"),
                        },
                        None => match method {
                            2 | 4 | 7 => AttachData::Missing("attachment_by_reference"),
                            _ => AttachData::Missing("attachment_no_data"),
                        },
                    };
                    data.attachments
                        .push(fill_attachment(&ap_get, method, content));
                }
                Ok(ReadOutcome::Message(Box::new(data)))
            }

            pub(super) fn read_message(
                store: &Rc<$Store>,
                nid: u32,
                in_scope: &dyn Fn(&str) -> bool,
                accept: &dyn Fn(&MessageData) -> Option<FilterReason>,
            ) -> io::Result<ReadOutcome> {
                let eid = store.properties().make_entry_id(NodeId::from(nid))?;
                let msg = <$Msg>::read(store.clone(), &eid, None)?;
                message(store, msg, 0, in_scope, accept)
            }

            pub(super) fn read_preview(store: &Rc<$Store>, nid: u32) -> io::Result<PreviewRead> {
                let eid = store.properties().make_entry_id(NodeId::from(nid))?;
                let msg = <$Msg>::read(store.clone(), &eid, None)?;
                let class = msg.properties().message_class().unwrap_or_default();
                let p = |id| msg.properties().get(id);
                let mut data = fill_props(&p, msg.recipient_table().cloned(), class);
                let mut attachments = Vec::new();
                if let Some(table) = msg.attachment_table() {
                    let rows: Vec<u32> = table.rows_matrix().map(|r| u32::from(r.id())).collect();
                    for id in rows {
                        let att = match <$Att>::read(msg.clone(), NodeId::from(id), None) {
                            Ok(a) => a,
                            Err(_) => {
                                // Sama dengan konversi: tidak masuk `.eml` dan tidak memakai nomor.
                                data.notes.push("attachment_open_failed");
                                continue;
                            }
                        };
                        let ap = att.properties();
                        let ap_get = |pid| ap.get(pid);
                        let method = ap.attachment_method().unwrap_or(-1);
                        // Hanya panjang yang dibaca; `data()` meminjam buffer milik pstsmith.
                        let (embedded, skipped, data_len) = match att.data() {
                            Some(AttachmentData::Binary(b)) => {
                                (false, None, Some(b.buffer().len()))
                            }
                            Some(AttachmentData::Message(_)) => (
                                true,
                                match Embedded::embedded(&*att) {
                                    Some(_) => None,
                                    None => Some("embedded_unsupported_ansi"),
                                },
                                None,
                            ),
                            None => (
                                false,
                                Some(match method {
                                    2 | 4 | 7 => "attachment_by_reference",
                                    _ => "attachment_no_data",
                                }),
                                None,
                            ),
                        };
                        // Panjang data bila ada (sama dengan ukuran berkas hasil ekspor);
                        // `PR_ATTACH_SIZE` (0x0E20) memuat overhead objek lampiran sehingga lebih
                        // besar, dan hanya dipakai untuk pesan tersemat atau data yang tidak ada.
                        let size = data_len
                            .map(|n| n as u64)
                            .or_else(|| int_of(ap.get(0x0E20)).and_then(|v| u64::try_from(v).ok()));
                        attachments.push(PreviewAttachment {
                            meta: fill_attachment(&ap_get, method, AttachData::Missing("preview")),
                            size,
                            embedded,
                            skipped,
                            // Lampiran yang gagal dibuka tidak memakai nomor, seperti di konversi.
                            index: attachments.len() + 1,
                        });
                    }
                }
                Ok(PreviewRead {
                    message: data,
                    attachments,
                })
            }
        }
    };
}

variant!(
    uni,
    UnicodePstFile,
    UnicodeStore,
    UnicodeMessage,
    UnicodeAttachment
);
variant!(ansi, AnsiPstFile, AnsiStore, AnsiMessage, AnsiAttachment);
