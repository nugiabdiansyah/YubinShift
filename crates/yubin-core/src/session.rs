//! `PstSession`: handle `Send + Sync` ke satu PST yang dibuka. Tipe `pstsmith` memakai `Rc` dan
//! bukan `Send` (ADR 0001, syarat 6), sedangkan UI memanggil dari thread pool. Satu thread
//! pekerja memegang `PstReader` (beserta pohon folder dan rencana `layout::plan` yang dibaca
//! sekali saat dibuka); handle hanya memegang `Sender` permintaan, dan setiap permintaan
//! membawa `Sender` balasannya sendiri.
//!
//! - Permintaan dilayani berurutan: tidak ada baca paralel dalam satu PST (satu file handle,
//!   kode sederhana).
//! - Setiap permintaan berjalan di `catch_unwind`. Setelah panic, reader dibuka ulang (syarat
//!   3 dan 6: panic bisa meracuni `Mutex` internal parser) dan permintaan itu mengembalikan
//!   `Error::Panicked`.
//! - `close()` mengirim perintah berhenti lalu `join`; `Drop` melakukan hal yang sama tanpa
//!   panic. Permintaan setelah ditutup mengembalikan `Error::SessionClosed`, tidak menggantung.
//! - `convert_pst` dan `inspect_pst` tetap fungsi bebas; konversi tidak lewat session.

use crate::error::{Error, Result, io_error_kind};
use crate::inspect::{InspectReport, build_report};
use crate::layout::{self, PlannedFolder};
use crate::preview::{self, MessagePage, MessagePreview};
use crate::pst::{FolderNode, PstReader, is_folder_nid, is_message_nid};
use std::{
    collections::HashSet,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, JoinHandle},
};

/// Batas `limit` untuk `list_messages`.
pub const MAX_LIST_LIMIT: u32 = 1000;

type Reply<T> = Sender<Result<T>>;

enum Request {
    Inspect(Reply<InspectReport>),
    List {
        folder_id: u32,
        offset: u64,
        limit: u32,
        reply: Reply<MessagePage>,
    },
    Preview {
        message_id: u32,
        reply: Reply<MessagePreview>,
    },
    #[cfg(test)]
    InjectPanic(Reply<()>),
    #[cfg(test)]
    Reopens(Sender<u32>),
    Close,
}

pub struct PstSession {
    tx: Sender<Request>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// Keadaan di thread pekerja. `reader` kosong hanya bila pembukaan ulang setelah panic gagal;
/// permintaan berikutnya mencoba membuka lagi.
struct State {
    path: PathBuf,
    size: u64,
    reader: Option<PstReader>,
    tree: FolderNode,
    plan: Vec<PlannedFolder>,
    /// Semua NID folder (tanpa akar) di pohon.
    folder_ids: HashSet<u32>,
    reopens: u32,
}

fn collect_ids(n: &FolderNode, out: &mut HashSet<u32>) {
    for c in &n.children {
        out.insert(c.nid);
        collect_ids(c, out);
    }
}

impl State {
    fn open(path: &Path) -> Result<Self> {
        let size = std::fs::metadata(path)
            .map_err(|source| Error::Open {
                path: path.to_path_buf(),
                source,
            })?
            .len();
        let reader = PstReader::open(path)?;
        let tree = reader.folder_tree()?;
        let plan = layout::plan(&tree, reader.info().wastebasket_nid);
        let mut folder_ids = HashSet::new();
        collect_ids(&tree, &mut folder_ids);
        Ok(Self {
            path: path.to_path_buf(),
            size,
            reader: Some(reader),
            tree,
            plan,
            folder_ids,
            reopens: 0,
        })
    }

    fn reader(&mut self) -> Result<&PstReader> {
        if self.reader.is_none() {
            self.reader = Some(PstReader::open(&self.path)?);
            self.reopens += 1;
        }
        self.reader
            .as_ref()
            .ok_or_else(|| Error::Internal("reader tidak tersedia".into()))
    }

    fn inspect(&mut self) -> Result<InspectReport> {
        self.reader()?;
        let reader = self
            .reader
            .as_ref()
            .ok_or_else(|| Error::Internal("reader tidak tersedia".into()))?;
        Ok(build_report(
            &self.path, self.size, reader, &self.tree, &self.plan,
        ))
    }

    fn list(&mut self, folder_id: u32, offset: u64, limit: u32) -> Result<MessagePage> {
        if limit > MAX_LIST_LIMIT {
            return Err(Error::InvalidRequest("limit melebihi 1000"));
        }
        if !is_folder_nid(folder_id) || !self.folder_ids.contains(&folder_id) {
            return Err(Error::UnknownFolder(folder_id));
        }
        let page = self
            .reader()?
            .contents_page(folder_id, offset, limit)
            .map_err(|e| Error::Item(io_error_kind(&e)))?;
        Ok(preview::page(offset, page))
    }

    fn preview(&mut self, message_id: u32) -> Result<MessagePreview> {
        if !is_message_nid(message_id) {
            return Err(Error::UnknownMessage(message_id));
        }
        let read = self
            .reader()?
            .read_preview(message_id)
            .map_err(|e| Error::Item(io_error_kind(&e)))?;
        Ok(preview::build_preview(message_id, read))
    }

    /// Setelah panic: buang reader lama dan buka ulang. Pohon dan rencana tetap berlaku
    /// (NID stabil).
    fn recover(&mut self) {
        self.reader = None;
        let path = self.path.clone();
        if let Ok(Ok(r)) = catch_unwind(|| PstReader::open(&path)) {
            self.reader = Some(r);
            self.reopens += 1;
        }
    }
}

/// Menjalankan satu permintaan; panic menjadi `Error::Panicked` dan reader dibuka ulang.
fn guarded<T>(state: &mut State, f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(|| f(state))) {
        Ok(r) => r,
        Err(_) => {
            state.recover();
            Err(Error::Panicked)
        }
    }
}

fn worker(path: PathBuf, rx: Receiver<Request>, ready: Sender<Result<()>>) {
    let mut state = match catch_unwind(|| State::open(&path)) {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            let _ = ready.send(Err(e));
            return;
        }
        Err(_) => {
            let _ = ready.send(Err(Error::Panicked));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Ok(req) = rx.recv() {
        match req {
            Request::Close => break,
            Request::Inspect(reply) => {
                let _ = reply.send(guarded(&mut state, State::inspect));
            }
            Request::List {
                folder_id,
                offset,
                limit,
                reply,
            } => {
                let _ = reply.send(guarded(&mut state, |s| s.list(folder_id, offset, limit)));
            }
            Request::Preview { message_id, reply } => {
                let _ = reply.send(guarded(&mut state, |s| s.preview(message_id)));
            }
            #[cfg(test)]
            Request::InjectPanic(reply) => {
                let _ = reply.send(guarded(&mut state, |_| -> Result<()> {
                    panic!("panic yang disuntikkan tes")
                }));
            }
            #[cfg(test)]
            Request::Reopens(reply) => {
                let _ = reply.send(state.reopens);
            }
        }
    }
}

impl PstSession {
    /// Membuka PST di thread pekerja baru dan membaca pohon folder sekali.
    pub fn open(path: &Path) -> Result<Self> {
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = channel();
        let p = path.to_path_buf();
        let handle = thread::Builder::new()
            .name("yubin-pst-session".into())
            .spawn(move || worker(p, rx, ready_tx))
            .map_err(|e| Error::Internal(io_error_kind(&e)))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                tx,
                worker: Mutex::new(Some(handle)),
            }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = handle.join();
                Err(Error::Panicked)
            }
        }
    }

    fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Request) -> Result<T> {
        let (reply_tx, reply_rx) = channel();
        self.tx
            .send(make(reply_tx))
            .map_err(|_| Error::SessionClosed)?;
        // Bila pekerja berhenti sebelum membalas, `Sender` balasan ikut jatuh dan `recv`
        // gagal: tidak ada hang.
        reply_rx.recv().map_err(|_| Error::SessionClosed)?
    }

    /// Pohon folder dengan jumlah item, `id`, dan `zimbra_path` (dibaca saat dibuka).
    pub fn inspect(&self) -> Result<InspectReport> {
        self.call(Request::Inspect)
    }

    /// Halaman ringkasan pesan folder `folder_id` (`offset..offset+limit`), dari kolom
    /// contents table tanpa membuka pesan. `limit` paling banyak [`MAX_LIST_LIMIT`].
    pub fn list_messages(&self, folder_id: u32, offset: u64, limit: u32) -> Result<MessagePage> {
        self.call(|reply| Request::List {
            folder_id,
            offset,
            limit,
            reply,
        })
    }

    /// Header, body, dan metadata lampiran satu pesan. Pesan yang gagal dibaca menghasilkan
    /// error untuk pesan itu saja; sesi tetap bisa dipakai.
    pub fn message_preview(&self, message_id: u32) -> Result<MessagePreview> {
        self.call(|reply| Request::Preview { message_id, reply })
    }

    /// Menutup sesi: menghentikan thread pekerja dan menunggunya. Aman dipanggil berulang.
    pub fn close(&self) {
        let _ = self.tx.send(Request::Close);
        let handle = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(h) = handle {
            let _ = h.join();
        }
    }
}

impl Drop for PstSession {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
impl PstSession {
    pub(crate) fn inject_panic(&self) -> Result<()> {
        self.call(Request::InjectPanic)
    }

    pub(crate) fn reopens(&self) -> Result<u32> {
        let (tx, rx) = channel();
        self.tx
            .send(Request::Reopens(tx))
            .map_err(|_| Error::SessionClosed)?;
        rx.recv().map_err(|_| Error::SessionClosed)
    }
}

#[cfg(test)]
#[path = "../../../tests/fixtures/synthetic.rs"]
mod synthetic;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use super::synthetic;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn handle_is_send_and_sync() {
        assert_send_sync::<PstSession>();
    }

    fn open_fixture() -> (tempfile::TempDir, PstSession) {
        let d = tempfile::tempdir().expect("tmp");
        let p = d.path().join("f.pst");
        synthetic::build(&p).expect("fixture");
        let s = PstSession::open(&p).expect("open");
        (d, s)
    }

    fn inbox_id(s: &PstSession) -> u32 {
        let r = s.inspect().expect("inspect");
        r.folders
            .iter()
            .find(|f| f.name == "Inbox")
            .expect("inbox")
            .id
    }

    #[test]
    fn serves_requests_from_many_threads_at_once() {
        let (_d, s) = open_fixture();
        let s = Arc::new(s);
        let inbox = inbox_id(&s);
        let first = s.list_messages(inbox, 0, 100).expect("list");
        assert_eq!(first.total, 9);
        let ids: Vec<u32> = first.items.iter().map(|m| m.id).collect();
        let handles: Vec<_> = (0..6)
            .map(|t| {
                let s = Arc::clone(&s);
                let ids = ids.clone();
                thread::spawn(move || {
                    for i in 0..20 {
                        match (t + i) % 3 {
                            0 => assert_eq!(s.inspect().expect("inspect").total_items, 18),
                            1 => assert_eq!(s.list_messages(inbox, 0, 100).expect("list").total, 9),
                            _ => {
                                let id = ids[(t + i) % ids.len()];
                                assert_eq!(s.message_preview(id).expect("preview").id, id);
                            }
                        }
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("thread tes");
        }
    }

    #[test]
    fn panic_in_a_request_reopens_the_reader_and_the_session_keeps_working() {
        let (_d, s) = open_fixture();
        let inbox = inbox_id(&s);
        assert_eq!(s.reopens().expect("reopens"), 0);
        assert!(matches!(s.inject_panic(), Err(Error::Panicked)));
        assert_eq!(s.reopens().expect("reopens"), 1, "reader dibuka ulang");
        assert_eq!(s.list_messages(inbox, 0, 5).expect("list").items.len(), 5);
        assert!(matches!(s.inject_panic(), Err(Error::Panicked)));
        assert_eq!(s.inspect().expect("inspect").total_items, 18);
        assert_eq!(s.reopens().expect("reopens"), 2);
    }

    #[test]
    fn requests_after_close_fail_instead_of_hanging_and_close_is_idempotent() {
        let (_d, s) = open_fixture();
        s.close();
        s.close();
        assert!(matches!(s.inspect(), Err(Error::SessionClosed)));
        assert!(matches!(
            s.list_messages(1, 0, 1),
            Err(Error::SessionClosed)
        ));
        assert!(matches!(s.message_preview(1), Err(Error::SessionClosed)));
    }

    #[test]
    fn drop_joins_the_worker_without_panicking() {
        let (_d, s) = open_fixture();
        let _ = s.inspect().expect("inspect");
        drop(s);
    }

    #[test]
    fn open_reports_errors_without_leaving_a_thread() {
        let d = tempfile::tempdir().expect("tmp");
        let p = d.path().join("bukan.pst");
        std::fs::write(&p, vec![1u8; 2048]).expect("w");
        assert!(matches!(PstSession::open(&p), Err(Error::NotPst { .. })));
        assert!(matches!(
            PstSession::open(&d.path().join("tidak-ada.pst")),
            Err(Error::Open { .. })
        ));
    }

    #[test]
    fn rejects_bad_ids_and_limits() {
        let (_d, s) = open_fixture();
        let inbox = inbox_id(&s);
        assert!(matches!(
            s.list_messages(999_999, 0, 10),
            Err(Error::UnknownFolder(999_999))
        ));
        // NID pesan bukan folder.
        let msg = s.list_messages(inbox, 0, 1).expect("list").items[0].id;
        assert!(matches!(
            s.list_messages(msg, 0, 10),
            Err(Error::UnknownFolder(_))
        ));
        assert!(matches!(
            s.message_preview(inbox),
            Err(Error::UnknownMessage(_))
        ));
        assert!(matches!(
            s.list_messages(inbox, 0, MAX_LIST_LIMIT + 1),
            Err(Error::InvalidRequest(_))
        ));
        assert_eq!(
            s.list_messages(inbox, 0, MAX_LIST_LIMIT)
                .expect("max")
                .total,
            9
        );
        assert_eq!(
            s.list_messages(inbox, 100, 10)
                .expect("lewat akhir")
                .items
                .len(),
            0
        );
        // Pesan dengan nomor valid tetapi tidak ada: error per item, sesi tetap hidup.
        let bogus = (msg & 0x1F) | (0x007F_FFFF << 5);
        assert!(matches!(s.message_preview(bogus), Err(Error::Item(_))));
        assert_eq!(s.inspect().expect("inspect").total_items, 18);
    }
}
