//! `yubinshift`: CLI di atas `yubin-core` untuk tes, otomasi, dan konversi tanpa GUI.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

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
use yubin_core::{ConvertOptions, Error, FolderReport, JobReport, Progress};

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
    },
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
        Command::Convert {
            input,
            out,
            no_meta,
            overwrite,
            quiet,
        } => convert(&input, &out, no_meta, overwrite, quiet),
    }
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
        "{}{} ({}){}",
        "  ".repeat(depth),
        f.name,
        f.items,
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
        "{name}: {} item ditulis, {} dilewati (di luar lingkup), {} gagal, {:.1} detik. Log: {}.log",
        r.total_written(),
        r.total_skipped(),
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
                Err(Error::Cancelled) => cancelled = true,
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
        Err(Error::Cancelled) => {
            eprintln!("dibatalkan");
            Ok(ExitCode::from(130))
        }
        Err(e) => bail!(e),
    }
}
