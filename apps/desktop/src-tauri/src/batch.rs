//! Batch konversi (K4): berurutan per PST di satu thread pekerja, error `write`/`storage_full`
//! menghentikan batch, batal diminta tidak memulai PST berikutnya. Logika murni (tanpa Tauri)
//! supaya bisa diuji.

use crate::dto::{BatchOutcome, ConvertEvent, ConvertJob, ProgressEvent, PstOutcome};
use crate::error::UiError;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use yubin_core::{ConvertOptions, Error, JobReport, Progress};

/// Selang minimum antar-event `items` (event terakhir `done == total` selalu dikirim).
const ITEMS_INTERVAL: Duration = Duration::from_millis(100);

/// Status batch yang dibaca command dan handler `CloseRequested`.
#[derive(Clone, Default)]
pub struct BatchControl {
    inner: Arc<Mutex<BatchState>>,
}

#[derive(Default)]
struct BatchState {
    running: bool,
    cancel: Arc<AtomicBool>,
    quit_when_done: bool,
}

/// Hasil `quit_after_cancel`.
#[derive(Debug, PartialEq, Eq)]
pub enum QuitDecision {
    /// Tidak ada batch: keluar sekarang.
    ExitNow,
    /// Batch berjalan: batal sudah diminta, keluar setelah `convert_pst` kembali.
    AfterBatch,
}

impl BatchControl {
    fn lock(&self) -> std::sync::MutexGuard<'_, BatchState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Menandai batch mulai; ditolak (`batch_running`) bila sudah ada. Mengembalikan flag batal baru.
    pub fn begin(&self) -> Result<Arc<AtomicBool>, UiError> {
        let mut s = self.lock();
        if s.running {
            return Err(UiError::new("batch_running"));
        }
        s.running = true;
        s.quit_when_done = false;
        s.cancel = Arc::new(AtomicBool::new(false));
        Ok(s.cancel.clone())
    }

    pub fn is_running(&self) -> bool {
        self.lock().running
    }

    /// `convert_cancel`: tanpa batch berjalan tidak melakukan apa-apa.
    pub fn cancel(&self) {
        let s = self.lock();
        if s.running {
            s.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn quit_after_cancel(&self) -> QuitDecision {
        let mut s = self.lock();
        if !s.running {
            return QuitDecision::ExitNow;
        }
        s.cancel.store(true, Ordering::SeqCst);
        s.quit_when_done = true;
        QuitDecision::AfterBatch
    }

    /// Dipanggil thread pekerja saat selesai. `true` bila aplikasi harus keluar.
    pub fn finish(&self) -> bool {
        let mut s = self.lock();
        s.running = false;
        s.quit_when_done
    }
}

/// Meneruskan `Progress` core sebagai `ProgressEvent`, dengan `items` dibatasi lajunya.
struct Forwarder<'a> {
    index: u32,
    emit: &'a mut dyn FnMut(ConvertEvent),
    last_items: Option<Instant>,
}

impl Forwarder<'_> {
    fn send(&mut self, progress: ProgressEvent) {
        (self.emit)(ConvertEvent::Progress {
            index: self.index,
            progress,
        });
    }

    fn on_progress(&mut self, p: &Progress) {
        match p {
            Progress::Started { total_items, .. } => {
                self.last_items = None;
                self.send(ProgressEvent::Started {
                    total_items: *total_items,
                });
            }
            Progress::Folder { path } => self.send(ProgressEvent::Folder {
                path: (*path).to_string(),
            }),
            Progress::Items { done, total } => {
                let due = self
                    .last_items
                    .is_none_or(|t| t.elapsed() >= ITEMS_INTERVAL || done >= total);
                if due {
                    self.last_items = Some(Instant::now());
                    self.send(ProgressEvent::Items {
                        done: *done,
                        total: *total,
                    });
                }
            }
            Progress::Finished { written, failed } => self.send(ProgressEvent::Finished {
                written: *written,
                failed: *failed,
            }),
        }
    }
}

fn is_write_stop(code: &str) -> bool {
    matches!(code, "write" | "storage_full")
}

/// Menjalankan seluruh `jobs`; `convert` melakukan satu PST (di produksi `yubin_core::convert_pst`).
/// Setiap PST mendapat tepat satu `PstResult`, lalu satu `BatchEnd` terakhir.
pub fn run_batch<C>(
    jobs: &[ConvertJob],
    cancel: &AtomicBool,
    mut convert: C,
    emit: &mut dyn FnMut(ConvertEvent),
) -> BatchOutcome
where
    C: FnMut(&ConvertJob, &mut dyn FnMut(&Progress)) -> Result<JobReport, Error>,
{
    let mut stopped: Option<String> = None;
    let mut unfinished = false; // ada PST yang dibatalkan atau tidak dimulai karena batal
    for (i, job) in jobs.iter().enumerate() {
        let index = u32::try_from(i).unwrap_or(u32::MAX);
        if stopped.is_some() || cancel.load(Ordering::SeqCst) {
            if stopped.is_none() {
                unfinished = true;
            }
            emit(ConvertEvent::PstResult {
                index,
                result: PstOutcome::NotStarted,
            });
            continue;
        }
        let result = {
            let mut fwd = Forwarder {
                index,
                emit: &mut *emit,
                last_items: None,
            };
            // Panic di luar `catch_unwind` per item milik core tidak boleh membekukan batch.
            catch_unwind(AssertUnwindSafe(|| {
                convert(job, &mut |p| fwd.on_progress(p))
            }))
            .unwrap_or(Err(Error::Panicked))
        };
        let outcome = match result {
            Ok(report) => PstOutcome::Ok {
                report: Box::new(report),
            },
            Err(Error::Cancelled(report)) => {
                unfinished = true;
                PstOutcome::Cancelled { report }
            }
            Err(e) => {
                let code = e.code();
                if is_write_stop(code) {
                    stopped = Some(code.to_string());
                }
                PstOutcome::Failed {
                    code: code.to_string(),
                }
            }
        };
        emit(ConvertEvent::PstResult {
            index,
            result: outcome,
        });
    }
    let end = match stopped {
        Some(code) => BatchOutcome::Stopped { code },
        None if unfinished => BatchOutcome::Cancelled,
        None => BatchOutcome::Completed,
    };
    emit(ConvertEvent::BatchEnd {
        result: end.clone(),
    });
    end
}

/// Batch sungguhan: `yubin_core::convert_pst` per PST dengan filter dan stem masing-masing.
pub fn run_convert(
    jobs: &[ConvertJob],
    out_dir: &Path,
    meta: bool,
    overwrite: bool,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(ConvertEvent),
) -> BatchOutcome {
    run_batch(
        jobs,
        cancel,
        |job, on_progress| {
            let path = Path::new(&job.path);
            // Stem bawaan (`output_stem(path)`) tidak melewati validasi `output_stem` core, sama
            // seperti CLI; hanya stem bersufiks dari `plan_outputs` yang dikirim eksplisit.
            let explicit = job.stem != yubin_core::output_stem(path);
            let opts = ConvertOptions {
                meta,
                overwrite,
                filter: job.filter.clone(),
                output_stem: explicit.then(|| job.stem.clone()),
            };
            yubin_core::convert_pst(path, out_dir, &opts, on_progress, cancel)
        },
        emit,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use yubin_core::log::JobStatus;

    fn job(name: &str) -> ConvertJob {
        ConvertJob {
            path: format!("/x/{name}.pst"),
            stem: name.into(),
            filter: yubin_core::Filter::default(),
        }
    }

    fn report(status: JobStatus) -> JobReport {
        JobReport {
            app_version: "0".into(),
            source_name: "x.pst".into(),
            source_bytes: 0,
            output_name: "x.tgz".into(),
            format: "unicode".into(),
            password_protected: false,
            meta: true,
            filter: None,
            status,
            duration_ms: 0,
            folders: Vec::new(),
            empty_folder_metas: 0,
            skipped_folders: Vec::new(),
            failures: Vec::new(),
            failures_truncated: 0,
            log_written: false,
        }
    }

    fn write_err(kind: io::ErrorKind) -> Error {
        Error::Write {
            path: "x".into(),
            source: io::Error::from(kind),
        }
    }

    /// Hasil per PST sebagai teks pendek, dan outcome batch.
    fn run(
        n: usize,
        cancel: &AtomicBool,
        mut f: impl FnMut(usize) -> Result<JobReport, Error>,
    ) -> (Vec<String>, BatchOutcome, Vec<ConvertEvent>) {
        let jobs: Vec<ConvertJob> = (0..n).map(|i| job(&format!("p{i}"))).collect();
        let mut events = Vec::new();
        let mut i = 0usize;
        let out = run_batch(
            &jobs,
            cancel,
            |_, _| {
                let k = i;
                i += 1;
                f(k)
            },
            &mut |e| events.push(e),
        );
        let results = events
            .iter()
            .filter_map(|e| match e {
                ConvertEvent::PstResult { result, .. } => Some(match result {
                    PstOutcome::Ok { .. } => "ok".to_string(),
                    PstOutcome::Cancelled { .. } => "cancelled".to_string(),
                    PstOutcome::Failed { code } => format!("failed:{code}"),
                    PstOutcome::NotStarted => "not_started".to_string(),
                }),
                _ => None,
            })
            .collect();
        (results, out, events)
    }

    #[test]
    fn all_ok_completes() {
        let (r, out, ev) = run(3, &AtomicBool::new(false), |_| {
            Ok(report(JobStatus::Completed))
        });
        assert_eq!(r, ["ok", "ok", "ok"]);
        assert_eq!(out, BatchOutcome::Completed);
        assert!(matches!(ev.last(), Some(ConvertEvent::BatchEnd { .. })));
    }

    #[test]
    fn per_pst_error_continues() {
        let (r, out, _) = run(3, &AtomicBool::new(false), |i| match i {
            1 => Err(Error::NotPst {
                path: "x".into(),
                reason: "r",
            }),
            _ => Ok(report(JobStatus::Completed)),
        });
        assert_eq!(r, ["ok", "failed:not_pst", "ok"]);
        assert_eq!(out, BatchOutcome::Completed);
    }

    #[test]
    fn output_exists_and_panicked_continue() {
        let (r, out, _) = run(3, &AtomicBool::new(false), |i| match i {
            0 => Err(Error::OutputExists("x".into())),
            1 => Err(Error::Panicked),
            _ => Ok(report(JobStatus::Completed)),
        });
        assert_eq!(r, ["failed:output_exists", "failed:panicked", "ok"]);
        assert_eq!(out, BatchOutcome::Completed);
    }

    #[test]
    fn write_error_stops_the_batch() {
        let (r, out, _) = run(4, &AtomicBool::new(false), |i| match i {
            0 => Ok(report(JobStatus::Completed)),
            _ => Err(write_err(io::ErrorKind::PermissionDenied)),
        });
        assert_eq!(r, ["ok", "failed:write", "not_started", "not_started"]);
        assert_eq!(
            out,
            BatchOutcome::Stopped {
                code: "write".into()
            }
        );
    }

    #[test]
    fn storage_full_stops_with_its_code() {
        let (r, out, _) = run(3, &AtomicBool::new(false), |_| {
            Err(write_err(io::ErrorKind::StorageFull))
        });
        assert_eq!(r, ["failed:storage_full", "not_started", "not_started"]);
        assert_eq!(
            out,
            BatchOutcome::Stopped {
                code: "storage_full".into()
            }
        );
    }

    #[test]
    fn cancel_during_a_pst_returning_cancelled() {
        let cancel = AtomicBool::new(false);
        let (r, out, _) = run(3, &cancel, |i| {
            if i == 1 {
                cancel.store(true, Ordering::SeqCst);
                Err(Error::Cancelled(Box::new(report(JobStatus::Cancelled))))
            } else {
                Ok(report(JobStatus::Completed))
            }
        });
        assert_eq!(r, ["ok", "cancelled", "not_started"]);
        assert_eq!(out, BatchOutcome::Cancelled);
    }

    #[test]
    fn cancel_requested_but_running_pst_returns_ok_keeps_its_status() {
        // Permintaan datang setelah item terakhir: `convert_pst` tetap `Ok`; PST berikutnya tidak dimulai.
        let cancel = AtomicBool::new(false);
        let (r, out, _) = run(3, &cancel, |i| {
            if i == 0 {
                cancel.store(true, Ordering::SeqCst);
            }
            Ok(report(JobStatus::Completed))
        });
        assert_eq!(r, ["ok", "not_started", "not_started"]);
        assert_eq!(out, BatchOutcome::Cancelled);
    }

    #[test]
    fn cancel_on_the_last_pst_that_still_succeeds_is_completed() {
        let cancel = AtomicBool::new(false);
        let (r, out, _) = run(2, &cancel, |i| {
            if i == 1 {
                cancel.store(true, Ordering::SeqCst);
            }
            Ok(report(JobStatus::Completed))
        });
        assert_eq!(r, ["ok", "ok"]);
        assert_eq!(out, BatchOutcome::Completed);
    }

    #[test]
    fn cancel_before_start_marks_everything_not_started() {
        let (r, out, _) = run(2, &AtomicBool::new(true), |_| unreachable!());
        assert_eq!(r, ["not_started", "not_started"]);
        assert_eq!(out, BatchOutcome::Cancelled);
    }

    #[test]
    fn panic_in_convert_becomes_a_failed_pst() {
        let (r, out, _) = run(2, &AtomicBool::new(false), |i| {
            if i == 0 {
                panic!("rahasia alice@example.test");
            }
            Ok(report(JobStatus::Completed))
        });
        assert_eq!(r, ["failed:panicked", "ok"]);
        assert_eq!(out, BatchOutcome::Completed);
    }

    #[test]
    fn items_events_are_throttled_but_the_last_one_is_sent() {
        let jobs = [job("p0")];
        let mut events = Vec::new();
        run_batch(
            &jobs,
            &AtomicBool::new(false),
            |_, cb| {
                cb(&Progress::Started {
                    source: "p0.pst",
                    total_items: 1000,
                });
                cb(&Progress::Folder { path: "Inbox" });
                for done in 1..=1000 {
                    cb(&Progress::Items { done, total: 1000 });
                }
                cb(&Progress::Finished {
                    written: 1000,
                    failed: 0,
                });
                Ok(report(JobStatus::Completed))
            },
            &mut |e| events.push(e),
        );
        let items: Vec<(u64, u64)> = events
            .iter()
            .filter_map(|e| match e {
                ConvertEvent::Progress {
                    progress: ProgressEvent::Items { done, total },
                    ..
                } => Some((*done, *total)),
                _ => None,
            })
            .collect();
        assert!(items.len() < 100, "{}", items.len());
        assert_eq!(items.last(), Some(&(1000, 1000)));
        assert!(matches!(
            events[0],
            ConvertEvent::Progress {
                index: 0,
                progress: ProgressEvent::Started { total_items: 1000 }
            }
        ));
    }

    #[test]
    fn control_allows_one_batch_and_quit_waits_for_it() {
        let c = BatchControl::default();
        assert_eq!(c.quit_after_cancel(), QuitDecision::ExitNow);
        let cancel = c.begin().expect("first batch");
        assert!(c.is_running());
        assert_eq!(c.begin().unwrap_err().code, "batch_running");
        assert!(!cancel.load(Ordering::SeqCst));
        assert_eq!(c.quit_after_cancel(), QuitDecision::AfterBatch);
        assert!(cancel.load(Ordering::SeqCst), "quit menyetel batal");
        assert!(c.finish(), "keluar setelah batch selesai");
        assert!(!c.is_running());
        // Batch berikutnya mulai bersih.
        let again = c.begin().expect("new batch");
        assert!(!again.load(Ordering::SeqCst));
        assert!(!c.finish());
    }

    #[test]
    fn cancel_without_batch_is_a_noop() {
        let c = BatchControl::default();
        c.cancel();
        let flag = c.begin().expect("batch");
        assert!(!flag.load(Ordering::SeqCst), "batal lama tidak bocor");
        c.cancel();
        assert!(flag.load(Ordering::SeqCst));
    }

    #[test]
    fn real_conversion_of_the_synthetic_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let pst = dir.path().join("Kantor.pst");
        crate::synthetic::build(&pst).unwrap();
        let out = dir.path().join("out");
        let mk = |stem: &str| ConvertJob {
            path: pst.to_string_lossy().into_owned(),
            stem: stem.into(),
            filter: yubin_core::Filter::default(),
        };
        let jobs = [mk("Kantor"), mk("Kantor-2")];
        let status = |ev: &[ConvertEvent]| -> Vec<String> {
            ev.iter()
                .filter_map(|e| match e {
                    ConvertEvent::PstResult { result, .. } => Some(match result {
                        PstOutcome::Ok { report } => format!("ok:{}", report.output_name),
                        PstOutcome::Failed { code } => format!("failed:{code}"),
                        PstOutcome::Cancelled { .. } => "cancelled".into(),
                        PstOutcome::NotStarted => "not_started".into(),
                    }),
                    _ => None,
                })
                .collect()
        };

        let mut ev = Vec::new();
        let r = run_convert(
            &jobs,
            &out,
            true,
            false,
            &AtomicBool::new(false),
            &mut |e| ev.push(e),
        );
        assert_eq!(r, BatchOutcome::Completed);
        assert_eq!(status(&ev), ["ok:Kantor.tgz", "ok:Kantor-2.tgz"]);
        assert!(out.join("Kantor.tgz").is_file() && out.join("Kantor-2.log").is_file());
        assert!(ev.iter().any(|e| matches!(
            e,
            ConvertEvent::Progress {
                index: 1,
                progress: ProgressEvent::Finished { .. }
            }
        )));

        // Tanpa overwrite: PST gagal `output_exists`, batch lanjut dan selesai.
        let mut ev = Vec::new();
        let r = run_convert(
            &jobs,
            &out,
            true,
            false,
            &AtomicBool::new(false),
            &mut |e| ev.push(e),
        );
        assert_eq!(r, BatchOutcome::Completed);
        assert_eq!(
            status(&ev),
            ["failed:output_exists", "failed:output_exists"]
        );

        // Dengan overwrite: berhasil lagi.
        let mut ev = Vec::new();
        run_convert(
            &jobs,
            &out,
            false,
            true,
            &AtomicBool::new(false),
            &mut |e| ev.push(e),
        );
        assert_eq!(status(&ev), ["ok:Kantor.tgz", "ok:Kantor-2.tgz"]);

        // Batal sebelum mulai: tidak ada yang ditulis.
        let out2 = dir.path().join("out2");
        let mut ev = Vec::new();
        let r = run_convert(
            &jobs,
            &out2,
            true,
            false,
            &AtomicBool::new(true),
            &mut |e| ev.push(e),
        );
        assert_eq!(r, BatchOutcome::Cancelled);
        assert_eq!(status(&ev), ["not_started", "not_started"]);
        assert!(!out2.exists());
    }
}
