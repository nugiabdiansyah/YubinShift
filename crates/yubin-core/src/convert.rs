//! Job konversi: PST → satu `.tgz` (+ `<nama>.log`). PST dibaca dan ditulis per item; satu-satunya
//! buffer yang diizinkan di RAM adalah MIME satu pesan (untuk ukuran header tar).

use crate::error::{Error, Result, io_error_kind};
use crate::filter::{Filter, FilterReason};
use crate::layout::SkipReason;
use crate::layout::{self, PlannedFolder, Special};
use crate::log::{
    Failure, FailureKind, FolderStat, JobReport, JobStatus, SkippedFolder, SkippedKind,
};
use crate::meta::{FolderMeta, MessageMeta, ZFlags};
use crate::mime;
use crate::model::{MSGFLAG_FROMME, MSGFLAG_UNSENT, MessageData};
use crate::pst::{PstReader, ReadOutcome, class_is_email};
use crate::tgz::TgzWriter;
use std::{
    collections::BTreeMap,
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

#[derive(Debug, Clone)]
pub struct ConvertOptions {
    /// Tulis `.meta` minimum (default). `false` = `--no-meta`: hanya `.eml`.
    pub meta: bool,
    /// Timpa `.tgz` yang sudah ada.
    pub overwrite: bool,
    /// Filter folder, tanggal, dan subjek. Kosong berarti semua dikonversi.
    pub filter: Filter,
    /// Nama dasar keluaran (`<stem>.tgz` dan `<stem>.log`) sebagai pengganti nama file PST.
    /// Tidak boleh kosong atau memuat pemisah path; hanya untuk `convert_pst`.
    pub output_stem: Option<String>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            meta: true,
            overwrite: false,
            filter: Filter::default(),
            output_stem: None,
        }
    }
}

/// Kejadian progress untuk UI/CLI.
#[derive(Debug, Clone)]
pub enum Progress<'a> {
    /// `total_items` = item di folder terpilih yang akan dibaca: sebelum filter tanggal dan
    /// subjek, dan tanpa folder yang dilewati (folder non-email, tidak bisa dibuka, atau tidak
    /// terpilih filter folder). `Items.done` mencapai `total_items` saat job selesai.
    Started {
        source: &'a str,
        total_items: u64,
    },
    Folder {
        path: &'a str,
    },
    /// `done` item sudah diproses (ditulis, dilewati, atau gagal) dari `total`.
    Items {
        done: u64,
        total: u64,
    },
    Finished {
        written: u64,
        failed: u64,
    },
}

/// Nama dasar keluaran: nama file PST tanpa ekstensi.
pub fn output_stem(input: &Path) -> String {
    input.file_stem().map_or_else(
        || "output".to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// Nama perangkat Windows; berlaku walau diikuti ekstensi (`NUL.tgz` tetap mengarah ke perangkat).
/// `COM¹`-`COM³` dan `LPT¹`-`LPT³` (digit superskrip U+00B9, U+00B2, U+00B3) juga dicadangkan Win32.
const WINDOWS_DEVICES: [&str; 28] = [
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

/// Memeriksa `ConvertOptions::output_stem`, sama di semua platform supaya `<stem>.tgz` selalu jatuh
/// di folder tujuan dan hasilnya sama di Linux dan Windows. Ditolak: kosong, `.`/`..`, pemisah path
/// (`/`, `\`), karakter kontrol, karakter yang dilarang di Windows (`< > : " | ? *`; `:` membuat
/// path drive-relatif yang mengganti folder tujuan atau alternate data stream NTFS), dan nama
/// perangkat Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, `COM¹`-`COM³`, `LPT¹`-`LPT³`,
/// tidak peka huruf besar/kecil) pada bagian sebelum `.` pertama.
fn validate_stem(stem: &str) -> Result<()> {
    let bad_char = |c: char| c.is_control() || "/\\<>:\"|?*".contains(c);
    let device = stem
        .split('.')
        .next()
        .map(str::trim_end)
        .is_some_and(|head| WINDOWS_DEVICES.iter().any(|d| head.eq_ignore_ascii_case(d)));
    if stem.trim().is_empty() || stem == "." || stem == ".." || stem.chars().any(bad_char) || device
    {
        return Err(Error::InvalidRequest(
            "output_stem tidak valid: tidak boleh kosong, memuat pemisah path, karakter terlarang, atau nama perangkat Windows",
        ));
    }
    Ok(())
}

/// Semua `.pst` (tidak peka huruf besar/kecil) langsung di dalam `dir`, terurut menurut nama.
pub fn find_psts(dir: &Path) -> Result<Vec<PathBuf>> {
    let rd = fs::read_dir(dir).map_err(|source| Error::Open {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut out: Vec<PathBuf> = rd
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pst")))
        .collect();
    out.sort();
    Ok(out)
}

/// Mode folder: semua `.pst` di `dir`, satu per satu. Satu file yang gagal tidak menghentikan
/// file berikutnya; pembatalan menghentikan seluruh batch.
pub fn convert_folder(
    dir: &Path,
    out_dir: &Path,
    opts: &ConvertOptions,
    on_progress: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
) -> Result<Vec<(PathBuf, Result<JobReport>)>> {
    // ID folder hanya bermakna untuk satu PST; tolak sebelum ada yang dikerjakan.
    if !opts.filter.folders.is_empty()
        || !opts.filter.folders_exact.is_empty()
        || !opts.filter.exclude_folders.is_empty()
    {
        return Err(Error::FolderFilterInBatch);
    }
    // Satu nama untuk banyak PST akan saling menimpa.
    if opts.output_stem.is_some() {
        return Err(Error::InvalidRequest(
            "output_stem hanya untuk satu file PST, bukan mode folder",
        ));
    }
    let files = find_psts(dir)?;
    if files.is_empty() {
        return Err(Error::NoPstFound(dir.to_path_buf()));
    }
    let mut used: BTreeMap<String, u32> = BTreeMap::new();
    let mut results = Vec::new();
    for f in files {
        let base = output_stem(&f);
        let n = used.entry(base.to_lowercase()).or_insert(0);
        *n += 1;
        let stem = if *n > 1 { format!("{base}-{n}") } else { base };
        let r = convert_named(&f, out_dir, &stem, opts, on_progress, cancel);
        let cancelled = matches!(r, Err(Error::Cancelled(_)));
        results.push((f, r));
        if cancelled {
            break;
        }
    }
    Ok(results)
}

pub fn convert_pst(
    input: &Path,
    out_dir: &Path,
    opts: &ConvertOptions,
    on_progress: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
) -> Result<JobReport> {
    let stem = match &opts.output_stem {
        Some(s) => {
            validate_stem(s)?;
            s.clone()
        }
        None => output_stem(input),
    };
    convert_named(input, out_dir, &stem, opts, on_progress, cancel)
}

struct Prepared {
    eml: Vec<u8>,
    /// JSON `.meta`; `None` bila mode `--no-meta`.
    meta: Option<Vec<u8>>,
    mtime: u64,
    notes: Vec<&'static str>,
}

fn prepare(
    msg: &MessageData,
    seed: &str,
    in_sent: bool,
    folder_path: &str,
    with_meta: bool,
) -> std::io::Result<Prepared> {
    let out = mime::build_eml(msg, seed)?;
    let date = mime::meta_date_unix(msg).unwrap_or(1);
    let flags = ZFlags {
        sent: in_sent || msg.message_flags & MSGFLAG_FROMME != 0,
        attachment: out.regular_attachments > 0,
        replied: matches!(msg.last_verb, Some(102 | 103)),
        forwarded: msg.last_verb == Some(104),
        flagged: msg.flag_status == Some(2),
        draft: msg.message_flags & MSGFLAG_UNSENT != 0,
        unread: mime::is_unread(msg),
    };
    // Dihitung sebelum ada yang ditulis: bila gagal, hanya item ini yang gagal.
    let meta = if with_meta {
        let m = MessageMeta::new(folder_path, date, &out.eml, flags);
        Some(m.to_json().map_err(std::io::Error::other)?)
    } else {
        None
    };
    Ok(Prepared {
        eml: out.eml,
        meta,
        mtime: date.unsigned_abs(),
        notes: out.notes,
    })
}

/// Hasil membaca satu item di dalam `guard`.
enum Step {
    Item(Prepared),
    OutOfScope,
    Filtered(FilterReason),
}

/// Hasil satu item. Kegagalan item (error maupun panic) tidak pernah menghentikan job.
enum ItemResult {
    Item(Prepared),
    OutOfScope,
    Filtered(FilterReason),
    /// Jenis error saja, tanpa isi email.
    Failed(FailureKind, String),
    Panicked,
}

/// Menjalankan satu item di dalam `catch_unwind` (ADR 0001, syarat 3).
fn guard(
    f: impl FnOnce() -> std::result::Result<Step, (FailureKind, std::io::Error)>,
) -> ItemResult {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(Step::Item(p))) => ItemResult::Item(p),
        Ok(Ok(Step::OutOfScope)) => ItemResult::OutOfScope,
        Ok(Ok(Step::Filtered(r))) => ItemResult::Filtered(r),
        Ok(Err((kind, e))) => ItemResult::Failed(kind, io_error_kind(&e)),
        Err(_) => ItemResult::Panicked,
    }
}

fn convert_named(
    input: &Path,
    out_dir: &Path,
    stem: &str,
    opts: &ConvertOptions,
    on_progress: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
) -> Result<JobReport> {
    let started = Instant::now();
    let mut reader = PstReader::open(input)?;
    let info = reader.info();
    let tree = reader.folder_tree()?;
    let plan = layout::plan(&tree, info.wastebasket_nid);
    // Sebelum ada berkas atau folder yang dibuat: ID folder yang tidak dikenal menggagalkan job.
    let filter = opts.filter.compile(&tree, &plan)?;
    let total: u64 = plan
        .iter()
        .zip(&filter.selected)
        .filter(|(f, sel)| **sel && f.skip.is_none())
        .map(|(f, _)| f.item_count)
        .sum();

    fs::create_dir_all(out_dir).map_err(|source| Error::Write {
        path: out_dir.to_path_buf(),
        source,
    })?;
    let tgz_path = out_dir.join(format!("{stem}.tgz"));
    let log_path = out_dir.join(format!("{stem}.log"));
    if tgz_path.exists() && !opts.overwrite {
        return Err(Error::OutputExists(tgz_path));
    }
    let source_name = input
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let source_bytes = fs::metadata(input).map(|m| m.len()).unwrap_or(0);

    let mut report = JobReport {
        app_version: crate::APP_VERSION.to_string(),
        source_name: source_name.clone(),
        source_bytes,
        output_name: format!("{stem}.tgz"),
        format: if info.ansi { "ansi" } else { "unicode" }.to_string(),
        password_protected: info.password_protected,
        meta: opts.meta,
        filter: opts.filter.summary(),
        status: JobStatus::Completed,
        duration_ms: 0,
        folders: Vec::new(),
        empty_folder_metas: 0,
        skipped_folders: Vec::new(),
        failures: Vec::new(),
        failures_truncated: 0,
        log_written: false,
    };

    on_progress(&Progress::Started {
        source: &source_name,
        total_items: total,
    });
    let mut writer = TgzWriter::create(&tgz_path)?;
    let mut seq: u64 = 0;
    let mut done: u64 = 0;
    let mut cancelled = false;

    'folders: for (folder, selected) in plan.iter().zip(&filter.selected) {
        if !selected {
            // Tidak dibuka sama sekali; semua itemnya dilewati karena filter folder.
            report.folders.push(FolderStat {
                path: folder.path.clone(),
                items: folder.item_count,
                skipped_filter: folder.item_count,
                ..FolderStat::default()
            });
            continue;
        }
        if let Some(reason) = &folder.skip {
            report.skipped_folders.push(SkippedFolder {
                folder: folder.path.clone(),
                kind: match reason {
                    SkipReason::NonMail(_) => SkippedKind::NonMail,
                    SkipReason::Unreadable(_) => SkippedKind::Unreadable,
                },
                container_class: match reason {
                    SkipReason::NonMail(c) => Some(c.clone()),
                    SkipReason::Unreadable(_) => None,
                },
                reason: match reason {
                    SkipReason::NonMail(c) => format!("bukan folder email ({c})"),
                    SkipReason::Unreadable(e) => format!("tidak bisa dibuka ({e})"),
                },
            });
            match reason {
                SkipReason::Unreadable(e) => report.push_failure(Failure {
                    folder: folder.path.clone(),
                    item: None,
                    kind: FailureKind::Read,
                    reason: e.clone(),
                }),
                // Item di folder non-email dihitung sebagai dilewati (di luar lingkup).
                SkipReason::NonMail(_) => report.folders.push(FolderStat {
                    path: folder.path.clone(),
                    items: folder.item_count,
                    skipped_out_of_scope: folder.item_count,
                    ..FolderStat::default()
                }),
            }
            continue;
        }
        on_progress(&Progress::Folder { path: &folder.path });
        let mut stat = FolderStat {
            path: folder.path.clone(),
            items: folder.item_count,
            ..FolderStat::default()
        };
        let items = match reader.folder_items(folder.nid) {
            Ok(i) => i,
            Err(e) => {
                // Semua item folder ini dihitung gagal (satu rincian untuk foldernya), supaya
                // `ditulis + di luar lingkup + filter + gagal = item_count` tetap berlaku dan
                // progress tetap mencapai `total`.
                report.push_failure(Failure {
                    folder: folder.path.clone(),
                    item: None,
                    kind: FailureKind::Read,
                    reason: e.to_string(),
                });
                stat.failed = folder.item_count;
                done += folder.item_count;
                on_progress(&Progress::Items { done, total });
                report.folders.push(stat);
                continue;
            }
        };
        for nid in items {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                report.folders.push(stat);
                break 'folders;
            }
            stat.read += 1;
            let seed = format!("{}/{nid:x}", folder.path);
            let in_sent = folder.in_special == Some(Special::Sent);
            let res = guard(|| {
                let outcome = reader
                    .read_message(nid, &class_is_email, &|m| filter.check(m))
                    .map_err(|e| (FailureKind::Read, e))?;
                match outcome {
                    ReadOutcome::OutOfScope(_) => Ok(Step::OutOfScope),
                    ReadOutcome::Filtered(r) => Ok(Step::Filtered(r)),
                    ReadOutcome::Message(m) => prepare(&m, &seed, in_sent, &folder.path, opts.meta)
                        .map(Step::Item)
                        .map_err(|e| (FailureKind::Build, e)),
                }
            });
            match res {
                ItemResult::Item(p) => {
                    seq += 1;
                    write_message(&mut writer, folder, seq, &p)?;
                    stat.written += 1;
                    for n in p.notes {
                        *stat.notes.entry(n.to_string()).or_insert(0) += 1;
                    }
                }
                ItemResult::OutOfScope => stat.skipped_out_of_scope += 1,
                ItemResult::Filtered(reason) => {
                    stat.skipped_filter += 1;
                    if reason == FilterReason::DateMissing {
                        *stat.notes.entry("filtered_no_date".into()).or_insert(0) += 1;
                    }
                }
                ItemResult::Failed(kind, reason) => {
                    stat.failed += 1;
                    report.push_failure(Failure {
                        folder: folder.path.clone(),
                        item: Some(nid),
                        kind,
                        reason,
                    });
                }
                ItemResult::Panicked => {
                    stat.failed += 1;
                    stat.panics += 1;
                    report.push_failure(Failure {
                        folder: folder.path.clone(),
                        item: Some(nid),
                        kind: FailureKind::Panic,
                        reason: "panic di parser atau penyusun MIME (item dilewati)".into(),
                    });
                    // Panic bisa terjadi saat lock internal parser dipegang dan men-poison `Mutex`
                    // reader; tanpa dibuka ulang, semua item berikutnya ikut gagal. NID tetap valid.
                    reader = PstReader::open(input)?;
                }
            }
            done += 1;
            on_progress(&Progress::Items { done, total });
        }
        if opts.meta && stat.written == 0 && folder.special.is_none() {
            let (parent, _) = folder.path.rsplit_once('/').unwrap_or(("", ""));
            let entry = if parent.is_empty() {
                format!("{}.meta", folder.name)
            } else {
                format!("{parent}/{}.meta", folder.name)
            };
            let json = FolderMeta::new(&folder.path, &folder.name)
                .to_json()
                .map_err(|e| Error::Internal(e.to_string()))?;
            writer.append(&entry, 0, &json)?;
            report.empty_folder_metas += 1;
        }
        report.folders.push(stat);
    }

    report.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if cancelled {
        report.status = JobStatus::Cancelled;
        drop(writer); // menghapus .part
        // Dengan --overwrite, pasangan .tgz/.log lama harus tetap utuh: log batal hanya ditulis
        // bila belum ada .tgz.
        if !tgz_path.exists() {
            report.log_written = fs::write(&log_path, report.render()).is_ok();
        }
        return Err(Error::Cancelled(Box::new(report)));
    }
    // Log ditulis ke .log.part sebelum TGZ terbit, lalu di-rename: tidak pernah ada `.tgz` final
    // tanpa log, dan kegagalan di sini tidak menyentuh pasangan lama (--overwrite). Gagal menulis
    // log: `writer` di-drop dan `.tgz.part` dihapus.
    let log_part = out_dir.join(format!("{stem}.log.part"));
    if let Err(source) = fs::write(&log_part, report.render()) {
        let _ = fs::remove_file(&log_part);
        return Err(Error::Write {
            path: log_part,
            source,
        });
    }
    if let Err(e) = writer.finish() {
        let _ = fs::remove_file(&log_part);
        return Err(e);
    }
    // Sisa risiko yang diterima: rename log gagal tepat setelah TGZ terbit (satu direktori, sangat kecil).
    fs::rename(&log_part, &log_path).map_err(|source| Error::Write {
        path: log_path.clone(),
        source,
    })?;
    report.log_written = true;
    on_progress(&Progress::Finished {
        written: report.total_written(),
        failed: report.total_failed(),
    });
    Ok(report)
}

fn write_message(w: &mut TgzWriter, folder: &PlannedFolder, seq: u64, p: &Prepared) -> Result<()> {
    let base = format!("{}/{seq:010}.eml", folder.path);
    if let Some(meta) = &p.meta {
        // `.meta` ditulis tepat sebelum `.eml` pasangannya.
        w.append(&format!("{base}.meta"), p.mtime, meta)?;
    }
    w.append(&base, p.mtime, &p.eml)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pst::{FAIL_FOLDER_ITEMS, FORCE_FOLDER_CLASS};
    use std::io;

    #[test]
    fn unreadable_folder_counts_all_its_items_as_failed_and_progress_reaches_total() {
        let dir = tempfile::tempdir().expect("tmp");
        let pst = dir.path().join("f.pst");
        crate::synthetic::build(&pst).expect("fixture");
        let inbox = crate::inspect_pst(&pst)
            .expect("inspect")
            .folders
            .iter()
            .find(|f| f.name == "Inbox")
            .expect("inbox")
            .id;
        FAIL_FOLDER_ITEMS.with(|f| f.borrow_mut().insert(inbox));
        let (mut total, mut last, mut finished) = (0, 0, None);
        let rep = convert_pst(
            &pst,
            &dir.path().join("out"),
            &ConvertOptions::default(),
            &mut |p| match p {
                Progress::Started { total_items, .. } => total = *total_items,
                Progress::Items { done, .. } => last = *done,
                Progress::Finished { written, failed } => finished = Some((*written, *failed)),
                Progress::Folder { .. } => {}
            },
            &AtomicBool::new(false),
        )
        .expect("convert");
        FAIL_FOLDER_ITEMS.with(|f| f.borrow_mut().clear());

        let inbox_stat = rep
            .folders
            .iter()
            .find(|f| f.path == "Inbox")
            .expect("stat");
        assert_eq!(
            (inbox_stat.items, inbox_stat.failed, inbox_stat.written),
            (9, 9, 0)
        );
        for f in &rep.folders {
            assert_eq!(
                f.written + f.skipped_out_of_scope + f.skipped_filter + f.failed,
                f.items,
                "akuntansi {}",
                f.path
            );
        }
        assert_eq!(rep.total_failed(), 9);
        assert_eq!(
            rep.total_written(),
            17 - 9,
            "subfolder Inbox dan folder lain tetap ditulis"
        );
        assert_eq!(rep.failures.len(), 1, "satu rincian untuk foldernya");
        assert_eq!(rep.failures[0].item, None);
        assert_eq!(rep.failures[0].kind, FailureKind::Read);
        assert_eq!(rep.failures[0].folder, "Inbox");
        assert!(
            rep.failures[0].reason.contains("InjectedFailure"),
            "{}",
            rep.failures[0].reason
        );
        assert_eq!(total, 18);
        assert_eq!(last, total, "progress mencapai total");
        assert_eq!(finished, Some((rep.total_written(), 9)));
        assert!(rep.render().contains("Total : "), "{}", rep.render());
    }

    #[test]
    fn non_mail_folder_is_skipped_with_a_structured_kind() {
        let dir = tempfile::tempdir().expect("tmp");
        let pst = dir.path().join("f.pst");
        crate::synthetic::build(&pst).expect("fixture");
        let contacts = crate::inspect_pst(&pst)
            .expect("inspect")
            .folders
            .iter()
            .find(|f| f.name == "Contacts")
            .expect("contacts")
            .id;
        FORCE_FOLDER_CLASS.with(|m| m.borrow_mut().insert(contacts, "IPF.Contact".into()));
        let rep = convert_pst(
            &pst,
            &dir.path().join("out"),
            &ConvertOptions::default(),
            &mut |_| {},
            &AtomicBool::new(false),
        );
        FORCE_FOLDER_CLASS.with(|m| m.borrow_mut().clear());
        let rep = rep.expect("convert");
        assert_eq!(rep.skipped_folders.len(), 1);
        let s = &rep.skipped_folders[0];
        assert_eq!(s.folder, "Contacts");
        assert_eq!(s.kind, SkippedKind::NonMail);
        assert_eq!(s.container_class.as_deref(), Some("IPF.Contact"));
        assert_eq!(s.reason, "bukan folder email (IPF.Contact)");
        let v = serde_json::to_value(s).expect("json");
        assert_eq!(v["kind"], "non_mail");
        assert!(rep.failures.is_empty());
    }

    #[test]
    fn output_stem_validation() {
        for ok in [
            "x",
            "Laporan 2026",
            "a.b",
            "日本語",
            "a-2",
            "CONTOH",
            "COM10",
            "nulo",
        ] {
            assert!(validate_stem(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            " ",
            ".",
            "..",
            "a/b",
            "a\\b",
            "../x",
            "a\nb",
            "a\0b",
            "C:x",
            "a:b",
            "a?b",
            "a*b",
            "a<b",
            "a>b",
            "a\"b",
            "a|b",
            "NUL",
            "con",
            "Com1.x",
            "lpt9",
            "AUX.tar.gz",
            "nul .x",
            "PRN ",
            "COM¹.x",
            "LPT²",
            "com³",
            "Lpt¹.tar.gz",
        ] {
            assert!(
                matches!(validate_stem(bad), Err(Error::InvalidRequest(_))),
                "{bad:?}"
            );
        }
    }

    fn prepared() -> Prepared {
        Prepared {
            eml: Vec::new(),
            meta: None,
            mtime: 1,
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_failing_item_is_classified_not_propagated() {
        assert!(matches!(
            guard(|| Ok(Step::Item(prepared()))),
            ItemResult::Item(_)
        ));
        assert!(matches!(
            guard(|| Ok(Step::OutOfScope)),
            ItemResult::OutOfScope
        ));
        assert!(matches!(
            guard(|| Ok(Step::Filtered(FilterReason::Date))),
            ItemResult::Filtered(FilterReason::Date)
        ));
        let e = io::Error::new(io::ErrorKind::InvalidData, "InvalidTableColumnSize(8)");
        match guard(|| Err((FailureKind::Read, e))) {
            ItemResult::Failed(FailureKind::Read, r) => {
                assert!(r.contains("InvalidData"), "{r}");
            }
            _ => panic!("harus Failed"),
        }
    }

    #[test]
    fn a_panicking_item_is_caught() {
        let r = guard(|| {
            let v: Vec<u8> = Vec::new();
            let i = v.len() + 5;
            Ok(Step::Item(Prepared {
                eml: vec![v[i]],
                ..prepared()
            }))
        });
        assert!(matches!(r, ItemResult::Panicked));
    }
}
