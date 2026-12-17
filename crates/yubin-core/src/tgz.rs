//! Penulis TGZ streaming: `tar::Builder` → `GzEncoder` (miniz_oxide, pure Rust) → `BufWriter`
//! → file. Ditulis ke `<nama>.tgz.part` lalu di-rename saat selesai; bila tidak selesai
//! (batal, error, atau panic) `.part` dihapus.
//!
//! Header tar selalu GNU (`Header::new_gnu`): nama panjang lewat `././@LongLink` dan nama
//! UTF-8 mentah. Header PAX merusak nama non-ASCII dan path panjang di import Zimbra, jadi
//! tidak boleh pernah ditulis.

use crate::error::{Error, Result};
use flate2::{Compression, write::GzEncoder};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

/// Level gzip 1 (cepat). Diukur di aespa pada PST sintetis 0,6 GB: level 1 selesai dalam 12 s,
/// level 3 dan 6 dalam 35 s, dengan ukuran keluaran berbeda < 0,1% (isi lampiran umumnya sudah
/// terkompresi). Ubah di sini bila ukuran arsip lebih penting daripada waktu.
const GZIP_LEVEL: u32 = 1;

pub struct TgzWriter {
    builder: Option<tar::Builder<GzEncoder<BufWriter<File>>>>,
    part: PathBuf,
    target: PathBuf,
    done: bool,
}

fn part_path(target: &Path) -> PathBuf {
    let mut s = target.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

impl TgzWriter {
    pub fn create(target: &Path) -> Result<Self> {
        let part = part_path(target);
        let file = File::create(&part).map_err(|source| Error::Write {
            path: part.clone(),
            source,
        })?;
        let gz = GzEncoder::new(
            BufWriter::with_capacity(256 * 1024, file),
            Compression::new(GZIP_LEVEL),
        );
        Ok(Self {
            builder: Some(tar::Builder::new(gz)),
            part,
            target: target.to_path_buf(),
            done: false,
        })
    }

    /// Menulis satu entri file. `mtime` dalam detik epoch (tanggal terima; jangan 0).
    pub fn append(&mut self, path: &str, mtime: u64, data: &[u8]) -> Result<()> {
        let part = self.part.clone();
        let werr = |source| Error::Write {
            path: part.clone(),
            source,
        };
        let builder = self
            .builder
            .as_mut()
            .ok_or_else(|| werr(std::io::Error::other("penulis sudah ditutup")))?;
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_uid(0);
        h.set_gid(0);
        h.set_mtime(mtime);
        h.set_entry_type(tar::EntryType::Regular);
        builder.append_data(&mut h, path, data).map_err(werr)
    }

    /// Menutup arsip dan me-rename `.part` menjadi `.tgz`.
    pub fn finish(mut self) -> Result<()> {
        let part = self.part.clone();
        let werr = |source| Error::Write {
            path: part.clone(),
            source,
        };
        if let Some(builder) = self.builder.take() {
            let gz = builder.into_inner().map_err(werr)?;
            let mut bw = gz.finish().map_err(werr)?;
            bw.flush().map_err(werr)?;
        }
        fs::rename(&self.part, &self.target).map_err(|source| Error::Write {
            path: self.target.clone(),
            source,
        })?;
        self.done = true;
        Ok(())
    }
}

impl Drop for TgzWriter {
    fn drop(&mut self) {
        self.builder = None;
        if !self.done {
            let _ = fs::remove_file(&self.part);
        }
    }
}
