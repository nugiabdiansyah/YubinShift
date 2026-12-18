# Fixture tes

Tidak ada file PST di repo. Semua fixture dibuat oleh kode tes (`synthetic.rs`) lewat writer
PST milik crate `pstsmith` (MIT, dev-dependency), langsung ke folder sementara saat tes berjalan.

| Fixture | Sumber | Lisensi |
|---|---|---|
| `synthetic.rs` (PST Unicode sintetis, 17 pesan di 9 folder email + 1 kontak) | Dikarang untuk proyek ini. Semua nama, alamat (`example.test`), dan isi fiktif. | MIT (lisensi repo) |

Yang dicakup: teks biasa, HTML, RTF berisi HTML, RTF asli, RTF `MELA` yang rusak, lampiran biasa
dan inline (`cid:`), lampiran 0 byte dan 300 KB, pesan tersemat yang punya lampiran, header
transport asli (`Received`, `References`, `X-Custom`), pesan belum dibaca, flag/diteruskan, draf
tanpa pengirim, folder sistem (Inbox, Sent Items, Deleted Items, Drafts), folder non-ASCII, folder
bernama `A/B`, path lebih dari 100 byte, folder induk tanpa pesan, dan satu kontak (di luar lingkup v1).

Aturan:
- Data PST asli (isi email, nama, alamat, lampiran) tidak boleh masuk repo, fixture, tes, atau log CI.
- Sampel asli hanya dipakai lokal di aespa (`/workdir/.samples/yubinshift/`) dan hanya angkanya yang dilaporkan.
- Fixture baru harus sintetis, atau sampel publik dengan lisensi kompatibel MIT; catat sumber dan lisensinya di tabel di atas.
- PST ANSI belum punya fixture: tidak ada library yang bisa menulisnya (ADR 0001, bagian Unknown).
