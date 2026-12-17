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
