# AGENTS.md: panduan untuk agent dan kontributor

YubinShift (郵便シフト) mengonversi file Outlook `.pst` menjadi paket `.tgz` yang bisa di-import ke
Zimbra, tanpa MS Outlook atau Zimbra di komputer pengguna. Aplikasi bekerja sepenuhnya offline.

## Stack dan struktur

Cargo workspace (edition 2024, `rust-version = "1.99"`):

| Path | Isi |
|---|---|
| `crates/yubin-core` | Pembaca PST (adapter `pst`), model data, pemetaan MAPI → MIME (`mime`), RTF (`rtf`), pemetaan folder (`layout`), `.meta` Zimbra (`meta`), penulis TGZ streaming (`tgz`), job konversi dan log (`convert`, `log`), `inspect`. Tidak ada kode UI. |
| `crates/yubin-cli` | Binary `yubinshift` (`inspect`, `convert`) di atas core, untuk tes, otomasi, dan konversi tanpa GUI. |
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
- API `convert` menerima callback progress dan `&AtomicBool` pembatal. Jangan mengubah bentuknya tanpa alasan:
  UI v1 memakainya.
- Error: `thiserror` di core, `anyhow` di CLI. Tidak ada `unwrap()`/`expect()` di jalur produksi; ditegakkan oleh
  `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]` di kedua crate.
- Dependency baru hanya berlisensi MIT, Apache-2.0, BSD, ISC, Zlib, atau Unicode. GPL, AGPL, LGPL, dan MPL tidak
  boleh dipakai tanpa persetujuan.

## Perintah

Jalankan dari root repo:

```sh
cargo build --workspace
cargo test --workspace
cargo run -p yubin-cli -- inspect <file.pst> [--json]
cargo run -p yubin-cli -- convert <file.pst|folder> --out <dir> [--no-meta] [--overwrite] [-q]
```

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
- Log job tidak pernah memuat isi email: tidak ada subjek, alamat, atau body. Alasan kegagalan hanya berupa nama
  jenis error.
- Aplikasi tidak boleh punya telemetri, pemeriksaan update otomatis, atau upload data.
- Import hanya ke akun Zimbra uji milik tim, tidak pernah ke server Zimbra lain.
- Jangan menyalin kode, aset, teks, atau UI TrustVare atau produk sejenis; hanya fiturnya yang jadi acuan.
- `.github/workflows/` diubah oleh owner. Usulan CI ditulis di issue.
