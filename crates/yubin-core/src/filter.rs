//! Filter konversi: folder (pilih/kecualikan), rentang tanggal, dan subjek.
//!
//! - Folder dihitung di tingkat rencana (`layout::plan`) sebelum job mulai; folder yang tidak
//!   terpilih tidak dibuka.
//! - Tanggal dan subjek dievaluasi per pesan setelah properti pesan dibaca dan sebelum lampiran
//!   dibaca (lihat `pst::PstReader::read_message`).
//! - Kata kunci subjek tidak pernah ditulis ke log atau pesan error; hanya jumlahnya.

use crate::error::{Error, Result};
use crate::layout::PlannedFolder;
use crate::mime;
use crate::model::MessageData;
use crate::pst::FolderNode;
use crate::timefmt::format_rfc3339_utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Pilihan filter dari pemanggil (UI atau CLI). Semua kosong berarti tanpa filter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Filter {
    /// NID folder yang dipilih; subfolder ikut. Kosong berarti semua folder.
    pub folders: Vec<u32>,
    /// NID folder yang dipilih persis: hanya folder itu sendiri, subfolder tidak ikut. Digabung
    /// (union) dengan `folders`; untuk pola bebas dari UI (induk ya, anak tidak, cucu ya).
    pub folders_exact: Vec<u32>,
    /// NID folder yang dikecualikan (beserta subfolder); menang atas `folders` dan `folders_exact`.
    pub exclude_folders: Vec<u32>,
    /// Batas bawah tanggal terima (inklusif), epoch UTC detik.
    pub since: Option<i64>,
    /// Batas atas tanggal terima (eksklusif), epoch UTC detik.
    pub until: Option<i64>,
    /// Kata kunci subjek; cocok bila subjek mengandung salah satunya. Entri kosong diabaikan.
    pub subjects: Vec<String>,
}

/// Mengapa sebuah pesan tersaring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterReason {
    /// Di luar rentang `[since, until)`.
    Date,
    /// Pesan tanpa tanggal sama sekali saat filter tanggal aktif.
    DateMissing,
    /// Subjek tidak memuat satu pun kata kunci.
    Subject,
}

impl Filter {
    /// Filter tingkat pesan (tanggal atau subjek) aktif.
    pub fn has_message_filter(&self) -> bool {
        self.since.is_some() || self.until.is_some() || self.subjects.iter().any(|s| !s.is_empty())
    }

    fn has_folder_selection(&self) -> bool {
        !self.folders.is_empty()
            || !self.folders_exact.is_empty()
            || !self.exclude_folders.is_empty()
    }

    pub fn is_active(&self) -> bool {
        self.has_folder_selection() || self.has_message_filter()
    }

    /// Ringkasan untuk log, tanpa isi kata kunci.
    pub fn summary(&self) -> Option<String> {
        if !self.is_active() {
            return None;
        }
        let mut parts = Vec::new();
        if self.has_folder_selection() {
            parts.push(format!("folder dipilih {}", self.folders.len()));
            if !self.folders_exact.is_empty() {
                parts.push(format!("dipilih persis {}", self.folders_exact.len()));
            }
            parts.push(format!("dikecualikan {}", self.exclude_folders.len()));
        }
        if self.since.is_some() || self.until.is_some() {
            let f = |v: Option<i64>| v.map_or_else(String::new, format_rfc3339_utc);
            parts.push(format!("tanggal {}..{}", f(self.since), f(self.until)));
        }
        let n = self.subjects.iter().filter(|s| !s.is_empty()).count();
        if n > 0 {
            parts.push(format!("subjek {n} kata kunci"));
        }
        Some(format!("filter: {}", parts.join(", ")))
    }

    /// Menyiapkan filter untuk satu job: memeriksa ID folder terhadap pohon PST dan
    /// menghitung folder terpilih (sejajar dengan `plan`). Gagal sebelum ada berkas ditulis.
    pub(crate) fn compile(&self, tree: &FolderNode, plan: &[PlannedFolder]) -> Result<Compiled> {
        let mut known = HashSet::new();
        collect_ids(tree, &mut known);
        known.remove(&tree.nid);
        for id in self
            .folders
            .iter()
            .chain(&self.folders_exact)
            .chain(&self.exclude_folders)
        {
            if !known.contains(id) {
                return Err(Error::UnknownFolder(*id));
            }
        }
        Ok(Compiled {
            selected: select_folders(
                plan,
                &self.folders,
                &self.folders_exact,
                &self.exclude_folders,
            ),
            since: self.since,
            until: self.until,
            subjects: self
                .subjects
                .iter()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_lowercase())
                .collect(),
        })
    }
}

fn collect_ids(n: &FolderNode, out: &mut HashSet<u32>) {
    out.insert(n.nid);
    for c in &n.children {
        collect_ids(c, out);
    }
}

/// Folder terpilih = (turunan dari `include` ∪ folder di `exact` itu sendiri, atau semua bila
/// keduanya kosong) dikurangi turunan dari `exclude`. "Turunan" mencakup folder itu sendiri.
/// `plan` berurutan pre-order, jadi leluhur sebuah folder adalah entri sebelumnya yang
/// `depth`-nya lebih kecil.
pub fn select_folders(
    plan: &[PlannedFolder],
    include: &[u32],
    exact: &[u32],
    exclude: &[u32],
) -> Vec<bool> {
    // (depth, dalam include, dalam exclude) untuk rantai leluhur terbuka.
    let mut stack: Vec<(usize, bool, bool)> = Vec::new();
    let mut out = Vec::with_capacity(plan.len());
    let all = include.is_empty() && exact.is_empty();
    for f in plan {
        while stack.last().is_some_and(|(d, _, _)| *d >= f.depth) {
            stack.pop();
        }
        let (inc_up, exc_up) = stack.last().map_or((false, false), |(_, i, e)| (*i, *e));
        let inc = inc_up || include.contains(&f.nid);
        let exc = exc_up || exclude.contains(&f.nid);
        stack.push((f.depth, inc, exc));
        let chosen = inc || exact.contains(&f.nid);
        out.push((all || chosen) && !exc);
    }
    out
}

/// Filter yang sudah divalidasi dan dinormalkan untuk satu job.
#[derive(Debug, Clone)]
pub(crate) struct Compiled {
    /// Sejajar dengan `plan`.
    pub selected: Vec<bool>,
    since: Option<i64>,
    until: Option<i64>,
    /// Sudah `to_lowercase()`, tanpa entri kosong.
    subjects: Vec<String>,
}

impl Compiled {
    /// `Some(alasan)` bila pesan harus dibuang. Tanggal memakai sumber yang sama dengan `date`
    /// dan `mtime` di `.meta` (`mime::meta_date_unix`); subjek setelah prefiks dibuang.
    pub fn check(&self, msg: &MessageData) -> Option<FilterReason> {
        if self.since.is_some() || self.until.is_some() {
            let Some(d) = mime::meta_date_unix(msg) else {
                return Some(FilterReason::DateMissing);
            };
            if self.since.is_some_and(|s| d < s) || self.until.is_some_and(|u| d >= u) {
                return Some(FilterReason::Date);
            }
        }
        if !self.subjects.is_empty() {
            let subject = msg
                .subject
                .as_deref()
                .map(|s| mime::clean_subject(s).to_lowercase())
                .unwrap_or_default();
            if !self.subjects.iter().any(|k| subject.contains(k.as_str())) {
                return Some(FilterReason::Subject);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::plan;

    fn node(nid: u32, name: &str, children: Vec<FolderNode>) -> FolderNode {
        FolderNode {
            nid,
            name: name.into(),
            container_class: Some("IPF.Note".into()),
            item_count: 2,
            children,
            error: None,
        }
    }

    /// root(0) → Inbox(1){ A(2){ A1(3) }, B(4) }, Sent Items(5), Lain(6){ L1(7) }
    fn tree() -> FolderNode {
        node(
            0,
            "root",
            vec![
                node(
                    1,
                    "Inbox",
                    vec![
                        node(2, "A", vec![node(3, "A1", vec![])]),
                        node(4, "B", vec![]),
                    ],
                ),
                node(5, "Sent Items", vec![]),
                node(6, "Lain", vec![node(7, "L1", vec![])]),
            ],
        )
    }

    fn selected_paths(include: &[u32], exclude: &[u32]) -> Vec<String> {
        selected_with_exact(include, &[], exclude)
    }

    fn selected_with_exact(include: &[u32], exact: &[u32], exclude: &[u32]) -> Vec<String> {
        let t = tree();
        let p = plan(&t, None);
        let sel = select_folders(&p, include, exact, exclude);
        p.iter()
            .zip(sel)
            .filter(|(_, s)| *s)
            .map(|(f, _)| f.path.clone())
            .collect()
    }

    #[test]
    fn empty_selection_means_every_folder() {
        assert_eq!(
            selected_paths(&[], &[]),
            [
                "Inbox",
                "Inbox/A",
                "Inbox/A/A1",
                "Inbox/B",
                "Sent",
                "Lain",
                "Lain/L1"
            ]
        );
    }

    #[test]
    fn choosing_a_folder_includes_its_subfolders() {
        assert_eq!(
            selected_paths(&[1], &[]),
            ["Inbox", "Inbox/A", "Inbox/A/A1", "Inbox/B"]
        );
        // Subfolder saja: induknya tidak ikut.
        assert_eq!(selected_paths(&[2], &[]), ["Inbox/A", "Inbox/A/A1"]);
        assert_eq!(selected_paths(&[3, 5], &[]), ["Inbox/A/A1", "Sent"]);
    }

    #[test]
    fn exclusion_wins_over_selection_and_covers_descendants() {
        assert_eq!(
            selected_paths(&[1], &[2]),
            ["Inbox", "Inbox/B"],
            "A dan A1 keluar"
        );
        assert_eq!(
            selected_paths(&[3], &[1]),
            Vec::<String>::new(),
            "induk dikecualikan walau anak dipilih eksplisit"
        );
        assert_eq!(
            selected_paths(&[], &[1, 6]),
            ["Sent"],
            "tanpa pilihan: semua kecuali yang dikecualikan"
        );
    }

    #[test]
    fn exact_selection_is_not_recursive() {
        // Induk ya (1), anak tidak (2), cucu ya (3): pola bebas dari UI.
        assert_eq!(
            selected_with_exact(&[], &[1, 3], &[]),
            ["Inbox", "Inbox/A/A1"]
        );
        // Satu folder persis: subfoldernya tidak ikut.
        assert_eq!(selected_with_exact(&[], &[2], &[]), ["Inbox/A"]);
        // Daftar persis saja tidak berarti "semua".
        assert_eq!(selected_with_exact(&[], &[5], &[]), ["Sent"]);
    }

    #[test]
    fn exact_selection_unions_with_recursive_selection() {
        assert_eq!(
            selected_with_exact(&[2], &[5, 7], &[]),
            ["Inbox/A", "Inbox/A/A1", "Sent", "Lain/L1"]
        );
        // Persis di dalam pohon yang sudah dipilih rekursif: tidak menggandakan.
        assert_eq!(
            selected_with_exact(&[1], &[2], &[]),
            ["Inbox", "Inbox/A", "Inbox/A/A1", "Inbox/B"]
        );
    }

    #[test]
    fn exclusion_wins_over_exact_selection() {
        // Pengecualian menutup folder dan turunannya, walau dipilih persis.
        assert_eq!(selected_with_exact(&[], &[1, 3, 5], &[1]), ["Sent"]);
        assert_eq!(selected_with_exact(&[], &[2], &[2]), Vec::<String>::new());
        assert_eq!(
            selected_with_exact(&[1], &[5], &[2]),
            ["Inbox", "Inbox/B", "Sent"]
        );
    }

    #[test]
    fn unknown_exact_ids_are_rejected_and_count_as_active() {
        let t = tree();
        let p = plan(&t, None);
        let f = Filter {
            folders_exact: vec![1, 99],
            ..Filter::default()
        };
        assert!(f.is_active());
        assert!(matches!(f.compile(&t, &p), Err(Error::UnknownFolder(99))));
    }

    #[test]
    fn unknown_folder_ids_are_rejected_before_any_work() {
        let t = tree();
        let p = plan(&t, None);
        let f = Filter {
            folders: vec![1, 99],
            ..Filter::default()
        };
        assert!(matches!(f.compile(&t, &p), Err(Error::UnknownFolder(99))));
        let f = Filter {
            exclude_folders: vec![0], // akar IPM bukan folder yang bisa dipilih
            ..Filter::default()
        };
        assert!(matches!(f.compile(&t, &p), Err(Error::UnknownFolder(0))));
        let f = Filter {
            folders: vec![7], // turunan folder yang dilewati tetap dikenal
            ..Filter::default()
        };
        assert!(f.compile(&t, &p).is_ok());
    }

    fn ft(unix: i64) -> i64 {
        (unix + 11_644_473_600) * 10_000_000
    }

    fn msg(subject: Option<&str>, delivery_unix: Option<i64>) -> MessageData {
        MessageData {
            subject: subject.map(str::to_string),
            delivery_time: delivery_unix.map(ft),
            ..MessageData::default()
        }
    }

    fn compiled(f: &Filter) -> Compiled {
        let t = tree();
        let p = plan(&t, None);
        f.compile(&t, &p).expect("compile")
    }

    #[test]
    fn date_range_is_inclusive_since_exclusive_until() {
        let c = compiled(&Filter {
            since: Some(1000),
            until: Some(2000),
            ..Filter::default()
        });
        assert_eq!(c.check(&msg(None, Some(999))), Some(FilterReason::Date));
        assert_eq!(c.check(&msg(None, Some(1000))), None);
        assert_eq!(c.check(&msg(None, Some(1999))), None);
        assert_eq!(c.check(&msg(None, Some(2000))), Some(FilterReason::Date));
        let only_since = compiled(&Filter {
            since: Some(1000),
            ..Filter::default()
        });
        assert_eq!(only_since.check(&msg(None, Some(5_000_000_000))), None);
    }

    #[test]
    fn dateless_message_is_filtered_only_when_a_date_filter_is_active() {
        let dateless = msg(Some("x"), None);
        assert!(dateless.delivery_time.is_none());
        let c = compiled(&Filter {
            until: Some(2000),
            ..Filter::default()
        });
        assert_eq!(c.check(&dateless), Some(FilterReason::DateMissing));
        assert_eq!(compiled(&Filter::default()).check(&dateless), None);
    }

    #[test]
    fn date_uses_the_same_source_as_meta() {
        // delivery → submit → creation → modification, sama dengan `.meta`.
        let c = compiled(&Filter {
            since: Some(1000),
            ..Filter::default()
        });
        let m = MessageData {
            submit_time: Some(ft(500)),
            creation_time: Some(ft(5000)),
            ..MessageData::default()
        };
        assert_eq!(
            c.check(&m),
            Some(FilterReason::Date),
            "submit 500 menang atas creation"
        );
        // Tanggal sebelum 1970 dianggap 1, seperti `.meta`.
        let old = msg(None, Some(-5));
        assert_eq!(mime::meta_date_unix(&old), Some(1));
    }

    #[test]
    fn subject_matches_case_insensitively_with_unicode_and_after_prefix() {
        let c = compiled(&Filter {
            subjects: vec!["LAPORAN".into(), "straße".into(), String::new()],
            ..Filter::default()
        });
        assert_eq!(c.check(&msg(Some("Re: laporan bulanan"), Some(1))), None);
        assert_eq!(
            c.check(&msg(Some("STRASSE"), Some(1))),
            Some(FilterReason::Subject)
        );
        assert_eq!(c.check(&msg(Some("Die STRAßE"), Some(1))), None);
        assert_eq!(
            c.check(&msg(Some("Tidak cocok"), Some(1))),
            Some(FilterReason::Subject)
        );
        assert_eq!(c.check(&msg(None, Some(1))), Some(FilterReason::Subject));
        // Prefiks `\u{1}` + satu karakter dibuang sebelum dicocokkan.
        assert_eq!(c.check(&msg(Some("\u{1}RLaporan"), Some(1))), None);
        let hidden = compiled(&Filter {
            subjects: vec!["x".into()],
            ..Filter::default()
        });
        assert_eq!(
            hidden.check(&msg(Some("\u{1}xAbc"), Some(1))),
            Some(FilterReason::Subject),
            "penanda prefiks bukan bagian subjek"
        );
    }

    #[test]
    fn summary_has_counts_and_never_the_keywords() {
        assert_eq!(Filter::default().summary(), None);
        let f = Filter {
            folders: vec![1, 2],
            folders_exact: Vec::new(),
            exclude_folders: vec![3],
            since: Some(1_704_067_200),
            until: Some(1_735_689_600),
            subjects: vec!["rahasia".into(), "gaji".into(), "x".into()],
        };
        let s = f.summary().expect("summary");
        assert_eq!(
            s,
            "filter: folder dipilih 2, dikecualikan 1, tanggal 2024-01-01T00:00:00Z..2025-01-01T00:00:00Z, subjek 3 kata kunci"
        );
        assert!(!s.contains("rahasia") && !s.contains("gaji"));
        let e = Filter {
            folders_exact: vec![4, 5, 6],
            ..Filter::default()
        };
        assert_eq!(
            e.summary().as_deref(),
            Some("filter: folder dipilih 0, dipilih persis 3, dikecualikan 0")
        );
    }
}
