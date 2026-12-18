//! Tes integrasi preview (`PstSession`: inspect, list, preview) dan filter `convert` pada fixture
//! sintetis. Isi TGZ dan hitungan log diperiksa per entri.

#[path = "../../../tests/fixtures/archive.rs"]
mod archive;
#[path = "../../../tests/fixtures/synthetic.rs"]
mod synthetic;

use archive::{Archive, read_tgz};
use mail_parser::MessageParser;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use synthetic::unix_of_hour;
use yubin_core::{
    ConvertOptions, Error, Filter, FolderReport, JobReport, MessagePreview, Progress, PstSession,
    convert_folder, convert_pst, inspect_pst,
};

struct Env {
    _dir: tempfile::TempDir,
    pst: PathBuf,
    out: PathBuf,
}

fn env(extended: bool) -> Env {
    let dir = tempfile::tempdir().expect("tmp");
    let pst = dir.path().join("fixture.pst");
    if extended {
        synthetic::build_extended(&pst).expect("fixture");
    } else {
        synthetic::build(&pst).expect("fixture");
    }
    let out = dir.path().join("out");
    Env {
        _dir: dir,
        pst,
        out,
    }
}

fn flat(folders: &[FolderReport], out: &mut Vec<FolderReport>) {
    for f in folders {
        out.push(f.clone());
        flat(&f.children, out);
    }
}

fn all_folders(path: &Path) -> Vec<FolderReport> {
    let mut v = Vec::new();
    flat(&inspect_pst(path).expect("inspect").folders, &mut v);
    v
}

/// ID folder menurut `zimbra_path` (path tujuan).
fn id_of(path: &Path, zimbra_path: &str) -> u32 {
    all_folders(path)
        .into_iter()
        .find(|f| f.zimbra_path.as_deref() == Some(zimbra_path))
        .unwrap_or_else(|| panic!("folder {zimbra_path}"))
        .id
}

fn run(e: &Env, filter: Filter) -> Result<JobReport, Error> {
    convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions {
            filter,
            ..ConvertOptions::default()
        },
        &mut |_| {},
        &AtomicBool::new(false),
    )
}

fn ok(e: &Env, filter: Filter) -> (JobReport, Archive) {
    let r = run(e, filter).expect("convert");
    (r, read_tgz(&e.out.join("fixture.tgz")))
}

fn parse(data: &[u8]) -> mail_parser::Message<'_> {
    MessageParser::default().parse(data).expect("eml")
}

fn subjects_in(a: &Archive, folder: &str) -> BTreeSet<String> {
    a.entries
        .iter()
        .filter(|e| e.name.ends_with(".eml"))
        .filter(|e| e.name.rsplit_once('/').map(|x| x.0) == Some(folder))
        .map(|e| parse(&e.data).subject().unwrap_or("").to_string())
        .collect()
}

fn folders_with_eml(a: &Archive) -> BTreeSet<String> {
    a.emls_by_folder().into_keys().collect()
}

fn stat<'a>(r: &'a JobReport, path: &str) -> &'a yubin_core::log::FolderStat {
    r.folders
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("stat {path}"))
}

/// `ditulis + dilewati (di luar lingkup) + dilewati (filter) + gagal = item_count` per folder.
fn assert_accounting(r: &JobReport) {
    for f in &r.folders {
        assert_eq!(
            f.written + f.skipped_out_of_scope + f.skipped_filter + f.failed,
            f.items,
            "akuntansi folder {}",
            f.path
        );
    }
}

// ---- inspect: id dan zimbra_path -----------------------------------------------------------

#[test]
fn inspect_reports_stable_ids_and_destination_paths() {
    let e = env(false);
    let all = all_folders(&e.pst);
    let ids: BTreeSet<u32> = all.iter().map(|f| f.id).collect();
    assert_eq!(ids.len(), all.len(), "ID unik");
    let again: Vec<u32> = all_folders(&e.pst).iter().map(|f| f.id).collect();
    assert_eq!(
        again,
        all.iter().map(|f| f.id).collect::<Vec<_>>(),
        "stabil"
    );
    let path = |name: &str| {
        all.iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .zimbra_path
            .clone()
    };
    assert_eq!(path("Inbox").as_deref(), Some("Inbox"));
    assert_eq!(path("Sent Items").as_deref(), Some("Sent"));
    assert_eq!(path("Deleted Items").as_deref(), Some("Trash"));
    assert_eq!(path("A/B folder").as_deref(), Some("A_B folder"));
    assert_eq!(path("Proyek 2026").as_deref(), Some("Inbox/Proyek 2026"));
    // Folder tanpa `PR_CONTAINER_CLASS` dianggap folder email; item kontaknya yang dilewati.
    assert_eq!(path("Contacts").as_deref(), Some("Contacts"));
    let v = serde_json::to_value(&all[0]).expect("json");
    assert!(v["id"].is_u64() && v.get("zimbra_path").is_some());
}

// ---- list_messages --------------------------------------------------------------------------

#[test]
fn list_matches_inspect_and_pages_are_consistent() {
    let e = env(true);
    let s = PstSession::open(&e.pst).expect("open");
    for f in all_folders(&e.pst) {
        let p = s.list_messages(f.id, 0, 1000).expect("list");
        assert_eq!(p.total, f.items, "total {}", f.name);
        assert_eq!(p.items.len() as u64, f.items.min(1000), "{}", f.name);
        assert!(p.missing_columns.is_empty(), "{:?}", p.missing_columns);
    }
    let paging = id_of(&e.pst, "Paging");
    let mut ids = Vec::new();
    let mut subjects = Vec::new();
    for (offset, want) in [(0u64, 100usize), (100, 100), (200, 50), (250, 0), (999, 0)] {
        let p = s.list_messages(paging, offset, 100).expect("page");
        assert_eq!(p.total, synthetic::PAGING_COUNT as u64);
        assert_eq!(p.offset, offset);
        assert_eq!(p.items.len(), want, "offset {offset}");
        ids.extend(p.items.iter().map(|m| m.id));
        subjects.extend(p.items.iter().filter_map(|m| m.subject.clone()));
    }
    let unique: BTreeSet<u32> = ids.iter().copied().collect();
    assert_eq!(
        unique.len(),
        synthetic::PAGING_COUNT,
        "halaman tidak tumpang tindih"
    );
    let whole = s.list_messages(paging, 0, 1000).expect("all");
    assert_eq!(
        whole.items.iter().map(|m| m.id).collect::<Vec<_>>(),
        ids,
        "urutan stabil"
    );
    assert_eq!(subjects.len(), synthetic::PAGING_COUNT);
    assert!(
        subjects.iter().all(|s| s.starts_with("Item ")),
        "{subjects:?}"
    );
    // Halaman di tengah sama dengan irisan daftar penuh.
    let mid = s.list_messages(paging, 37, 11).expect("mid");
    assert_eq!(
        mid.items.iter().map(|m| m.id).collect::<Vec<_>>(),
        ids[37..48].to_vec()
    );
}

#[test]
fn list_summaries_carry_display_fields_from_the_contents_table() {
    let e = env(false);
    let s = PstSession::open(&e.pst).expect("open");
    let inbox = id_of(&e.pst, "Inbox");
    let p = s.list_messages(inbox, 0, 100).expect("list");
    assert_eq!(p.items.len(), 9);
    assert!(p.items.iter().all(|m| m.class == "IPM.Note"));
    assert!(
        p.items
            .iter()
            .all(|m| !m.subject.as_deref().unwrap_or("").starts_with('\u{1}'))
    );
    let by = |subject: &str| {
        p.items
            .iter()
            .find(|m| m.subject.as_deref() == Some(subject))
            .unwrap_or_else(|| panic!("{subject}"))
    };
    let m1 = by("Plain text only");
    assert_eq!(m1.received, Some(unix_of_hour(0)));
    assert_eq!(m1.sender.as_deref(), Some("Alice Contoh"));
    assert!(!m1.unread && !m1.has_attachments);
    assert!(m1.size.is_some_and(|n| n > 0));
    assert!(
        by("Rapat – 会議 ✓ HTML").unread,
        "satu-satunya yang belum dibaca"
    );
    assert_eq!(p.items.iter().filter(|m| m.unread).count(), 1);
    assert!(by("Dengan lampiran").has_attachments);
    assert!(by("Meneruskan pesan sebagai lampiran").has_attachments);
    assert_eq!(p.items.iter().filter(|m| m.has_attachments).count(), 2);
    // Kontak: kelasnya terlihat di daftar.
    let contacts = id_of_name(&e.pst, "Contacts");
    let c = s.list_messages(contacts, 0, 10).expect("contacts");
    assert_eq!(c.items[0].class, "IPM.Contact");
    // JSON snake_case.
    let v = serde_json::to_value(&p).expect("json");
    assert!(v["items"][0]["has_attachments"].is_boolean());
    assert!(v["total"].is_u64() && v["offset"].is_u64());
}

fn id_of_name(path: &Path, name: &str) -> u32 {
    all_folders(path)
        .into_iter()
        .find(|f| f.name == name)
        .expect("folder")
        .id
}

// ---- message_preview ------------------------------------------------------------------------

fn fmt_addrs(a: Option<mail_parser::AddressList<'_>>) -> Option<String> {
    let a = a?;
    Some(
        a.mailboxes()
            .map(|x| match x.name() {
                Some(n) => format!("{n} <{}>", x.address().unwrap_or("")),
                None => x.address().unwrap_or("").to_string(),
            })
            .collect::<Vec<_>>()
            .join(", "),
    )
}

fn previews(e: &Env, folder: &str) -> Vec<MessagePreview> {
    let s = PstSession::open(&e.pst).expect("open");
    let id = id_of(&e.pst, folder);
    s.list_messages(id, 0, 1000)
        .expect("list")
        .items
        .iter()
        .map(|m| s.message_preview(m.id).expect("preview"))
        .collect()
}

#[test]
fn preview_matches_the_converted_eml_for_every_inbox_message() {
    let e = env(false);
    let (_, a) = ok(&e, Filter::default());
    let inbox: Vec<_> = a
        .entries
        .iter()
        .filter(|x| {
            x.name.ends_with(".eml")
                && x.name.starts_with("Inbox/")
                && x.name.matches('/').count() == 1
        })
        .collect();
    assert_eq!(inbox.len(), 9);
    let pv = previews(&e, "Inbox");
    assert_eq!(pv.len(), 9);
    for p in &pv {
        let subj = p.headers.subject.clone().expect("subjek");
        let raw = inbox
            .iter()
            .find(|x| parse(&x.data).subject() == Some(subj.as_str()))
            .unwrap_or_else(|| panic!("eml untuk {subj}"));
        let m = parse(&raw.data);
        assert_eq!(p.headers.from, fmt_addrs(m.from()), "From {subj}");
        assert_eq!(p.headers.to, fmt_addrs(m.to()), "To {subj}");
        assert_eq!(p.headers.cc, fmt_addrs(m.cc()), "Cc {subj}");
        assert_eq!(p.headers.bcc, fmt_addrs(m.bcc()), "Bcc {subj}");
        assert_eq!(
            p.headers.date,
            m.date().map(|d| d.to_timestamp()),
            "Date {subj}"
        );
        // Lampiran: nama dan ukuran sama dengan part di `.eml` (kecuali pesan tersemat).
        let mut want: Vec<(String, Option<usize>)> = m
            .attachments()
            .filter(|x| x.content_id().is_none())
            .map(|x| {
                (
                    x.attachment_name().unwrap_or("").to_string(),
                    if x.is_message() {
                        None
                    } else {
                        Some(x.decoded().len())
                    },
                )
            })
            .collect();
        want.sort();
        let mut got: Vec<(String, Option<usize>)> = p
            .attachments
            .iter()
            .filter(|x| !x.inline)
            .map(|x| {
                (
                    x.name.clone(),
                    if x.embedded_message {
                        None
                    } else {
                        x.size.map(|n| n as usize)
                    },
                )
            })
            .collect();
        got.sort();
        assert_eq!(got, want, "lampiran {subj}");
        assert_eq!(
            p.attachments.iter().filter(|x| x.inline).count(),
            usize::from(subj == "Dengan lampiran")
        );
        assert_eq!(
            p.body_text.as_deref().map(str::trim),
            m.body_text(0)
                .as_deref()
                .map(str::trim)
                .filter(|_| p.body_text.is_some()),
            "teks {subj}"
        );
        if let Some(h) = &p.body_html {
            assert_eq!(
                h.trim(),
                m.body_html(0).expect("html eml").trim(),
                "html {subj}"
            );
        }
    }
}

#[test]
fn preview_details_follow_the_adr_rules() {
    let e = env(false);
    let pv = previews(&e, "Inbox");
    let by = |s: &str| {
        pv.iter()
            .find(|p| p.headers.subject.as_deref() == Some(s))
            .unwrap_or_else(|| panic!("{s}"))
    };
    // Header dibangun dari properti MAPI.
    let p = by("Rapat – 会議 ✓ HTML");
    assert_eq!(
        p.headers.from.as_deref(),
        Some("Alice Contoh <alice@example.test>")
    );
    assert_eq!(
        p.headers.bcc.as_deref(),
        Some("Dewi Rahasia <dewi@example.test>")
    );
    assert_eq!(p.headers.date, Some(unix_of_hour(1) - 60));
    assert_eq!(p.received, Some(unix_of_hour(1)));
    assert!(p.unread);
    assert!(
        p.body_html
            .as_deref()
            .is_some_and(|h| h.contains("Halo <b>dunia</b>"))
    );
    assert_eq!(p.body_text.as_deref(), Some("Versi teks dari HTML"));
    // Header transport asli: subjek RFC 2047 di-decode, Date dari header.
    let p = by("Balasan: header asli");
    assert_eq!(
        p.headers.date,
        Some(unix_of_hour(4)),
        "Mon, 1 Jan 2024 11:00:00 +0700"
    );
    // RTF berisi HTML: HTML hasil de-enkapsulasi, tanpa disanitasi.
    let p = by("RTF berisi HTML");
    assert!(
        p.body_html
            .as_deref()
            .is_some_and(|h| h.contains("Halo dari RTF é")),
        "{:?}",
        p.body_html
    );
    assert!(p.notes.iter().any(|n| n == "html_from_rtf"));
    // RTF asli: tidak ada HTML.
    assert!(by("RTF asli").body_html.is_none());
    // Pesan tersemat: metadata saja.
    let p = by("Meneruskan pesan sebagai lampiran");
    assert_eq!(p.attachments.len(), 1);
    let a = &p.attachments[0];
    assert!(
        a.embedded_message && a.mime_type == "message/rfc822" && a.name.ends_with(".eml"),
        "{a:?}"
    );
    // Lampiran biasa dan inline: nama, tipe, ukuran.
    let p = by("Dengan lampiran");
    let names: Vec<(&str, &str, bool)> = p
        .attachments
        .iter()
        .map(|a| (a.name.as_str(), a.mime_type.as_str(), a.inline))
        .collect();
    assert_eq!(
        names,
        [
            ("catatan.txt", "text/plain", false),
            ("data biner ü.bin", "application/octet-stream", false),
            ("logo.png", "image/png", true),
            ("kosong.dat", "application/octet-stream", false),
        ]
    );
    assert_eq!(p.attachments[1].size, Some(300 * 1024));
    assert_eq!(p.attachments[3].size, Some(0));
    assert_eq!(
        p.attachments.iter().map(|a| a.index).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
}

#[test]
fn preview_never_carries_attachment_bytes_and_draft_has_no_sender() {
    let e = env(false);
    let pv = previews(&e, "Inbox");
    let p = pv
        .iter()
        .find(|p| p.headers.subject.as_deref() == Some("Dengan lampiran"))
        .expect("pesan");
    let json = serde_json::to_string(p).expect("json");
    assert!(
        json.len() < 4000,
        "JSON {} byte: data lampiran ikut?",
        json.len()
    );
    assert!(!json.contains("isi lampiran teks"));
    let d = previews(&e, "Drafts");
    assert_eq!(d[0].headers.from, None);
}

#[test]
fn panic_free_errors_for_bad_message_ids() {
    let e = env(false);
    let s = PstSession::open(&e.pst).expect("open");
    let inbox = id_of(&e.pst, "Inbox");
    assert!(matches!(
        s.message_preview(inbox),
        Err(Error::UnknownMessage(_))
    ));
    assert!(matches!(
        s.message_preview(0),
        Err(Error::UnknownMessage(_))
    ));
    assert!(s.inspect().is_ok(), "sesi tetap hidup");
}

// ---- filter folder --------------------------------------------------------------------------

const LONG: &str =
    "Laporan tahunan 日本語 ☕ café Laporan tahunan 日本語 ☕ café Laporan tahunan 日本語 ☕ café";

#[test]
fn selecting_a_folder_converts_it_with_subfolders_only() {
    let e = env(false);
    let inbox = id_of(&e.pst, "Inbox");
    let mut started = 0;
    let r = convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions {
            filter: Filter {
                folders: vec![inbox],
                ..Filter::default()
            },
            ..ConvertOptions::default()
        },
        &mut |p| {
            if let Progress::Started { total_items, .. } = p {
                started = *total_items;
            }
        },
        &AtomicBool::new(false),
    )
    .expect("convert");
    let a = read_tgz(&e.out.join("fixture.tgz"));
    assert_eq!(
        folders_with_eml(&a),
        BTreeSet::from([
            "Inbox".to_string(),
            "Inbox/Proyek 2026".to_string(),
            format!("Inbox/{LONG}")
        ])
    );
    assert_eq!(started, 9 + 1 + 1, "total_items = item di folder terpilih");
    assert_eq!(r.total_written(), 11);
    assert_accounting(&r);
    // Folder lain tidak dibuka: seluruh itemnya "dilewati (filter)".
    assert_eq!(stat(&r, "Sent").skipped_filter, 1);
    assert_eq!(stat(&r, "Sent").read, 0);
    assert_eq!(stat(&r, "Contacts").skipped_filter, 1);
    assert_eq!(stat(&r, "Contacts").skipped_out_of_scope, 0);
    assert_eq!(r.total_skipped(), 0);
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert!(
        log.contains("Filter   : folder dipilih 1, dikecualikan 0"),
        "{log}"
    );
}

#[test]
fn exclusion_wins_over_selection_and_excluded_folders_are_not_written() {
    let e = env(false);
    let inbox = id_of(&e.pst, "Inbox");
    let proyek = id_of(&e.pst, "Inbox/Proyek 2026");
    let (r, a) = ok(
        &e,
        Filter {
            folders: vec![inbox, proyek],
            exclude_folders: vec![proyek],
            ..Filter::default()
        },
    );
    assert_eq!(
        folders_with_eml(&a),
        BTreeSet::from(["Inbox".to_string(), format!("Inbox/{LONG}")])
    );
    assert!(
        a.entries
            .iter()
            .all(|x| !x.name.starts_with("Inbox/Proyek 2026")),
        "tidak ada .eml maupun .meta folder"
    );
    assert_eq!(stat(&r, "Inbox/Proyek 2026").skipped_filter, 1);
    assert_accounting(&r);
}

#[test]
fn excluding_without_a_selection_keeps_everything_else() {
    let e = env(false);
    let inbox = id_of(&e.pst, "Inbox");
    let (r, a) = ok(
        &e,
        Filter {
            exclude_folders: vec![inbox],
            ..Filter::default()
        },
    );
    let f = folders_with_eml(&a);
    assert!(
        f.iter().all(|p| p != "Inbox" && !p.starts_with("Inbox/")),
        "{f:?}"
    );
    assert!(f.contains("Sent") && f.contains("Trash") && f.contains("Parent Kosong/Anak"));
    assert_eq!(r.total_written(), 17 - 11);
    assert_accounting(&r);
}

#[test]
fn unselected_parent_is_not_written_but_selected_child_keeps_its_path() {
    let e = env(false);
    let anak = id_of(&e.pst, "Parent Kosong/Anak");
    let (r, a) = ok(
        &e,
        Filter {
            folders: vec![anak],
            ..Filter::default()
        },
    );
    assert_eq!(
        folders_with_eml(&a),
        BTreeSet::from(["Parent Kosong/Anak".to_string()])
    );
    assert!(
        a.entries.iter().all(|x| x.name != "Parent Kosong.meta"),
        "induk yang tidak terpilih tidak ditulis; Zimbra membuatnya dari path"
    );
    assert_accounting(&r);
}

#[test]
fn unknown_folder_id_fails_before_anything_is_written() {
    let e = env(false);
    for filter in [
        Filter {
            folders: vec![id_of(&e.pst, "Inbox"), 0x7FFF_FFE2],
            ..Filter::default()
        },
        Filter {
            exclude_folders: vec![0x7FFF_FFE2],
            ..Filter::default()
        },
    ] {
        let r = run(&e, filter);
        assert!(matches!(r, Err(Error::UnknownFolder(_))), "{r:?}");
        assert!(!e.out.exists(), "folder keluaran tidak dibuat");
    }
}

#[test]
fn folder_ids_are_refused_in_folder_mode() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    synthetic::build(&src.join("a.pst")).expect("a");
    let r = convert_folder(
        &src,
        &dir.path().join("out"),
        &ConvertOptions {
            filter: Filter {
                folders: vec![1],
                ..Filter::default()
            },
            ..ConvertOptions::default()
        },
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(matches!(r, Err(Error::FolderFilterInBatch)));
    assert!(!dir.path().join("out").exists());
    // Filter tanggal dan subjek boleh dipakai pada mode folder.
    let ok = convert_folder(
        &src,
        &dir.path().join("out"),
        &ConvertOptions {
            filter: Filter {
                subjects: vec!["plain".into()],
                ..Filter::default()
            },
            ..ConvertOptions::default()
        },
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .expect("batch");
    assert_eq!(ok[0].1.as_ref().expect("job").total_written(), 1);
}

#[test]
fn exact_selection_converts_only_the_chosen_folders_without_subfolders() {
    let e = env(false);
    let inbox = id_of(&e.pst, "Inbox");
    let mut started = 0;
    let r = convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions {
            filter: Filter {
                // Induk ya, Proyek 2026 tidak (tidak diberikan), folder bernama panjang ya.
                folders_exact: vec![inbox, id_of(&e.pst, &format!("Inbox/{LONG}"))],
                ..Filter::default()
            },
            ..ConvertOptions::default()
        },
        &mut |p| {
            if let Progress::Started { total_items, .. } = p {
                started = *total_items;
            }
        },
        &AtomicBool::new(false),
    )
    .expect("convert");
    let a = read_tgz(&e.out.join("fixture.tgz"));
    assert_eq!(
        folders_with_eml(&a),
        BTreeSet::from(["Inbox".to_string(), format!("Inbox/{LONG}")])
    );
    assert!(
        a.entries
            .iter()
            .all(|x| !x.name.starts_with("Inbox/Proyek 2026")),
        "subfolder yang tidak dipilih tidak ditulis"
    );
    assert_eq!(started, 9 + 1, "total_items menghitung folder persis");
    assert_eq!(r.total_written(), 10);
    assert_eq!(stat(&r, "Inbox/Proyek 2026").skipped_filter, 1);
    assert_eq!(stat(&r, "Inbox/Proyek 2026").read, 0);
    assert_accounting(&r);
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert!(
        log.contains("Filter   : folder dipilih 0, dipilih persis 2, dikecualikan 0"),
        "{log}"
    );
}

#[test]
fn exact_selection_unions_with_recursive_and_exclusion_wins() {
    let e = env(false);
    let inbox = id_of(&e.pst, "Inbox");
    let proyek = id_of(&e.pst, "Inbox/Proyek 2026");
    let sent = id_of(&e.pst, "Sent");
    let (r, a) = ok(
        &e,
        Filter {
            folders: vec![inbox],
            folders_exact: vec![sent],
            exclude_folders: vec![proyek],
            ..Filter::default()
        },
    );
    assert_eq!(
        folders_with_eml(&a),
        BTreeSet::from([
            "Inbox".to_string(),
            format!("Inbox/{LONG}"),
            "Sent".to_string()
        ])
    );
    assert_accounting(&r);
    // Pengecualian menang atas pilihan persis.
    let e2 = env(false);
    let (_, a2) = ok(
        &e2,
        Filter {
            folders_exact: vec![sent, proyek],
            exclude_folders: vec![proyek],
            ..Filter::default()
        },
    );
    assert_eq!(folders_with_eml(&a2), BTreeSet::from(["Sent".to_string()]));
}

#[test]
fn exact_selected_folder_without_messages_still_gets_a_folder_meta() {
    let e = env(false);
    let kosong = id_of(&e.pst, "Parent Kosong");
    let proyek = id_of(&e.pst, "Inbox/Proyek 2026");
    let (r, a) = ok(
        &e,
        Filter {
            folders_exact: vec![kosong, proyek],
            // Semua pesan Proyek 2026 tersaring, folder tetap dibuat lewat .meta.
            subjects: vec!["tidak-ada-yang-cocok".into()],
            ..Filter::default()
        },
    );
    assert!(a.emls_by_folder().is_empty());
    assert!(a.get("Parent Kosong.meta").is_some());
    assert!(a.get("Inbox/Proyek 2026.meta").is_some());
    assert!(
        a.entries
            .iter()
            .all(|x| !x.name.starts_with("Parent Kosong/")),
        "anak yang tidak dipilih tidak ikut"
    );
    assert_eq!(r.empty_folder_metas, 2);
    assert_eq!(stat(&r, "Inbox/Proyek 2026").skipped_filter, 1);
    assert_accounting(&r);
}

#[test]
fn unknown_exact_folder_fails_before_any_file_is_written() {
    let e = env(false);
    let r = run(
        &e,
        Filter {
            folders_exact: vec![0x7FFF_FFE2],
            ..Filter::default()
        },
    );
    assert!(matches!(r, Err(Error::UnknownFolder(0x7FFF_FFE2))), "{r:?}");
    assert!(!e.out.exists());
}

#[test]
fn exact_selection_is_rejected_in_folder_mode() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    synthetic::build(&src.join("a.pst")).expect("fixture");
    let r = convert_folder(
        &src,
        &dir.path().join("out"),
        &ConvertOptions {
            filter: Filter {
                folders_exact: vec![1],
                ..Filter::default()
            },
            ..ConvertOptions::default()
        },
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(matches!(r, Err(Error::FolderFilterInBatch)));
    assert!(!dir.path().join("out").exists());
}

// ---- filter tanggal -------------------------------------------------------------------------

fn day_start(day: i64) -> i64 {
    unix_of_hour(day * 24)
}

#[test]
fn date_filter_keeps_since_inclusive_until_exclusive() {
    let e = env(true);
    // 2024-01-01T00:00:00Z .. 2024-02-01T00:00:00Z
    let (r, a) = ok(
        &e,
        Filter {
            since: Some(day_start(0)),
            until: Some(day_start(31)),
            ..Filter::default()
        },
    );
    assert_eq!(
        subjects_in(&a, "Laporan Harian"),
        BTreeSet::from([
            "Laporan 2024-01-01".to_string(),
            "Slip GAJI Januari".to_string(),
            "Laporan 2024-01-31".to_string(),
        ])
    );
    let lh = stat(&r, "Laporan Harian");
    assert_eq!((lh.written, lh.skipped_filter, lh.read), (3, 5, 8));
    assert_eq!(stat(&r, "Laporan Harian/Arsip").written, 2);
    // Pesan tepat pada `since` (2024-01-01T00:00:00Z, delivery jam 0) ikut.
    assert!(subjects_in(&a, "Inbox").contains("Plain text only"));
    // Paging: hari 0..30 dari tiap blok 100.
    let want = (0..synthetic::PAGING_COUNT)
        .filter(|i| i % 100 < 31)
        .count() as u64;
    assert_eq!(stat(&r, "Paging").written, want);
    assert_eq!(
        stat(&r, "Paging").skipped_filter,
        synthetic::PAGING_COUNT as u64 - want
    );
    assert_accounting(&r);
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert!(
        log.contains("Filter   : tanggal 2024-01-01T00:00:00Z..2024-02-01T00:00:00Z"),
        "{log}"
    );
}

#[test]
fn date_bounds_are_exact_to_the_second() {
    let e = env(true);
    let noon14 = unix_of_hour(14 * 24 + 12);
    let only = |since: Option<i64>, until: Option<i64>| {
        let _ = std::fs::remove_dir_all(&e.out);
        let (_, a) = ok(
            &e,
            Filter {
                since,
                until,
                folders: vec![id_of(&e.pst, "Laporan Harian")],
                exclude_folders: vec![id_of(&e.pst, "Laporan Harian/Arsip")],
                ..Filter::default()
            },
        );
        subjects_in(&a, "Laporan Harian").contains("Slip GAJI Januari")
    };
    assert!(only(Some(noon14), None), "since inklusif");
    assert!(!only(Some(noon14 + 1), None));
    assert!(!only(None, Some(noon14)), "until eksklusif");
    assert!(only(None, Some(noon14 + 1)));
}

#[test]
fn folder_selected_but_fully_filtered_still_gets_its_folder_meta() {
    let e = env(true);
    let (r, a) = ok(
        &e,
        Filter {
            since: Some(day_start(1000)), // di luar semua pesan
            ..Filter::default()
        },
    );
    assert_eq!(r.total_written(), 0);
    assert!(
        a.get("Laporan Harian.meta").is_some(),
        "struktur folder utuh"
    );
    assert!(a.get("Laporan Harian/Arsip.meta").is_some());
    assert!(a.get("Paging.meta").is_some());
    assert_eq!(
        r.empty_folder_metas as usize,
        a.entries
            .iter()
            .filter(|x| x.name.ends_with(".meta") && !x.name.ends_with(".eml.meta"))
            .count()
    );
    assert_accounting(&r);
}

// ---- filter subjek --------------------------------------------------------------------------

#[test]
fn subject_filter_is_case_insensitive_unicode_aware_and_keeps_keywords_out_of_the_log() {
    let e = env(true);
    let (r, a) = ok(
        &e,
        Filter {
            subjects: vec!["LAPORAN 2024".into(), "gaji".into(), "STRAßE".into()],
            folders: vec![id_of(&e.pst, "Laporan Harian")],
            ..Filter::default()
        },
    );
    assert_eq!(
        subjects_in(&a, "Laporan Harian"),
        BTreeSet::from([
            "Laporan 2024-01-01".to_string(),
            "Slip GAJI Januari".to_string(),
            "Laporan 2024-01-31".to_string(),
            "Laporan 2024-02-01".to_string(),
            "Rapat Straße Februari".to_string(),
            "Laporan 2024-03-01".to_string(),
        ])
    );
    assert_eq!(
        stat(&r, "Laporan Harian").skipped_filter,
        2,
        "2023-12-31 dan 'Tanpa kata kunci'"
    );
    assert_accounting(&r);
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert!(log.contains("subjek 3 kata kunci"), "{log}");
    for kw in ["gaji", "GAJI", "STRAßE", "LAPORAN 2024"] {
        assert!(!log.contains(kw), "kata kunci {kw} bocor ke log");
    }
    assert!(!r.render().contains("gaji"));
}

#[test]
fn subject_filter_matches_after_the_prefix_and_substring_of_paging_items() {
    let e = env(true);
    let (r, a) = ok(
        &e,
        Filter {
            subjects: vec!["item 02".into()],
            folders: vec![id_of(&e.pst, "Paging")],
            ..Filter::default()
        },
    );
    let got = subjects_in(&a, "Paging");
    assert_eq!(got.len(), 10, "Item 020 .. Item 029");
    assert!(got.iter().all(|s| s.starts_with("Item 02")));
    assert_eq!(stat(&r, "Paging").written, 10);
}

#[test]
fn filters_combine_with_and() {
    let e = env(true);
    let (r, a) = ok(
        &e,
        Filter {
            folders: vec![id_of(&e.pst, "Laporan Harian")],
            folders_exact: Vec::new(),
            exclude_folders: vec![id_of(&e.pst, "Laporan Harian/Arsip")],
            since: Some(day_start(0)),
            until: Some(day_start(60)),
            subjects: vec!["laporan".into()],
        },
    );
    assert_eq!(
        subjects_in(&a, "Laporan Harian"),
        BTreeSet::from([
            "Laporan 2024-01-01".to_string(),
            "Laporan 2024-01-31".to_string(),
            "Laporan 2024-02-01".to_string(),
        ])
    );
    assert_eq!(r.total_written(), 3);
    assert!(
        a.entries
            .iter()
            .all(|x| !x.name.starts_with("Laporan Harian/Arsip"))
    );
    assert_accounting(&r);
}

#[test]
fn unfiltered_conversion_is_unchanged_by_the_filter_machinery() {
    let e = env(false);
    let (r, _) = ok(&e, Filter::default());
    assert_eq!(r.filter, None);
    assert_eq!(r.total_skipped_filter(), 0);
    assert_eq!(r.total_written(), 17);
    assert_accounting(&r);
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert!(!log.contains("Filter"), "{log}");
}

// ---- fixture untuk verifikasi manual (Tester) --------------------------------------------------

/// Menulis fixture ke `$YUBIN_FIXTURE_OUT`: `fixture.pst` (dasar) dan `fixture-extended.pst`.
/// `YUBIN_FIXTURE_OUT=/path cargo test -p yubin-core --test preview_filter -- --ignored write_fixtures`
#[test]
#[ignore = "menulis berkas; dijalankan manual dengan YUBIN_FIXTURE_OUT"]
fn write_fixtures() {
    let dir = PathBuf::from(std::env::var("YUBIN_FIXTURE_OUT").expect("set YUBIN_FIXTURE_OUT"));
    std::fs::create_dir_all(&dir).expect("mkdir");
    synthetic::build(&dir.join("fixture.pst")).expect("fixture");
    synthetic::build_extended(&dir.join("fixture-extended.pst")).expect("extended");
}
