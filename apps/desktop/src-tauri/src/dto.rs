//! DTO milik lapisan Tauri: argumen command dan payload event konversi. Semuanya `derive(TS)`,
//! jadi tipe TypeScript-nya di-generate (K2), bukan ditulis tangan.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use yubin_core::{Filter, JobReport};

/// Satu PST di batch. `stem` datang dari `plan_outputs`.
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
pub struct ConvertJob {
    pub path: String,
    /// Nama dasar `<stem>.tgz` dan `<stem>.log`.
    pub stem: String,
    /// Filter per PST: ID folder hanya bermakna untuk satu PST.
    pub filter: Filter,
}

/// Progress satu PST, diteruskan dari `yubin_core::Progress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressEvent {
    Started {
        total_items: u64,
    },
    /// Path folder Zimbra yang sedang dikerjakan.
    Folder {
        path: String,
    },
    Items {
        done: u64,
        total: u64,
    },
    Finished {
        written: u64,
        failed: u64,
    },
}

/// Hasil akhir satu PST.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PstOutcome {
    /// `.tgz` dan `.log` terbit (termasuk bila batal diminta setelah item terakhir).
    Ok {
        report: Box<JobReport>,
    },
    /// Dibatalkan di tengah jalan; `.tgz` tidak terbit. `report.log_written` menyatakan ada tidaknya `.log`.
    Cancelled {
        report: Box<JobReport>,
    },
    /// Gagal; `code` dari `Error::code()`. Batch lanjut kecuali `write` dan `storage_full`.
    Failed {
        code: String,
    },
    NotStarted,
}

/// Akhir batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum BatchOutcome {
    Completed,
    /// Batal diminta dan sedikitnya satu PST tidak selesai (dibatalkan atau tidak dimulai).
    Cancelled,
    /// Berhenti karena error tulis (`write` atau `storage_full`); PST sisanya `not_started`.
    Stopped {
        code: String,
    },
}

/// Pesan di channel `convert_start`. `index` = posisi PST di `jobs`.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConvertEvent {
    Progress {
        index: u32,
        progress: ProgressEvent,
    },
    PstResult {
        index: u32,
        result: PstOutcome,
    },
    /// Selalu pesan terakhir.
    BatchEnd {
        result: BatchOutcome,
    },
}
