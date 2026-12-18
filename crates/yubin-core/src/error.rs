use std::path::PathBuf;

/// Error fatal sebuah job. Kegagalan satu item bukan `Error`: item itu dicatat di log job.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("tidak bisa membuka {path}: {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} bukan file PST yang dikenali ({reason})")]
    NotPst { path: PathBuf, reason: &'static str },
    #[error("struktur PST tidak bisa dibaca: {0}")]
    Pst(String),
    #[error("gagal menulis {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("file keluaran sudah ada: {0} (pakai --overwrite untuk menimpa)")]
    OutputExists(PathBuf),
    #[error("tidak ada file .pst di {0}")]
    NoPstFound(PathBuf),
    #[error("folder dengan id {0} tidak ada di PST")]
    UnknownFolder(u32),
    #[error("id {0} bukan pesan di PST ini")]
    UnknownMessage(u32),
    #[error("permintaan tidak valid: {0}")]
    InvalidRequest(&'static str),
    #[error(
        "pilihan folder (dipilih atau dikecualikan, berdasarkan id) hanya berlaku untuk satu file PST, bukan mode folder (input direktori)"
    )]
    FolderFilterInBatch,
    /// Satu pesan gagal dibaca; hanya jenis error, tanpa isi.
    #[error("pesan tidak bisa dibaca ({0})")]
    Item(String),
    #[error("sesi PST sudah ditutup")]
    SessionClosed,
    #[error("panic di parser: permintaan dibatalkan dan PST dibuka ulang")]
    Panicked,
    #[error("kesalahan internal: {0}")]
    Internal(String),
    #[error("job dibatalkan")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Alasan kegagalan untuk log: jenis `io::Error` dan nama varian error library di dalamnya
/// (huruf dan angka saja, dipotong), tanpa teks bebas, supaya tidak ada isi email atau nama
/// yang ikut tercatat.
pub fn io_error_kind(e: &std::io::Error) -> String {
    let mut out = format!("{:?}", e.kind());
    if let Some(inner) = e.get_ref() {
        let dbg = format!("{inner:?}");
        for tok in dbg
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .take(3)
        {
            out.push(' ');
            out.push_str(&tok.chars().take(40).collect::<String>());
        }
    }
    out
}
