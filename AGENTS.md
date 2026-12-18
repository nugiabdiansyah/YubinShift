# AGENTS.md: panduan untuk agent dan kontributor

YubinShift (郵便シフト) mengonversi file Outlook `.pst` menjadi paket `.tgz` yang bisa di-import ke
Zimbra, tanpa MS Outlook atau Zimbra di komputer pengguna. Aplikasi bekerja sepenuhnya offline.

## Stack dan struktur

Cargo workspace (edition 2024, `rust-version = "1.99"`):

| Path | Isi |
|---|---|
| `crates/yubin-core` | Pembaca PST (adapter `pst`), model data, pemetaan MAPI → MIME (`mime`), RTF (`rtf`), pemetaan folder (`layout`), `.meta` Zimbra (`meta`), penulis TGZ streaming (`tgz`), job konversi dan log (`convert`, `log`), `inspect`, filter konversi (`filter`), preview (`preview`), dan sesi PST lintas-thread (`session`). Tidak ada kode UI. |
| `crates/yubin-cli` | Binary `yubinshift` (`inspect`, `list`, `show`, `convert`) di atas core, untuk tes, otomasi, dan konversi tanpa GUI. |
| `apps/desktop` | (belum ada) Tauri 2 + React + Vite + TypeScript. UI hanya memanggil core lewat command Tauri. |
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

## Perintah

Jalankan dari root repo:

```sh
cargo build --workspace
cargo test --workspace
cargo run -p yubin-cli -- inspect <file.pst> [--json]          # memuat id dan zimbra_path tiap folder
cargo run -p yubin-cli -- list <file.pst> --folder <id> [--offset N] [--limit N] [--json]
cargo run -p yubin-cli -- show <file.pst> <message-id> [--json]
cargo run -p yubin-cli -- convert <file.pst|folder> --out <dir> [--no-meta] [--overwrite] [-q] \
    [--folder <id>]... [--exclude-folder <id>]... [--since YYYY-MM-DD] [--until YYYY-MM-DD] [--subject <teks>]...
```

`list` dan `show` hanya untuk dibaca lokal: keluarannya memuat isi email dan tidak boleh ditempel ke issue atau PR.
Flag filter `convert`: `--folder`/`--exclude-folder` (ID dari `inspect --json`, subfolder ikut, pengecualian menang,
hanya untuk satu file `.pst`, ditolak pada input direktori); `--since` inklusif dan `--until` eksklusif, keduanya
tengah malam zona waktu lokal; `--subject` cocok bila subjek mengandung salah satu teks (tidak peka huruf besar/kecil).

Fixture sintetis untuk uji manual: `YUBIN_FIXTURE_OUT=<dir> cargo test -p yubin-core --test preview_filter -- --ignored write_fixtures`
(detail di `tests/fixtures/README.md`).

## Gate tes

Semua harus lulus sebelum PR dibuka (CI menjalankan langkah 1–3 di Ubuntu dan Windows):

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. Frontend (setelah `apps/desktop` ada): `pnpm install --frozen-lockfile`, `pnpm run typecheck`, `pnpm run build`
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
