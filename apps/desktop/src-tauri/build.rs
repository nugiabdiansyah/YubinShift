fn main() {
    // Setiap command milik aplikasi punya permission `allow-<nama>` (diberikan di
    // `capabilities/default.json`). Daftar ini harus sama dengan `generate_handler!` di `src/lib.rs`
    // dan `src/api.ts`; `src/api.test.ts` memeriksa kesamaannya.
    let manifest = tauri_build::AppManifest::new().commands(&[
        "find_psts",
        "inspect_pst",
        "plan_outputs",
        "session_open",
        "session_list",
        "session_preview",
        "session_close",
        "check_existing",
        "convert_start",
        "convert_cancel",
        "quit_after_cancel",
        "get_last_out_dir",
        "set_last_out_dir",
        "open_out_dir",
        "open_log",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri-build gagal");
}
