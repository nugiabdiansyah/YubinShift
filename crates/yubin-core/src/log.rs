//! Log job: jumlah per folder, item gagal (path folder + id item + alasan), durasi, dan versi
//! aplikasi. Isi email tidak pernah dicatat: tidak ada subjek, alamat, atau body, dan alasan
//! kegagalan hanya berupa nama jenis error.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FolderStat {
    pub path: String,
    /// Item di contents table yang dicoba dibaca.
    pub read: u64,
    pub written: u64,
    /// Dilewati karena kelas di luar lingkup v1 (kalender, kontak, tugas, ...).
    pub skipped_out_of_scope: u64,
    pub failed: u64,
    pub panics: u64,
    /// Kejadian non-fatal per jenis, misalnya `attachment_by_reference`, `sender_no_smtp`.
    pub notes: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Failure {
    pub folder: String,
    /// NID item; `None` bila yang gagal folder.
    pub item: Option<u32>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkippedFolder {
    pub folder: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobReport {
    pub app_version: String,
    pub source_name: String,
    pub source_bytes: u64,
    pub output_name: String,
    pub format: String,
    pub password_protected: bool,
    pub meta: bool,
    pub status: JobStatus,
    pub duration_ms: u64,
    pub folders: Vec<FolderStat>,
    pub empty_folder_metas: u64,
    pub skipped_folders: Vec<SkippedFolder>,
    pub failures: Vec<Failure>,
}

impl JobReport {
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
            "Jumlah per folder (dibaca / ditulis / dilewati di luar lingkup / gagal):"
        );
        for f in &self.folders {
            let _ = writeln!(
                s,
                "  {} : {} / {} / {} / {}",
                f.path, f.read, f.written, f.skipped_out_of_scope, f.failed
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
            "Total : {} / {} / {} / {}",
            self.total_read(),
            self.total_written(),
            self.total_skipped(),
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
        }
        s
    }
}
