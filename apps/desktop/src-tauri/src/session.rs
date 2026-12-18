//! Sesi Preview: paling banyak satu `PstSession` terbuka. Pada `session_closed`, sesi dibuka ulang
//! sekali dan permintaan diulang; gagal lagi → kode `session_closed` (§4.3).

use crate::error::UiError;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};
use yubin_core::{Error, InspectReport, PstSession};

struct Active {
    path: PathBuf,
    session: Arc<PstSession>,
}

#[derive(Clone, Default)]
pub struct SessionSlot {
    active: Arc<Mutex<Option<Active>>>,
    /// Membuka sesi satu per satu, supaya tidak pernah ada dua sesi hidup bersamaan.
    open_lock: Arc<Mutex<()>>,
}

impl SessionSlot {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Active>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Menutup sesi lama lalu membuka `path`; mengembalikan pohon folder.
    pub fn open(&self, path: PathBuf) -> Result<InspectReport, UiError> {
        let _serial = self
            .open_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.close();
        let session = Arc::new(PstSession::open(&path)?);
        let report = session.inspect();
        match report {
            Ok(r) => {
                *self.slot() = Some(Active { path, session });
                Ok(r)
            }
            Err(e) => {
                session.close();
                Err(e.into())
            }
        }
    }

    pub fn close(&self) {
        let old = self.slot().take();
        if let Some(a) = old {
            a.session.close();
        }
    }

    fn current(&self) -> Option<(PathBuf, Arc<PstSession>)> {
        self.slot()
            .as_ref()
            .map(|a| (a.path.clone(), a.session.clone()))
    }

    /// Menjalankan `f` pada sesi aktif. Tanpa sesi → `session_closed`.
    pub fn call<T>(&self, f: impl Fn(&PstSession) -> Result<T, Error>) -> Result<T, UiError> {
        let (path, session) = self
            .current()
            .ok_or_else(|| UiError::new("session_closed"))?;
        self.call_on(path, session, f)
    }

    /// `call` untuk sesi `session` (PST `path`) yang sudah diambil dari slot. Dipisah supaya tes bisa
    /// menjalankannya dengan sesi yang sudah usang.
    fn call_on<T>(
        &self,
        path: PathBuf,
        session: Arc<PstSession>,
        f: impl Fn(&PstSession) -> Result<T, Error>,
    ) -> Result<T, UiError> {
        match f(&session) {
            Err(Error::SessionClosed) => {}
            other => return other.map_err(Into::into),
        }
        // Pekerja berhenti: buka ulang sekali, lalu ulangi permintaan.
        let _serial = self
            .open_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let session = {
            let mut slot = self.slot();
            match slot.as_ref() {
                // Sesi sudah diganti. Dipakai ulang hanya bila untuk PST yang sama (dibuka ulang oleh
                // permintaan lain). PST lain (`session_open` baru): ID folder/pesan permintaan ini
                // milik PST sebelumnya, jadi `f` tidak boleh dijalankan di sana.
                Some(a) if !Arc::ptr_eq(&a.session, &session) => {
                    if a.path == path {
                        a.session.clone()
                    } else {
                        return Err(UiError::new("session_closed"));
                    }
                }
                // Sesi lama sudah ditutup `session_close`: jangan dihidupkan lagi.
                None => return Err(UiError::new("session_closed")),
                Some(_) => {
                    let fresh =
                        PstSession::open(&path).map_err(|_| UiError::new("session_closed"))?;
                    let fresh = Arc::new(fresh);
                    *slot = Some(Active {
                        path,
                        session: fresh.clone(),
                    });
                    fresh
                }
            }
        };
        f(&session).map_err(|e| match e {
            Error::SessionClosed => UiError::new("session_closed"),
            other => other.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::synthetic;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let pst = dir.path().join("fixture.pst");
        synthetic::build(&pst).unwrap();
        (dir, pst)
    }

    fn inbox(r: &InspectReport) -> u32 {
        r.folders
            .iter()
            .flat_map(|f| std::iter::once(f).chain(f.children.iter()))
            .find(|f| f.zimbra_path.as_deref() == Some("Inbox"))
            .map(|f| f.id)
            .expect("Inbox")
    }

    #[test]
    fn no_session_is_session_closed() {
        let s = SessionSlot::default();
        let e = s.call(|x| x.list_messages(1, 0, 10)).unwrap_err();
        assert_eq!(e.code, "session_closed");
    }

    #[test]
    fn open_list_preview_close() {
        let (_d, pst) = fixture();
        let s = SessionSlot::default();
        let report = s.open(pst).unwrap();
        let id = inbox(&report);
        let page = s.call(|x| x.list_messages(id, 0, 5)).unwrap();
        assert!(page.total > 0 && !page.items.is_empty());
        let m = page.items[0].id;
        let p = s.call(|x| x.message_preview(m)).unwrap();
        assert_eq!(p.id, m);
        s.close();
        assert_eq!(
            s.call(|x| x.list_messages(id, 0, 5)).unwrap_err().code,
            "session_closed"
        );
    }

    #[test]
    fn open_replaces_the_previous_session() {
        let (_d, pst) = fixture();
        let s = SessionSlot::default();
        s.open(pst.clone()).unwrap();
        let first = s.current().unwrap().1;
        s.open(pst).unwrap();
        let second = s.current().unwrap().1;
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(
            first.inspect().unwrap_err().code(),
            "session_closed",
            "sesi lama sudah ditutup"
        );
    }

    #[test]
    fn closed_worker_is_reopened_once_and_the_request_repeated() {
        let (_d, pst) = fixture();
        let s = SessionSlot::default();
        let report = s.open(pst).unwrap();
        let id = inbox(&report);
        // Pekerja berhenti di luar pengetahuan slot.
        s.current().unwrap().1.close();
        let page = s.call(|x| x.list_messages(id, 0, 5)).unwrap();
        assert!(page.total > 0);
    }

    #[test]
    fn stale_request_never_runs_on_another_pst() {
        let (_d, pst_a) = fixture();
        let dir_b = tempfile::tempdir().unwrap();
        let pst_b = dir_b.path().join("lain.pst");
        synthetic::build(&pst_b).unwrap(); // ID folder standar sama dengan PST A
        let s = SessionSlot::default();
        let report = s.open(pst_a.clone()).unwrap();
        let id = inbox(&report);
        let (path_a, session_a) = s.current().unwrap();
        // Permintaan untuk A sudah mengambil sesinya, lalu `session_open(B)` menutup A dan membuka B.
        s.open(pst_b).unwrap();
        let runs_on_b = std::cell::Cell::new(0);
        let r = s.call_on(path_a, session_a, |x| {
            let r = x.list_messages(id, 0, 5);
            if r.is_ok() {
                runs_on_b.set(runs_on_b.get() + 1);
            }
            r
        });
        assert_eq!(r.unwrap_err().code, "session_closed");
        assert_eq!(runs_on_b.get(), 0, "tidak ada data dari B");
        // Sesi B tetap utuh dan bisa dipakai.
        assert!(s.call(|x| x.list_messages(id, 0, 5)).unwrap().total > 0);
    }

    #[test]
    fn stale_request_reuses_a_reopened_session_of_the_same_pst() {
        let (_d, pst) = fixture();
        let s = SessionSlot::default();
        let report = s.open(pst).unwrap();
        let id = inbox(&report);
        let (path, stale) = s.current().unwrap();
        stale.close();
        // Permintaan lain sudah membuka ulang PST yang sama.
        assert!(s.call(|x| x.list_messages(id, 0, 5)).is_ok());
        let page = s
            .call_on(path, stale, |x| x.list_messages(id, 0, 5))
            .unwrap();
        assert!(page.total > 0);
    }

    #[test]
    fn reopen_failure_is_session_closed() {
        let (d, pst) = fixture();
        let s = SessionSlot::default();
        let report = s.open(pst.clone()).unwrap();
        let id = inbox(&report);
        s.current().unwrap().1.close();
        std::fs::remove_file(&pst).unwrap();
        let e = s.call(|x| x.list_messages(id, 0, 5)).unwrap_err();
        assert_eq!(e.code, "session_closed");
        drop(d);
    }

    #[test]
    fn open_failure_keeps_no_session() {
        let s = SessionSlot::default();
        let e = s.open(PathBuf::from("/tidak/ada.pst")).unwrap_err();
        assert_eq!(e.code, "open");
        assert!(s.current().is_none());
    }
}
