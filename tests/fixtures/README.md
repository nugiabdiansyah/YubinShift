# Fixture tes

Tidak ada file PST di repo. Semua fixture dibuat oleh kode tes (`synthetic.rs`) lewat writer
PST milik crate `pstsmith` (MIT, dev-dependency), langsung ke folder sementara saat tes berjalan.

| Fixture | Sumber | Lisensi |
|---|---|---|
| `synthetic.rs` `build` (PST Unicode sintetis, 17 pesan di 9 folder email + 1 kontak) | Dikarang untuk proyek ini. Semua nama, alamat (`example.test`), dan isi fiktif. | MIT (lisensi repo) |
| `synthetic.rs` `build_extended` (isi `build` + folder `Laporan Harian`, `Laporan Harian/Arsip`, dan `Paging`) | Sama; tanggal tersebar dan folder 250 item untuk uji filter dan paging. | MIT (lisensi repo) |

Yang dicakup: teks biasa, HTML, RTF berisi HTML, RTF asli, RTF `MELA` yang rusak, lampiran biasa
dan inline (`cid:`), lampiran 0 byte dan 300 KB, pesan tersemat yang punya lampiran, header
transport asli (`Received`, `References`, `X-Custom`), pesan belum dibaca, flag/diteruskan, draf
tanpa pengirim, folder sistem (Inbox, Sent Items, Deleted Items, Drafts), folder non-ASCII, folder
bernama `A/B`, path lebih dari 100 byte, folder induk tanpa pesan, dan satu kontak (di luar lingkup v1).

## Menulis fixture untuk uji manual

```sh
YUBIN_FIXTURE_OUT=/path/tujuan cargo test -p yubin-core --test preview_filter -- --ignored write_fixtures
```

Menulis `fixture.pst` (`build`, 18 item) dan `fixture-extended.pst` (`build_extended`, 278 item) ke folder itu.
Ambil ID folder dari `yubinshift inspect <file> --json` (kolom `id` dan `zimbra_path`). Writer `pstsmith` memberi
ID yang sama setiap kali; untuk `fixture-extended.pst` hasilnya saat ini:

| Folder (`zimbra_path`) | ID | Item |
|---|---|---|
| `Inbox` | 32930 | 9 |
| `Inbox/Proyek 2026` | 32962 | 1 |
| `Laporan Harian` | 33250 | 8 |
| `Laporan Harian/Arsip` | 33282 | 2 |
| `Paging` | 33314 | 250 |

Rentang tanggal (semua UTC; pesan tambahan jatuh pada tengah hari 12:00 UTC supaya tanggal kalender tidak bergeser
di zona waktu lokal sampai ±11 jam):
- Folder bawaan `build` (Inbox, Sent, ...): 2024-01-01 00:00 sampai 16:00 UTC.
- `Laporan Harian`: 2023-12-31, 2024-01-01, 2024-01-15 (subjek `Slip GAJI Januari`), 2024-01-31, 2024-02-01,
  2024-02-15 (`Rapat Straße Februari`), 2024-03-01, 2024-03-31 (`Tanpa kata kunci`).
- `Laporan Harian/Arsip`: 2024-01-21 dan 2024-01-22.
- `Paging`: `Item 001` sampai `Item 250`, tanggal 2024-01-01 sampai 2024-04-09 (hari ke `n mod 100`).

Contoh untuk Tester (zona waktu lokal UTC): `--folder 33250 --exclude-folder 33282` memberi 8 pesan di `Laporan Harian`
saja; `--since 2024-01-01 --until 2024-02-01` memberi 3 pesan di `Laporan Harian` (2024-01-01, 2024-01-15, 2024-01-31).
Pesan tanpa tanggal tidak bisa dibuat dengan writer (creation time selalu ada); logikanya diuji di unit test `filter`.

Aturan:
- Data PST asli (isi email, nama, alamat, lampiran) tidak boleh masuk repo, fixture, tes, atau log CI.
- Sampel asli hanya dipakai lokal di aespa (`/workdir/.samples/yubinshift/`) dan hanya angkanya yang dilaporkan.
- Fixture baru harus sintetis, atau sampel publik dengan lisensi kompatibel MIT; catat sumber dan lisensinya di tabel di atas.
- PST ANSI belum punya fixture: tidak ada library yang bisa menulisnya (ADR 0001, bagian Unknown).
