//! Log job: jumlah per folder, item gagal (path folder + id item + alasan), durasi, dan versi
//! aplikasi. Isi email tidak pernah dicatat: tidak ada subjek, alamat, atau body, dan alasan
//! kegagalan hanya berupa nama jenis error.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum JobStatus {
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FolderStat {
    pub path: String,
    /// Jumlah item folder menurut contents table. Per folder berlaku
    /// `written + skipped_out_of_scope + skipped_filter + failed = items`.
    pub items: u64,
    /// Item di contents table yang dicoba dibaca (0 untuk folder yang dikecualikan filter).
    pub read: u64,
    pub written: u64,
    /// Dilewati karena kelas di luar lingkup v1 (kalender, kontak, tugas, ...).
    pub skipped_out_of_scope: u64,
    /// Dilewati karena filter: seluruh folder tidak terpilih, atau pesan di luar rentang tanggal
    /// atau tanpa kata kunci subjek. Terpisah dari `skipped_out_of_scope`.
    pub skipped_filter: u64,
    pub failed: u64,
    pub panics: u64,
    /// Kejadian non-fatal per jenis, misalnya `attachment_by_reference`, `sender_no_smtp`.
    pub notes: BTreeMap<String, u64>,
}

/// Sumber sebuah kegagalan, untuk UI. Diturunkan dari jalur kode yang mencatatnya.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FailureKind {
    /// Folder atau item tidak bisa dibaca dari PST.
    Read,
    /// Item terbaca, tetapi `.eml` atau `.meta`-nya gagal disusun.
    Build,
    /// Panic di parser atau penyusun MIME; item dilewati.
    Panic,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Failure {
    pub folder: String,
    /// NID item; `None` bila yang gagal folder.
    pub item: Option<u32>,
    pub kind: FailureKind,
    /// Teks Indonesia untuk log; UI memakai `kind`.
    pub reason: String,
}

/// Mengapa sebuah folder dilewati.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SkippedKind {
    /// Bukan folder email (kalender, kontak, ...).
    NonMail,
    /// Folder tidak bisa dibuka.
    Unreadable,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SkippedFolder {
    pub folder: String,
    pub kind: SkippedKind,
    /// `PR_CONTAINER_CLASS` folder; hanya untuk `non_mail`.
    pub container_class: Option<String>,
    /// Teks Indonesia untuk log; UI memakai `kind`.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JobReport {
    pub app_version: String,
    pub source_name: String,
    pub source_bytes: u64,
    pub output_name: String,
    pub format: String,
    pub password_protected: bool,
    pub meta: bool,
    /// Ringkasan filter yang dipakai (hanya jumlah, tanpa kata kunci); `None` tanpa filter.
    pub filter: Option<String>,
    pub status: JobStatus,
    pub duration_ms: u64,
    pub folders: Vec<FolderStat>,
    pub empty_folder_metas: u64,
    pub skipped_folders: Vec<SkippedFolder>,
    pub failures: Vec<Failure>,
    /// Kegagalan yang tidak dirinci karena `failures` sudah mencapai `MAX_FAILURE_DETAILS`.
    /// Jumlah per folder (`FolderStat::failed`) tetap penuh.
    pub failures_truncated: u64,
    /// `true` hanya bila `<nama>.log` untuk job ini benar-benar ditulis. Pada job batal bernilai
    /// `false` bila log dilewati (ada `.tgz` lama) atau penulisannya gagal.
    pub log_written: bool,
}

/// Batas rincian kegagalan di log, supaya memori log tetap terbatas pada PST yang hampir semua
/// itemnya rusak.
pub const MAX_FAILURE_DETAILS: usize = 10_000;

impl JobReport {
    /// Mencatat satu kegagalan; setelah batas tercapai hanya penghitung yang naik.
    pub fn push_failure(&mut self, f: Failure) {
        if self.failures.len() < MAX_FAILURE_DETAILS {
            self.failures.push(f);
        } else {
            self.failures_truncated += 1;
        }
    }

    pub fn total_read(&self) -> u64 {
        self.folders.iter().map(|f| f.read).sum()
    }
    pub fn total_written(&self) -> u64 {
        self.folders.iter().map(|f| f.written).sum()
    }
    pub fn total_failed(&self) -> u64 {
        self.folders.iter().map(|f| f.failed).sum()
    }
    pub fn total_skipped(&self) -> u64 {
        self.folders.iter().map(|f| f.skipped_out_of_scope).sum()
    }
    pub fn total_skipped_filter(&self) -> u64 {
        self.folders.iter().map(|f| f.skipped_filter).sum()
    }

    /// Teks log yang ditulis ke `<nama>.log`.
    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "YubinShift {}", self.app_version);
        let _ = writeln!(
            s,
            "Sumber   : {} ({}, {} byte{})",
            self.source_name,
            self.format,
            self.source_bytes,
            if self.password_protected {
                ", berpassword: dikonversi tanpa password"
            } else {
                ""
            }
        );
        let _ = writeln!(
            s,
            "Keluaran : {} (mode: {})",
            self.output_name,
            if self.meta { "eml + meta" } else { "eml saja" }
        );
        if let Some(f) = &self.filter {
            let _ = writeln!(s, "Filter   : {}", f.trim_start_matches("filter: "));
        }
        let _ = writeln!(
            s,
            "Status   : {}",
            match self.status {
                JobStatus::Completed => "selesai",
                JobStatus::Cancelled => "dibatalkan",
            }
        );
        let _ = writeln!(
            s,
            "Durasi   : {:.1} detik",
            self.duration_ms as f64 / 1000.0
        );
        let _ = writeln!(s);
        let _ = writeln!(
            s,
            "Jumlah per folder (dibaca / ditulis / dilewati di luar lingkup / dilewati filter / gagal):"
        );
        for f in &self.folders {
            let _ = writeln!(
                s,
                "  {} : {} / {} / {} / {} / {}",
                f.path, f.read, f.written, f.skipped_out_of_scope, f.skipped_filter, f.failed
            );
            if f.panics > 0 {
                let _ = writeln!(s, "    panic ditangkap: {}", f.panics);
            }
            for (k, v) in &f.notes {
                let _ = writeln!(s, "    {k}: {v}");
            }
        }
        let _ = writeln!(
            s,
            "Total : {} / {} / {} / {} / {}",
            self.total_read(),
            self.total_written(),
            self.total_skipped(),
            self.total_skipped_filter(),
            self.total_failed()
        );
        if self.meta {
            let _ = writeln!(
                s,
                "Folder kosong ditulis sebagai .meta: {}",
                self.empty_folder_metas
            );
        }
        if !self.skipped_folders.is_empty() {
            let _ = writeln!(s);
            let _ = writeln!(s, "Folder dilewati:");
            for f in &self.skipped_folders {
                let _ = writeln!(s, "  {} : {}", f.folder, f.reason);
            }
        }
        if !self.failures.is_empty() {
            let _ = writeln!(s);
            let _ = writeln!(s, "Item gagal (folder | id item | alasan):");
            for f in &self.failures {
                match f.item {
                    Some(id) => {
                        let _ = writeln!(s, "  {} | {:#x} | {}", f.folder, id, f.reason);
                    }
                    None => {
                        let _ = writeln!(s, "  {} | - | {}", f.folder, f.reason);
                    }
                }
            }
            if self.failures_truncated > 0 {
                let _ = writeln!(
                    s,
                    "  … {} kegagalan lain tidak dirinci (lihat jumlah per folder)",
                    self.failures_truncated
                );
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> JobReport {
        JobReport {
            app_version: "0".into(),
            source_name: "x.pst".into(),
            source_bytes: 0,
            output_name: "x.tgz".into(),
            format: "unicode".into(),
            password_protected: false,
            meta: true,
            filter: None,
            status: JobStatus::Completed,
            duration_ms: 0,
            folders: Vec::new(),
            empty_folder_metas: 0,
            skipped_folders: Vec::new(),
            failures: Vec::new(),
            failures_truncated: 0,
            log_written: false,
        }
    }

    #[test]
    fn failure_details_are_capped_and_summarized() {
        let mut r = report();
        let extra = 25u64;
        for i in 0..(MAX_FAILURE_DETAILS as u64 + extra) {
            r.push_failure(Failure {
                folder: "Inbox".into(),
                item: Some(i as u32),
                kind: FailureKind::Read,
                reason: "InvalidData".into(),
            });
        }
        assert_eq!(r.failures.len(), MAX_FAILURE_DETAILS);
        assert_eq!(r.failures_truncated, extra);
        let text = r.render();
        assert!(text.contains(&format!(
            "… {extra} kegagalan lain tidak dirinci (lihat jumlah per folder)"
        )));
        assert_eq!(text.matches("| InvalidData").count(), MAX_FAILURE_DETAILS);
    }

    #[test]
    fn kinds_serialize_as_snake_case() {
        let f = Failure {
            folder: "Inbox".into(),
            item: Some(1),
            kind: FailureKind::Panic,
            reason: "x".into(),
        };
        assert_eq!(serde_json::to_value(&f).expect("json")["kind"], "panic");
        let s = SkippedFolder {
            folder: "Kalender".into(),
            kind: SkippedKind::NonMail,
            container_class: Some("IPF.Appointment".into()),
            reason: "x".into(),
        };
        let v = serde_json::to_value(&s).expect("json");
        assert_eq!(v["kind"], "non_mail");
        assert_eq!(v["container_class"], "IPF.Appointment");
        let b = serde_json::to_value(FailureKind::Build).expect("json");
        assert_eq!(b, "build");
        let u = serde_json::to_value(SkippedKind::Unreadable).expect("json");
        assert_eq!(u, "unreadable");
    }

    #[test]
    fn no_summary_line_below_the_cap() {
        let mut r = report();
        r.push_failure(Failure {
            folder: "Inbox".into(),
            item: None,
            kind: FailureKind::Read,
            reason: "X".into(),
        });
        assert_eq!(r.failures_truncated, 0);
        assert!(!r.render().contains("tidak dirinci"));
    }
}
