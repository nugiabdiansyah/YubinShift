# ADR 0001: Parser PST dan aturan pemetaan MAPI → MIME

- Status: diterima (owner, APIN-454, 2026-12-17)
- Tanggal: 2026-12-11
- Sumber: spike APIN-454 (bagian 1 dari APIN-453)

## Konteks

`yubin-core` harus membaca PST Outlook (ANSI dan Unicode, hingga puluhan GB) secara streaming per item, lalu menyusun `.eml` (MIME) yang benar untuk diarsipkan ke TGZ Zimbra. Semua dependency wajib berlisensi kompatibel MIT; GPL/LGPL/AGPL tidak boleh di-link.

## Kandidat

| Crate | Versi | Lisensi | Catatan |
|---|---|---|---|
| `outlook-pst` (Microsoft) | 1.2.0 (rilis 2026-03-17) | MIT | Reader saja ("read-only by design"). Rilis terakhir Maret 2026; perbaikan deadlock `root_hierarchy_table` sudah di `main` (Mei 2026) tapi belum dirilis; PR perbaikan pihak luar (#78–#95, Nov 2026) belum di-merge. |
| `pstsmith` | 0.1.0 (2026-11-06) | MIT | Hard fork `outlook-pst` → `outlook-pst-rw` → `pstsmith`. API reader sama, plus perbaikan PST dunia nyata dan writer Unicode PST. Satu maintainer, 6 star. Dipakai dengan `default-features = false` (tanpa modul konversi mail): dependency hanya `byteorder`, `thiserror`, `tracing`. |
| `outlook-pst-rw` | 1.2.14 | MIT | Pendahulu `pstsmith` (writer). Tidak diukur terpisah karena `pstsmith` sudah memuat seluruh commit-nya. |
| `outlook-pst-fixed`, `outlook-pst-ost`, `pst-markdown` | – | MIT / MIT OR Apache-2.0 | Fork kecil atau keluaran Markdown; tidak diukur. |
| `libpff`, `pst-rs` | – | LGPL / AGPL-3.0 | Hanya pembanding; tidak di-link dan kodenya tidak dibaca. |

Crate pendukung yang diuji: `compressed-rtf` 1.0.1 (MIT, Microsoft), `encoding_rs` 0.8 ((Apache-2.0 OR MIT) AND BSD-3-Clause), `codepage` 0.1.3 (Apache-2.0 OR MIT), `mail-builder` 2.0.1 (Apache-2.0 OR MIT; menarik `gethostname`, Apache-2.0), `mail-parser` 1.0.4 (Apache-2.0 OR MIT, hanya untuk tes). Tidak ditemukan crate MIT/Apache untuk de-enkapsulasi HTML dari RTF (MS-OXRTFEX); `rtf-to-html` (MIT OR Apache-2.0) mengubah RTF umum ke HTML, bukan de-enkapsulasi.

## Cara mengukur

Harness scratch (tidak di-push) di aespa, container `nix`, shell `rust` (rustc 1.99.1), membuka PST secara read-only (`read_from(BufReader<File>)`), menelusuri semua folder di IPM subtree, membuka setiap pesan, penerima, lampiran, dan pesan tersemat, menyusun `.eml` per pesan dengan `mail-builder`, lalu mem-parse ulang dengan `mail-parser` untuk memeriksa jumlah part lampiran. Kode yang sama dikompilasi terhadap kedua parser. Memori diukur dengan GNU `time -v` (Maximum resident set size).

Set uji:
- fixture sintetis dibuat lewat writer `pstsmith`: 9 folder (termasuk subfolder, nama non-ASCII, nama berisi `/`), 13 email + 1 kontak, plain/HTML/RTF-berisi-HTML/RTF asli, lampiran biasa, lampiran 0 byte, lampiran inline `cid:`, pesan tersemat yang punya lampiran sendiri, `PR_TRANSPORT_MESSAGE_HEADERS`, draf tanpa pengirim;
- varian enkripsi high: fixture dan `aspose-Outlook.pst` di-transcode dari permute ke cyclic oleh skrip scratch (blok data dienkode ulang, CRC blok dan header dihitung ulang);
- 15 PST publik: `Aspose.Email-for-Java` dan `Aspose.Email-for-.NET` (repo berlisensi MIT), `java-libpst` (`dist-list.pst`, `passworded.pst`), `pst-extractor` (`enron.pst`), `microsoft/outlook-pst-rs` (`Empty.pst`). Hanya dipakai lokal untuk pengukuran, tidak masuk repo;
- 3 sampel asli owner (S1 mail, S2 kalender, S3 kontak; total 6,9 MB). Hanya angka yang dilaporkan;
- PST sintetis besar dari writer `pstsmith`: 1,14 GB, 2,37 GB, 2,38 GB (dengan satu lampiran 150 MiB), 4,71 GB. Semua sudah dihapus setelah diukur.

## Hasil ukur

### Format dan enkripsi

| Butir | `outlook-pst` 1.2.0 | `pstsmith` 0.1.0 | Bukti |
|---|---|---|---|
| Unicode PST | ya | ya | semua sampel Unicode (wVer 23) |
| ANSI PST | kode ada (`AnsiPstFile`), **tidak teruji** | kode ada, **tidak teruji** | tidak ditemukan sampel ANSI publik; lihat Unknown |
| Enkripsi compressible (permute) | ya | ya | semua 18 sampel publik/asli memakai permute |
| Enkripsi high (cyclic) | ya | ya | fixture-cyclic 14/14 item, aspose-Outlook-cyclic 16/16 item dan 34/34 lampiran, identik dengan versi permute |
| PST berpassword | terbaca tanpa password | terbaca tanpa password | `PR_PST_PASSWORD` (0x67FF) ≠ 0 pada 2 sampel publik **dan ketiga sampel asli owner**; password PST hanya CRC di store, data tidak dienkripsi dengannya |

### Keterbacaan per file (item = baris contents table)

| File | Ukuran (B) | Item | `outlook-pst` terbaca | `pstsmith` terbaca | Lampiran / tersemat (`pstsmith`) | `.eml` lolos parse ulang (`pstsmith`) |
|---|---|---|---|---|---|---|
| fixture sintetis | 525.312 | 14 | 14 (lampiran tersemat dilewati karena deadlock; 1 lampiran 0 byte gagal) | 14 | 5 / 1 | 13 + 1 selisih hitung oracle (lampiran bertingkat) |
| fixture sintetis cyclic | 525.312 | 14 | sama dengan di atas | 14 | 5 / 1 | idem |
| aspose-Outlook (permute dan cyclic) | 3.318.784 | 16 | 16 (4 tersemat dilewati) | 16 | 34 / 4 | 16 |
| aspose-Sub | 9.159.680 | 148 | 148 (36 tersemat dilewati) | 148 | 154 / 36 | 148 |
| aspose-destination | 18.809.856 | 157 | 157 (24 tersemat dilewati) | 157 | 220 / 24 | 157 |
| aspose-test | 9.413.632 | 193 | 193 (48 tersemat dilewati) | 193 | 196 / 48 | 193 |
| aspose-source / asposenet-smtp-Outlook | 14,2 MB / 16,3 MB | 60 / 60 | 60 / 60 | 60 / 60 | 120 / 0 masing-masing | 60 / 60 |
| asposenet-Outlook_1 | 1.287.168 | 16 | 16 (4 tersemat dilewati) | 16 | 34 / 4 | 16 |
| aspose-passwordprotectedPST | 525.312 | 18 | 18 (5 tersemat dilewati) | 18 | 17 / 5 | 18 (13 RTF memicu panic di `compressed-rtf`, ditangkap) |
| aspose-sample / aspose-search | 271.360 / 779.264 | 1 / 1 | 1 / 1 | 1 / 1 | 0 | 1 / 1 (RTF panic ditangkap) |
| aspose-PersonalStorage / aspose-SampleContacts | 271.360 | 6 / 6 | **0** (`MessageSubNodeTreeNotFound`) | 6 / 6 | 0 | 6 / 6 |
| jlibpst-dist-list / jlibpst-passworded | 271.360 | 3 / 2 | 2 / 1 (`MessageSubNodeTreeNotFound`) | 3 / 2 | 2 / 2 | 3 / 2 |
| pstx-enron | 13.984.768 | 71 | **0** (`InvalidHeapPageFreeCount`) | 71 | 70 / 0 | 71 |
| asposenet-Test_part0 (PST potongan buatan Aspose) | 5.096.448 | 99 | **0** (`InvalidTableColumnSize 8`) | **0** (98× `InvalidTableColumnSize 8`, 1× `InvalidPropertyType 0`) | – | – |
| ms-Empty | 271.360 | 0 | 0 | 0 | – | – |
| **S1 asli (mail)** | 4.334.592 | 30 | 30 | 30 | 42 / 0 | 30 |
| **S2 asli (kalender)** | 2.302.976 | 98 | **1** (97× `MessageSubNodeTreeNotFound`) | 98 | 0 | 98 |
| **S3 asli (kontak)** | 271.360 | 1 | 1 | 1 | 0 | 1 |

Total sampel publik + asli (tanpa Test_part0 dan fixture): `pstsmith` 887/887 item terbaca, 0 gagal; `outlook-pst` 705/887 terbaca, ditambah 123 lampiran tersemat yang harus dilewati agar tidak deadlock.

### Cacat yang ditemukan

| Cacat | `outlook-pst` 1.2.0 | `pstsmith` 0.1.0 |
|---|---|---|
| Deadlock (mutex reader dikunci dua kali, proses menggantung 0% CPU) saat membuka lampiran pesan tersemat (`afEmbeddedMessage`): `read_embedded` dipanggil di dalam scope lock pada `AttachmentInner::read`. Masih ada di `main` upstream. | **ya**, terkonfirmasi (timeout) | tidak; diperbaiki |
| Deadlock pada `Store::root_hierarchy_table()` | **ya** (sudah diperbaiki di `main`, belum dirilis) | tidak |
| Pesan tanpa sub-node tree (dibuat Outlook) gagal dibuka | **ya** (S2 asli: 97 dari 98) | tidak |
| `cFree` heap yang basi (PST Enron) | **ya** (71/71 gagal) | tidak |
| Lampiran 0 byte (HNID 0) gagal | **ya** (`InvalidMessageObjectData Null`) | tidak |
| Lampiran dari pesan tersemat bisa dibuka | tidak: `AttachmentData::Message` berupa `Rc<dyn Message>`, sedangkan `UnicodeAttachment::read` butuh `Rc<UnicodeMessage>` | ya untuk Unicode (`UnicodeAttachment::attached_message()`); **tidak untuk ANSI** (accessor tidak ada) |
| `NamedPropertyMapProperties::lookup_guid` salah offset (+3) lalu **panic** slice out of range | ya | ya (sama); pakai `stream_guid()` |
| `compressed_rtf::decompress_rtf` **panic** pada RTF tipe `MELA` (tidak terkompresi) bila `RawSize` tidak cocok dengan panjang data, dan bila data < 16 byte | crate terpisah, berlaku untuk keduanya | idem |
| Batas memori cache halaman B-tree saat membaca | tidak dibatasi | tidak dibatasi (writer dibatasi 1.024 halaman, reader tidak) |

### File besar, memori, kecepatan (`pstsmith`; `outlook-pst` setara bila tersemat dilewati)

Streaming per item: ya. Hanya header, root B-tree, satu contents table folder, dan satu item yang dimuat; isi PST tidak dimuat utuh.

| PST sintetis | Item | Lampiran | Puncak RSS | Waktu | Kecepatan |
|---|---|---|---|---|---|
| 1,14 GB | 7.600 | 1.900 | 15 MB | 15,2 s (baca pertama setelah ditulis) | 71 MB/s, 499 item/s |
| 2,37 GB, tanpa MIME | 15.800 | 3.950 | 21 MB | 7,4 s (cache hangat) | 304 MB/s, 2.126 item/s |
| 2,37 GB, dengan MIME + parse ulang | 15.800 | 3.950 | 22 MB | 8,6 s | 263 MB/s, 1.841 item/s |
| 2,38 GB, ada 1 lampiran 150 MiB | 14.801 | 3.701 | **466 MB** | 9,0 s | 253 MB/s, 1.652 item/s |
| 4,71 GB | 31.400 | 7.850 | 35 MB | 64,8 s (baca pertama) | 69 MB/s, 485 item/s |

Kesimpulan ukur:
- Memori dasar sekitar 9 MB, lalu tumbuh ~5 MB per GB PST karena cache halaman B-tree tidak dibatasi. Ekstrapolasi PST 50 GB: sekitar 270 MB.
- Memori per item ≈ 2× lampiran terbesar di dalam library (nilai `0x3701` disimpan di properti lalu di-`clone` ke `AttachmentData`), ditambah salinan yang dibuat pemanggil. Lampiran 150 MiB → puncak 466 MB di harness yang menyalin sekali lagi dan membangun `.eml` di memori.
- Kecepatan 70 MB/s (baca pertama dari disk aespa) sampai 300 MB/s (cache hangat). Kecepatan disk dingin di Windows belum diukur.
- Writer `pstsmith` membuat PST 2,37 GB dalam 33 s dengan puncak RSS 9 MB (lampiran di-stream).

### Body, header, lampiran (sampel publik + asli, `pstsmith`)

Dari 887 item yang terbaca (758 publik + 129 asli):
- Body: 633 punya `PR_HTML` (0x1013); 85 hanya plain; 158 punya RTF tanpa HTML (96 `\fromtext` dari S2, 48 RTF asli, 4 `\fromhtml1`, 10 gagal didekompresi); 11 tanpa body sama sekali.
- `PR_RTF_COMPRESSED` (0x1009): 150 berhasil didekompresi (148 pesan + 2 pesan tersemat); 15 memicu panic `compressed-rtf` (10 + 5 tersemat, semuanya tipe `MELA`), ditangkap `catch_unwind`. RTF berisi HTML (`\fromhtml1`): 5/5 berhasil di-de-enkapsulasi oleh prototipe MS-OXRTFEX (4 publik + fixture). RTF asli tanpa `PR_BODY`: 0 kasus.
- `PR_TRANSPORT_MESSAGE_HEADERS` (0x007D): 552/758 publik, 30/30 S1; tidak ada di S2 (kalender) dan draf.
- Subjek: **semua** `PR_SUBJECT` diawali penanda prefiks `U+0001` + satu karakter panjang prefiks (887/887); harus dibuang.
- Pengirim: SMTP 767; EX (Exchange) 102, dan 96 di antaranya punya `PR_SENDER_SMTP_ADDRESS` (0x5D01); tanpa pengirim 13.
- Tanggal: `PR_CLIENT_SUBMIT_TIME` (0x0039) tidak ada pada 72 item publik (pakai `PR_MESSAGE_DELIVERY_TIME`); 12 item tanpa tanggal apa pun.
- Penerima: 786 baris; 784 ber-`PR_ADDRTYPE` SMTP (hanya 30 yang punya `PR_SMTP_ADDRESS` 0x39FE, sisanya memakai `PR_EMAIL_ADDRESS` 0x3003), 1 EX, 1 tidak dikenal; 4 tanpa alamat SMTP yang bisa dipakai.
- Lampiran: 1.009 (967 publik + 42 S1). Metode `afByValue` 886, `afEmbeddedMessage` 123; tidak ada by-reference atau `afStorage`. S1: 42 lampiran, semua punya `PR_ATTACH_CONTENT_ID`, tetapi hanya 28 yang `PR_ATTACHMENT_HIDDEN`; jadi Content-ID saja tidak menandakan inline.
- Prototipe MIME (aturan di bawah) menghasilkan `.eml` yang bisa di-parse ulang untuk 887/887 item, dengan jumlah part lampiran yang cocok (satu selisih di fixture berasal dari oracle yang ikut menghitung lampiran di dalam pesan tersemat).

### Kontak (bahan tahap berikutnya)

Terbaca dari S3 asli dan fixture (ID properti saja):
- Tagged: `0x3001` DisplayName, `0x3A06` GivenName, `0x3A11` Surname, `0x3A44` MiddleName, `0x3A45` DisplayNamePrefix, `0x3A05` Generation, `0x3A16` CompanyName, `0x3A17` Title, `0x3A18` DepartmentName, `0x3A08` BusinessPhone, `0x3A1C` MobilePhone (fixture), `0x3A26/0x3A27/0x3A28` Country/Locality/StateOrProvince, `0x3A0A`, `0x3A0B`, `0x3A0C`, `0x3A0D`, `0x3A00`, `0x1000` catatan (body), `0x1009` RTF.
- Named (PSETID_Address `{00062004-…}`): LID `0x8005` FileUnder, `0x8080/0x8082/0x8083` Email1 DisplayName/AddrType/Address (fixture; S3 tidak punya email), `0x8006`, `0x800E`, `0x8010`, `0x8023`, `0x8025`, `0x8026`, `0x8029`, `0x8062`, `0x8063`, `0x80B2–0x80B4`, `0x80C2–0x80C4`, `0x80D2–0x80D4`, `0x80DD`; PSETID_Common `{00062008-…}`: `0x8501`, `0x8503`, `0x8506`, `0x850E`, `0x8510`, `0x8518`, `0x8552`, `0x8554`, `0x8580`, `0x8581`, `0x85BF`.
- Named property harus di-resolve lewat `stream_entry()` + `stream_guid()` (jangan `lookup_guid`, lihat Cacat).

### Menulis PST untuk fixture

- `outlook-pst`: **tidak bisa** menulis PST (hanya pemulihan AMap).
- `pstsmith`: bisa membuat dan menambah PST Unicode (tanpa enkripsi atau permute), termasuk folder bertingkat, penerima To/CC/BCC, plain + HTML, lampiran (streaming), pesan tersemat bertingkat, properti tagged/named bebas (misalnya `PR_RTF_COMPRESSED`, header transport). Tidak bisa ANSI dan tidak bisa cyclic. Fixture 525 KB di atas dibuat dalam < 1 s.

## Keputusan

**Proceed** dengan `pstsmith = { version = "=0.1.0", default-features = false }` sebagai parser PST di `yubin-core`, dan `pstsmith` yang sama sebagai dev-dependency untuk membuat fixture lewat kode.

- Trade-off: `pstsmith` membaca 887/887 item sampel nyata dan tidak deadlock, sementara `outlook-pst` 1.2.0 menggantung pada setiap lampiran pesan tersemat dan gagal pada 182 item. Harganya: bergantung pada fork satu maintainer yang baru berumur satu bulan.
- Alternatif ditolak (satu baris): `outlook-pst` 1.2.0 dari Microsoft, karena deadlock lampiran tersemat yang belum diperbaiki di upstream dan gagal membaca PST nyata (S2 97/98, Enron 71/71), tanpa rilis sejak Maret 2026.

Syarat yang wajib dipenuhi Back-End:
1. Pin versi persis (`=0.1.0`) dan bungkus parser di belakang modul adapter internal (`yubin-core::pst`) supaya bisa diganti ke `outlook-pst` upstream atau fork milik owner bila `pstsmith` berhenti dipelihara. Lisensi MIT mengizinkan fork.
2. Buka PST read-only: `UnicodePstFile::read_from(Box::new(BufReader::new(File::open(p)?)))` / `AnsiPstFile::read_from(...)` setelah membaca `wVer` di header (≥ 23 Unicode, 14/15 ANSI). Jangan pakai `open()`/`open_store()`, karena keduanya juga membuka handle tulis.
3. Setiap item (pesan, lampiran, pesan tersemat) diproses di dalam `std::panic::catch_unwind`; profil release tetap `panic = "unwind"`. Panic dicatat di log sebagai item gagal, dan job lanjut. Setelah panic, `PstReader` dibuka ulang karena lock internal parser bisa ter-poison.
4. Jangan panggil `compressed_rtf::decompress_rtf` tanpa validasi: data harus ≥ 16 byte, dan `CompSize + 4 == len`; untuk tipe `MELA` ambil `data[16..min(16 + RawSize, len)]` sendiri. Tetap di dalam `catch_unwind`.
5. Named property di-resolve lewat `stream_entry()` + `stream_guid()`, bukan `lookup_guid`.
6. Tipe library memakai `Rc` (bukan `Send`): satu job konversi berjalan di satu thread pekerja yang membuka PST sendiri. Progress dan cancel lewat channel/`AtomicBool` yang dicek di antara item.
7. Lampiran ditulis dari `&[u8]` yang dipinjam langsung ke encoder base64 → tar, tanpa salinan tambahan dan tanpa membangun seluruh `.eml` di memori bila bisa.
8. Item kelas di luar lingkup v1 (`IPM.Appointment*`, `IPM.Contact*`, `IPM.DistList*`, `IPM.Task*`, `IPM.StickyNote*`, `IPM.Activity*`) dilewati dan dihitung di log sebagai "dilewati (di luar lingkup)". Email = `IPM.Note*`, `IPM.Schedule.Meeting*`, `REPORT.IPM.Note*`, `IPM.Post*`; kelas tidak dikenal diperlakukan sebagai email.

## Aturan pemetaan MAPI → MIME (wajib diikuti Back-End)

Notasi: `PR_X (0xNNNN)`; "→" berarti fallback berurutan.

### Teks dan charset

- PST Unicode: string `PtypString` (UTF-16LE) → UTF-8, buang NUL di akhir.
- PST ANSI / `PtypString8`: decode dengan `PR_MESSAGE_CODEPAGE (0x3FFD)` → `PR_INTERNET_CPID (0x3FDE)` → windows-1252, lewat `codepage::to_encoding` + `encoding_rs`.
- `PR_SUBJECT (0x0037)`: jika karakter pertama `U+0001`, buang dua karakter pertama (penanda + panjang prefiks). `PR_NORMALIZED_SUBJECT (0x0E1D)` tidak dipakai untuk header.

### Header

1. Jika `PR_TRANSPORT_MESSAGE_HEADERS (0x007D)` ada dan tidak kosong:
   - pakai blok header itu sebagai basis, apa adanya (urutan, `Received`, `X-*`, folding);
   - buang `Content-Type`, `Content-Transfer-Encoding`, `Content-Disposition`, `Content-ID`, `MIME-Version`, karena body disusun ulang; tulis ulang `MIME-Version: 1.0` dan `Content-Type` milik struktur baru;
   - jika ada baris non-ASCII (sudah di-decode Outlook), encode ulang nilainya dengan RFC 2047 (UTF-8, B);
   - jika penerima `MAPI_BCC` ada di tabel penerima dan header `Bcc` belum ada, tambahkan `Bcc`.
2. Jika tidak ada, bangun dari properti MAPI:

| Header | Sumber |
|---|---|
| `From` | nama `PR_SENT_REPRESENTING_NAME (0x0042)`; alamat `PR_SENT_REPRESENTING_SMTP_ADDRESS (0x5D02)` → `PR_SENT_REPRESENTING_EMAIL_ADDRESS (0x0065)` bila `PR_SENT_REPRESENTING_ADDRTYPE (0x0064)` = `SMTP` → `PR_SENDER_SMTP_ADDRESS (0x5D01)` → `PR_SENDER_EMAIL_ADDRESS (0x0C1F)` bila `PR_SENDER_ADDRTYPE (0x0C1E)` = `SMTP`. Alamat `EX` (DN X.500) tidak pernah ditulis sebagai alamat. Tanpa alamat SMTP: `"Nama" <unknown@yubinshift.invalid>` dan peringatan di log. Tanpa pengirim sama sekali (draf): header `From` dihilangkan. |
| `Sender` | hanya bila pengirim (`0x0C1A`/`0x5D01`) berbeda dari sent-representing. |
| `To` / `Cc` / `Bcc` | tabel penerima, `PR_RECIPIENT_TYPE (0x0C15)` = 1 / 2 / 3; nama `PR_DISPLAY_NAME (0x3001)`; alamat `PR_SMTP_ADDRESS (0x39FE)` → `PR_EMAIL_ADDRESS (0x3003)` bila `PR_ADDRTYPE (0x3002)` = `SMTP` → nama saja dengan `unknown@yubinshift.invalid` + log. Tanpa tabel penerima: nama dari `PR_DISPLAY_TO/CC/BCC (0x0E04/0x0E03/0x0E02)` tanpa alamat tidak ditulis; catat di log. |
| `Date` | `PR_CLIENT_SUBMIT_TIME (0x0039)` → `PR_MESSAGE_DELIVERY_TIME (0x0E06)` → `PR_CREATION_TIME (0x3007)`; FILETIME UTC → RFC 5322 dengan zona `+0000`. Selalu ditulis eksplisit, karena `mail-builder` mengisi `Date::now()` bila kosong. |
| `Subject` | `PR_SUBJECT` setelah prefiks dibuang; RFC 2047 bila non-ASCII (otomatis oleh `mail-builder`). |
| `Message-ID` | `PR_INTERNET_MESSAGE_ID (0x1035)` → `<yubin-{hex SHA-1 dari PR_SEARCH_KEY (0x300B), atau dari path folder + NID bila tidak ada}@yubinshift.invalid>`. Selalu ditulis eksplisit: tanpa itu `mail-builder` membuat ID dari hostname komputer pengguna (bocor data) dan berbeda setiap konversi (merusak deduplikasi impor ulang). |
| `In-Reply-To` | `PR_IN_REPLY_TO_ID (0x1042)` |
| `References` | `PR_INTERNET_REFERENCES (0x1039)` |
| `Importance` / `X-Priority` | `PR_IMPORTANCE (0x0017)`: 0 → `low` / `5`, 2 → `high` / `1`; 1 tidak ditulis. |
| `MIME-Version` | `1.0` |

Status baca (`PR_MESSAGE_FLAGS (0x0E07)` & `MSGFLAG_READ` 0x1), draf (`MSGFLAG_UNSENT` 0x8), dan flag (`PR_FLAG_STATUS (0x1090)` = 2) tidak masuk header `.eml`; penyalurannya mengikuti keputusan `.meta` di `docs/zimbra-tgz-format.md` (APIN-455).

### Body

- `text/plain`: `PR_BODY (0x1000)`, selalu disertakan bila ada; charset UTF-8.
- `text/html`: `PR_HTML (0x1013)` apa adanya (byte), dengan `charset` = nama codepage dari `PR_INTERNET_CPID (0x3FDE)` (UTF-8 bila tidak ada), tanpa transcoding, supaya `<meta charset>` di dalam HTML tetap konsisten.
- Bila `PR_HTML` tidak ada dan `PR_RTF_COMPRESSED (0x1009)` mengandung `\fromhtml1` di header RTF: de-enkapsulasi HTML sesuai MS-OXRTFEX (diimplementasikan sendiri di core, ±150 baris; prototipe spike lolos 5/5):
  - keluarkan isi grup `{\*\htmltag…}`;
  - teks di luar tag dikeluarkan hanya bila tidak dalam `\htmlrtf` (toggle `\htmlrtf` / `\htmlrtf0`, berlaku per grup);
  - lewati `\fonttbl`, `\colortbl`, `\stylesheet`, `\*\mhtmltag`, dan destinasi `\*` lain;
  - `\par`/`\line` → CRLF, `\tab` → TAB, `\'hh` → byte, `\uN` → `&#N;` (lewati `\ucN` karakter pengganti), `\{ \} \\` → literal;
  - charset hasil = `\ansicpgN` (fallback windows-1252).
- RTF `\fromtext` atau RTF asli: jangan disertakan sebagai body; pakai `PR_BODY`. Jika `PR_BODY` tidak ada (0 kasus terukur), ekstrak teks polos dari RTF dengan tokenizer yang sama (tanpa grup `htmltag`); jika gagal, lampirkan RTF sebagai `body.rtf` (`application/rtf`) dan catat di log.
- Tanpa body sama sekali: satu part `text/plain` kosong.
- Selalu pakai `PR_BODY`/`PR_HTML` sebagai sumber utama; `PR_RTF_IN_SYNC (0x0E1F)` dan `PR_NATIVE_BODY_INFO (0x1016)` hanya untuk log.

### Lampiran

- Data: `afByValue` (1) → `PR_ATTACH_DATA_BIN (0x3701)`. `afEmbeddedMessage` (5) → pesan disusun rekursif dengan aturan yang sama menjadi part `message/rfc822`, `Content-Disposition: attachment; filename="<PR_DISPLAY_NAME>.eml"`. Batas kedalaman 10; lebih dalam dicatat sebagai gagal. `afByReference` (2), `afByReferenceOnly` (4), dan `afByWebReference` (7) tidak membawa data: dilewati dan dicatat. `afStorage` (6): data OLE mentah dilampirkan sebagai `application/octet-stream` dan dicatat.
- Nama file: `PR_ATTACH_LONG_FILENAME (0x3707)` → `PR_ATTACH_FILENAME (0x3704)` → `PR_DISPLAY_NAME (0x3001)` → `attachment-<n>.bin`. Non-ASCII ditulis RFC 2231 (`filename*=UTF-8''…`), yang dilakukan `mail-builder`.
- `Content-Type`: `PR_ATTACH_MIME_TAG (0x370E)` → tebakan dari ekstensi → `application/octet-stream`. Transfer encoding base64.
- Inline: lampiran dijadikan part inline di `multipart/related` hanya bila **semua** terpenuhi: punya `PR_ATTACH_CONTENT_ID (0x3712)`, (`PR_ATTACHMENT_HIDDEN (0x7FFE)` = true **atau** `PR_ATTACH_FLAGS (0x3714)` & `ATT_MHTML_REF` 0x4), ada body HTML, dan HTML berisi `cid:<id>`. Selain itu menjadi lampiran biasa; `Content-ID` tetap ditulis bila ada.
- Lampiran 0 byte tetap ditulis (part kosong).

### Struktur MIME

```
multipart/mixed                 ← hanya bila ada lampiran biasa
├── multipart/related           ← hanya bila ada part inline
│   ├── multipart/alternative   ← hanya bila plain dan HTML sama-sama ada
│   │   ├── text/plain
│   │   └── text/html
│   └── image/… (inline, Content-ID)
├── application/… (attachment)
└── message/rfc822 (pesan tersemat)
```

Lapisan yang tidak diperlukan tidak dibuat: satu body saja → part tunggal; tidak ada lampiran → tanpa `multipart/mixed`. Struktur ini disusun dengan `MimePart` (`MessageBuilder::body`), bukan `MessageBuilder::inline`, karena `inline()` menaruh part inline di `multipart/mixed`, bukan di `multipart/related`.

### Log (tanpa isi email)

Per item gagal: path folder, indeks/NID item, kelas, jenis error (nama varian), tanpa subjek, alamat, atau body. Hitungan per folder: dibaca, ditulis, dilewati (di luar lingkup), gagal, panic, lampiran by-reference dilewati, alamat EX tanpa SMTP.

## Keputusan owner (2026-12-17)

- Parser: `pstsmith` `=0.1.0` (`default-features = false`) dengan syarat 1–8 di bagian Keputusan. Disetujui.
- Aturan pemetaan MAPI → MIME di atas. Disetujui.
- PST berpassword dikonversi tanpa meminta password, karena datanya tidak dienkripsi oleh password; log job mencatat bahwa PST tersebut berpassword. Disetujui.
- PST ANSI tetap tercatat sebagai unknown. Verifikasinya menunggu sampel ANSI sintetis dan tidak memblokir pekerjaan fondasi.

## Unknown

| Unknown | Alasan | Cara menutup |
|---|---|---|
| PST ANSI (Outlook 97–2002) | Tidak ada sampel publik ANSI dengan lisensi jelas; kedua library tidak bisa menulis ANSI. Kode `AnsiPstFile` ada di kedua crate tetapi belum dijalankan. Lampiran dari pesan tersemat di ANSI tidak bisa dibuka lewat `pstsmith` (tidak ada `AnsiAttachment::attached_message`). | Owner membuat satu PST ANSI berisi data sintetis (Outlook 2010: New Outlook Data File → "Outlook 97-2002 Data File"), atau Tester mencarinya. Jalankan harness yang sama. Jika gagal, patch di fork. |
| Enkripsi high buatan Outlook asli | Diuji lewat transcoding permute → cyclic (jalur decode library sama). | Opsional: PST "High encryption" dari Outlook 2003/2007. |
| `InvalidTableColumnSize 8` pada PST potongan Aspose (99/99 gagal di kedua parser) | Belum diketahui apakah PST buatan Outlook bisa memicunya. | Kegagalan per item sudah tertangani (job lanjut). Pantau di sampel nyata; patch di fork bila muncul. |
| Kecepatan disk dingin di Windows dan PST puluhan GB | aespa: 70 MB/s (baca pertama) sampai 300 MB/s (cache hangat); PST terbesar yang diuji 4,71 GB. | Ukur ulang di Windows saat issue UI; ekstrapolasi memori 50 GB ≈ 270 MB. Bila perlu, batasi cache halaman B-tree (LRU) di fork. |
| Lampiran sangat besar (ratusan MB sampai 2 GB) | Library memuat lampiran utuh dua kali; puncak ≈ 2× lampiran terbesar. | Jika dibutuhkan, baca data lampiran lewat `DataTree::reader` (API ndb publik) agar ter-stream; belum dicoba. |
| RTF asli tanpa `PR_BODY` | 0 kasus di 887 item. | Aturan fallback di atas; uji bila muncul. |
| Keberlanjutan `pstsmith` | Fork satu maintainer, dibuat November 2026. | Adapter + pin versi; fork ke akun owner bila tidak ada rilis perbaikan saat dibutuhkan. |

## Konsekuensi

- `yubin-core` mendapat dependency `pstsmith` (MIT), `compressed-rtf` (MIT), `encoding_rs`, `codepage`, `mail-builder` (Apache-2.0 OR MIT, menarik `gethostname` Apache-2.0); dev-dependency `mail-parser`. Tidak ada GPL/LGPL/AGPL. `cargo tree` + lisensi diperiksa QA di PR fondasi.
- De-enkapsulasi RTF → HTML dan validasi RTF ditulis sendiri di core, dengan unit test dari fixture.
- Fixture repo dibuat oleh kode tes memakai writer `pstsmith` (tanpa file biner PST di repo). Varian cyclic dibuat oleh helper tes kecil yang mengenkode ulang blok data (algoritma di MS-PST 5.2).
