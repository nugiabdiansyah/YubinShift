//! Lapisan Tauri YubinShift: command, event, dan keamanan. UI hanya memanggil core lewat sini.
//! Aturan K1–K5 (APIN-502) ada di `AGENTS.md`.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod batch;
pub mod commands;
pub mod dto;
pub mod error;
pub mod plan;
pub mod session;

/// Fixture PST sintetis yang sama dengan tes core (writer `pstsmith`, tanpa file biner di repo).
#[cfg(test)]
#[path = "../../../../tests/fixtures/synthetic.rs"]
mod synthetic;

use commands::AppState;
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

/// Panic hook tanpa pesan panic: pesan bisa memuat nilai dari data yang sedang diproses. Hanya
/// lokasi kode yang ditulis ke stderr.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let at = info
            .location()
            .map_or_else(|| "?".to_string(), |l| format!("{}:{}", l.file(), l.line()));
        eprintln!("panic di {at}");
    }));
}

pub fn run() {
    install_panic_hook();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::find_psts,
            commands::inspect_pst,
            commands::plan_outputs,
            commands::session_open,
            commands::session_list,
            commands::session_preview,
            commands::session_close,
            commands::check_existing,
            commands::convert_start,
            commands::convert_cancel,
            commands::quit_after_cancel,
            commands::get_last_out_dir,
            commands::set_last_out_dir,
            commands::open_out_dir,
            commands::open_log,
        ])
        .on_window_event(|window, event| {
            // Saat konversi berjalan jendela tidak boleh langsung tertutup: UI menampilkan dialog
            // dan memanggil `quit_after_cancel` bila pengguna setuju.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.batch.is_running() {
                    api.prevent_close();
                    let _ = window.emit("close-requested", ());
                }
            }
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|handle, event| {
            if let RunEvent::Exit = event {
                handle.state::<AppState>().session.close();
            }
        }),
        Err(e) => {
            eprintln!("YubinShift gagal dimulai: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        dto::{BatchOutcome, ConvertEvent, ConvertJob, ProgressEvent, PstOutcome},
        error::UiError,
    };
    use ts_rs::TS;
    use yubin_core::{
        AttachmentInfo, Filter, FolderReport, InspectReport, JobReport, MessagePage,
        MessagePreview, MessageSummary, PreviewHeaders,
    };

    /// K1: versi app = versi workspace core; yang menyimpang gagal di gate.
    #[test]
    fn version_matches_core() {
        assert_eq!(env!("CARGO_PKG_VERSION"), yubin_core::APP_VERSION);
    }

    /// K2: tipe TypeScript di-generate ke `apps/desktop/src/bindings` (lihat `.cargo/config.toml`).
    /// Gate: jalankan tes ini lalu `git diff --exit-code src/bindings`.
    #[test]
    fn export_bindings() {
        let cfg = ts_rs::Config::from_env();
        InspectReport::export_all(&cfg).unwrap();
        FolderReport::export_all(&cfg).unwrap();
        MessagePage::export_all(&cfg).unwrap();
        MessageSummary::export_all(&cfg).unwrap();
        MessagePreview::export_all(&cfg).unwrap();
        PreviewHeaders::export_all(&cfg).unwrap();
        AttachmentInfo::export_all(&cfg).unwrap();
        JobReport::export_all(&cfg).unwrap();
        Filter::export_all(&cfg).unwrap();
        ConvertJob::export_all(&cfg).unwrap();
        ConvertEvent::export_all(&cfg).unwrap();
        ProgressEvent::export_all(&cfg).unwrap();
        PstOutcome::export_all(&cfg).unwrap();
        BatchOutcome::export_all(&cfg).unwrap();
        UiError::export_all(&cfg).unwrap();
    }
}
