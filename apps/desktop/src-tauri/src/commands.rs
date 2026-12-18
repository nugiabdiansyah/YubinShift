//! Command Tauri. Tipis: validasi argumen, pekerjaan berat di `spawn_blocking`, error hanya kode.
//! Tidak ada log di sini (K5): tidak ada isi email, subjek, alamat, nama lampiran, atau teks error core.

use crate::{
    batch::{BatchControl, QuitDecision, run_convert},
    dto::{ConvertEvent, ConvertJob},
    error::UiError,
    plan,
    session::SessionSlot,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_store::StoreExt;
use yubin_core::{InspectReport, MessagePage, MessagePreview};

#[derive(Clone, Default)]
pub struct AppState {
    pub session: SessionSlot,
    pub batch: BatchControl,
}

const STORE_FILE: &str = "settings.json";
const LAST_OUT_DIR_KEY: &str = "last_out_dir";
const MAX_PATH_CHARS: usize = 4096;

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, UiError> + Send + 'static,
) -> Result<T, UiError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| UiError::internal())?
}

fn path_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Path dari UI: tidak kosong, tidak memuat NUL, panjang wajar.
fn checked_path(s: &str) -> Result<PathBuf, UiError> {
    if s.trim().is_empty() || s.contains('\0') || s.chars().count() > MAX_PATH_CHARS {
        return Err(UiError::invalid_request());
    }
    Ok(PathBuf::from(s))
}

fn checked_abs_dir(s: &str) -> Result<PathBuf, UiError> {
    let p = checked_path(s)?;
    if !p.is_absolute() {
        return Err(UiError::invalid_request());
    }
    Ok(p)
}

/// Semua `.pst` langsung di `dir`, terurut. Mengembalikan path penuh.
#[tauri::command(rename_all = "snake_case")]
pub async fn find_psts(dir: String) -> Result<Vec<String>, UiError> {
    let dir = checked_path(&dir)?;
    blocking(move || {
        let files = yubin_core::find_psts(&dir)?;
        Ok(files.iter().map(|p| path_string(p)).collect())
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn inspect_pst(path: String) -> Result<InspectReport, UiError> {
    let path = checked_path(&path)?;
    blocking(move || Ok(yubin_core::inspect_pst(&path)?)).await
}

/// Satu stem keluaran per PST, unik (K3).
#[tauri::command(rename_all = "snake_case")]
pub fn plan_outputs(paths: Vec<String>) -> Result<Vec<String>, UiError> {
    for p in &paths {
        checked_path(p)?;
    }
    Ok(plan::plan_outputs(&paths))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_open(
    state: State<'_, AppState>,
    path: String,
) -> Result<InspectReport, UiError> {
    let path = checked_path(&path)?;
    let slot = state.session.clone();
    blocking(move || slot.open(path)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_list(
    state: State<'_, AppState>,
    folder_id: u32,
    offset: u64,
    limit: u32,
) -> Result<MessagePage, UiError> {
    let slot = state.session.clone();
    blocking(move || slot.call(|s| s.list_messages(folder_id, offset, limit))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_preview(
    state: State<'_, AppState>,
    message_id: u32,
) -> Result<MessagePreview, UiError> {
    let slot = state.session.clone();
    blocking(move || slot.call(|s| s.message_preview(message_id))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn session_close(state: State<'_, AppState>) -> Result<(), UiError> {
    let slot = state.session.clone();
    blocking(move || {
        slot.close();
        Ok(())
    })
    .await
}

/// Stem yang `<out_dir>/<stem>.tgz`-nya sudah ada.
#[tauri::command(rename_all = "snake_case")]
pub async fn check_existing(out_dir: String, stems: Vec<String>) -> Result<Vec<String>, UiError> {
    let out_dir = checked_path(&out_dir)?;
    if stems.iter().any(|s| !plan::is_plain_name(s)) {
        return Err(UiError::invalid_request());
    }
    blocking(move || {
        Ok(stems
            .into_iter()
            .filter(|s| out_dir.join(format!("{s}.tgz")).exists())
            .collect())
    })
    .await
}

fn validate_jobs(jobs: &[ConvertJob], out_dir: &str) -> Result<PathBuf, UiError> {
    let out_dir = checked_path(out_dir)?;
    if jobs.is_empty() {
        return Err(UiError::invalid_request());
    }
    let mut stems = HashSet::new();
    for j in jobs {
        checked_path(&j.path)?;
        if !plan::is_plain_name(&j.stem) || !stems.insert(j.stem.to_lowercase()) {
            return Err(UiError::invalid_request());
        }
    }
    Ok(out_dir)
}

/// Memulai batch di thread pekerja dan segera kembali. Progress dan hasil dikirim lewat `on_event`
/// (satu `Channel` per batch); pesan terakhir selalu `batch_end`. Batch kedua ditolak (`batch_running`).
#[tauri::command(rename_all = "snake_case")]
pub fn convert_start(
    app: AppHandle,
    state: State<'_, AppState>,
    jobs: Vec<ConvertJob>,
    out_dir: String,
    meta: bool,
    overwrite: bool,
    on_event: Channel<ConvertEvent>,
) -> Result<(), UiError> {
    let out_dir = validate_jobs(&jobs, &out_dir)?;
    let cancel = state.batch.begin()?;
    let control = state.batch.clone();
    let spawned = std::thread::Builder::new()
        .name("yubin-convert".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            // Menandai batch selesai (dan keluar bila diminta `quit_after_cancel`) walau thread panic.
            struct Done(BatchControl, AppHandle);
            impl Drop for Done {
                fn drop(&mut self) {
                    if self.0.finish() {
                        self.1.exit(0);
                    }
                }
            }
            let _done = Done(control, app);
            run_convert(&jobs, &out_dir, meta, overwrite, &cancel, &mut |ev| {
                let _ = on_event.send(ev);
            });
        });
    if spawned.is_err() {
        state.batch.finish();
        return Err(UiError::internal());
    }
    Ok(())
}

/// Meminta batal. Tanpa batch berjalan: tidak melakukan apa-apa.
#[tauri::command(rename_all = "snake_case")]
pub fn convert_cancel(state: State<'_, AppState>) {
    state.batch.cancel();
}

/// Menutup aplikasi dengan aman: tanpa batch langsung keluar; dengan batch, menyetel batal,
/// menunggu `convert_pst` kembali, lalu keluar.
#[tauri::command(rename_all = "snake_case")]
pub fn quit_after_cancel(app: AppHandle, state: State<'_, AppState>) {
    if state.batch.quit_after_cancel() == QuitDecision::ExitNow {
        app.exit(0);
    }
}

/// Folder tujuan terakhir (D7), hanya bila masih ada.
#[tauri::command(rename_all = "snake_case")]
pub fn get_last_out_dir(app: AppHandle) -> Result<Option<String>, UiError> {
    let store = app.store(STORE_FILE).map_err(|_| UiError::new("store"))?;
    Ok(store
        .get(LAST_OUT_DIR_KEY)
        .and_then(|v| v.as_str().map(str::to_owned))
        .filter(|s| Path::new(s).is_dir()))
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_last_out_dir(app: AppHandle, dir: String) -> Result<(), UiError> {
    let dir = checked_abs_dir(&dir)?;
    let store = app.store(STORE_FILE).map_err(|_| UiError::new("store"))?;
    store.set(LAST_OUT_DIR_KEY, path_string(&dir));
    store.save().map_err(|_| UiError::new("store"))
}

fn open_with_default_app(app: &AppHandle, path: &Path) -> Result<(), UiError> {
    app.opener()
        .open_path(path_string(path), None::<&str>)
        .map_err(|_| UiError::new("open_failed"))
}

/// Membuka folder tujuan di file manager. Hanya folder yang ada; bukan URL.
#[tauri::command(rename_all = "snake_case")]
pub fn open_out_dir(app: AppHandle, out_dir: String) -> Result<(), UiError> {
    let dir = checked_abs_dir(&out_dir)?;
    if !dir.is_dir() {
        return Err(UiError::new("open_failed"));
    }
    open_with_default_app(&app, &dir)
}

/// Path log yang boleh dibuka: tepat `out_dir/<stem>.log`, file biasa (bukan symlink) yang ada.
pub fn log_path(out_dir: &str, stem: &str) -> Result<PathBuf, UiError> {
    let dir = checked_abs_dir(out_dir)?;
    if !plan::is_plain_name(stem) {
        return Err(UiError::invalid_request());
    }
    let p = dir.join(format!("{stem}.log"));
    match fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_file() => Ok(p),
        _ => Err(UiError::new("open_failed")),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn open_log(app: AppHandle, out_dir: String, stem: String) -> Result<(), UiError> {
    let p = log_path(&out_dir, &stem)?;
    open_with_default_app(&app, &p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yubin_core::Filter;

    fn job(path: &str, stem: &str) -> ConvertJob {
        ConvertJob {
            path: path.into(),
            stem: stem.into(),
            filter: Filter::default(),
        }
    }

    #[test]
    fn jobs_are_validated_before_anything_starts() {
        assert!(validate_jobs(&[job("/a/x.pst", "x")], "/out").is_ok());
        let code = |r: Result<PathBuf, UiError>| r.unwrap_err().code;
        assert_eq!(code(validate_jobs(&[], "/out")), "invalid_request");
        assert_eq!(
            code(validate_jobs(&[job("/a/x.pst", "x")], "")),
            "invalid_request"
        );
        assert_eq!(
            code(validate_jobs(&[job("", "x")], "/out")),
            "invalid_request"
        );
        for bad in ["", "../x", "a/b", "C:x", "."] {
            assert_eq!(
                code(validate_jobs(&[job("/a/x.pst", bad)], "/out")),
                "invalid_request",
                "{bad:?}"
            );
        }
        // Dua PST ke satu file keluaran (tidak peka huruf besar/kecil) ditolak.
        assert_eq!(
            code(validate_jobs(
                &[job("/a/x.pst", "X"), job("/b/x.pst", "x")],
                "/out"
            )),
            "invalid_request"
        );
    }

    #[test]
    fn open_log_only_for_a_plain_existing_log_file() {
        let d = tempfile::tempdir().unwrap();
        let dir = path_string(d.path());
        assert_eq!(log_path(&dir, "a").unwrap_err().code, "open_failed");
        fs::write(d.path().join("a.log"), "x").unwrap();
        assert_eq!(log_path(&dir, "a").unwrap(), d.path().join("a.log"));
        // Bukan `.log`, bukan path lain.
        for bad in ["../a", "a/../a", "a.log/..", ""] {
            assert_eq!(log_path(&dir, bad).unwrap_err().code, "invalid_request");
        }
        assert_eq!(
            log_path("relatif", "a").unwrap_err().code,
            "invalid_request"
        );
        // Folder bernama `x.log` bukan file biasa.
        fs::create_dir(d.path().join("x.log")).unwrap();
        assert_eq!(log_path(&dir, "x").unwrap_err().code, "open_failed");
    }

    #[cfg(unix)]
    #[test]
    fn open_log_rejects_symlinks() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("target.txt"), "x").unwrap();
        std::os::unix::fs::symlink(d.path().join("target.txt"), d.path().join("a.log")).unwrap();
        assert_eq!(
            log_path(&path_string(d.path()), "a").unwrap_err().code,
            "open_failed"
        );
    }

    #[test]
    fn paths_from_the_ui_are_checked() {
        assert!(checked_path("/a/b").is_ok());
        for bad in ["", "  ", "a\0b"] {
            assert!(checked_path(bad).is_err());
        }
        assert!(checked_path(&"x".repeat(MAX_PATH_CHARS + 1)).is_err());
        assert!(checked_abs_dir("rel/dir").is_err());
    }
}
