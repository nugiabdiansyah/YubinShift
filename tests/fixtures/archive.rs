//! Pembaca tar mentah untuk tes: memeriksa tipe entri (tidak boleh ada PAX) dan nama persis
//! seperti yang ditulis, tanpa bantuan crate `tar` (yang menyembunyikan entri `L`/`x`).
#![allow(dead_code)]

use flate2::read::GzDecoder;
use std::{collections::BTreeMap, io::Read, path::Path};

pub struct Entry {
    pub name: String,
    pub size: u64,
    pub mtime: u64,
    pub data: Vec<u8>,
    pub typeflag: u8,
    /// Nama datang dari entri GNU `././@LongLink`.
    pub long_name: bool,
}

pub struct Archive {
    pub entries: Vec<Entry>,
    /// Semua tipe entri yang muncul, termasuk `L`.
    pub raw_types: Vec<u8>,
}

fn octal(b: &[u8]) -> u64 {
    let s: String = b
        .iter()
        .take_while(|c| **c != 0 && **c != b' ')
        .map(|c| *c as char)
        .collect();
    u64::from_str_radix(s.trim(), 8).unwrap_or(0)
}

pub fn read_tgz(path: &Path) -> Archive {
    let mut gz = Vec::new();
    GzDecoder::new(std::fs::File::open(path).expect("open tgz"))
        .read_to_end(&mut gz)
        .expect("gunzip");
    let mut entries = Vec::new();
    let mut raw_types = Vec::new();
    let mut pending_long: Option<String> = None;
    let mut off = 0usize;
    while off + 512 <= gz.len() {
        let h = &gz[off..off + 512];
        if h.iter().all(|b| *b == 0) {
            break;
        }
        let typeflag = h[156];
        let size = octal(&h[124..136]);
        let mtime = octal(&h[136..148]);
        let data_start = off + 512;
        let data = gz[data_start..data_start + size as usize].to_vec();
        raw_types.push(typeflag);
        off = data_start + (size as usize).div_ceil(512) * 512;
        if typeflag == b'L' {
            let n: Vec<u8> = data.iter().copied().take_while(|b| *b != 0).collect();
            pending_long = Some(String::from_utf8(n).expect("utf8 long name"));
            continue;
        }
        let long_name = pending_long.is_some();
        let name = pending_long.take().unwrap_or_else(|| {
            let n: Vec<u8> = h[..100].iter().copied().take_while(|b| *b != 0).collect();
            String::from_utf8(n).expect("utf8 name")
        });
        entries.push(Entry {
            name,
            size,
            mtime,
            data,
            typeflag,
            long_name,
        });
    }
    Archive { entries, raw_types }
}

impl Archive {
    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }
    /// `.eml` entries dikelompokkan per folder (path tanpa nama file).
    pub fn emls_by_folder(&self) -> BTreeMap<String, Vec<&Entry>> {
        let mut m: BTreeMap<String, Vec<&Entry>> = BTreeMap::new();
        for e in self.entries.iter().filter(|e| e.name.ends_with(".eml")) {
            let folder = e.name.rsplit_once('/').map_or("", |(f, _)| f).to_string();
            m.entry(folder).or_default().push(e);
        }
        m
    }
}
