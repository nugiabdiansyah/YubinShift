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

/// Alasan kegagalan untuk log dan pesan error: `ErrorKind` dan, bila ada, nama varian enum error
/// library di dalamnya serta paling banyak dua angka sesudahnya (`InvalidData InvalidTableColumnSize 8`).
///
/// Tanpa teks bebas, supaya tidak ada isi email atau nama yang ikut tercatat. Dasarnya `Debug`
/// error di dalam `io::Error`, yang dipotong di tanda kutip pertama (awal string atau field
/// string); token pertama dipakai hanya bila diawali huruf besar ASCII (nama varian enum yang
/// didefinisikan kode, bukan data), token berikutnya hanya bila seluruhnya digit dan berurutan.
pub fn io_error_kind(e: &std::io::Error) -> String {
    let mut out = format!("{:?}", e.kind());
    let Some(inner) = e.get_ref() else {
        return out;
    };
    let dbg = format!("{inner:?}");
    let head = dbg.split('"').next().unwrap_or("");
    let normalized: String = head
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let mut tokens = normalized.split_whitespace();
    match tokens.next() {
        Some(name) if name.starts_with(|c: char| c.is_ascii_uppercase()) => {
            out.push(' ');
            out.push_str(&name.chars().take(40).collect::<String>());
        }
        _ => return out,
    }
    for tok in tokens.take(2) {
        if !tok.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        out.push(' ');
        out.push_str(&tok.chars().take(10).collect::<String>());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[derive(Debug)]
    #[allow(dead_code)]
    enum Typed {
        InvalidTableColumnSize(u8),
        TwoNumbers(u8, u8, u8),
        WithText(String),
        Named { subject: String },
        Plain,
    }
    impl std::fmt::Display for Typed {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "typed")
        }
    }
    impl std::error::Error for Typed {}

    fn kind_of(e: Typed) -> String {
        io_error_kind(&io::Error::new(io::ErrorKind::InvalidData, e))
    }

    #[test]
    fn real_enum_keeps_variant_name_and_numbers() {
        assert_eq!(
            kind_of(Typed::InvalidTableColumnSize(8)),
            "InvalidData InvalidTableColumnSize 8"
        );
        assert_eq!(kind_of(Typed::Plain), "InvalidData Plain");
        assert_eq!(
            kind_of(Typed::TwoNumbers(1, 2, 3)),
            "InvalidData TwoNumbers 1 2",
            "paling banyak dua angka"
        );
    }

    #[test]
    fn free_text_never_gets_through() {
        let secret = "Rahasia subjek alice@example.test";
        for e in [
            io::Error::other(secret),
            io::Error::new(io::ErrorKind::InvalidData, format!("{secret} 42")),
            io::Error::new(io::ErrorKind::InvalidData, secret.to_string()),
        ] {
            let k = io_error_kind(&e);
            assert!(
                !k.contains("Rahasia") && !k.contains("alice") && !k.contains("42"),
                "{k}"
            );
            assert!(k == "Other" || k == "InvalidData", "hanya kind: {k}");
        }
    }

    #[test]
    fn enum_with_string_field_drops_the_string() {
        let k = kind_of(Typed::WithText(
            "Rahasia subjek 7 alice@example.test".into(),
        ));
        assert_eq!(k, "InvalidData WithText");
        let k = kind_of(Typed::Named {
            subject: "Rahasia 9".into(),
        });
        assert_eq!(k, "InvalidData Named", "{k}");
        // Nama diawali huruf kecil bukan nama varian: hanya kind.
        let lower = io::Error::new(io::ErrorKind::InvalidData, "rahasia");
        assert_eq!(io_error_kind(&lower), "InvalidData");
    }

    #[test]
    fn errors_without_inner_are_just_the_kind() {
        assert_eq!(
            io_error_kind(&io::Error::from(io::ErrorKind::UnexpectedEof)),
            "UnexpectedEof"
        );
    }
}
