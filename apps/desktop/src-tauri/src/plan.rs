//! Nama keluaran (K3) dan pemeriksaan nama file milik lapisan ini.

use std::{collections::HashSet, path::Path};

/// Satu stem per PST, urut sesuai `paths`: `output_stem(path)` untuk yang pertama, lalu sufiks
/// `-2`, `-3`, … untuk nama yang sama (tidak peka huruf besar/kecil), seperti `convert_folder`.
/// Hasil akhirnya selalu unik walau stem yang sudah bersufiks ikut ada di daftar
/// (`Arsip`, `Arsip`, `Arsip-2` → `Arsip`, `Arsip-2`, `Arsip-2-2`).
pub fn plan_outputs(paths: &[String]) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::new();
    paths
        .iter()
        .map(|p| {
            let base = yubin_core::output_stem(Path::new(p));
            let mut stem = base.clone();
            let mut n = 1u32;
            while used.contains(&stem.to_lowercase()) {
                n += 1;
                stem = format!("{base}-{n}");
            }
            used.insert(stem.to_lowercase());
            stem
        })
        .collect()
}

/// Nama dasar file biasa: tidak kosong, tanpa pemisah path, karakter kontrol, atau karakter yang
/// dilarang di Windows (`:` membuat path drive-relatif). Dipakai sebelum `out_dir.join(...)`.
/// Aturan lengkap (nama perangkat Windows dan lain-lain) tetap ada di core (`output_stem`
/// ditolak `invalid_request` oleh `convert_pst`).
pub fn is_plain_name(s: &str) -> bool {
    !s.trim().is_empty()
        && s != "."
        && s != ".."
        && !s
            .chars()
            .any(|c| c.is_control() || "/\\<>:\"|?*".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Vec<String> {
        v.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn same_name_from_other_folders_gets_suffixes() {
        let r = plan_outputs(&p(&["/a/Arsip.pst", "/b/Arsip.pst", "/c/arsip.PST"]));
        assert_eq!(r, ["Arsip", "Arsip-2", "arsip-3"]);
    }

    #[test]
    fn suffixed_name_in_the_list_never_collides() {
        let r = plan_outputs(&p(&["/a/Arsip.pst", "/b/Arsip.pst", "/c/Arsip-2.pst"]));
        assert_eq!(r, ["Arsip", "Arsip-2", "Arsip-2-2"]);
        let r = plan_outputs(&p(&["/c/Arsip-2.pst", "/a/Arsip.pst", "/b/Arsip.pst"]));
        assert_eq!(r, ["Arsip-2", "Arsip", "Arsip-3"]);
    }

    #[test]
    fn result_is_always_unique_case_insensitively() {
        let input = p(&[
            "/1/A.pst",
            "/2/a.pst",
            "/3/A-2.pst",
            "/4/a-2.pst",
            "/5/A.pst",
            "/6/A-3.pst",
        ]);
        let r = plan_outputs(&input);
        let set: HashSet<String> = r.iter().map(|s| s.to_lowercase()).collect();
        assert_eq!(set.len(), r.len(), "{r:?}");
    }

    #[test]
    fn empty_and_single() {
        assert!(plan_outputs(&[]).is_empty());
        assert_eq!(plan_outputs(&p(&["/x/Kantor lama.pst"])), ["Kantor lama"]);
    }

    #[test]
    fn plain_names() {
        assert!(is_plain_name("Arsip 2023"));
        assert!(is_plain_name("日本語-2"));
        for bad in [
            "", " ", ".", "..", "a/b", "a\\b", "C:x", "a\0b", "a\nb", "a*b", "a|b",
        ] {
            assert!(!is_plain_name(bad), "{bad:?}");
        }
    }
}
