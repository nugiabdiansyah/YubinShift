# Format TGZ Zimbra untuk YubinShift

Status: hasil spike APIN-455 (bagian 2 dari APIN-453). **Keputusan `.meta`: diputuskan 2026-12-17 WIB** (lihat bagian "Keputusan" di akhir dokumen).

- Diuji pada: Zimbra `10.1.21_GA_4899 NETWORK` (server uji `192.168.4.125`), akun uji project, 2026-12-11 20:01–20:09 WIB.
- Semua data uji sintetis (alamat `@example.invalid`). Tidak ada data PST asli.
- Ekspor: `GET /home/<akun>/?fmt=tgz` (varian `meta=0`, `query=is:anywhere`, `/Trash`).
- Import: `POST /home/<akun>/?fmt=tgz&resolve=skip` dengan body `.tgz`. Cara ini sama dengan endpoint REST yang dipakai `zmmailbox getRestURL/postRestURL`. Akses shell ke server tidak diperlukan.

## 1. Struktur arsip ekspor Zimbra

Arsip adalah tar dalam gzip. Header berformat **ustar dengan ekstensi GNU**: nama lebih dari 100 byte ditulis lewat entri `././@LongLink` (tipe `L`). Arsip tidak memakai header PAX. Nama file ditulis sebagai byte UTF-8 mentah.

| Entri | Contoh | Catatan |
|---|---|---|
| Meta folder | `0000000259-Projek.meta`, `Projek/0000000260-Sub A.meta` | `<id 10 digit>-<nama>.meta`, diletakkan di direktori induk |
| Meta tag | `Tags/0000000257-Penting.meta` | `type: 3` |
| Pesan | `Inbox/0000000266-Tindak lanjut.eml` | `<id 10 digit>-<subjek>.eml`; isinya RFC 822 mentah, identik dengan blob |
| Meta pesan | `Inbox/0000000266-Tindak lanjut.eml.meta` | Selalu tepat **sebelum** `.eml` pasangannya |
| Kontak (default) | `Contacts/Sintetis, Andi.meta` | Hanya `.meta` (field kontak di `metadata`) |
| Kontak (`meta=0`) | `Contacts/Klien/日本, Kōji.vcf` | vCard 3.0 (`FN`, `N`, `EMAIL`, `TEL`, `ORG`, `NOTE`, `UID`) |

Detail header tar:
- `mtime` = tanggal terima item.
- `gname` = jenis item (`folder`, `message`, `contact`, `tag`), `uname` kosong, uid/gid 0.
- Arsip tidak berisi entri direktori.
- Di nama file, karakter `< > ? * |` diganti `_`. Nama folder asli tetap utuh di `.meta`.

Perilaku ekspor:
- `fmt=tgz` default **tidak menyertakan pesan di Trash dan Junk**. Pesan Trash/Junk baru ikut lewat `query=is:anywhere` atau ekspor per folder, tapi `query=` justru membuang kontak.
- `meta=0` menghasilkan format resmi Zimbra tanpa `.meta`: folder + `.eml` + `.vcf`.

Isi `.meta` pesan (JSON satu baris). Field yang relevan:

```json
{"Ver":10,"type":5,"id":266,"parent_id":-266,"folder_id":2,"imap_id":266,
 "date":1796994157,"size":331,"blob_digest":"bn2N+9kFGdJ3IUHa,BkENJicRjTTkL5ENzoMjyibITU=",
 "unread":0,"flags":32,"FlagStr":"f","TagStr":"257,258","TagNames":"Penting:Proyek-X",
 "Path":"/Inbox/","subject":"…","sender":"…","metadata":"d1:f…e",
 "mod_metadata":11,"mod_content":11,"change_date":1796994157,"volume_id":0,"index_id":0}
```

- `date`: tanggal terima, dalam detik epoch.
- `blob_digest`: `base64(sha256(isi .eml))`, dengan `/` diganti `,`. Sudah diverifikasi cocok.
- `flags`: bitmask, `s`=1 (dari saya), `a`=2 (lampiran), `r`=4, `w`=8, `f`=32, `d`=64 (draf).
- `FlagStr`: huruf flag, `u` berarti belum dibaca.
- `TagNames`: nama tag, dipisah `:`.

## 2. Hasil uji import tanpa `.meta` (folder + `.eml` saja)

| Butir | Hasil yang diamati | Akibat bagi converter |
|---|---|---|
| Tanggal terima | Diambil dari **`mtime` entri tar**. Header `Date` dan `Received` diabaikan: pesan dengan `mtime`=2019, `Date`=2020, `Received`=2021 masuk sebagai 2019. Kalau `mtime`=0, tanggalnya jadi 1970-01-01. Tanggal yang tampil di daftar (`Date` header) tetap dari `.eml`. | `mtime` wajib diisi tanggal terima dari PST |
| Status dibaca | **Hilang. Semua pesan masuk sebagai sudah dibaca.** Header `Status: RO`/`X-Status` diabaikan. | Pesan yang belum dibaca di Outlook akan tampil sudah dibaca |
| Flag (`f`), replied/forwarded | Hilang | — |
| Draf (`d`), dari-saya (`s`) | Hilang. Pesan tetap di folder Drafts/Sent, tapi tidak lagi berstatus draf | Draf tidak bisa dilanjutkan sebagai draf |
| Tag | Hilang | — |
| Lampiran | Utuh (multipart, nama file dan ukuran sama); flag `a` dihitung ulang server | — |
| Folder khusus | Hanya nama sistem Zimbra di level atas yang masuk ke folder sistem: `Inbox`, `Sent`, `Drafts`, `Trash`, `Junk` (tidak peka huruf besar/kecil, `inbox` masuk ke Inbox). `Sent Items`, `Deleted Items`, `Junk E-mail`, dan `Outbox` menjadi **folder baru** | Converter wajib mengganti nama (lihat §4) |
| Folder bersarang | Path `A/B/C/x.eml` membuat hierarki; folder antara dibuat otomatis (`view` kosong, seperti hasil Zimbra sendiri). `Inbox/Sub/x.eml` menjadi subfolder Inbox | — |
| Nama non-ASCII | Utuh dengan GNU tar (UTF-8 mentah di header). **Rusak dengan PAX**: `Café ☕ 日本語` menjadi `Caf? ? ???` | Wajib GNU, dilarang PAX |
| Path lebih dari 100 / 255 byte | Utuh dengan GNU `././@LongLink`. **Rusak dengan PAX**: path terpotong dan pesan hilang | Wajib GNU |
| Nama berisi `/` | Tidak mungkin: `/` adalah pemisah path, dan Zimbra menolak `A/B` (`mail.INVALID_NAME`) | Ganti `_` |
| Nama berisi `:` atau `"` | Ditolak Zimbra. Lewat tar, **pesannya dibuang diam-diam** (HTTP 200) | Ganti `_` |
| Karakter `? * < > \| \ & # % .` dan `／` (fullwidth) | Diterima apa adanya | Biarkan |
| Nama folder 140 karakter | Diterima | — |
| Folder kosong (entri direktori tar) | **Tidak dibuat**; entri direktori diabaikan | Folder kosong hilang tanpa `.meta` |
| File tanpa ekstensi `.eml` | Tidak diimpor sebagai pesan: folder jadi `view=document` dan pesannya hilang | Ekstensi `.eml` wajib |
| Nama file `.eml` bebas | `pesan-1.eml`, `Ünïcödé — 件名.eml`, dan `0000000001.eml` semuanya diterima; prefix id tidak diperlukan | Pakai `<urut 10 digit>.eml` |
| `resolve=skip`, import diulang | **Terjadi duplikat.** Ekspor `meta=0` Zimbra: 13 → 26 pesan, 3 → 6 kontak. TGZ converter: 21 → 42 (sekali 21 → 40, tidak konsisten). `resolve=replace` juga menduplikasi | Import ulang tidak aman tanpa `.meta` |
| Respons server | Selalu HTTP 200 dengan body kosong, termasuk saat ada item yang dibuang | Jangan mengandalkan respons; verifikasi lewat jumlah per folder |

Pembanding: import TGZ ekspor lengkap (dengan `.meta`) mempertahankan semua yang hilang di atas, yaitu unread, flag, draf, sent, tag, folder kosong, dan nama asli folder `Laporan Q1 <final>? *|\ & %`. Import ulang dengan `resolve=skip` tidak membuat duplikat (13 → 13).

## 3. `.meta` minimum yang bisa dibuat converter (diuji)

### Pesan

```json
{"Ver":10,"type":5,"id":0,"parent_id":-1,"folder_id":0,"imap_id":-1,
 "date":<epoch detik tanggal terima>,"size":<byte .eml>,"blob_digest":"<sha256 b64, '/'→','>",
 "unread":<0|1>,"flags":<bitmask>,"FlagStr":"<huruf>","TagNames":"",
 "mod_metadata":0,"mod_content":0,"change_date":0,"Path":"/<path folder>/"}
```

Entri `<nama>.eml.meta` ditulis tepat sebelum `<nama>.eml`. Hasil uji per field:

- **Wajib.** Kalau salah satu tidak ada, item ditolak: `Ver`, `type`, `id`, `parent_id`, `folder_id`, `imap_id`, `date`, `size`, `unread`, `flags`, `mod_metadata`, `mod_content`, `change_date`.
- **Opsional:** `metadata`, `subject`, `sender`, `TagStr`, `volume_id`, `index_id`, `uuid`.
- Kalau ada `.meta`, `date` di `.meta` mengalahkan `mtime` tar. Converter tetap menulis keduanya dengan nilai yang sama.
- `Path` di `.meta` mengalahkan path tar (pesan masuk ke `/LainPath` walau tar-nya di `P10/`). Converter menulis keduanya identik.
- `FlagStr` mengatur `u`, `f`, `r`, `w`. `unread:1` dengan `FlagStr` kosong **tidak** membuat pesan belum dibaca.
- Draf dan dari-saya hanya masuk lewat **bit `flags`** (`d`=64, `s`=1). Huruf `d`/`s` di `FlagStr` diabaikan. Converter menulis `flags` dan `FlagStr` secara konsisten.
- `blob_digest` membuat `resolve=skip` bekerja: import ulang 3× tetap 1 item. Tanpa digest: 1 → 2 → 3. Dedupe berlaku **per folder**, jadi salinan sah di dua folder tetap masuk dua-duanya.
- `size` harus ada. Nilai yang salah tetap diterima selama tidak ada digest; converter tetap menulis ukuran yang benar.
- **Bahaya 1:** `id` bukan 0 yang bentrok dengan item lain di mailbox (tanpa digest) membuat item itu gagal **dan seluruh sisa arsip berhenti diimpor diam-diam**. Item yang sudah ada tidak tertimpa. Converter selalu menulis `id: 0`.
- **Bahaya 2:** `blob_digest` yang tidak cocok dengan isi `.eml` juga menghentikan sisa arsip diam-diam.
- **Bahaya 3:** satu `.meta` yang invalid menghentikan semua entri sesudahnya, dengan HTTP 200. Contoh: 5 varian `.meta` tanpa field wajib dalam satu arsip membuat 0 item masuk.

### Folder kosong

```json
{"Ver":10,"type":1,"id":0,"parent_id":1,"folder_id":1,"imap_id":-1,"date":0,"size":0,"unread":0,"flags":0,
 "mod_metadata":0,"mod_content":0,"change_date":0,"FlagStr":"","TagNames":"",
 "name":"Arsip Kosong","Path":"/Arsip Kosong","metadata":"d1:vi10e2:vti5ee"}
```

Entri ini ditulis sebagai `Arsip Kosong.meta` di direktori induk, misalnya `Inbox/Kosong Juga.meta` untuk folder bersarang. Nama file tanpa prefix id tetap diterima. Dengan `metadata` `vt` 5, folder dibuat dengan `view=message`; tanpanya, folder tetap dibuat tapi `view` kosong. Converter cukup menulis meta folder untuk folder yang tidak punya pesan.

### Tag (untuk Categories Outlook, kalau nanti masuk lingkup)

Tanpa entri tag, `TagNames` hanya membuat tag implisit. Tag itu menempel di pesan, tapi tidak muncul di daftar tag. Supaya terlihat, tulis entri `Tags/<nama>.meta` dengan `type: 3`, `folder_id: 8`, `Path: "/Tags/<nama>"`, dan `metadata: "d1:ci<warna>e3:lst4:true1:vi10ee"`. Ini sudah diuji dan berhasil.

### Pemetaan dari PST (usulan; parser dan properti dikonfirmasi di ADR 0001 / APIN-454)

| Zimbra | Properti PST |
|---|---|
| `date` + `mtime` | `PR_MESSAGE_DELIVERY_TIME` → cadangan `PR_CLIENT_SUBMIT_TIME` → header `Date` → waktu konversi |
| `u` | `PR_MESSAGE_FLAGS` tanpa `MSGFLAG_READ` (0x1) |
| `d` (bit 64) | `MSGFLAG_UNSENT` (0x8) |
| `s` (bit 1) | `MSGFLAG_FROMME` (0x20), atau pesan di folder Sent |
| `f` (bit 32) | `PR_FLAG_STATUS` = 2 |
| `r` (bit 4) / `w` (bit 8) | `PR_LAST_VERB_EXECUTED` 102/103 → `r`, 104 → `w` |
| `a` (bit 2) | Ada lampiran (server juga menghitung ulang) |
| `TagNames` | `PR_KEYWORDS` (Categories), di luar v1 kecuali diputuskan lain |

## 4. Aturan path untuk converter

1. **Format tar:** GNU, yaitu ustar dengan `././@LongLink` untuk nama lebih dari 100 byte dan nama UTF-8 mentah. **Jangan pernah menulis header PAX (`x`/`g`).** Untuk crate `tar`: `Header::new_gnu()` + `Builder::append_data` (menulis GNU long name). Pastikan di tes integrasi bahwa tidak ada entri bertipe `x`.
2. **Folder akar PST** ("Top of Personal Folders" / IPM subtree) tidak ditulis sebagai folder. Turunan langsungnya menjadi level atas di TGZ.
3. **Folder khusus level atas.** Petakan dengan entry ID store kalau parser menyediakannya, karena nama folder dilokalisasi Outlook (misalnya "Kotak Masuk"). Kalau tidak tersedia, pakai nama Inggris (tidak peka huruf besar/kecil):

   | PST | Path TGZ |
   |---|---|
   | Inbox | `Inbox` |
   | Sent Items | `Sent` |
   | Deleted Items | `Trash` |
   | Drafts | `Drafts` |
   | Junk E-mail / Junk Email | `Junk` |
   | Outbox | `Outbox` (folder biasa; atau dilewati kalau kosong) |

   Subfolder di dalamnya ikut pindah, misalnya `Sent Items/Proyek` → `Sent/Proyek`. Folder non-email (Calendar, Contacts, Tasks, Notes, Journal) tidak ditulis di v1.
4. **Sanitasi per segmen nama:**
   - ganti `/`, `:`, `"`, dan karakter kontrol (U+0000–U+001F, U+007F) dengan `_`;
   - trim spasi, lalu buang titik di akhir; segmen kosong menjadi `_`;
   - batasi panjang segmen 128 karakter (140 karakter sudah terbukti diterima);
   - karakter lain, termasuk non-ASCII, dibiarkan.

   Catatan: trim spasi/titik adalah langkah aman yang belum diuji dalam bentuk mentahnya.
5. **Tabrakan nama setelah sanitasi atau pemetaan.** Contoh: `A/B` dan `A_B`, atau `Inbox` dan `inbox`, yang di Zimbra tidak peka huruf besar/kecil. Kalau dibiarkan, isinya tergabung ke satu folder. Usulan: beri sufiks ` (2)`, kecuali untuk folder sistem (`Sent Items` + folder `Sent` buatan pengguna tetap digabung ke Sent). Catat tabrakan di log job.
6. **Nama file pesan:** `<path folder>/<nomor urut 10 digit>.eml`. Subjek tidak ditulis di nama file, supaya tidak perlu sanitasi atau aturan panjang.
7. `mtime` setiap entri pesan = tanggal terima (lihat §3). Jangan pernah 0.
8. **Untuk dedupe:** isi `.eml` harus deterministik antar-run (boundary MIME dan `Message-ID` hasil sintesis tidak acak), supaya digest konversi ulang sama dan `resolve=skip` mengenalinya.
9. Server tidak melaporkan item yang dibuang atau arsip yang berhenti di tengah jalan. Jumlah per folder di log job adalah satu-satunya pembanding; Tester mencocokkannya dengan Zimbra (gate 5).

## 5. Rekomendasi

**Converter ikut membuat `.meta` minimum (§3) sebagai default, dan menyediakan mode `--no-meta` (hanya `.eml`) sebagai cadangan.**

| Pilihan | Konsekuensi bagi pengguna |
|---|---|
| Hanya `.eml` | Aman terhadap perubahan format internal Zimbra (formatnya sama dengan ekspor `meta=0` resmi). Tapi: **semua email tampil sudah dibaca**, tanda follow-up/replied hilang, draf tidak bisa dilanjutkan, folder kosong hilang, dan **import ulang (misalnya setelah gagal di tengah) menggandakan semua email**. |
| `.eml` + `.meta` minimum | Status dibaca, flag, draf, sent, replied/forwarded, dan folder kosong terbawa. Import ulang dengan `resolve=skip` tidak menggandakan email. Risikonya: `.meta` adalah format internal tanpa dokumentasi resmi, baru terbukti di Zimbra 10.1.21; kesalahan satu `.meta` menghentikan sisa import tanpa pesan error. Mitigasinya: tes integrasi per entri (field wajib, `id: 0`, digest dihitung dari byte yang benar-benar ditulis), gate 5 di Zimbra uji, dan mode `--no-meta` untuk Zimbra versi lain. |

Biaya implementasi `.meta`: satu SHA-256 per pesan (streaming, tidak menambah RAM) dan satu JSON kecil per pesan. `.eml` harus sudah selesai disusun sebelum entri `.meta` ditulis, karena `size` dan digest ada di `.meta` yang mendahului `.eml`. Ini sudah sejalan dengan header tar yang memang butuh `size` di depan.

## 6. Unknown

- Kompatibilitas `.meta` `Ver: 10` dengan Zimbra 8.8.15 / 9.0. Hanya 10.1.21 yang diuji.
- Import lewat UI web Zimbra (Preferences → Import/Export) diasumsikan memakai endpoint REST yang sama. Belum diuji langsung.
- Perilaku arsip besar (ratusan MB/GB): timeout HTTP, batas upload, durasi. Belum diuji; masuk verifikasi parent (Bagian 4).
- Dedupe tanpa `.meta` sekali menghasilkan 40, bukan 42, kemungkinan karena cache dedupe `Message-ID` server. Tidak bisa diandalkan.
- Kuota akun uji tercatat 130 byte setelah dikosongkan, padahal tidak ada item (termasuk dumpster). Kemungkinan sisa akuntansi kuota.

## Keputusan

Diputuskan Tech Lead pada 2026-12-17 WIB. Owner menyerahkan keputusan ini ke Tech Lead dan menyetujuinya di thread APIN-455.

- **Default:** `convert` menulis `.eml` disertai `.meta` minimum sesuai §3, yaitu `.meta` pesan, plus `.meta` folder untuk folder yang tidak berisi pesan. Tag/Categories belum ditulis di v1.
- **Cadangan:** flag CLI `--no-meta` menulis `.eml` saja, dengan aturan path §4 yang sama. Mode ini untuk Zimbra versi lain yang `.meta`-nya ternyata ditolak.
- **Trade-off:** status dibaca, flag, draf, dan folder kosong ikut terbawa, dan import ulang aman. Harganya: bergantung pada format internal Zimbra yang tidak terdokumentasi (baru terbukti di 10.1.21), dan satu `.meta` yang salah menghentikan sisa import tanpa error.
- **Ditolak:** default hanya `.eml`, karena semua email akan tampil sudah dibaca, flag dan draf hilang, dan import ulang menggandakan semua email.
- **Syarat implementasi**, diperiksa lewat tes integrasi di PR fondasi:
  - `id` selalu 0;
  - `blob_digest` dan `size` dihitung dari byte `.eml` yang benar-benar ditulis;
  - `flags` dan `FlagStr` konsisten (`d`/`s` lewat bit);
  - `date` sama dengan `mtime`;
  - `Path` sama dengan path tar;
  - `.eml` deterministik antar-run;
  - arsip berformat GNU tanpa entri PAX (`x`/`g`);
  - nama non-ASCII dan path lebih dari 100 byte tetap utuh saat dibaca balik.
