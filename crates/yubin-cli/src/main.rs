//! `yubinshift`: CLI di atas `yubin-core` untuk tes, otomasi, dan konversi tanpa GUI.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

mod dates;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use yubin_core::{
    ConvertOptions, Error, Filter, FolderReport, JobReport, MessagePreview, Progress, PstSession,
};

#[derive(Parser)]
#[command(
    name = "yubinshift",
    version,
    about = "Konversi PST Outlook ke TGZ yang bisa di-import ke Zimbra"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Tampilkan pohon folder PST beserta jumlah item (tanpa membuka isi pesan)
    Inspect {
        /// File .pst
        file: PathBuf,
        /// Keluaran JSON
        #[arg(long)]
        json: bool,
    },
    /// Daftar pesan satu folder (dari contents table, tanpa membuka pesan). Hanya untuk dibaca
    /// lokal: keluaran memuat isi email dan tidak boleh ditempel ke issue atau PR.
    List {
        /// File .pst
        file: PathBuf,
        /// ID folder (lihat `inspect --json`); desimal atau 0x...
        #[arg(long, value_name = "ID", value_parser = parse_id)]
        folder: u32,
        /// Lewati sekian pesan pertama
        #[arg(long, default_value_t = 0)]
        offset: u64,
        /// Jumlah pesan per halaman (maksimum 1000)
        #[arg(long, default_value_t = 100)]
        limit: u32,
        /// Keluaran JSON
        #[arg(long)]
        json: bool,
    },
    /// Isi satu pesan: header, body, dan daftar lampiran (tanpa data lampiran). Hanya untuk
    /// dibaca lokal: keluaran memuat isi email dan tidak boleh ditempel ke issue atau PR.
    Show {
        /// File .pst
        file: PathBuf,
        /// ID pesan (kolom `id` dari `list`); desimal atau 0x...
        #[arg(value_name = "MESSAGE_ID", value_parser = parse_id)]
        message_id: u32,
        /// Keluaran JSON (memuat body HTML mentah)
        #[arg(long)]
        json: bool,
    },
    /// Konversi satu file .pst, atau semua .pst di sebuah folder, menjadi .tgz
    Convert {
        /// File .pst atau folder berisi file .pst
        input: PathBuf,
        /// Folder tujuan untuk <nama>.tgz dan <nama>.log
        #[arg(long)]
        out: PathBuf,
        /// Tulis hanya .eml, tanpa .meta (status dibaca, flag, draf, dan folder kosong tidak terbawa)
        #[arg(long)]
        no_meta: bool,
        /// Timpa .tgz yang sudah ada
        #[arg(long)]
        overwrite: bool,
        /// Jangan tampilkan progress di stderr
        #[arg(long, short)]
        quiet: bool,
        /// Hanya folder ini (ID dari `inspect --json`) beserta subfolder; bisa diulang. Hanya
        /// untuk satu file .pst
        #[arg(long = "folder", value_name = "ID", value_parser = parse_id)]
        folders: Vec<u32>,
        /// Hanya folder ini saja (ID dari `inspect --json`), subfolder TIDAK ikut; bisa diulang
        /// dan digabung dengan --folder. Hanya untuk satu file .pst
        #[arg(long = "only-folder", value_name = "ID", value_parser = parse_id)]
        only_folders: Vec<u32>,
        /// Kecualikan folder ini beserta subfolder; menang atas --folder; bisa diulang. Hanya
        /// untuk satu file .pst
        #[arg(long = "exclude-folder", value_name = "ID", value_parser = parse_id)]
        exclude_folders: Vec<u32>,
        /// Hanya pesan yang diterima mulai tanggal ini (YYYY-MM-DD, tengah malam zona waktu
        /// lokal, inklusif)
        #[arg(long, value_name = "YYYY-MM-DD", value_parser = dates::parse_date)]
        since: Option<chrono::NaiveDate>,
        /// Hanya pesan yang diterima sebelum tanggal ini (YYYY-MM-DD, tengah malam zona waktu
        /// lokal; hari itu sendiri tidak ikut)
        #[arg(long, value_name = "YYYY-MM-DD", value_parser = dates::parse_date)]
        until: Option<chrono::NaiveDate>,
        /// Hanya pesan yang subjeknya mengandung teks ini (tidak peka huruf besar/kecil); bisa
        /// diulang, cocok bila salah satu terpenuhi
        #[arg(long, value_name = "TEKS")]
        subject: Vec<String>,
    },
}

/// ID desimal atau heksadesimal (`0x...`).
fn parse_id(s: &str) -> std::result::Result<u32, String> {
    let r = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16),
        None => s.parse::<u32>(),
    };
    r.map_err(|_| "ID harus bilangan bulat (desimal atau 0x...)".to_string())
}

fn main() -> ExitCode {
    // Pesan panic bawaan memuat teks bebas dari library; cukup lokasinya. Panic per item
    // ditangkap di core dan dicatat di log job.
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map_or_else(String::new, |l| format!("{}:{}", l.file(), l.line()));
        eprintln!("peringatan: panic internal ditangkap di {loc}");
    }));
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<ExitCode> {
    match Cli::parse().command {
        Command::Inspect { file, json } => inspect(&file, json),
        Command::List {
            file,
            folder,
            offset,
            limit,
            json,
        } => list(&file, folder, offset, limit, json),
        Command::Show {
            file,
            message_id,
            json,
        } => show(&file, message_id, json),
        Command::Convert {
            input,
            out,
            no_meta,
            overwrite,
            quiet,
            folders,
            only_folders,
            exclude_folders,
            since,
            until,
            subject,
        } => {
            if input.is_dir()
                && (!folders.is_empty() || !only_folders.is_empty() || !exclude_folders.is_empty())
            {
                bail!(
                    "--folder, --only-folder, dan --exclude-folder hanya berlaku untuk satu file .pst, bukan untuk folder berisi banyak .pst (ID folder berbeda di setiap PST)"
                );
            }
            if subject.iter().any(|s| s.is_empty()) {
                bail!("--subject tidak boleh kosong");
            }
            let filter = Filter {
                folders,
                folders_exact: only_folders,
                exclude_folders,
                since: since.map(dates::local_midnight_utc),
                until: until.map(dates::local_midnight_utc),
                subjects: subject,
            };
            if let (Some(a), Some(b)) = (filter.since, filter.until)
                && a >= b
            {
                bail!("rentang tanggal kosong: --since harus lebih awal dari --until");
            }
            convert(&input, &out, no_meta, overwrite, quiet, filter)
        }
    }
}

/// Teks untuk terminal: karakter kontrol (termasuk escape) diganti `?` supaya isi email tidak
/// bisa menggerakkan terminal. Baris baru dan tab dipertahankan bila `multiline`.
fn clean(s: &str, multiline: bool) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() && !(multiline && matches!(c, '\n' | '\t')) {
                if c == '\r' && multiline { ' ' } else { '?' }
            } else {
                c
            }
        })
        .collect()
}

fn utc_text(epoch: Option<i64>) -> String {
    epoch
        .and_then(|e| chrono::DateTime::from_timestamp(e, 0))
        .map_or_else(
            || "-".to_string(),
            |d| d.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
        )
}

fn list(file: &Path, folder: u32, offset: u64, limit: u32, json: bool) -> Result<ExitCode> {
    let s = PstSession::open(file).with_context(|| format!("buka {}", file.display()))?;
    let page = s.list_messages(folder, offset, limit)?;
    let mut out = std::io::stdout().lock();
    if json {
        serde_json::to_writer_pretty(&mut out, &page)?;
        writeln!(out)?;
        return Ok(ExitCode::SUCCESS);
    }
    writeln!(
        out,
        "Folder {folder}: {} pesan; menampilkan {}..{}",
        page.total,
        page.offset,
        page.offset + page.items.len() as u64
    )?;
    for m in &page.items {
        writeln!(
            out,
            "{} | {} | {}{} | {} byte | {} | {}",
            m.id,
            utc_text(m.received),
            if m.unread { 'U' } else { '-' },
            if m.has_attachments { 'A' } else { '-' },
            m.size.map_or_else(|| "-".to_string(), |n| n.to_string()),
            clean(m.sender.as_deref().unwrap_or("-"), false),
            clean(m.subject.as_deref().unwrap_or("(tanpa subjek)"), false),
        )?;
    }
    if !page.missing_columns.is_empty() {
        eprintln!(
            "peringatan: kolom contents table tidak lengkap: {:?}",
            page.missing_columns
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn show(file: &Path, message_id: u32, json: bool) -> Result<ExitCode> {
    let s = PstSession::open(file).with_context(|| format!("buka {}", file.display()))?;
    let p = s.message_preview(message_id)?;
    let mut out = std::io::stdout().lock();
    if json {
        serde_json::to_writer_pretty(&mut out, &p)?;
        writeln!(out)?;
    } else {
        print_preview(&mut out, &p)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn print_preview(out: &mut impl Write, p: &MessagePreview) -> std::io::Result<()> {
    let h = &p.headers;
    let line = |out: &mut dyn Write, k: &str, v: Option<&str>| -> std::io::Result<()> {
        writeln!(out, "{k:<8}: {}", clean(v.unwrap_or("-"), false))
    };
    line(out, "Id", Some(&p.id.to_string()))?;
    line(out, "Dari", h.from.as_deref())?;
    line(out, "Kepada", h.to.as_deref())?;
    line(out, "Cc", h.cc.as_deref())?;
    line(out, "Bcc", h.bcc.as_deref())?;
    line(out, "Tanggal", Some(&utc_text(h.date)))?;
    line(out, "Subjek", h.subject.as_deref())?;
    writeln!(out, "Lampiran ({}):", p.attachments.len())?;
    for a in &p.attachments {
        let mut extra = vec![a.mime_type.clone()];
        if a.inline {
            extra.push("inline".into());
        }
        if a.embedded_message {
            extra.push("pesan tersemat".into());
        }
        if let Some(r) = &a.skipped {
            extra.push(format!("tidak ikut ke .eml: {r}"));
        }
        writeln!(
            out,
            "  {}. {} ({} byte; {})",
            a.index,
            clean(&a.name, false),
            a.size.map_or_else(|| "?".to_string(), |n| n.to_string()),
            extra.join(", ")
        )?;
    }
    writeln!(out, "--- body teks ---")?;
    match &p.body_text {
        Some(t) => writeln!(out, "{}", clean(t, true))?,
        None => writeln!(out, "(tidak ada body teks)")?,
    }
    if let Some(h) = &p.body_html {
        writeln!(
            out,
            "--- body HTML: {} karakter (pakai --json untuk mengambilnya) ---",
            h.chars().count()
        )?;
    }
    Ok(())
}

fn inspect(file: &Path, json: bool) -> Result<ExitCode> {
    let r = yubin_core::inspect_pst(file).with_context(|| format!("inspect {}", file.display()))?;
    let mut out = std::io::stdout().lock();
    if json {
        serde_json::to_writer_pretty(&mut out, &r)?;
        writeln!(out)?;
    } else {
        writeln!(
            out,
            "{} ({}, {} byte{})",
            r.file,
            r.format,
            r.size_bytes,
            if r.password_protected {
                ", berpassword"
            } else {
                ""
            }
        )?;
        for f in &r.folders {
            print_folder(&mut out, f, 0)?;
        }
        writeln!(out, "Total item: {}", r.total_items)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn print_folder(out: &mut impl Write, f: &FolderReport, depth: usize) -> std::io::Result<()> {
    let mark = match (&f.error, f.converted) {
        (Some(e), _) => format!("  [tidak bisa dibuka: {e}]"),
        (None, false) => "  [bukan email, tidak dikonversi]".to_string(),
        _ => String::new(),
    };
    writeln!(
        out,
        "{}{} ({}) [id {}]{}",
        "  ".repeat(depth),
        clean(&f.name, false),
        f.items,
        f.id,
        mark
    )?;
    for c in &f.children {
        print_folder(out, c, depth + 1)?;
    }
    Ok(())
}

/// Progress di stderr, paling sering sekali per detik.
struct Printer {
    quiet: bool,
    last: Instant,
    file_no: usize,
}

impl Printer {
    fn on(&mut self, p: &Progress) {
        if self.quiet {
            return;
        }
        match p {
            Progress::Started {
                source,
                total_items,
            } => {
                self.file_no += 1;
                eprintln!("[{}] {source}: {total_items} item", self.file_no);
            }
            Progress::Items { done, total } => {
                if self.last.elapsed() >= Duration::from_secs(1) {
                    self.last = Instant::now();
                    eprintln!("    {done}/{total}");
                }
            }
            Progress::Finished { written, failed } => {
                eprintln!("    selesai: {written} ditulis, {failed} gagal");
            }
            Progress::Folder { .. } => {}
        }
    }
}

fn summarize(name: &str, r: &JobReport) {
    eprintln!(
        "{name}: {} item ditulis, {} dilewati (di luar lingkup), {} dilewati (filter), {} gagal, {:.1} detik. Log: {}.log",
        r.total_written(),
        r.total_skipped(),
        r.total_skipped_filter(),
        r.total_failed(),
        r.duration_ms as f64 / 1000.0,
        r.output_name.trim_end_matches(".tgz"),
    );
}

fn convert(
    input: &Path,
    out: &Path,
    no_meta: bool,
    overwrite: bool,
    quiet: bool,
    filter: Filter,
) -> Result<ExitCode> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let c = Arc::clone(&cancel);
        ctrlc::set_handler(move || c.store(true, Ordering::Relaxed))
            .context("tidak bisa memasang penangan Ctrl-C")?;
    }
    let opts = ConvertOptions {
        meta: !no_meta,
        overwrite,
        filter,
        output_stem: None,
    };
    let mut printer = Printer {
        quiet,
        last: Instant::now(),
        file_no: 0,
    };
    let mut on = |p: &Progress| printer.on(p);

    if input.is_dir() {
        let results = match yubin_core::convert_folder(input, out, &opts, &mut on, &cancel) {
            Ok(r) => r,
            Err(e) => bail!(e),
        };
        let mut failed_files = 0;
        let mut cancelled = false;
        for (path, r) in &results {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            match r {
                Ok(rep) => summarize(&name, rep),
                Err(Error::Cancelled(_)) => cancelled = true,
                Err(e) => {
                    failed_files += 1;
                    eprintln!("{name}: GAGAL: {e}");
                }
            }
        }
        if cancelled {
            eprintln!("dibatalkan");
            return Ok(ExitCode::from(130));
        }
        if failed_files > 0 {
            return Ok(ExitCode::from(1));
        }
        return Ok(ExitCode::SUCCESS);
    }

    match yubin_core::convert_pst(input, out, &opts, &mut on, &cancel) {
        Ok(rep) => {
            summarize(&rep.source_name, &rep);
            Ok(ExitCode::SUCCESS)
        }
        Err(Error::Cancelled(_)) => {
            eprintln!("dibatalkan");
            Ok(ExitCode::from(130))
        }
        Err(e) => bail!(e),
    }
}
