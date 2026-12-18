//! Tes integrasi inspect/convert pada fixture sintetis: isi TGZ diperiksa per entri.

#[path = "../../../tests/fixtures/archive.rs"]
mod archive;
#[path = "../../../tests/fixtures/synthetic.rs"]
mod synthetic;

use archive::{Archive, read_tgz};
use mail_parser::MessageParser;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use yubin_core::log::JobStatus;
use yubin_core::{ConvertOptions, Error, convert_folder, convert_pst, inspect_pst};

const LONG_FOLDER: &str =
    "Laporan tahunan 日本語 ☕ café Laporan tahunan 日本語 ☕ café Laporan tahunan 日本語 ☕ café";

struct Env {
    _dir: tempfile::TempDir,
    pst: PathBuf,
    out: PathBuf,
}

fn env() -> Env {
    let dir = tempfile::tempdir().expect("tmp");
    let pst = dir.path().join("fixture.pst");
    synthetic::build(&pst).expect("build fixture");
    let out = dir.path().join("out");
    Env {
        _dir: dir,
        pst,
        out,
    }
}

fn convert(e: &Env, opts: &ConvertOptions) -> yubin_core::JobReport {
    convert_pst(&e.pst, &e.out, opts, &mut |_| {}, &AtomicBool::new(false)).expect("convert")
}

fn read_out(e: &Env) -> Archive {
    read_tgz(&e.out.join("fixture.tgz"))
}

fn parse(data: &[u8]) -> mail_parser::Message<'_> {
    MessageParser::default().parse(data).expect("parse eml")
}

fn find_eml<'a>(a: &'a Archive, subject: &str) -> &'a [u8] {
    for e in a.entries.iter().filter(|e| e.name.ends_with(".eml")) {
        if parse(&e.data).subject() == Some(subject) {
            return &e.data;
        }
    }
    panic!("pesan dengan subjek {subject:?} tidak ada di arsip");
}

#[test]
fn inspect_reports_tree_and_counts() {
    let e = env();
    let r = inspect_pst(&e.pst).expect("inspect");
    assert_eq!(r.format, "unicode");
    assert_eq!(r.file, "fixture.pst");
    assert_eq!(r.total_items, 18);
    let find = |name: &str| {
        r.folders
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let inbox = find("Inbox");
    assert_eq!(inbox.items, 9);
    assert!(inbox.converted);
    assert_eq!(inbox.children.len(), 2);
    assert_eq!(
        inbox
            .children
            .iter()
            .find(|c| c.name == "Proyek 2026")
            .map(|c| c.items),
        Some(1)
    );
    assert_eq!(find("Sent Items").items, 1);
    assert_eq!(find("Deleted Items").items, 1);
    assert_eq!(find("Drafts").items, 1);
    assert_eq!(find("Arsip – 日本語").items, 1);
    assert_eq!(find("A/B folder").items, 1);
    assert_eq!(find("Parent Kosong").items, 0);
    assert_eq!(find("Parent Kosong").children[0].items, 1);
    assert_eq!(find("Contacts").items, 1);
}

#[test]
fn inspect_rejects_non_pst() {
    let dir = tempfile::tempdir().expect("tmp");
    let p = dir.path().join("bukan.pst");
    std::fs::write(&p, vec![7u8; 4096]).expect("write");
    assert!(matches!(inspect_pst(&p), Err(Error::NotPst { .. })));
    std::fs::write(&p, b"abc").expect("write");
    assert!(matches!(inspect_pst(&p), Err(Error::NotPst { .. })));
}

#[test]
fn convert_writes_expected_entries_per_folder() {
    let e = env();
    let rep = convert(&e, &ConvertOptions::default());
    assert_eq!(rep.total_written(), 17);
    assert_eq!(rep.total_failed(), 0);
    assert_eq!(
        rep.total_skipped(),
        1,
        "kontak dilewati sebagai di luar lingkup"
    );
    let a = read_out(&e);
    let by: Vec<(String, usize)> = a
        .emls_by_folder()
        .into_iter()
        .map(|(k, v)| (k, v.len()))
        .collect();
    let expect = [
        ("A_B folder", 1usize),
        ("Arsip – 日本語", 1),
        ("Drafts", 1),
        ("Inbox", 9),
        (&format!("Inbox/{LONG_FOLDER}")[..], 1),
        ("Inbox/Proyek 2026", 1),
        ("Parent Kosong/Anak", 1),
        ("Sent", 1),
        ("Trash", 1),
    ];
    let expect: Vec<(String, usize)> = expect.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    assert_eq!(by, expect);
    // Folder sistem Outlook dipetakan, tidak ada "Sent Items"/"Deleted Items" di arsip.
    assert!(
        a.entries
            .iter()
            .all(|e| !e.name.starts_with("Sent Items") && !e.name.starts_with("Deleted Items"))
    );
    // Folder induk tanpa pesan sendiri mendapat .meta folder; folder sistem tidak.
    assert!(a.get("Parent Kosong.meta").is_some());
    assert!(a.get("Inbox.meta").is_none());
    // Fixture menandai Contacts sebagai folder email biasa yang hanya berisi item di luar
    // lingkup, jadi ia juga tidak punya pesan dan mendapat .meta folder.
    assert!(a.get("Contacts.meta").is_some());
    assert_eq!(rep.empty_folder_metas, 2);
    let fm: serde_json::Value =
        serde_json::from_slice(&a.get("Parent Kosong.meta").expect("meta").data).expect("json");
    assert_eq!((fm["type"].as_u64(), fm["id"].as_u64()), (Some(1), Some(0)));
    assert_eq!(fm["Path"], "/Parent Kosong");
    assert_eq!(fm["name"], "Parent Kosong");
    // Nama file: urutan global 10 digit, 1..=17 tanpa lubang.
    let mut seqs: Vec<u64> = a
        .entries
        .iter()
        .filter(|e| e.name.ends_with(".eml"))
        .map(|e| {
            let file = e.name.rsplit('/').next().expect("nama");
            assert_eq!(file.len(), 14, "{file}");
            file.trim_end_matches(".eml").parse().expect("angka")
        })
        .collect();
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=17).collect::<Vec<u64>>());
}

#[test]
fn tar_is_gnu_without_pax_and_names_survive() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    assert!(
        a.raw_types.iter().all(|t| *t != b'x' && *t != b'g'),
        "arsip tidak boleh punya header PAX: {:?}",
        a.raw_types
    );
    assert!(
        a.raw_types.contains(&b'L'),
        "path > 100 byte harus lewat GNU LongLink"
    );
    let long = a
        .entries
        .iter()
        .find(|e| e.name.starts_with(&format!("Inbox/{LONG_FOLDER}/")) && e.name.ends_with(".eml"))
        .expect("entri path panjang");
    assert!(long.name.len() > 100);
    assert!(long.long_name);
    // Nama non-ASCII utuh (UTF-8 mentah).
    assert!(
        a.entries
            .iter()
            .any(|e| e.name.starts_with("Arsip – 日本語/"))
    );
    // Semua entri file biasa, mtime tidak pernah 0 untuk pesan.
    assert!(a.entries.iter().all(|e| e.typeflag == b'0'));
    assert!(
        a.entries
            .iter()
            .filter(|e| e.name.ends_with(".eml"))
            .all(|e| e.mtime > 1_000_000_000)
    );
}

#[test]
fn every_meta_is_complete_and_matches_the_eml_bytes() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    let mut n = 0;
    for (i, ent) in a.entries.iter().enumerate() {
        if !ent.name.ends_with(".eml.meta") {
            continue;
        }
        n += 1;
        let eml_name = ent.name.trim_end_matches(".meta");
        // .meta tepat sebelum .eml pasangannya.
        let next = &a.entries[i + 1];
        assert_eq!(next.name, eml_name);
        let v: serde_json::Value = serde_json::from_slice(&ent.data).expect("meta json");
        for k in [
            "Ver",
            "type",
            "id",
            "parent_id",
            "folder_id",
            "imap_id",
            "date",
            "size",
            "unread",
            "flags",
            "mod_metadata",
            "mod_content",
            "change_date",
            "blob_digest",
            "FlagStr",
            "Path",
        ] {
            assert!(v.get(k).is_some(), "{}: field {k} hilang", ent.name);
        }
        assert_eq!(v["id"], 0, "id harus 0");
        assert_eq!(v["size"], next.data.len() as u64);
        let digest = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .encode(Sha256::digest(&next.data))
                .replace('/', ",")
        };
        assert_eq!(v["blob_digest"], digest);
        assert_eq!(v["date"], ent.mtime, "date = mtime");
        assert_eq!(ent.mtime, next.mtime);
        let folder = eml_name.rsplit_once('/').map_or("", |(f, _)| f);
        assert_eq!(v["Path"], format!("/{folder}/"));
        // flags dan FlagStr konsisten; d dan s hanya lewat bit.
        let flags = v["flags"].as_u64().expect("flags");
        let fs = v["FlagStr"].as_str().expect("flagstr");
        for (bit, c) in [(1, 's'), (2, 'a'), (4, 'r'), (8, 'w'), (32, 'f'), (64, 'd')] {
            assert_eq!(
                flags & bit != 0,
                fs.contains(c),
                "{}: bit {bit} vs FlagStr {fs}",
                ent.name
            );
        }
        assert_eq!(v["unread"] == 1, fs.contains('u'));
    }
    assert_eq!(n, 17);
}

#[test]
fn meta_flags_follow_message_state() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    let meta_of = |subject: &str| -> serde_json::Value {
        for (i, ent) in a.entries.iter().enumerate() {
            if ent.name.ends_with(".eml") && parse(&ent.data).subject() == Some(subject) {
                return serde_json::from_slice(&a.entries[i - 1].data).expect("json");
            }
        }
        panic!("{subject}");
    };
    let unread = meta_of("Rapat – 会議 ✓ HTML");
    assert_eq!(unread["unread"], 1);
    assert!(unread["FlagStr"].as_str().expect("s").contains('u'));
    let read = meta_of("Plain text only");
    assert_eq!(read["unread"], 0);
    assert_eq!(read["flags"], 0);
    let att = meta_of("Dengan lampiran");
    assert_eq!(att["flags"].as_u64().expect("f") & 2, 2, "flag lampiran");
    let flagged = meta_of("Diberi flag dan diteruskan");
    assert_eq!(flagged["flags"].as_u64().expect("f") & (32 | 8), 32 | 8);
    let draft = meta_of("Draf tanpa pengirim");
    assert_eq!(draft["flags"].as_u64().expect("f") & 64, 64);
    let sent = meta_of("Terkirim");
    assert_eq!(
        sent["flags"].as_u64().expect("f") & 1,
        1,
        "folder Sent = dari saya"
    );
    // Tanggal terima = waktu delivery di PST.
    let m1 = meta_of("Plain text only");
    assert_eq!(m1["date"], synthetic::unix_of_hour(0));
}

#[test]
fn eml_headers_and_attachments() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);

    // Pesan dengan header dibangun dari properti MAPI.
    let raw = find_eml(&a, "Rapat – 会議 ✓ HTML");
    let m = parse(raw);
    let from = m.from().and_then(|f| f.first()).expect("from");
    assert_eq!(from.address(), Some("alice@example.test"));
    assert_eq!(from.name(), Some("Alice Contoh"));
    assert_eq!(
        m.to().and_then(|t| t.first()).and_then(|x| x.address()),
        Some("budi@example.test")
    );
    assert_eq!(
        m.cc().and_then(|t| t.first()).and_then(|x| x.address()),
        Some("citra@example.test")
    );
    assert_eq!(
        m.cc().and_then(|t| t.first()).and_then(|x| x.name()),
        Some("Citra 日本")
    );
    assert_eq!(
        m.bcc().and_then(|t| t.first()).and_then(|x| x.address()),
        Some("dewi@example.test")
    );
    assert_eq!(m.message_id(), Some("syn-2@example.test"));
    // Date = client submit time (1 menit sebelum delivery).
    assert_eq!(
        m.date().map(|d| d.to_timestamp()),
        Some(synthetic::unix_of_hour(1) - 60)
    );
    assert!(m.body_html(0).expect("html").contains("Halo <b>dunia</b>"));
    assert!(m.body_text(0).is_some());
    assert!(String::from_utf8_lossy(raw).contains("multipart/alternative"));

    // Lampiran: nama, ukuran, isi; satu inline (cid) dan tiga lampiran biasa.
    let raw = find_eml(&a, "Dengan lampiran");
    let m = parse(raw);
    let mut got: Vec<(String, usize)> = m
        .attachments()
        .filter(|p| p.content_id().is_none())
        .map(|p| {
            (
                p.attachment_name().unwrap_or("").to_string(),
                p.decoded().len(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("catatan.txt".to_string(), 19),
            ("data biner ü.bin".to_string(), 300 * 1024),
            ("kosong.dat".to_string(), 0),
        ]
    );
    let big = synthetic::big_attachment();
    assert!(
        m.attachments()
            .any(|p| p.decoded().as_ref() == big.as_slice()),
        "isi lampiran besar utuh"
    );
    let inline: Vec<_> = m
        .attachments()
        .filter(|p| p.content_id().is_some())
        .collect();
    assert_eq!(inline.len(), 1);
    assert_eq!(inline[0].content_id(), Some("logo123"));
    let text = String::from_utf8_lossy(raw);
    assert!(text.contains("multipart/related") && text.contains("multipart/mixed"));
    assert!(text.contains("Content-Disposition: inline"));
}

#[test]
fn embedded_message_becomes_rfc822_part_with_its_own_attachment() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    let m = parse(find_eml(&a, "Meneruskan pesan sebagai lampiran"));
    let inner = m
        .attachments()
        .find(|p| p.is_message())
        .expect("part message/rfc822");
    let im = inner.nested().expect("pesan tersemat");
    assert_eq!(im.subject(), Some("Pesan tersemat"));
    let nested: Vec<_> = im.attachments().collect();
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].attachment_name(), Some("nested.txt"));
    assert_eq!(
        nested[0].decoded().as_ref(),
        b"lampiran di dalam pesan tersemat"
    );
}

#[test]
fn transport_headers_are_kept_and_mime_headers_rebuilt() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    let raw = find_eml(&a, "Balasan: header asli");
    let text = String::from_utf8_lossy(raw).into_owned();
    assert!(text.contains("Received: from mx.example.test"));
    assert!(text.contains("X-Custom: keep-me"));
    assert!(text.contains("Message-ID: <orig-123@example.test>"));
    assert!(text.contains("In-Reply-To: <parent-1@example.test>"));
    assert!(text.contains("Date: Mon, 1 Jan 2024 11:00:00 +0700"));
    // Content-Type asli (boundary "b1") dibuang; satu MIME-Version baru.
    assert!(!text.contains("boundary=\"b1\""));
    assert_eq!(text.matches("MIME-Version:").count(), 1);
    assert_eq!(text.matches("Message-ID:").count(), 1);
    assert_eq!(
        text.matches("\nDate:").count() + usize::from(text.starts_with("Date:")),
        1
    );
}

#[test]
fn rtf_bodies_are_mapped_as_the_adr_says() {
    let e = env();
    let rep = convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    // RTF berisi HTML → text/html hasil de-enkapsulasi (+ plain dari PR_BODY).
    let m = parse(find_eml(&a, "RTF berisi HTML"));
    let html = m.body_html(0).expect("html dari rtf");
    assert!(
        html.contains("<p>") && html.contains("Halo dari RTF"),
        "{html}"
    );
    // RTF asli dengan PR_BODY: RTF tidak ikut dilampirkan.
    let m = parse(find_eml(&a, "RTF asli"));
    assert_eq!(m.attachments().len(), 0);
    assert!(m.body_text(0).expect("text").contains("RTF asli"));
    // RTF MELA rusak: tidak panic, job jalan, teks dari RTF dipakai.
    let m = parse(find_eml(&a, "RTF MELA rusak"));
    assert!(m.body_text(0).expect("text").contains("isi cadangan"));
    let inbox = rep
        .folders
        .iter()
        .find(|f| f.path == "Inbox")
        .expect("inbox");
    assert_eq!(inbox.notes.get("html_from_rtf"), Some(&1));
    assert_eq!(inbox.notes.get("text_from_rtf"), Some(&1));
    assert_eq!(inbox.panics, 0);
}

#[test]
fn draft_without_sender_has_no_from_and_no_placeholder() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let a = read_out(&e);
    let raw = find_eml(&a, "Draf tanpa pengirim");
    let m = parse(raw);
    assert!(m.from().is_none());
    assert!(!String::from_utf8_lossy(raw).contains("yubinshift.invalid>\r\nTo"));
    // Message-ID disintesis, bukan hostname mesin.
    let id = m.message_id().expect("message-id");
    assert!(id.starts_with("yubin-") || id.starts_with("syn-"), "{id}");
}

#[test]
fn eml_is_deterministic_across_runs() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let first = std::fs::read(e.out.join("fixture.tgz")).expect("read");
    let a1 = read_out(&e);
    let e2 = Env {
        out: e.out.join("kedua"),
        ..env_from(&e)
    };
    convert(&e2, &ConvertOptions::default());
    let a2 = read_out(&e2);
    let digests = |a: &Archive| -> Vec<(String, [u8; 32])> {
        a.entries
            .iter()
            .map(|x| (x.name.clone(), Sha256::digest(&x.data).into()))
            .collect()
    };
    assert_eq!(
        digests(&a1),
        digests(&a2),
        "isi entri harus identik antar-run"
    );
    let second = std::fs::read(e2.out.join("fixture.tgz")).expect("read");
    assert_eq!(first, second, "seluruh .tgz identik antar-run");
}

fn env_from(e: &Env) -> Env {
    // Env tanpa kepemilikan TempDir baru: pakai pst yang sama dan folder keluaran lain.
    Env {
        _dir: tempfile::tempdir().expect("tmp"),
        pst: e.pst.clone(),
        out: e.out.clone(),
    }
}

#[test]
fn no_meta_mode_writes_only_eml() {
    let e = env();
    let rep = convert(
        &e,
        &ConvertOptions {
            meta: false,
            overwrite: false,
            ..ConvertOptions::default()
        },
    );
    let a = read_out(&e);
    assert!(
        a.entries.iter().all(|e| e.name.ends_with(".eml")),
        "tidak boleh ada .meta"
    );
    assert_eq!(a.entries.len(), 17);
    assert!(a.raw_types.iter().all(|t| *t != b'x' && *t != b'g'));
    assert_eq!(rep.empty_folder_metas, 0);
    // .eml identik dengan mode default.
    let e2 = Env {
        out: e.out.join("meta"),
        ..env_from(&e)
    };
    convert(&e2, &ConvertOptions::default());
    let with = read_out(&e2);
    let emls = |a: &Archive| -> Vec<(String, Vec<u8>)> {
        a.entries
            .iter()
            .filter(|x| x.name.ends_with(".eml"))
            .map(|x| (x.name.clone(), x.data.clone()))
            .collect()
    };
    assert_eq!(emls(&a), emls(&with));
}

#[test]
fn log_has_counts_and_never_contains_mail_content() {
    let e = env();
    let rep = convert(&e, &ConvertOptions::default());
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert_eq!(log, rep.render());
    assert!(log.contains(&format!("YubinShift {}", yubin_core::APP_VERSION)));
    assert!(log.contains("Inbox : 9 / 9 / 0 / 0 / 0"), "{log}");
    assert!(log.contains("Contacts : 1 / 0 / 1 / 0 / 0"), "{log}");
    assert!(log.contains("Durasi"));
    for secret in [
        "Plain text only",
        "alice@example.test",
        "budi@example.test",
        "Alice",
        "Budi",
        "Citra",
        "Dewi",
        "Halo,",
        "catatan.txt",
        "data biner",
        "Rapat",
    ] {
        assert!(!log.contains(secret), "log memuat isi email: {secret}");
    }
}

#[test]
fn cancel_removes_part_and_leaves_no_tgz() {
    let e = env();
    let cancel = AtomicBool::new(true);
    let r = convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions::default(),
        &mut |_| {},
        &cancel,
    );
    let Err(Error::Cancelled(report)) = r else {
        panic!("harus Cancelled: {r:?}");
    };
    assert_eq!(report.status, JobStatus::Cancelled);
    assert!(report.log_written, "tanpa .tgz lama, log batal ditulis");
    assert_eq!(report.source_name, "fixture.pst");
    assert_eq!(report.output_name, "fixture.tgz");
    assert!(!e.out.join("fixture.tgz").exists());
    assert!(!e.out.join("fixture.tgz.part").exists());
    let log = std::fs::read_to_string(e.out.join("fixture.log")).expect("log");
    assert!(log.contains("Status   : dibatalkan"), "{log}");
}

#[test]
fn cancel_midway_cleans_up_part() {
    let e = env();
    let cancel = AtomicBool::new(false);
    let mut seen = 0;
    let r = convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions::default(),
        &mut |p| {
            if let yubin_core::Progress::Items { done, .. } = p {
                seen = *done;
                if *done == 5 {
                    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        },
        &cancel,
    );
    let Err(Error::Cancelled(report)) = r else {
        panic!("harus Cancelled: {r:?}");
    };
    assert_eq!(seen, 5, "berhenti tepat di antara item");
    assert_eq!(report.status, JobStatus::Cancelled);
    assert!(report.log_written);
    assert_eq!(
        report.total_written(),
        5,
        "laporan memuat yang sudah ditulis"
    );
    assert_eq!(report.total_read(), 5);
    assert!(!e.out.join("fixture.tgz").exists());
    assert!(!e.out.join("fixture.tgz.part").exists());
}

#[test]
fn progress_reports_total_and_finish() {
    let e = env();
    let mut total = 0;
    let mut last = 0;
    let mut finished = None;
    convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions::default(),
        &mut |p| match p {
            yubin_core::Progress::Started { total_items, .. } => total = *total_items,
            yubin_core::Progress::Items { done, .. } => last = *done,
            yubin_core::Progress::Finished { written, failed } => {
                finished = Some((*written, *failed))
            }
            yubin_core::Progress::Folder { .. } => {}
        },
        &AtomicBool::new(false),
    )
    .expect("convert");
    assert_eq!(total, 17 + 1, "17 email + 1 kontak");
    assert_eq!(last, total);
    assert_eq!(finished, Some((17, 0)));
}

#[test]
fn existing_output_is_refused_unless_overwrite() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let r = convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions::default(),
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(matches!(r, Err(Error::OutputExists(_))));
    convert(
        &e,
        &ConvertOptions {
            meta: true,
            overwrite: true,
            ..ConvertOptions::default()
        },
    );
}

#[test]
fn folder_mode_converts_every_pst_in_the_folder() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    synthetic::build(&src.join("a.pst")).expect("a");
    synthetic::build(&src.join("B.PST")).expect("b");
    std::fs::write(src.join("catatan.txt"), "bukan pst").expect("txt");
    let out = dir.path().join("out");
    let res = convert_folder(
        &src,
        &out,
        &ConvertOptions::default(),
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .expect("batch");
    assert_eq!(res.len(), 2);
    assert!(res.iter().all(|(_, r)| r.is_ok()));
    for stem in ["a", "B"] {
        assert!(out.join(format!("{stem}.tgz")).is_file());
        assert!(out.join(format!("{stem}.log")).is_file());
    }
    let empty = dir.path().join("kosong");
    std::fs::create_dir_all(&empty).expect("mkdir");
    assert!(matches!(
        convert_folder(
            &empty,
            &out,
            &ConvertOptions::default(),
            &mut |_| {},
            &AtomicBool::new(false)
        ),
        Err(Error::NoPstFound(_))
    ));
}

#[test]
fn bad_file_in_batch_does_not_stop_the_others() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    std::fs::write(src.join("a-rusak.pst"), vec![1u8; 2048]).expect("bad");
    synthetic::build(&src.join("b-baik.pst")).expect("good");
    let out = dir.path().join("out");
    let res = convert_folder(
        &src,
        &out,
        &ConvertOptions::default(),
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .expect("batch");
    assert!(matches!(res[0].1, Err(Error::NotPst { .. })));
    assert!(res[1].1.is_ok());
    assert!(out.join("b-baik.tgz").is_file());
    assert!(!out.join("a-rusak.tgz").exists());
}

#[allow(dead_code)]
fn _unused(_: &Path) {}

#[test]
fn log_write_failure_leaves_no_tgz_and_no_part() {
    let e = env();
    // Direktori bernama <stem>.log.part membuat penulisan log gagal.
    std::fs::create_dir_all(e.out.join("fixture.log.part")).expect("mkdir");
    let r = convert_pst(
        &e.pst,
        &e.out,
        &ConvertOptions::default(),
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(matches!(r, Err(Error::Write { .. })), "{r:?}");
    assert!(!e.out.join("fixture.tgz").exists());
    assert!(!e.out.join("fixture.tgz.part").exists());
    // Setelah hambatan dihapus, percobaan ulang tidak tertolak OutputExists.
    std::fs::remove_dir(e.out.join("fixture.log.part")).expect("rmdir");
    convert(&e, &ConvertOptions::default());
    assert!(e.out.join("fixture.tgz").is_file());
}

#[test]
fn overwrite_failure_keeps_previous_pair() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let tgz = std::fs::read(e.out.join("fixture.tgz")).expect("tgz");
    let log = std::fs::read(e.out.join("fixture.log")).expect("log");
    std::fs::create_dir_all(e.out.join("fixture.log.part")).expect("mkdir");
    let opts = ConvertOptions {
        meta: true,
        overwrite: true,
        ..ConvertOptions::default()
    };
    let r = convert_pst(&e.pst, &e.out, &opts, &mut |_| {}, &AtomicBool::new(false));
    assert!(matches!(r, Err(Error::Write { .. })), "{r:?}");
    assert_eq!(std::fs::read(e.out.join("fixture.tgz")).expect("tgz"), tgz);
    assert_eq!(std::fs::read(e.out.join("fixture.log")).expect("log"), log);
    assert!(!e.out.join("fixture.tgz.part").exists());
    std::fs::remove_dir(e.out.join("fixture.log.part")).expect("rmdir");
    convert(&e, &opts);
    assert!(e.out.join("fixture.tgz").is_file());
    assert!(!e.out.join("fixture.log.part").exists());
}

#[test]
fn cancel_with_overwrite_keeps_previous_pair() {
    let e = env();
    convert(&e, &ConvertOptions::default());
    let tgz = std::fs::read(e.out.join("fixture.tgz")).expect("tgz");
    let log = std::fs::read(e.out.join("fixture.log")).expect("log");
    let opts = ConvertOptions {
        meta: true,
        overwrite: true,
        ..ConvertOptions::default()
    };
    let r = convert_pst(&e.pst, &e.out, &opts, &mut |_| {}, &AtomicBool::new(true));
    let Err(Error::Cancelled(report)) = r else {
        panic!("harus Cancelled: {r:?}");
    };
    assert_eq!(report.status, JobStatus::Cancelled);
    assert!(
        !report.log_written,
        "log batal dilewati karena .tgz lama ada"
    );
    assert_eq!(std::fs::read(e.out.join("fixture.tgz")).expect("tgz"), tgz);
    assert_eq!(std::fs::read(e.out.join("fixture.log")).expect("log"), log);
    assert!(!e.out.join("fixture.tgz.part").exists());
    assert!(!e.out.join("fixture.log.part").exists());
}

// ---- output_stem (C2) -----------------------------------------------------------------------

#[test]
fn output_stem_overrides_the_tgz_and_log_names() {
    let e = env();
    let opts = ConvertOptions {
        output_stem: Some("Paket Uji 1".into()),
        ..ConvertOptions::default()
    };
    let rep = convert(&e, &opts);
    assert_eq!(rep.output_name, "Paket Uji 1.tgz");
    assert!(e.out.join("Paket Uji 1.tgz").is_file());
    assert!(e.out.join("Paket Uji 1.log").is_file());
    assert!(!e.out.join("fixture.tgz").exists());
    assert!(!e.out.join("fixture.log").exists());
    assert_eq!(
        read_tgz(&e.out.join("Paket Uji 1.tgz")).entries.len(),
        {
            let plain = env();
            convert(&plain, &ConvertOptions::default());
            read_out(&plain).entries.len()
        },
        "isi arsip tidak berubah"
    );
}

#[test]
fn invalid_output_stem_is_rejected_before_anything_is_written() {
    let e = env();
    for bad in ["", "  ", "..", "a/b", "a\\b", "../escape"] {
        let opts = ConvertOptions {
            output_stem: Some(bad.into()),
            ..ConvertOptions::default()
        };
        let r = convert_pst(&e.pst, &e.out, &opts, &mut |_| {}, &AtomicBool::new(false));
        assert!(
            matches!(&r, Err(Error::InvalidRequest(_))),
            "{bad:?}: {r:?}"
        );
        assert_eq!(r.expect_err("err").code(), "invalid_request");
    }
    assert!(!e.out.exists(), "tidak ada folder tujuan yang dibuat");
}

#[test]
fn output_stem_is_not_allowed_in_folder_mode() {
    let dir = tempfile::tempdir().expect("tmp");
    let src = dir.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    synthetic::build(&src.join("a.pst")).expect("fixture");
    let opts = ConvertOptions {
        output_stem: Some("x".into()),
        ..ConvertOptions::default()
    };
    let r = convert_folder(
        &src,
        &dir.path().join("out"),
        &opts,
        &mut |_| {},
        &AtomicBool::new(false),
    );
    assert!(matches!(r, Err(Error::InvalidRequest(_))));
    assert!(!dir.path().join("out").exists());
}
