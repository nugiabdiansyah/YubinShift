//! Tes integrasi CLI `yubinshift` pada fixture sintetis.

#[path = "../../../tests/fixtures/archive.rs"]
mod archive;
#[path = "../../../tests/fixtures/synthetic.rs"]
mod synthetic;

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_yubinshift"))
}

fn fixture(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    synthetic::build(&p).expect("fixture");
    p
}

fn run(cmd: &mut Command) -> Output {
    cmd.output().expect("jalankan yubinshift")
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[test]
fn prints_version() {
    let o = run(bin().arg("--version"));
    assert!(o.status.success());
    assert!(text(&o.stdout).starts_with("yubinshift 0.1.0"));
}

#[test]
fn inspect_prints_tree_with_item_counts() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let o = run(bin().arg("inspect").arg(&pst));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let out = text(&o.stdout);
    assert!(out.contains("fixture.pst (unicode,"), "{out}");
    assert!(out.contains("Inbox (9)"), "{out}");
    assert!(out.contains("  Proyek 2026 (1)"), "{out}");
    assert!(out.contains("Sent Items (1)"), "{out}");
    assert!(out.contains("Parent Kosong (0)"), "{out}");
    assert!(out.contains("Total item: 18"), "{out}");
}

#[test]
fn inspect_json_is_valid_and_has_counts() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let o = run(bin().args(["inspect", "--json"]).arg(&pst));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    assert_eq!(v["format"], "unicode");
    assert_eq!(v["total_items"], 18);
    let inbox = v["folders"]
        .as_array()
        .expect("folders")
        .iter()
        .find(|f| f["name"] == "Inbox")
        .expect("inbox");
    assert_eq!(inbox["items"], 9);
    assert_eq!(inbox["converted"], true);
}

#[test]
fn inspect_fails_clearly_on_non_pst() {
    let d = tempfile::tempdir().expect("tmp");
    let p = d.path().join("x.pst");
    std::fs::write(&p, vec![3u8; 1024]).expect("w");
    let o = run(bin().arg("inspect").arg(&p));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("bukan file PST"),
        "{}",
        text(&o.stderr)
    );
}

#[test]
fn convert_file_writes_tgz_and_log() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let out = d.path().join("out");
    let o = run(bin().arg("convert").arg(&pst).arg("--out").arg(&out));
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(
        text(&o.stderr).contains("17 item ditulis"),
        "{}",
        text(&o.stderr)
    );
    let a = archive::read_tgz(&out.join("fixture.tgz"));
    assert_eq!(
        a.entries
            .iter()
            .filter(|e| e.name.ends_with(".eml"))
            .count(),
        17
    );
    assert_eq!(
        a.entries
            .iter()
            .filter(|e| e.name.ends_with(".eml.meta"))
            .count(),
        17
    );
    assert!(a.raw_types.iter().all(|t| *t != b'x' && *t != b'g'));
    let log = std::fs::read_to_string(out.join("fixture.log")).expect("log");
    assert!(log.contains("Inbox : 9 / 9 / 0 / 0"), "{log}");
    assert!(!out.join("fixture.tgz.part").exists());
}

#[test]
fn convert_no_meta_flag_writes_eml_only() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let out = d.path().join("out");
    let o = run(bin()
        .arg("convert")
        .arg(&pst)
        .arg("--out")
        .arg(&out)
        .args(["--no-meta", "--quiet"]));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let a = archive::read_tgz(&out.join("fixture.tgz"));
    assert_eq!(a.entries.len(), 17);
    assert!(a.entries.iter().all(|e| e.name.ends_with(".eml")));
    assert!(
        std::fs::read_to_string(out.join("fixture.log"))
            .expect("log")
            .contains("eml saja")
    );
}

#[test]
fn convert_folder_mode_processes_every_pst() {
    let d = tempfile::tempdir().expect("tmp");
    let src = d.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    fixture(&src, "satu.pst");
    fixture(&src, "dua.pst");
    std::fs::write(src.join("readme.txt"), "x").expect("w");
    let out = d.path().join("out");
    let o = run(bin()
        .arg("convert")
        .arg(&src)
        .arg("--out")
        .arg(&out)
        .arg("-q"));
    assert!(o.status.success(), "{}", text(&o.stderr));
    for n in ["satu", "dua"] {
        assert!(out.join(format!("{n}.tgz")).is_file());
        assert!(out.join(format!("{n}.log")).is_file());
    }
}

#[test]
fn convert_refuses_existing_output_unless_overwrite() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let out = d.path().join("out");
    assert!(
        run(bin()
            .arg("convert")
            .arg(&pst)
            .arg("--out")
            .arg(&out)
            .arg("-q"))
        .status
        .success()
    );
    let o = run(bin()
        .arg("convert")
        .arg(&pst)
        .arg("--out")
        .arg(&out)
        .arg("-q"));
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o.stderr).contains("sudah ada"), "{}", text(&o.stderr));
    let o = run(bin()
        .arg("convert")
        .arg(&pst)
        .arg("--out")
        .arg(&out)
        .args(["-q", "--overwrite"]));
    assert!(o.status.success(), "{}", text(&o.stderr));
}

#[test]
fn convert_folder_with_a_bad_file_exits_1_but_converts_the_rest() {
    let d = tempfile::tempdir().expect("tmp");
    let src = d.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    std::fs::write(src.join("rusak.pst"), vec![9u8; 2048]).expect("w");
    fixture(&src, "baik.pst");
    let out = d.path().join("out");
    let o = run(bin()
        .arg("convert")
        .arg(&src)
        .arg("--out")
        .arg(&out)
        .arg("-q"));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("rusak.pst: GAGAL"),
        "{}",
        text(&o.stderr)
    );
    assert!(out.join("baik.tgz").is_file());
}

// ---- list, show, dan flag filter convert -------------------------------------------------------

fn extended(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    synthetic::build_extended(&p).expect("fixture");
    p
}

/// Menjalankan `yubinshift` dengan zona waktu UTC supaya tanggal CLI deterministik.
fn run_utc(args: &[&str], extra: &[&Path]) -> Output {
    let mut c = bin();
    c.env("TZ", "UTC").args(args);
    for p in extra {
        c.arg(p);
    }
    run(&mut c)
}

fn folder_id(pst: &Path, name: &str) -> u32 {
    let o = run(bin().args(["inspect", "--json"]).arg(pst));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    fn find(fs: &[serde_json::Value], name: &str) -> Option<u32> {
        for f in fs {
            if f["name"] == name {
                return f["id"].as_u64().map(|n| n as u32);
            }
            if let Some(id) = find(f["children"].as_array().expect("children"), name) {
                return Some(id);
            }
        }
        None
    }
    find(v["folders"].as_array().expect("folders"), name).expect("folder")
}

fn emls(a: &archive::Archive, folder: &str) -> Vec<String> {
    let mut v: Vec<String> = a
        .entries
        .iter()
        .filter(|e| {
            e.name.ends_with(".eml") && e.name.rsplit_once('/').map(|x| x.0) == Some(folder)
        })
        .map(|e| {
            String::from_utf8_lossy(&e.data)
                .lines()
                .find_map(|l| l.strip_prefix("Subject: "))
                .unwrap_or("")
                .to_string()
        })
        .collect();
    v.sort();
    v
}

#[test]
fn inspect_json_has_folder_ids_and_destination_paths() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let o = run(bin().args(["inspect", "--json"]).arg(&pst));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    let sent = v["folders"]
        .as_array()
        .expect("folders")
        .iter()
        .find(|f| f["name"] == "Sent Items")
        .expect("sent");
    assert!(sent["id"].is_u64());
    assert_eq!(sent["zimbra_path"], "Sent");
    let t = run(bin().arg("inspect").arg(&pst));
    assert!(
        text(&t.stdout).contains(&format!("[id {}]", sent["id"])),
        "{}",
        text(&t.stdout)
    );
}

#[test]
fn list_prints_rows_pages_and_json() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = extended(d.path(), "f.pst");
    let inbox = folder_id(&pst, "Inbox").to_string();
    let o = run(bin().args(["list", "--folder", &inbox]).arg(&pst));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let out = text(&o.stdout);
    assert!(out.contains("9 pesan; menampilkan 0..9"), "{out}");
    assert!(out.contains("Plain text only"), "{out}");
    assert!(out.contains("| U- |"), "pesan belum dibaca: {out}");
    assert!(out.contains("| -A |"), "pesan berlampiran: {out}");
    // JSON dan paging.
    let page = |offset: &str, limit: &str| -> serde_json::Value {
        let o = run(bin()
            .args([
                "list", "--json", "--folder", &inbox, "--offset", offset, "--limit", limit,
            ])
            .arg(&pst));
        assert!(o.status.success(), "{}", text(&o.stderr));
        serde_json::from_slice(&o.stdout).expect("json")
    };
    let p = page("0", "3");
    assert_eq!(p["total"], 9);
    assert_eq!(p["items"].as_array().expect("items").len(), 3);
    let tail = page("8", "100");
    assert_eq!(tail["offset"], 8);
    assert_eq!(tail["items"].as_array().expect("items").len(), 1);
    let paging = folder_id(&pst, "Paging").to_string();
    let o = run(bin()
        .args(["list", "--json", "--folder", &paging, "--limit", "1000"])
        .arg(&pst));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    assert_eq!(v["total"], synthetic::PAGING_COUNT);
    assert_eq!(
        v["items"].as_array().expect("items").len(),
        synthetic::PAGING_COUNT
    );
    // Hex diterima untuk ID.
    let hex = format!("{:#x}", inbox.parse::<u32>().expect("id"));
    assert!(
        run(bin().args(["list", "--folder", &hex]).arg(&pst))
            .status
            .success()
    );
}

#[test]
fn list_rejects_bad_folder_and_limit_without_hanging() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let inbox = folder_id(&pst, "Inbox").to_string();
    let o = run(bin().args(["list", "--folder", "4194242"]).arg(&pst));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("tidak ada di PST"),
        "{}",
        text(&o.stderr)
    );
    let o = run(bin()
        .args(["list", "--folder", &inbox, "--limit", "1001"])
        .arg(&pst));
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o.stderr).contains("limit"), "{}", text(&o.stderr));
    let o = run(bin().args(["list", "--folder", "abc"]).arg(&pst));
    assert_eq!(o.status.code(), Some(2), "clap menolak ID yang bukan angka");
}

#[test]
fn show_prints_headers_attachments_and_body_and_json() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = fixture(d.path(), "fixture.pst");
    let inbox = folder_id(&pst, "Inbox").to_string();
    let o = run(bin().args(["list", "--json", "--folder", &inbox]).arg(&pst));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    let id = v["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|m| m["subject"] == "Dengan lampiran")
        .expect("pesan")["id"]
        .to_string();
    let o = run(bin().args(["show", &id]).arg(&pst));
    // Argumen posisi: file dulu, lalu ID.
    assert_eq!(o.status.code(), Some(2));
    let o = run(bin().arg("show").arg(&pst).arg(&id));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let out = text(&o.stdout);
    assert!(out.contains("Subjek  : Dengan lampiran"), "{out}");
    assert!(
        out.contains("Dari    : Alice Contoh <alice@example.test>"),
        "{out}"
    );
    assert!(out.contains("Lampiran (4):"), "{out}");
    assert!(
        out.contains("1. catatan.txt (19 byte; text/plain)"),
        "{out}"
    );
    assert!(out.contains("data biner ü.bin (307200 byte"), "{out}");
    assert!(out.contains("logo.png") && out.contains("inline"), "{out}");
    assert!(out.contains("Lihat lampiran."), "{out}");
    let o = run(bin().args(["show", "--json"]).arg(&pst).arg(&id));
    assert!(o.status.success(), "{}", text(&o.stderr));
    let j: serde_json::Value = serde_json::from_slice(&o.stdout).expect("json");
    assert_eq!(j["attachments"].as_array().expect("att").len(), 4);
    assert_eq!(j["headers"]["subject"], "Dengan lampiran");
    assert!(
        j["body_html"]
            .as_str()
            .expect("html")
            .contains("cid:logo123")
    );
    assert!(o.stdout.len() < 5000, "data lampiran tidak boleh ikut");
    // ID folder bukan pesan.
    let o = run(bin().arg("show").arg(&pst).arg(&inbox));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("bukan pesan"),
        "{}",
        text(&o.stderr)
    );
}

#[test]
fn convert_flags_filter_folder_date_and_subject() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = extended(d.path(), "fixture.pst");
    let lh = folder_id(&pst, "Laporan Harian").to_string();
    let arsip = folder_id(&pst, "Arsip").to_string();
    let out = d.path().join("out");
    let o = run_utc(
        &[
            "convert",
            "--out",
            out.to_str().expect("utf8"),
            "--folder",
            &lh,
            "--exclude-folder",
            &arsip,
            "--since",
            "2024-01-01",
            "--until",
            "2024-02-01",
            "--subject",
            "LAPORAN",
        ],
        &[&pst],
    );
    assert!(o.status.success(), "{}", text(&o.stderr));
    let a = archive::read_tgz(&out.join("fixture.tgz"));
    assert_eq!(
        emls(&a, "Laporan Harian"),
        ["Laporan 2024-01-01", "Laporan 2024-01-31"]
    );
    let folders: std::collections::BTreeSet<_> = a.emls_by_folder().into_keys().collect();
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert!(
        text(&o.stderr).contains("dilewati (filter)"),
        "{}",
        text(&o.stderr)
    );
    let log = std::fs::read_to_string(out.join("fixture.log")).expect("log");
    assert!(log.contains("Filter   : folder dipilih 1, dikecualikan 1, tanggal 2024-01-01T00:00:00Z..2024-02-01T00:00:00Z, subjek 1 kata kunci"), "{log}");
    assert!(!log.contains("LAPORAN") && !log.contains("laporan 2024"));
}

#[test]
fn convert_only_folder_flag_is_not_recursive_and_rejected_on_a_directory() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = extended(d.path(), "fixture.pst");
    let lh = folder_id(&pst, "Laporan Harian").to_string();
    let out = d.path().join("out");
    let o = run_utc(
        &[
            "convert",
            "-q",
            "--out",
            out.to_str().expect("utf8"),
            "--only-folder",
            &lh,
        ],
        &[&pst],
    );
    assert!(o.status.success(), "{}", text(&o.stderr));
    let a = archive::read_tgz(&out.join("fixture.tgz"));
    let folders: std::collections::BTreeSet<_> = a.emls_by_folder().into_keys().collect();
    assert_eq!(
        folders,
        std::collections::BTreeSet::from(["Laporan Harian".to_string()]),
        "Arsip (subfolder) tidak ikut"
    );
    let log = std::fs::read_to_string(out.join("fixture.log")).expect("log");
    assert!(log.contains("dipilih persis 1"), "{log}");

    let src = d.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    fixture(&src, "a.pst");
    let o = run(bin()
        .arg("convert")
        .arg(&src)
        .arg("--out")
        .arg(d.path().join("out2"))
        .args(["--only-folder", "5", "-q"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("hanya berlaku untuk satu file .pst"),
        "{}",
        text(&o.stderr)
    );
}

#[test]
fn convert_subject_flag_can_repeat_and_is_unicode_aware() {
    let d = tempfile::tempdir().expect("tmp");
    let pst = extended(d.path(), "fixture.pst");
    let lh = folder_id(&pst, "Laporan Harian").to_string();
    let out = d.path().join("out");
    let o = run_utc(
        &[
            "convert",
            "-q",
            "--out",
            out.to_str().expect("utf8"),
            "--folder",
            &lh,
            "--subject",
            "gaji",
            "--subject",
            "STRAßE",
        ],
        &[&pst],
    );
    assert!(o.status.success(), "{}", text(&o.stderr));
    assert!(!text(&o.stderr).to_lowercase().contains("gaji"));
    let a = archive::read_tgz(&out.join("fixture.tgz"));
    let got: Vec<String> = emls(&a, "Laporan Harian");
    assert_eq!(got.len(), 2, "{got:?}");
}

#[test]
fn convert_rejects_folder_flags_on_a_directory_and_bad_values() {
    let d = tempfile::tempdir().expect("tmp");
    let src = d.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    let pst = fixture(&src, "a.pst");
    let out = d.path().join("out");
    let o = run(bin()
        .arg("convert")
        .arg(&src)
        .arg("--out")
        .arg(&out)
        .args(["--folder", "5", "-q"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("hanya berlaku untuk satu file .pst"),
        "{}",
        text(&o.stderr)
    );
    let o = run(bin().arg("convert").arg(&src).arg("--out").arg(&out).args([
        "--exclude-folder",
        "5",
        "-q",
    ]));
    assert_eq!(o.status.code(), Some(1));
    assert!(!out.exists(), "tidak ada yang ditulis");
    // Tanggal tidak valid → clap (kode 2); rentang kosong dan subjek kosong → kode 1.
    let base = |extra: &[&str]| {
        run(bin()
            .arg("convert")
            .arg(&pst)
            .arg("--out")
            .arg(&out)
            .arg("-q")
            .args(extra))
    };
    let o = base(&["--since", "2024-1-1"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        text(&o.stderr).contains("YYYY-MM-DD"),
        "{}",
        text(&o.stderr)
    );
    let o = base(&["--since", "2024-02-01", "--until", "2024-01-01"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("rentang tanggal kosong"),
        "{}",
        text(&o.stderr)
    );
    let o = base(&["--subject", ""]);
    assert_eq!(o.status.code(), Some(1));
    let o = base(&["--folder", "4194242"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("tidak ada di PST"),
        "{}",
        text(&o.stderr)
    );
    assert!(!out.exists(), "ID tidak dikenal gagal sebelum ada berkas");
}

#[test]
fn convert_date_flags_apply_to_every_pst_in_folder_mode() {
    let d = tempfile::tempdir().expect("tmp");
    let src = d.path().join("in");
    std::fs::create_dir_all(&src).expect("mkdir");
    extended(&src, "a.pst");
    let out = d.path().join("out");
    let o = run_utc(
        &[
            "convert",
            "-q",
            "--since",
            "2030-01-01",
            "--out",
            out.to_str().expect("utf8"),
        ],
        &[&src],
    );
    assert!(o.status.success(), "{}", text(&o.stderr));
    let a = archive::read_tgz(&out.join("a.tgz"));
    assert_eq!(
        a.entries
            .iter()
            .filter(|e| e.name.ends_with(".eml"))
            .count(),
        0
    );
}
