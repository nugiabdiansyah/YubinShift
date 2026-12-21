# AGENTS.md: panduan untuk agent dan kontributor

YubinShift (郵便シフト) mengonversi file Outlook `.pst` menjadi paket `.tgz` yang bisa di-import ke
Zimbra, tanpa MS Outlook atau Zimbra di komputer pengguna. Aplikasi bekerja sepenuhnya offline.

## Stack dan struktur

Cargo workspace (edition 2024, `rust-version = "1.99"`):

| Path | Isi |
|---|---|
| `crates/yubin-core` | Pembaca PST (adapter `pst`), model data, pemetaan MAPI → MIME (`mime`), RTF (`rtf`), pemetaan folder (`layout`), `.meta` Zimbra (`meta`), penulis TGZ streaming (`tgz`), job konversi dan log (`convert`, `log`), `inspect`, filter konversi (`filter`), preview (`preview`), dan sesi PST lintas-thread (`session`). Tidak ada kode UI. |
| `crates/yubin-cli` | Binary `yubinshift` (`inspect`, `list`, `show`, `convert`) di atas core, untuk tes, otomasi, dan konversi tanpa GUI. |
| `apps/desktop` | Tauri 2 + React + Vite + TypeScript + Tailwind (pnpm 10). UI hanya memanggil core lewat command Tauri. `src-tauri` adalah workspace Cargo terpisah (lihat "Aturan desktop"). |
| `docs/adr/0001-pst-parser.md` | Keputusan parser PST (`pstsmith =0.1.0`) dan aturan pemetaan MAPI → MIME. Wajib diikuti. |
| `docs/zimbra-tgz-format.md` | Format TGZ Zimbra, aturan path, `.meta` minimum, dan keputusan `.meta`. Wajib diikuti. |
| `tests/fixtures` | Pembuat fixture PST sintetis (kode, bukan file biner) dan pembaca tar untuk tes. Lihat `tests/fixtures/README.md`. |

Aturan arsitektur:
- PST dibaca dan ditulis **per item**. Satu-satunya buffer yang diizinkan di RAM adalah MIME satu pesan. Jangan
  membuat `Vec` berisi seluruh folder atau PST, dan jangan `read_to_end` pada file PST.
- Hanya `yubin-core::pst` yang mengenal `pstsmith` (pin `=0.1.0`). Buka PST read-only lewat `read_from`.
- Setiap item diproses di dalam `catch_unwind`; item gagal masuk log dan job lanjut. Profil rilis tetap
  `panic = "unwind"`.
- Tar selalu GNU (`Header::new_gnu`), tidak pernah PAX. `.tgz` ditulis ke `.tgz.part` lalu di-rename; saat batal
  atau gagal, `.part` dihapus.
- `.eml` harus deterministik antar-run (boundary, `Message-ID`, dan `Date` tidak bergantung waktu, hostname, atau acak).
- Preview dan UI memakai `PstSession` (`session.rs`): satu thread pekerja memegang `PstReader` (tipe `pstsmith`
  bukan `Send`), handle-nya `Send + Sync` berbasis channel, permintaan dilayani berurutan di `catch_unwind`, dan
  reader dibuka ulang setelah panic. `list_messages` membaca kolom contents table (tanpa membuka pesan) dan hanya
  jendela `offset..offset+limit` (maksimum `MAX_LIST_LIMIT` = 1000). `convert` tidak lewat session.
- `message_preview` memakai fungsi yang sama dengan `.eml` untuk header (`mime::plan_headers`), pilihan body
  (`mime::pick_html`), dan nama/tipe lampiran (`mime::describe_attachment`); jangan menduplikasi aturan ADR.
  Lampiran hanya metadata (tanpa `.to_vec()`), HTML tidak disanitasi di core.
- Filter `convert` (`ConvertOptions::filter`): folder dihitung dari rencana sebelum job mulai (folder tak terpilih
  tidak dibuka), tanggal dan subjek dievaluasi setelah properti pesan dibaca dan sebelum lampiran dibaca. Tanggal
  memakai `mime::meta_date_unix`, sumber yang sama dengan `date`/`mtime` `.meta`. Per folder di log:
  `ditulis + dilewati (di luar lingkup) + dilewati (filter) + gagal = item_count`.
- Seleksi folder persis: `Filter::folders_exact` memilih folder itu sendiri tanpa subfolder, digabung (union) dengan
  `folders` (rekursif); `exclude_folders` tetap menang atas keduanya. Tanpa `folders` dan `folders_exact`, semua folder
  terpilih. `folders` tidak boleh diubah menjadi non-rekursif (kontrak CLI `--folder`). Folder terpilih yang tidak
  menulis pesan tetap mendapat `.meta` folder, dan `Progress::Started.total_items` menghitungnya.
- `ConvertOptions::output_stem`: pengganti `output_stem(input)` untuk `<stem>.tgz`/`<stem>.log`. Ditolak `Error::InvalidRequest`
  di semua platform: kosong, `.`/`..`, `/`, `\`, karakter kontrol, `< > : " | ? *` (`:` membuat path drive-relatif
  Windows yang mengganti folder tujuan), dan nama perangkat Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`,
  `LPT1`-`LPT9`, `COM¹`-`COM³`, `LPT¹`-`LPT³` (superskrip), tidak peka huruf besar/kecil, juga bila diikuti `.`). Hanya untuk `convert_pst`; `convert_folder`
  menolaknya (sufiks `-2` tetap diberikan sendiri).
- Batal mengembalikan `Err(Error::Cancelled(Box<JobReport>))` (bukan `Ok`, supaya pemanggil yang hanya memeriksa `Ok`
  tidak menganggapnya sukses). `status = Cancelled`; `JobReport::log_written` bernilai `true` hanya bila `<stem>.log`
  job ini benar-benar ditulis: pada job batal `false` bila dilewati karena `.tgz` lama ada atau penulisannya gagal.
  `Display` `Cancelled` tidak memuat isi laporan.
- `SkippedFolder.kind` (`non_mail`/`unreadable`) dengan `container_class` untuk `non_mail`, dan `Failure.kind`
  (`read`/`build`/`panic`) diserialisasi `snake_case`; `reason` berbahasa Indonesia tetap untuk log. Tidak ada isi email
  di field ini.
- `Error::code()` memberi kode `snake_case` yang stabil per varian (UI memetakannya ke key i18n). `Write` dengan
  `io::ErrorKind::StorageFull` menjadi `storage_full`. Varian baru wajib mendapat kode baru; kode lama tidak diubah.
- Tipe publik hasil preview/inspect `derive(Serialize)` dengan field `snake_case` dan waktu epoch UTC detik: UI memakai
  bentuk JSON itu apa adanya.
- API `convert` menerima callback progress dan `&AtomicBool` pembatal. Jangan mengubah bentuknya tanpa alasan:
  UI v1 memakainya.
- Error: `thiserror` di core, `anyhow` di CLI. Tidak ada `unwrap()`/`expect()` di jalur produksi; ditegakkan oleh
  `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]` di kedua crate.
- `chrono` hanya dipakai di `yubin-cli` (tanggal CLI: tengah malam zona waktu lokal → UTC). Core hanya menerima
  epoch UTC.
- Dependency baru hanya berlisensi MIT, Apache-2.0, BSD, ISC, Zlib, atau Unicode. GPL, AGPL, LGPL, dan MPL tidak
  boleh dipakai tanpa persetujuan.
- Pengecualian lisensi (disetujui owner di APIN-501, 2026-12-18): dependency **transitif** yang tidak dimodifikasi
  dari Tauri dan alat build frontend boleh berlisensi MPL-2.0 (`option-ext` di runtime; `cssparser`,
  `cssparser-macros`, `selectors`, `dtoa-short` saat build; `lightningcss` beserta binding native-nya di dev),
  BlueOak-1.0.0 (`graceful-fs`, dev; `lru-cache`, dev, via `jsdom`), dan `Apache-2.0 WITH LLVM-exception` (`target-lexicon`, build).
  Dependency langsung tetap hanya dari daftar di atas. Dependency transitif baru di luar daftar ini butuh
  persetujuan baru. DOMPurify, bila dipakai, diambil lewat opsi Apache-2.0.

## Aturan desktop (`apps/desktop`, APIN-502)

- **K1, workspace terpisah.** `apps/desktop/src-tauri` punya `Cargo.toml` dan `Cargo.lock` sendiri (di-commit) dan
  di-`exclude` dari workspace root, supaya `cargo clippy --workspace` dan job CI core tidak butuh WebKitGTK. Profil
  root tidak berlaku di sana: `[profile.release]`/`[profile.dev]` `panic = "unwind"` disalin (ADR 0001).
  `version` di `src-tauri/Cargo.toml` harus sama dengan versi workspace (tes `version_matches_core`);
  `tauri.conf.json` tidak mengisi `version`.
- **K6, versi dan rilis (APIN-533).** Versi `MAJOR.DEVELOP.RELEASE` ada di tiga tempat yang harus sama: `Cargo.toml`
  workspace (`[workspace.package]`), `apps/desktop/src-tauri/Cargo.toml`, dan `apps/desktop/package.json`; jalankan
  `cargo check` di root dan di `src-tauri` supaya kedua `Cargo.lock` ikut. Bump dilakukan di PR sebelum owner membuat tag
  `v<versi>`; `release.yml` gagal bila tag berbeda dari ketiganya. Bundle macOS di-sign ad-hoc
  (`bundle.macOS.signingIdentity: "-"` di `tauri.conf.json`), tanpa secret; Developer ID + notarization butuh keputusan owner.
  Jangan menghapus `signingIdentity`: tanpa tanda tangan, Apple Silicon menampilkan "app is damaged" yang tidak bisa dilewati
  lewat Open Anyway. Pengguna mengikuti catatan instalasi di README.
- **K2, tipe TS di-generate.** Tipe yang dikirim ke UI `derive(ts_rs::TS)`: tipe core lewat feature `ts` di
  `yubin-core` (mati secara default; tidak mengubah perilaku atau serialisasi), DTO `src-tauri` langsung.
  `TS_RS_LARGE_INT=number` dan `TS_RS_EXPORT_DIR` ada di `src-tauri/.cargo/config.toml`. Hasil di
  `apps/desktop/src/bindings/` (di-commit, jangan diedit tangan); tipe baru didaftarkan di tes `export_bindings`
  (`src-tauri/src/lib.rs`). Gate: `pnpm run check:types`. Tipe yang tidak bisa diwakili `ts-rs` dilaporkan di issue,
  bukan ditulis tangan.
- **K3, nama keluaran.** `plan_outputs(paths)` (`plan.rs`) memberi satu stem unik per PST (`output_stem`, lalu
  `-2`, `-3`, … tidak peka huruf besar/kecil). Stem dikirim ke `convert_pst` lewat `ConvertOptions::output_stem`
  (stem bawaan dikirim sebagai `None`, seperti CLI) dan dipakai untuk `check_existing` dan `open_log`.
- **K4, batch dan batal.** `convert_start` menjalankan `convert_pst` berurutan di satu thread pekerja (`batch.rs`),
  satu batch pada satu waktu (`batch_running`). Filter folder per PST; `meta` dan `overwrite` global. Error per PST
  selain `write`/`storage_full` menggagalkan PST itu saja; `write`/`storage_full` menghentikan batch (sisa PST
  `not_started`). Batal tidak memulai PST berikutnya; status PST berjalan mengikuti nilai balik `convert_pst`
  (`Ok` tetap `ok`, `Err(Cancelled)` = `cancelled`). `CloseRequested` saat batch berjalan dicegah dan UI diberi event
  `close-requested`; `quit_after_cancel` menyetel batal, menunggu `convert_pst`, lalu keluar.
- **K5, error hanya kode.** Command mengembalikan `UiError { code }` (`Error::code()` core, ditambah `batch_running`,
  `open_failed`, `store`). Tidak pernah `to_string()`/`Display`/`Debug` error core, path, atau teks bebas ke UI.
  Lapisan Tauri tidak menulis log (tanpa `tauri-plugin-log`, tanpa `println!`/`dbg!` berisi data); panic hook hanya
  menulis lokasi kode, bukan pesan panic.
- **Keamanan Tauri.** CSP di `tauri.conf.json` tanpa sumber jaringan luar; `withGlobalTauri: false`. Capability hanya
  untuk jendela `main`: permission `allow-<command>` milik sendiri (dibuat `build.rs` dari daftar command),
  `dialog:allow-open`, `core:event:allow-listen`/`allow-unlisten`. `opener` dan `store` dipakai dari Rust saja
  (tidak ada permission-nya di JS). Tidak memakai plugin `shell`, `http`, `fs`, `updater`, atau `log`. Menambah
  command berarti mengubah tiga tempat: `build.rs`, `generate_handler!` di `lib.rs`, dan `src/api.ts`
  (`COMMANDS`) plus capability; `src/api.test.ts` memeriksa kesamaannya.
- Argumen command memakai `snake_case` (`rename_all = "snake_case"`), sama dengan field DTO; panggil lewat
  `src/api.ts`, bukan `invoke` langsung.
- Data di tes desktop hanya sintetis (`tests/fixtures/synthetic.rs`, di-include lewat `#[path]`).

## Aturan UI (`apps/desktop/src`, APIN-503)

- Spesifikasi layar: `docs/ui/desktop-v1.md` (acuan visual: `docs/ui/mockups`, `docs/ui/screens`). Teks yang tampil selalu
  lewat `i18next` (`src/i18n/en.ts`, key datar); tidak ada string tertanam di komponen. `src/i18n/keys.test.ts` memeriksa
  semua key yang dipakai ada. Menghapus atau mengganti teks spesifikasi berarti mengubah tabel §6 di dokumen yang sama.
- UI hanya memakai field terstruktur dari core (status, jenis, `code`, angka). `FolderReport.error`, `Failure.reason`, dan
  `SkippedFolder.reason` tidak dirender dan tidak dicatat di console (`src/free-text.test.tsx`). Error ditampilkan lewat
  `src/lib/errors.ts` (kode → key).
- Body HTML email hanya masuk iframe lewat `buildSrcdoc` (`src/lib/sanitize.ts`): allowlist elemen dan atribut sendiri di
  atas `DOMParser`, tanpa library sanitasi. Iframe `sandbox=""` dan `referrerpolicy="no-referrer"`. Jangan melonggarkan
  allowlist atau CSP tanpa tes fixture §4.3.2 di `sanitize.test.ts`.
- Seleksi folder per PST dipetakan ke `Filter` di `src/lib/folders.ts` (`buildFilter`): semua folder email tercentang →
  seleksi kosong, selain itu `folders_exact`. PST tanpa folder tercentang tidak pernah dikirim ke batch.
- Perintah import yang bisa disalin dibentuk `src/lib/shell.ts` (`importCommand`): nama file selalu di-quote POSIX kutip
  tunggal; nama berkarakter kontrol diganti `file.tgz`.
- Mock IPC (`src/mock`, `VITE_MOCK_IPC=1`) hanya untuk dev server dan screenshot, dengan data sintetis. Kode mock tidak
  boleh diimpor dari luar `main.tsx` dan tidak boleh ada di `dist/` (periksa dengan `grep -r mockIPC dist`).
- Jangan menaruh `<style>` atau `<script>` inline di `index.html` (nonce CSP Tauri membuat `'unsafe-inline'` diabaikan).

## Perintah

Jalankan dari root repo:

```sh
cargo build --workspace
cargo test --workspace
cargo run -p yubin-cli -- inspect <file.pst> [--json]          # memuat id dan zimbra_path tiap folder
cargo run -p yubin-cli -- list <file.pst> --folder <id> [--offset N] [--limit N] [--json]
cargo run -p yubin-cli -- show <file.pst> <message-id> [--json]
cargo run -p yubin-cli -- convert <file.pst|folder> --out <dir> [--no-meta] [--overwrite] [-q] \
    [--folder <id>]... [--only-folder <id>]... [--exclude-folder <id>]... [--since YYYY-MM-DD] [--until YYYY-MM-DD] [--subject <teks>]...
```

`list` dan `show` hanya untuk dibaca lokal: keluarannya memuat isi email dan tidak boleh ditempel ke issue atau PR.
Flag filter `convert`: `--folder`/`--only-folder`/`--exclude-folder` (ID dari `inspect --json`; `--folder` dengan
subfolder, `--only-folder` hanya folder itu sendiri tanpa subfolder, pengecualian menang, hanya untuk satu file `.pst`,
ditolak pada input direktori); `--since` inklusif dan `--until` eksklusif, keduanya
tengah malam zona waktu lokal; `--subject` cocok bila subjek mengandung salah satu teks (tidak peka huruf besar/kecil).

Fixture sintetis untuk uji manual: `YUBIN_FIXTURE_OUT=<dir> cargo test -p yubin-core --test preview_filter -- --ignored write_fixtures`
(detail di `tests/fixtures/README.md`).

## Gate tes

Semua harus lulus sebelum PR dibuka (CI `ci.yml` menjalankan langkah 1–3 di Ubuntu dan Windows, dan langkah 4 lewat job `desktop` di Ubuntu, Windows, dan macOS; installer hanya dibangun `release.yml`):

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. Desktop, dari `apps/desktop` (shell `tauri` di aespa): `pnpm install --frozen-lockfile`, `pnpm run typecheck`,
   `pnpm test`, `pnpm run build`, `pnpm run check:types` (generate ulang tipe, tidak boleh ada selisih); lalu di
   `apps/desktop/src-tauri`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; dan
   `cargo tauri build --no-bundle`. Clippy core dengan feature `ts`: `cargo clippy -p yubin-core --all-targets --features ts -- -D warnings`.
5. Untuk perubahan pada penulis TGZ atau `.meta`: hasil konversi fixture di-import ke akun Zimbra uji, lalu
   jumlah item per folder dicocokkan (dikerjakan Tester).

## Larangan data

- Data PST asli (isi email, nama orang, alamat email, lampiran) tidak boleh masuk repo, fixture, tes, issue,
  komentar, PR, log CI, atau screenshot yang dilampirkan ke GitHub. Fixture harus sintetis, atau sampel publik
  berlisensi kompatibel dengan sumber yang dicatat di `tests/fixtures/README.md`.
- Log job tidak pernah memuat isi email: tidak ada subjek, alamat, nama lampiran, atau body, dan tidak ada kata kunci
  filter subjek (hanya jumlahnya). Alasan kegagalan hanya berupa nama jenis error; `Display` setiap `Error` juga
  bebas isi email.
- Aplikasi tidak boleh punya telemetri, pemeriksaan update otomatis, atau upload data.
- Import hanya ke akun Zimbra uji milik tim, tidak pernah ke server Zimbra lain.
- Jangan menyalin kode, aset, teks, atau UI TrustVare atau produk sejenis; hanya fiturnya yang jadi acuan.
- `.github/workflows/` diubah oleh owner. Usulan CI ditulis di issue.
