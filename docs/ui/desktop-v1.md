# Alur dan layar aplikasi desktop v1

Status: usulan UI/UX untuk APIN-494 / APIN-495. Acuan langsung untuk issue UI Tauri (`apps/desktop`).

- API yang dirujuk: `main` @ `a693ac9` (`yubin-core`). Nama fungsi dan field ditulis persis seperti di kode.
- Mockup: `docs/ui/mockups/desktop-v1.html` (satu file, CSS dan JS kecil di dalamnya, tanpa sumber daya luar). Buka `desktop-v1.html#<layar>`; tambahkan `?theme=dark` atau `?theme=light` untuk memaksa tema. Tanpa parameter, tema mengikuti sistem.
- Screenshot 1024×700: `docs/ui/screens/<layar>-light.png` dan `<layar>-dark.png`.
- Semua data di mockup sintetis (`@example.invalid`). Bahasa UI v1: Inggris. Teks layar ditulis verbatim di §6 bersama key i18n-nya.

## 1. Prinsip yang mengikat

1. **Wizard lima langkah**: Files → Preview → Options → Convert → Results. Langkah yang sudah dilewati bisa dibuka lagi lewat stepper, kecuali saat konversi berjalan.
2. **UI hanya memanggil core lewat command Tauri.** Batch dijalankan lapisan Tauri: satu `convert_pst` per PST secara berurutan, juga untuk PST yang datang dari Folder Mode (keputusan Tech Lead 1). `convert_folder` tidak dipakai.
3. **Angka yang ditampilkan harus pasti.** Sebelum konversi hanya ada "hingga N item"; efek filter tanggal/subjek baru muncul di Results (`skipped_filter`). Tidak ada estimasi waktu selesai di v1.
4. **Daftar pesan di Preview tidak terfilter** dan layar mengatakannya.
5. **Body HTML dinetralkan di UI lalu ditampilkan di iframe sandbox** (§4.3.1): tanpa konten jarak jauh, tautan tanpa `href`, dengan banner "konten eksternal diblokir". Tidak ada tombol untuk memuatnya. Kriteria terimanya nol permintaan keluar (§4.3.2).
6. **Teks error core tidak pernah ditampilkan.** UI memetakan varian `yubin_core::Error` ke key i18n (§5.3).
7. **Offline penuh**: tidak ada akun, login, telemetri, atau pengecekan update. Satu-satunya yang disimpan lokal adalah folder tujuan terakhir (keputusan owner D7).

## 2. Diagram alur

```mermaid
flowchart TD
    A[Start: empty] -->|Add PST files| B[Native file dialog, multi-select .pst]
    A -->|Add a folder| C[Native folder dialog]
    C --> C1{find_psts}
    C1 -->|Err Open| A1[Start: folder unreadable]
    C1 -->|0 files| A2[Start: no PST in folder]
    C1 -->|1+ files| D
    B --> D[Files: list, each row opens + inspects]
    D -->|row Err Open/NotPst/Pst/Panicked| D1[Row: can't open, excluded]
    D -->|0 items in email folders| D2[Row: no email, excluded]
    D -->|Remove last row| A
    D -->|Next, at least 1 usable PST| E[Preview: tree + messages + message]
    E -->|switch PST| E
    E -->|Next| F[Options + filters + summary]
    F -->|Start, validation fails| F
    F -->|Start conversion| G[Converting: one convert_pst per PST]
    G -->|per-PST error except Write| G
    G -->|Write error| H2[Results: stopped]
    G -->|Cancel, confirmed: wait for current convert_pst, start no more| H3[Results: cancelled]
    G -->|Window close, confirmed| Q[Cancel, wait, quit app]
    G -->|all PSTs done| H[Results: finished / finished with problems]
    H --> I[Open destination folder / Open log / Import guide]
    H -->|Start over| A
    H2 -->|Start over| A
    H3 -->|Start over| A
```

## 3. Kerangka jendela

```
┌───────────────────────────────────────────────────────────────────────────┐
│ [■] YubinShift   ①Files ─ ②Preview ─ ③Options ─ ④Convert ─ ⑤Results       │ header 56px
├───────────────────────────────────────────────────────────────────────────┤
│                                                                           │
│  content (scrolls inside its own panes, never the whole window)           │
│                                                                           │
├───────────────────────────────────────────────────────────────────────────┤
│ status/helper text                                   [Back]  [Primary →]  │ footer 64px
└───────────────────────────────────────────────────────────────────────────┘
```

- **Ukuran jendela**: minimum 1024×700 (Tauri `minWidth`/`minHeight`), default 1280×800. Pada 1024×700 tinggi konten 580px. Tidak ada layout ponsel; yang berubah antar-ukuran hanya lebar panel (§4.3, §4.4).
- **Stepper**: `<nav aria-label="Steps">` berisi `<ol>`. Langkah aktif `aria-current="step"`; langkah selesai berupa tombol; langkah yang belum dicapai teks biasa (bukan tombol). Saat konversi berjalan semua langkah non-interaktif. Status langkah tidak hanya warna: nomor dalam lingkaran, langkah selesai bertanda ✓, langkah aktif bergaris bawah tebal.
- **Footer**: kiri teks status/bantuan (`aria-live="polite"`), kanan tombol Back (sekunder) dan tombol utama. Urutan fokus: header → konten → footer.
- **Fokus** selalu terlihat: ring 2px warna `--focus` dengan offset 2px pada semua elemen interaktif, di kedua tema. Tidak ada `outline: none` tanpa pengganti.
- **Pindah langkah**: fokus pindah ke `<h1>` langkah baru (`tabindex="-1"`).
- **Dialog**: modal dengan focus trap, `Esc` = tombol aman (tidak membatalkan apa pun), fokus awal di tombol aman, fokus kembali ke pemicu setelah ditutup.

## 4. Layar

Setiap layar punya mockup `#<id>` di `desktop-v1.html`.

### 4.1 Files: kosong (`#start`)

```
┌ YubinShift   ①Files ─ ②Preview ─ ③Options ─ ④Convert ─ ⑤Results ─────────┐
│                                                                          │
│   Convert Outlook PST files for Zimbra                                   │
│   Add the PST files you want to convert. You can preview them first.     │
│                                                                          │
│   ┌──────────────────────────────┐  ┌──────────────────────────────┐     │
│   │ [file]  Add PST files        │  │ [folder]  Add a folder       │     │
│   │ Pick one or more .pst files. │  │ Adds every .pst directly in  │     │
│   │                              │  │ the folder. Subfolders are   │     │
│   │                              │  │ not searched.                │     │
│   └──────────────────────────────┘  └──────────────────────────────┘     │
│                                                                          │
│   Everything runs on this computer. Nothing is uploaded.                 │
├──────────────────────────────────────────────────────────────────────────┤
│                                                              [Next] (off)│
└──────────────────────────────────────────────────────────────────────────┘
```

- Dua kartu adalah `<button>` besar. **Add PST files** membuka dialog file native, multi-select, filter `*.pst` (File Mode). **Add a folder** membuka dialog folder native (Folder Mode), lalu Tauri memanggil `find_psts(dir)`: hanya file `.pst` langsung di folder itu, tidak rekursif, terurut nama.
- Dialog dibatalkan: tidak ada perubahan, fokus kembali ke kartu.
- **Folder tanpa `.pst`** (`#start-no-pst`): `find_psts` mengembalikan daftar kosong. Banner error di atas kartu, fokus pindah ke banner:
  `No PST files in this folder` / `D:\Backup\Mail has no .pst files directly inside it. Subfolders are not searched.` + tombol `Choose another folder`.
- **Folder tidak bisa dibaca**: `find_psts` → `Error::Open` → banner `error.open` dengan tombol yang sama.
- Next nonaktif sampai ada minimal satu PST yang bisa dikonversi; teks footer menjelaskan alasannya (`start.footer.hint`).

### 4.2 Files: daftar PST (`#files`)

```
┌ ... ①Files ─ ②Preview ... ───────────────────────────────────────────────┐
│ Files to convert                          [+ Add PST files] [+ Add folder]│
│ 3 of 5 files can be converted.                                           │
│ ┌──────────────────────────────────────────────────────────────────────┐ │
│ │ File                         Format    Size     Email items  Notes   │ │
│ │ Arsip-2023.pst               Unicode   2.4 GB   18,204      🔒Pass…  [Preview][×]
│ │  D:\Backup\Mail                                                      │ │
│ │ Kantor-lama.pst              ANSI      812 MB   6,930       ⚠ Older… [Preview][×]
│ │ Proyek.pst                   Unicode   96 MB    1,204                [Preview][×]
│ │ Kalender.pst                 Unicode   3 MB     0           ⓘ No email to convert [×]
│ │ Rusak.pst                    —         1.1 GB   —           ⛔ Damaged, can't be read [×]
│ │ Besar.pst                    ⟳ Reading folders…                      [×]
│ └──────────────────────────────────────────────────────────────────────┘ │
├──────────────────────────────────────────────────────────────────────────┤
│ Files that can't be converted are skipped.                     [Next →]  │
└──────────────────────────────────────────────────────────────────────────┘
```

- Setiap file baru ditambahkan di akhir daftar dengan status **Reading folders…** (spinner + teks), lalu Tauri memanggil `inspect_pst(path)` (atau `PstSession::open` + `inspect`) satu per satu, berurutan. Baris yang sedang dibaca tetap bisa dihapus.
- **Path yang sama ditambahkan lagi**: tidak ditambahkan; footer `files.duplicatePath` ("Already in the list: …").
- **Nama keluaran sama** (tidak peka huruf besar/kecil, misalnya `D:\A\Arsip.pst` dan `E:\Arsip.pst`): bukan error (C2, APIN-497). Command `plan_outputs` memberi satu stem unik per PST (`Arsip`, `Arsip-2`, `Arsip-3`, …) dan stem itu dikirim ke `convert_pst` lewat `ConvertOptions::output_stem`. Daftar Files tidak menampilkan apa pun untuk ini; nama keluarannya muncul di ringkasan Options (§4.4).
- Kolom:
  - **File**: nama file (`InspectReport.file` → nama dasar) dan folder induknya di baris kedua (teks redup).
  - **Format**: `format` → `Unicode` / `ANSI` (lencana teks, bukan warna saja).
  - **Size**: `size_bytes`, satuan biner berlabel desimal yang lazim (`2.4 GB`), satu desimal.
  - **Email items**: jumlah `items` semua folder dengan `converted == true` (diturunkan UI dari `folders[]`). Tooltip: `files.items.tooltip` dengan `total_items`.
  - **Notes** (boleh lebih dari satu lencana, masing-masing ikon + teks):
    - `password_protected == true` → `Password-protected`. Tooltip/teks bantuan: `files.note.password.help`. Perilakunya sudah diputuskan di ADR 0001: dikonversi tanpa password, log mencatatnya. Tidak ada dialog password.
    - `format == "ansi"` → `Older format (ANSI)`, bantuan `files.note.ansi.help` (keterbatasan dekode daftar pesan, APIN-490).
    - Email items = 0 → `No email to convert`; baris tidak ikut dikonversi (D5).
    - Error buka → teks error terpetakan (§5.3), baris tidak ikut dikonversi.
- Aksi per baris: **Preview** (membuka langkah Preview untuk PST itu; hanya untuk PST yang bisa dikonversi) dan **Remove** (ikon ×, `aria-label="Remove Arsip-2023.pst"`). Remove langsung, tanpa konfirmasi, dan menutup `PstSession` PST itu bila terbuka. Menghapus baris terakhir kembali ke §4.1.
- Header daftar: `files.count` ("3 of 5 files can be converted."). Langkah Files tidak punya tombol Back.
- **Next** aktif bila minimal satu PST bisa dikonversi dan tidak ada yang masih "Reading folders…". Next → Preview PST pertama yang bisa dikonversi.
- **Tidak ada satu pun yang bisa dikonversi**: Next nonaktif, footer `files.noneUsable`.
- Fokus: tombol tambah → baris (Tab masuk ke tombol Preview/Remove per baris) → footer. Setelah Remove, fokus ke tombol Remove baris berikutnya, atau sebelumnya bila yang dihapus baris terakhir.

### 4.3 Preview (`#preview`, `#preview-nonmail`, `#preview-loading`)

```
┌ ... ②Preview ... ────────────────────────────────────────────────────────────┐
│ Preview  [Arsip-2023.pst ▾]  Unicode · 2.4 GB · 18,240 items · 🔒Password-protected
│ 12 of 14 folders selected · up to 18,204 items                               │
├──────────────────┬───────────────────────────┬───────────────────────────────┤
│ Folders          │ Inbox            1,204    │ Quarterly report draft        │
│ ☑ ▾ Inbox  1,204 │ Zimbra folder: Inbox      │ From  Rina Hartono <rina@…>   │
│ ☑   Proyek  310  │ Shows every message in    │ To    tim@example.invalid     │
│ ☐   Lama     88  │ this folder. Filters apply│ Date  12 Mar 2024, 09:14      │
│ ☑ ▸ Sent Items   │ during conversion.        │ ───────────────────────────── │
│ ☑   Drafts       │ ● Rina Hartono   12 Mar   │ ⓘ External content is blocked.│
│ ⊘   Calendar  —  │   Quarterly report… 📎    │ [ sandboxed HTML body       ] │
│     Not converted│   Budi S.        11 Mar   │                               │
│                  │   Re: Vendor list         │ Attachments (2)               │
│                  │ ...                       │ 📎 report-q1.xlsx  48 KB      │
│                  │ 1–100 of 1,204  [‹][›]    │ 🖼 logo.png  Inline           │
├──────────────────┴───────────────────────────┴───────────────────────────────┤
│ Checked folders are converted with their subfolders.      [Back]  [Next →]   │
└──────────────────────────────────────────────────────────────────────────────┘
```

Tiga panel: pohon 240px (tetap), daftar pesan, detail pesan. Pada 1024px: 240 / 340 / sisa (~444). Di atas 1280px sisa lebar dibagi 45% daftar dan 55% detail. Setiap panel menggulir sendiri.

**Data dan sesi.** Saat Preview sebuah PST dibuka, Tauri memegang satu `PstSession` untuk PST itu (`PstSession::open`). Saat pengguna pindah PST atau keluar dari Preview, sesi lama ditutup (`close`). Paling banyak satu sesi terbuka, supaya PST besar tidak menahan banyak thread.

**Header.**
- Pemilih PST (`<select>`, label tersembunyi `Previewing file`) bila ada lebih dari satu PST yang bisa dikonversi; satu PST cukup teks.
- Meta: `format`, `size_bytes`, `total_items`, lencana password bila `password_protected`.
- Ringkasan seleksi: `preview.selection` ("12 of 14 folders selected · up to 18,204 items"). Hanya folder `converted == true` yang dihitung. Item = jumlah `items` folder terpilih.

**Pohon folder** (`role="tree"`, `aria-label="Folders"`, `aria-multiselectable="false"`).
- Setiap node: checkbox, panah buka/tutup (bila punya `children`), `name`, `items` (rata kanan, angka tabular).
- Semua folder `converted == true` tercentang saat PST pertama kali dibuka. Seleksi disimpan per PST selama sesi aplikasi.
- **Arti checkbox**: folder itu beserta semua subfolder. Mencentang/menghapus centang induk mengubah semua turunan. Induk yang sebagian turunannya tercentang tampil *mixed* (`aria-checked="mixed"`).
- **Tanpa kunci turunan** (C1, APIN-497): setiap folder bisa dicentang bebas, termasuk pola "induk tercentang, anak tidak, cucu tercentang". Checkbox induk tetap mengubah semua turunannya sekaligus, dan induk yang turunannya sebagian tercentang tampil *mixed*, tetapi turunan itu lalu bisa diubah satu per satu.
- **Pemetaan ke `Filter`** per PST: semua folder `converted` tercentang → `folders = []`, `folders_exact = []`, `exclude_folders = []` (core memilih semuanya). Selain itu `folders_exact` = ID semua folder `converted` yang tercentang, tanpa `folders` dan `exclude_folders`. PST tanpa folder tercentang tidak dikirim ke batch (seleksi kosong berarti "semua" di core), dan Next di Preview nonaktif bila tidak ada folder tercentang di PST mana pun.
- **Folder non-email** (`converted == false`, `error == null`): checkbox nonaktif tidak tercentang, nama redup, label `Not converted` di bawah nama dengan jenis dari `container_class` (`IPF.Appointment` → Calendar, `IPF.Contact` → Contacts, `IPF.Task` → Tasks, `IPF.StickyNote` → Notes, `IPF.Journal` → Journal, lainnya → `Not an email folder`). Folder ini tetap bisa dibuka untuk dilihat.
- **Folder gagal dibuka** (`error != null`): ikon peringatan + label `Can't be read`, checkbox nonaktif. Nilai `error` tidak ditampilkan (teks core); hanya label.
- Keyboard (pola ARIA tree, roving tabindex): ↑/↓ pindah node, → buka atau masuk ke anak, ← tutup atau naik ke induk, Home/End node pertama/terakhir, **Enter** tampilkan isi folder di daftar pesan, **Space** centang/hapus centang. Klik nama = tampilkan isi; klik checkbox = centang.
- Folder pertama yang ditampilkan saat masuk: folder `converted` pertama yang `items > 0`.

**Daftar pesan** (`<ul role="listbox" aria-label="Messages in Inbox">`, satu opsi per pesan, `aria-selected` pada pesan yang dibuka).
- Header panel: nama folder, `items`, `preview.list.zimbraPath` ("Zimbra folder: Inbox/Proyek 2026" dari `zimbra_path`) atau, bila `zimbra_path == null`, `preview.list.notConverted`. Di bawahnya selalu `preview.list.unfiltered`.
- PST ANSI: banner info `preview.list.ansiNotice` di atas daftar (sekali per PST, bisa ditutup lewat tombol ikon × berlabel `common.dismiss`).
- Baris dua tingkat: (1) titik belum dibaca + `sender` + tanggal `received`; (2) `subject` + ikon lampiran (`has_attachments`) + `size`.
  - `unread`: tebal + titik + teks tersembunyi `Unread`.
  - `subject` null → `(no subject)`; `sender` null → `(no sender)`; `received` null → `—`.
  - Kolom di `missing_columns` → seluruh nilai kolom itu `—` (bukan "(no subject)").
  - `class` yang tidak lolos `yubin_core::pst::class_is_email` (kalender, kontak, tugas, dll. di dalam folder email) → label `Not converted` di baris itu.
  - Tanggal: zona waktu lokal, format pendek `12 Mar 2024` (tahun ini: `12 Mar, 09:14`).
- Paging: `list_messages(folder_id, offset, 100)`. Footer panel: `1–100 of 1,204` + tombol `Previous page` / `Next page` (ikon ‹ › dengan `aria-label`). Ganti halaman → pilihan pesan pertama di halaman baru tidak otomatis; detail tetap pesan lama sampai pengguna memilih.
- Keyboard: ↑/↓ pindah pilihan dan memuat detail (jeda 150 ms supaya tidak memanggil `message_preview` untuk setiap tekanan), Home/End baris pertama/terakhir di halaman.
- State:
  - Memuat: 6 baris kerangka + teks `Loading messages…` (`aria-busy="true"`).
  - Folder kosong (`total == 0`): `This folder is empty.`
  - Error `list_messages`: `preview.list.error` + tombol `Try again`.

**Detail pesan** (`#message-heading` = subjek).
- Header: `headers.subject` (judul), `From`, `To`, `Cc`, `Bcc`, `Date` (`headers.date`), `Received` (`received`). Baris Cc/Bcc disembunyikan bila null; From/To/Date tampil `—` bila null. Pesan belum dibaca (`unread`) diberi lencana `Unread`.
- Body:
  - `body_html` ada → banner `preview.message.externalBlocked` di atasnya (ikon + teks, bukan warna saja), lalu body dinetralkan dan ditampilkan di iframe sandbox sesuai §4.3.1. Gambar `cid:` diganti placeholder `Inline image` (lampiran tidak tersedia di preview). Tautan tampil sebagai teks bergaris bawah yang tidak bisa diklik.
  - Hanya `body_text` → teks `white-space: pre-wrap`, font sistem.
  - Keduanya null → `This message has no body.`
- Lampiran (`attachments[]`): `Attachments (2)`, tiap baris ikon jenis + `name` + `size` + `mime_type`; label tambahan: `Inline` (`inline`), `Attached email` (`embedded_message`), `Not included: linked file` (`skipped == "attachment_by_reference"`) atau `Not included` (alasan lain). Tidak ada tombol buka/simpan lampiran.
- `notes` tidak kosong → disclosure `Conversion notes (n)` berisi label terpetakan (§6, `preview.note.*`); key tak dikenal ditampilkan sebagai `Other: <key>` (key adalah nama kode, bukan isi email).
- State: belum ada pesan dipilih → `Select a message to read it.`; memuat → `Loading message…`; error (`Item`, `Panicked`, `UnknownMessage`) → `preview.message.error`; `SessionClosed` → Tauri membuka ulang sesi sekali, bila gagal lagi `error.sessionClosed`.

**Footer**: teks `preview.footer.hint`, Back (ke Files), Next (ke Options). Next nonaktif bila tidak ada folder tercentang di semua PST, dengan teks `preview.footer.noneSelected`.

`#preview-nonmail` menunjukkan folder Calendar dipilih (daftar tetap bisa dilihat, header `Not converted`). `#preview-loading` menunjukkan state memuat daftar dan detail.

#### 4.3.1 Menampilkan body HTML tanpa permintaan keluar

Syarat APIN-494: membuka email di preview tidak boleh memicu permintaan jaringan apa pun, supaya pengirim tidak tahu email itu dibuka. Iframe sandbox + CSP saja tidak cukup:
- `sandbox` tanpa `allow-popups` hanya memblokir jendela baru. `<a href>` biasa tetap menavigasikan iframe itu sendiri saat diklik.
- CSP di `srcdoc` tidak mengatur navigasi dokumen itu sendiri.
- `dns-prefetch`/`preconnect` dan prefetch DNS untuk tautan tidak dijamin terkena CSP di WebView2 maupun WebKitGTK.

Karena itu ada tiga lapisan, ketiganya wajib. Pekerjaan ini milik frontend (`apps/desktop`); core tetap mengirim `body_html` mentah.

**Lapisan 0: CSP aplikasi Tauri.** `app.security.csp` di `tauri.conf.json` berlaku untuk webview utama sejak aplikasi dibuka, jadi sudah aktif sebelum HTML email mana pun di-parse. Bentuk minimumnya:

```
default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; font-src 'self'; connect-src ipc: http://ipc.localhost; frame-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'
```

Front-End mencocokkan nilai finalnya dengan kebutuhan IPC Tauri 2 di issue UI. Apa pun hasilnya, CSP ini tidak boleh memuat sumber jaringan luar.

**Lapisan 1: netralkan HTML sebelum masuk `srcdoc`.**
1. Parse dengan `new DOMParser().parseFromString(body_html, "text/html")`. `DOMParser` dipakai karena dokumen hasilnya tidak punya browsing context dan skripnya tidak dijalankan. Larangan jaringan **tidak** bergantung pada asumsi ini: lapisan 0 sudah aktif saat parsing, dan §4.3.2 menguji jalur Preview yang sebenarnya, termasuk tahap parsing ini.
2. Telusuri semua elemen di `body` dan `head`, dengan **allowlist**:
   - Elemen yang dibuang beserta isinya: `script`, `noscript`, `template`, `link`, `meta`, `base`, `title`, `iframe`, `frame`, `frameset`, `object`, `embed`, `applet`, `form`, `input`, `button`, `select`, `textarea`, `audio`, `video`, `source`, `track`, `picture`, `svg`, `math`, `canvas`, `portal`.
   - Elemen yang dipertahankan: `a`, `abbr`, `address`, `b`, `bdi`, `bdo`, `big`, `blockquote`, `br`, `caption`, `center`, `cite`, `code`, `col`, `colgroup`, `dd`, `del`, `dfn`, `div`, `dl`, `dt`, `em`, `font`, `h1`–`h6`, `hr`, `i`, `img`, `ins`, `kbd`, `li`, `mark`, `ol`, `p`, `pre`, `q`, `s`, `samp`, `small`, `span`, `strike`, `strong`, `style`, `sub`, `sup`, `table`, `tbody`, `td`, `tfoot`, `th`, `thead`, `tr`, `tt`, `u`, `ul`, `var`, `wbr`.
   - Elemen lain yang tidak dikenal dibuka (*unwrap*): elemennya dibuang, teks dan anaknya dipertahankan lalu ikut diperiksa.
3. Atribut, juga dengan allowlist. Yang boleh tetap ada: `align`, `alt`, `bgcolor`, `border`, `cellpadding`, `cellspacing`, `class`, `color`, `colspan`, `dir`, `face`, `height`, `lang`, `rowspan`, `size`, `span`, `style`, `title`, `valign`, `width`, serta `src` khusus pada `img`.
   - Semua atribut lain dibuang, termasuk `href`, `action`, `formaction`, `ping`, `srcset`, `background`, `poster`, `target`, `xlink:href`, `id`, dan semua `on*`.
   - `img src`: nilai `cid:…` diganti placeholder `data:` bertuliskan `Inline image`. Nilai `data:image/…` dipertahankan. Nilai lain dibuang, dan elemen `img` itu diganti placeholder yang sama dengan teks `alt` bila ada.
4. CSS, di elemen `style` dan atribut `style`: hapus semua aturan `@import` dan `@font-face`, dan ganti setiap `url(…)` yang nilainya bukan `data:` dengan `none`. Properti lain dibiarkan.
5. Tautan: `<a>` dipertahankan tanpa `href` dan diberi gaya `text-decoration: underline; cursor: default`. Alamat aslinya disalin ke `title`, hanya sebagai teks tooltip, supaya pengguna bisa melihat tujuan tautan tanpa membukanya. Klik tidak melakukan apa-apa.
6. Hasilnya diserialisasi (`body.innerHTML`, ditambah elemen `style` yang sudah dibersihkan) lalu dibungkus dokumen buatan UI:

```html
<!doctype html><html><head>
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
<meta http-equiv="x-dns-prefetch-control" content="off">
<style>html{background:#fff;color:#000} a{text-decoration:underline;cursor:default}</style>
<!-- CSS email yang sudah dibersihkan -->
</head><body><!-- HTML email yang sudah dinetralkan --></body></html>
```

   Kedua `meta` disisipkan UI **setelah** HTML email dinetralkan, jadi email tidak bisa menimpa atau mendahuluinya.

**Lapisan 2: iframe.** `<iframe sandbox="" referrerpolicy="no-referrer" srcdoc="…">`. Atribut `sandbox` kosong berarti tanpa `allow-scripts`, `allow-same-origin`, `allow-forms`, `allow-popups`, dan `allow-top-navigation`. Iframe diberi judul `title` dari `preview.message.bodyFrame` ("Message body").

**Library.** Pemilihan library sanitasi diputuskan di issue UI. Kode allowlist sendiri di atas `DOMParser` sudah cukup. Kalau memakai DOMPurify, ambil opsi lisensi **Apache-2.0** dari lisensi gandanya `MPL-2.0 OR Apache-2.0` dan catat pilihannya. MPL-2.0 tidak boleh dipakai. Konfigurasinya tetap harus memenuhi aturan 2–5 di atas, termasuk membuang `href`.

#### 4.3.2 Kriteria terima untuk issue UI: nol permintaan keluar

Fixture sintetis disimpan di tes `apps/desktop` (bukan data PST asli). Semua host memakai domain `.invalid`, yang tidak pernah resolve, jadi tidak ada server sungguhan yang tersentuh:

```html
<html><head>
<base href="http://base.example.invalid/">
<meta http-equiv="refresh" content="3;url=http://refresh.example.invalid/">
<link rel="dns-prefetch" href="//dns.example.invalid">
<link rel="preconnect" href="http://preconnect.example.invalid">
<link rel="stylesheet" href="http://css.example.invalid/a.css">
<style>
@import url("http://import.example.invalid/b.css");
@font-face { font-family: X; src: url("http://font.example.invalid/x.woff2"); }
body { background: url("http://bg.example.invalid/bg.png"); }
</style>
</head><body>
<p>Pixel: <img src="http://pixel.example.invalid/open.gif" width="1" height="1" alt=""></p>
<p>Srcset: <img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" srcset="http://srcset.example.invalid/2x.png 2x" alt="data image"></p>
<p>Inline: <img src="cid:logo@example.invalid" alt="logo"></p>
<p style="background-image:url('http://inline-style.example.invalid/c.png')">Inline style</p>
<table background="http://table.example.invalid/t.png"><tr><td>Table</td></tr></table>
<p><a href="http://link.example.invalid/click">Plain link</a>
   <a href="http://blank.example.invalid/" target="_blank">New-window link</a>
   <a href="mailto:user@example.invalid">Mail link</a></p>
<form action="http://form.example.invalid/"><input type="image" src="http://input.example.invalid/i.png"></form>
<video poster="http://poster.example.invalid/p.png"></video>
<script>fetch("http://script.example.invalid/")</script>
<p onclick="location='http://onclick.example.invalid/'">Click handler</p>
</body></html>
```

Cara uji, dijalankan Tester atau QA di build aplikasi:
1. Mulai rekam log jaringan **sebelum aplikasi dijalankan**, lalu biarkan merekam sampai pengujian selesai: semua HTTP(S) lewat proxy pencatat (misalnya mitmproxy sebagai proxy sistem), dan tangkapan DNS di port 53 (Wireshark/tcpdump). Karena perekaman sudah berjalan sebelum pesan fixture dibuka, tahap parsing `DOMParser` ikut teruji di jalur Preview yang sebenarnya. Pada build debug, panel Network devtools WebView boleh dipakai sebagai bukti tambahan, tetapi tidak menggantikan log proxy dan DNS.
2. Buka pesan berisi fixture di Preview. Tunggu 10 detik, lebih lama dari `meta refresh`.
3. Klik setiap tautan dan teks "Click handler". Arahkan kursor ke setiap tautan.

Lulus bila semua ini terpenuhi:
- **Tidak ada satu pun permintaan HTTP(S) atau kueri DNS** ke host `*.example.invalid` di log proxy maupun tangkapan DNS.
- Iframe tetap menampilkan dokumen yang sama setelah klik dan setelah 10 detik.
- Gambar `data:` tampil. Gambar `cid:` dan gambar jarak jauh tampil sebagai placeholder `Inline image`.
- Tautan tampil bergaris bawah, tooltip-nya menunjukkan alamat asli, dan klik tidak melakukan apa-apa.
- Banner `preview.message.externalBlocked` terlihat.

Bukti berupa potongan log proxy dan DNS dilampirkan di PR UI.

### 4.4 Options (`#options`)

```
┌ ... ③Options ... ───────────────────────────────────────────────────────────┐
│ Options                                                                     │
│ ┌ Destination ─────────────────────────┐ ┌ Filters (all files) ────────────┐ │
│ │ Save .tgz files to                   │ │ Received between                │ │
│ │ [D:\Export\Zimbra        ] [Choose…] │ │ [2023-01-01] and [2023-12-31]   │ │
│ │ ⚠ Arsip-2023.tgz already exists.     │ │ Subject contains                │ │
│ │ ☐ Replace existing files             │ │ [invoice ×][kontrak ×][type…]   │ │
│ ├ Format ──────────────────────────────┤ │ Any word matches. Not case-…    │ │
│ │ ◉ Email with Zimbra metadata (rec.)  │ ├ What will be converted ─────────┤ │
│ │   Keeps read status, flags, drafts…  │ │ Arsip-2023.pst  12/14  ≤18,204  │ │
│ │ ○ Email only (.eml)                  │ │ Kantor-lama.pst 9/9    ≤6,930   │ │
│ │   All email arrives as read…         │ │ Total                  ≤25,134  │ │
│ └──────────────────────────────────────┘ │ Date and subject filters are    │ │
│                                          │ applied during conversion…      │ │
│                                          └─────────────────────────────────┘ │
├─────────────────────────────────────────────────────────────────────────────┤
│                                               [Back]  [Start conversion]    │
└─────────────────────────────────────────────────────────────────────────────┘
```

Dua kolom sama lebar (kolom kanan menggulir sendiri bila panjang).

**Destination** (`out_dir`).
- Field baca-saja + tombol `Choose…` (dialog folder native). Diisi folder tujuan terakhir yang disimpan (D7), bila folder itu masih ada.
- Setelah dipilih dan setiap kali layar dibuka, Tauri memeriksa `<output_stem>.tgz` di folder itu untuk setiap PST yang akan dikonversi (pemeriksaan berkas di lapisan Tauri, bukan core).
  - Ada yang bentrok dan `Replace existing files` mati → peringatan `options.destination.exists` dengan daftar nama, plus `options.destination.existsHelp`.
  - `Replace existing files` (checkbox, `overwrite`) selalu terlihat, default mati.

**Format** (`meta`). Radio group berlabel `Output format`:
- `Email with Zimbra metadata (recommended)` → `meta: true` (default), teks `options.format.meta.help`.
- `Email only (.eml)` → `meta: false`, teks `options.format.emlOnly.help`.

**Filters** (berlaku global untuk semua PST, keputusan Tech Lead 1).
- `Received between` dua `<input type="date">` berlabel `From` dan `To`, keduanya opsional. Ke core: `since` = 00:00 lokal tanggal From (epoch UTC), `until` = 00:00 lokal sehari setelah To (eksklusif), sama dengan aturan CLI.
- Validasi saat field berubah/blur: To sebelum From → error di bawah field `options.filter.date.invalid` (`aria-describedby`, ikon + teks).
- `Subject contains`: input token. Enter menambah kata kunci (spasi di awal/akhir dipangkas, kosong diabaikan, duplikat tidak peka huruf diabaikan). Setiap token tombol `×` dengan `aria-label="Remove keyword invoice"`; Backspace di input kosong menghapus token terakhir. Ke core: `subjects`.
- Bantuan: `options.filter.subject.help`, `options.filter.date.help`.
- Tombol teks `Clear filters` muncul bila ada filter aktif.

**What will be converted** (ringkasan).
- Satu baris per PST yang akan dikonversi: nama, nama keluaran (`options.summary.output`, `→ Arsip-2.tgz`, dari `plan_outputs`, C2), `folders terpilih / folders converted`, `up to N items` (jumlah `items` folder terpilih; sama dengan `Started.total_items` nanti).
- Baris total.
- Bila ada filter tanggal/subjek: `options.summary.filterNote`. Tanpa filter, catatan itu tidak ada.
- PST yang tidak ikut: `options.summary.excluded` ("Not converted: Kalender.pst (no email), Rusak.pst (can't be read)"); PST tanpa folder tercentang ikut daftar ini dengan "no folders selected".
- Jumlah file yang akan ditimpa, bila `overwrite` aktif: `options.summary.replacing`.

**Start conversion** selalu aktif. Saat diklik:
1. Validasi: tujuan kosong → `options.destination.required` di bawah field; tanggal tidak valid → error tanggal. Fokus ke field pertama yang salah; tidak ada konversi.
2. Valid → pindah ke Convert dan mulai batch.

Fokus: Choose… → Replace → radio format → From → To → Subject → Clear filters → Back → Start conversion.

### 4.5 Convert (`#converting`, `#confirm-close`)

```
┌ ... ④Convert (stepper locked) ──────────────────────────────────────────────┐
│ Converting 2 of 3 files                                                     │
│ ████████████░░░░░░░░░░░░░░░░  9,812 of 25,134 items · 4 min 12 s elapsed    │
│                                                                             │
│ ┌ Kantor-lama.pst ──────────────────────────────────────────────────────┐   │
│ │ Folder: Inbox/Proyek                                                  │   │
│ │ ███████░░░░░░░░░░░░  2,410 of 6,930 items                             │   │
│ └───────────────────────────────────────────────────────────────────────┘   │
│ ✓ Arsip-2023.pst      Done · 7,402 written · 0 failed                       │
│ ⟳ Kantor-lama.pst     Converting                                            │
│ ○ Proyek.pst          Waiting                                               │
├─────────────────────────────────────────────────────────────────────────────┤
│ Keep the app open until the conversion ends.          [Cancel conversion]   │
└─────────────────────────────────────────────────────────────────────────────┘
```

- **Urutan**: urutan baris di Files. Untuk setiap PST: `convert_pst(input, out_dir, ConvertOptions{meta, overwrite, filter}, on_progress, cancel)`. Tauri meneruskan `Progress` ke UI sebagai event dengan indeks PST.
- **Progress per PST**: `Started{total_items}` → bar 0; `Folder{path}` → `Folder: <path>`; `Items{done,total}` → bar dan `done of total items`; `Finished{written,failed}` → baris jadi `Done · N written · M failed`.
- **Progress total**: (jumlah `done` PST selesai + `done` PST berjalan) / jumlah `total_items` semua PST (yang belum mulai memakai angka ringkasan Options). Waktu berlalu dihitung UI. Tidak ada perkiraan selesai.
- Bar: `<progress>` dengan label terlihat dan `aria-valuetext` dari `convert.progress.valueText` ("9,812 of 25,134 items", tanpa waktu berlalu). Nama aksesibel bar total `convert.progress.allFiles` ("All files"); bar per PST memakai nama file. Pembaruan teks yang dibacakan dibatasi: region `aria-live="polite"` hanya diumumkan saat PST berganti, bukan per item.
- Status baris (ikon + teks): `Waiting`, `Converting`, `Done`, `Done with failures` (failed > 0), `Failed: <pesan terpetakan>`, `Cancelled`, `Not started`. Status selalu mengikuti nilai balik `convert_pst` yang sebenarnya, bukan permintaan batal (lihat **Batal**).
- **Error per PST** (`Open`, `NotPst`, `Pst`, `OutputExists`, `Panicked`, `Internal`, `UnknownFolder`): baris `Failed`, batch lanjut ke PST berikutnya.
- **`Write`** (termasuk disk penuh): batch berhenti (D4); PST sisanya `Not started`; langsung ke Results dengan judul `Conversion stopped`.
- Batch selesai karena alasan apa pun → otomatis ke Results, fokus ke judulnya.

**Batal.**
- Tombol `Cancel conversion` → dialog (tata letak sama dengan `#confirm-close`): judul `Cancel the conversion?`, isi `convert.cancel.body`, tombol `Keep converting` (fokus awal, `Esc`) dan `Cancel conversion` (gaya bahaya).
- Dikonfirmasi: `cancel` di-set; tombol footer jadi `Cancelling…` nonaktif dan footer menampilkan `convert.cancelling`. Lapisan Tauri juga mencatat bahwa batal sudah diminta, lalu menunggu `convert_pst` PST yang sedang berjalan kembali.
- **Status PST yang sedang berjalan mengikuti nilai balik `convert_pst`.** Core hanya memeriksa flag batal di antara item, jadi permintaan yang datang setelah item terakhir tidak menghentikan job:
  - `Ok(report)` → `Done` / `Done with failures` dengan angkanya seperti biasa, ditambah catatan `results.finishedBeforeCancel`. `.tgz` dan `.log`-nya sudah terbit.
  - `Err(Error::Cancelled)` → `Cancelled`.
  - Error lain → `Failed: <pesan terpetakan>`, seperti biasa.
- **Setelah batal diminta, PST berikutnya tidak dimulai.** Semua PST yang belum mulai ditandai `Not started`, lalu pindah ke Results.
- Teks dialog tidak menjanjikan apa pun tentang file yang sedang diproses, karena hasilnya baru diketahui setelah `convert_pst` kembali.

**Menutup jendela saat konversi** (keputusan Tech Lead 5). Tauri mencegat `CloseRequested`:
- Dialog `#confirm-close`: judul `Quit while converting?`, isi `convert.quit.body`, tombol `Keep converting` (fokus awal, `Esc`) dan `Cancel and quit`.
- Dikonfirmasi: tombol jadi `Stopping…` nonaktif, teks `convert.cancelling`; set `cancel`, tunggu `convert_pst` kembali, lalu tutup aplikasi. Aturan status sama dengan **Batal** di atas: PST berjalan yang kembali `Ok` tetap menghasilkan `.tgz`; PST yang kembali `Err(Cancelled)` tidak menghasilkan `.tgz` baru (core menghapus `.tgz.part`); PST yang belum mulai tidak dimulai; PST yang sudah selesai tetap ada.
- Menutup jendela di luar konversi: tidak ada dialog.

### 4.6 Results (`#results`, `#results-stopped`)

```
┌ ... ⑤Results ───────────────────────────────────────────────────────────────┐
│ Conversion finished with problems                                           │
│ 2 files converted, 1 failed. Saved to D:\Export\Zimbra  [Open destination folder]
│ ┌─────────────────────────────────────────────────┐ ┌ Import into Zimbra ──┐ │
│ │ ✓ Arsip-2023.pst → Arsip-2023.tgz   [Open log]  │ │ 1. Copy the .tgz …   │ │
│ │   Written 7,402 · Filter 10,790 · Not email 12  │ │ 2. On the server:    │ │
│ │   Failed 0 · 6 min 02 s     ▸ Folders (12)      │ │ zmmailbox -z -m user@│ │
│ │ ⚠ Kantor-lama.pst → Kantor-lama.tgz [Open log]  │ │ example.invalid post…│ │
│ │   Written 6,911 · Failed 19 (listed in the log) │ │ [Copy command]       │ │
│ │ ⛔ Proyek.pst  Failed: already exists           │ │ 3. Compare counts…   │ │
│ └─────────────────────────────────────────────────┘ │ ⚠ Large files: …     │ │
│                                                     └──────────────────────┘ │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                           [Start over]      │
└─────────────────────────────────────────────────────────────────────────────┘
```

- **Judul** (`<h1>`), ikon + teks:
  - semua PST `completed` dan total failed 0 → `Conversion finished`;
  - ada PST gagal atau item gagal → `Conversion finished with problems`;
  - batal diminta dan ada PST yang berstatus `Cancelled` atau `Not started` → `Conversion cancelled`, dengan ringkasan `results.summaryCancelled`. Bila batal diminta tetapi PST terakhir sempat selesai dan tidak ada yang tersisa, aturan judul biasa berlaku;
  - berhenti karena `Write` → `Conversion stopped` + banner `results.stopped.body` (disk penuh: `error.diskFull`).
- Ringkasan: `results.summary` + path tujuan + `Open destination folder` (membuka file manager OS lewat Tauri opener).
- **Kartu per PST** (urutan batch):
  - Berhasil (`Ok(JobReport)`), termasuk yang selesai setelah batal diminta (ditambah catatan `results.finishedBeforeCancel`): `source_name → output_name`, angka `total_written()` (Written), `total_skipped_filter()` (Skipped by filter), `total_skipped()` (Not email), `total_failed()` (Failed), `duration_ms`. Failed > 0 → `results.failedHelp`. `failures_truncated` tidak ditampilkan (log yang merinci).
  - Disclosure `Folders (n)`: tabel `folders[]` (`path`, `items`, `written`, `skipped_filter`, `skipped_out_of_scope`, `failed`), angka tabular. `skipped_folders[]` di bawahnya sebagai `Not converted: <folder> (<jenis>)` (`results.notConvertedFolderKind`): `kind == "non_mail"` → jenis dari `container_class` (key `preview.tree.kind.*`, sama dengan pohon), `kind == "unreadable"` → `preview.tree.unreadable`. `reason` core (teks Indonesia untuk log) tidak pernah ditampilkan (C4).
  - `Open log` membuka `<stem>.log` di aplikasi bawaan OS.
  - Gagal: `Failed: <pesan terpetakan>`, tanpa angka.
  - Dibatalkan (`Err(Cancelled(report))`, C3): `results.cancelled.item` ("tidak ada `.tgz` baru") tetap ditampilkan, ditambah angka dari laporan batal (Written, Skipped by filter, Not email, Failed). Bila `overwrite` aktif dan `.tgz` lama ada: `results.cancelled.kept`.
  - `Open log` ditampilkan hanya bila `JobReport.log_written == true`, juga untuk PST berstatus `Cancelled`. Pada job batal nilainya `false` bila log dilewati karena ada `.tgz` lama atau penulisannya gagal.
  - Not started: `Not started`.
  - PST yang tidak ikut sejak Files (tanpa email, tidak bisa dibaca) tidak diulang di sini.
- **Panduan import** (panel kanan, selalu terlihat; isi dari `docs/zimbra-tgz-format.md`):
  1. `results.import.step1`
  2. `results.import.step2` + blok kode
     `zmmailbox -z -m user@example.invalid postRestURL '//?fmt=tgz&resolve=skip' '/path/Arsip-2023.tgz'` dengan tombol `Copy command`. Teks yang ditampilkan sama persis dengan yang disalin. Setelah disalin, label tombol jadi `Copied` selama 2 detik dan diumumkan lewat `aria-live`.
     - Akun selalu `user@example.invalid`. Folder selalu placeholder `/path/`, karena file akan dipindah ke server.
     - Nama file = `output_name` PST pertama yang berhasil. Nama ini berasal dari nama file PST, jadi dianggap tidak tepercaya.
     - **Quoting**: argumen path dibentuk sebagai argumen POSIX bertanda kutip tunggal: `'/path/` + nama + `'`, dengan setiap `'` di dalam nama diganti `'\''`. Tanda kutip ganda tidak dipakai di mana pun dalam perintah. Di dalam kutip tunggal, shell POSIX tidak mengekspansi `$`, backtick, `\`, `!`, atau `*`.
     - Nama yang memuat karakter kontrol (U+0000–U+001F, U+007F) tidak disisipkan. Sebagai gantinya dipakai `'/path/file.tgz'`, supaya baris baru tidak ikut tertempel ke terminal.
     - Contoh: nama keluaran `` Arsip $(id) `uname` O'Brien.tgz `` menjadi argumen
       ```
       '/path/Arsip $(id) `uname` O'\''Brien.tgz'
       ```
       sehingga perintah lengkapnya:
       ```
       zmmailbox -z -m user@example.invalid postRestURL '//?fmt=tgz&resolve=skip' '/path/Arsip $(id) `uname` O'\''Brien.tgz'
       ```
       Bash dan sh menerima argumen itu sebagai satu string literal `` /path/Arsip $(id) `uname` O'Brien.tgz ``, tanpa substitusi perintah.
     Teks: `results.import.step2.rest` (endpoint `POST /home/<account>/?fmt=tgz&resolve=skip`).
  3. `results.import.step3`
  - Peringatan `results.import.largeWarning` (tanpa angka; arsip besar belum diuji).
  - Mode `.eml` saja: tambahan `results.import.emlOnlyWarning`.
  - Mode metadata: tambahan `results.import.metaNote`.
- **Start over**: kembali ke Files kosong, menutup sesi, mengosongkan daftar, seleksi, dan filter. Tujuan dan format tetap.
- Fokus awal: judul. Urutan: Open destination folder → kartu (Open log, Folders) → Copy command → Start over.

## 5. Data

### 5.1 Elemen layar → sumber data core

| Layar | Elemen | Sumber | Catatan |
|---|---|---|---|
| Files | Daftar file dari folder | `find_psts(dir)` | Hanya anak langsung, terurut |
| Files | Nama file, folder induk | `InspectReport.file` | Dipecah UI |
| Files | Format | `InspectReport.format` | `"unicode"`/`"ansi"` |
| Files | Ukuran | `InspectReport.size_bytes` | |
| Files | Lencana password | `InspectReport.password_protected` | |
| Files | Email items | `FolderReport.items` di mana `converted` | Diturunkan UI |
| Files | Tooltip total | `InspectReport.total_items` | |
| Files | No email | turunan di atas = 0 | |
| Files | Error buka | varian `Error` dari `inspect_pst` / `PstSession::open` | §5.3 |
| Options | Nama keluaran per PST | `plan_outputs(paths)` | Stem unik (`-2`, `-3`, …), dipakai untuk cek `.tgz` yang ada, `Open log`, dan Copy command (C2) |
| Preview | Meta PST di header | `InspectReport.format`, `size_bytes`, `total_items`, `password_protected` | |
| Preview | Node pohon | `FolderReport.id`, `name`, `items`, `children` | |
| Preview | Not converted + jenis | `FolderReport.converted`, `container_class` | |
| Preview | Can't be read | `FolderReport.error` (hanya null/tidak) | Teksnya tidak ditampilkan |
| Preview | Zimbra folder | `FolderReport.zimbra_path` | null = tidak dikonversi |
| Preview | Ringkasan seleksi | `FolderReport.items` folder tercentang | Diturunkan UI |
| Preview | Daftar pesan | `PstSession::list_messages` → `MessagePage.items[]` | limit 100 |
| Preview | Paging | `MessagePage.total`, `offset` | |
| Preview | Kolom kosong "—" | `MessagePage.missing_columns` | |
| Preview | Baris pesan | `MessageSummary.sender`, `subject`, `received`, `unread`, `has_attachments`, `size` | |
| Preview | Not converted di baris | `MessageSummary.class` + `pst::class_is_email` | |
| Preview | Header pesan | `MessagePreview.headers.from/to/cc/bcc/date/subject` | |
| Preview | Received, Unread | `MessagePreview.received`, `unread` | |
| Preview | Body | `MessagePreview.body_html` / `body_text` | HTML dinetralkan UI (§4.3.1), lalu iframe sandbox |
| Preview | Lampiran | `AttachmentInfo.name`, `size`, `mime_type`, `inline`, `embedded_message`, `skipped` | `index` = key list |
| Preview | Conversion notes | `MessagePreview.notes` | Label dipetakan |
| Options | Folder tujuan | `out_dir` (input) | Disimpan lokal (D7) |
| Options | Sudah ada | `<output_stem>.tgz` di `out_dir` | Cek berkas di Tauri |
| Options | Replace | `ConvertOptions.overwrite` | |
| Options | Format | `ConvertOptions.meta` | |
| Options | Tanggal | `Filter.since`, `Filter.until` | Konversi tanggal lokal di UI |
| Options | Subjek | `Filter.subjects` | |
| Options | Seleksi folder | `Filter.folders_exact` (kosong bila semua tercentang) | Dari Preview (C1) |
| Options | Up to N items | jumlah `FolderReport.items` tercentang | = `Started.total_items` |
| Convert | Bar PST | `Progress::Started{total_items}`, `Items{done,total}` | |
| Convert | Folder berjalan | `Progress::Folder{path}` | Path Zimbra |
| Convert | Done · written · failed | `Progress::Finished{written,failed}` | |
| Convert | Bar total, waktu | Diturunkan UI | Tanpa ETA |
| Convert | Status gagal/batal | varian `Error` dari `convert_pst` | |
| Results | Angka per PST | `JobReport.total_written()`, `total_skipped_filter()`, `total_skipped()`, `total_failed()` | |
| Results | Durasi | `JobReport.duration_ms` | |
| Results | Nama keluaran | `JobReport.output_name`, `source_name` | |
| Results | Tabel folder | `JobReport.folders[]` (`FolderStat.path`, `items`, `written`, `skipped_filter`, `skipped_out_of_scope`, `failed`) | |
| Results | Folder tidak dikonversi | `JobReport.skipped_folders[].folder`, `kind`, `container_class` | `reason` tidak ditampilkan (C4) |
| Results | Open log | `<stem>.log` di `out_dir` | Hanya bila `JobReport.log_written`; juga untuk `Cancelled` (C3) |
| Results | Angka PST yang batal | `Err(Error::Cancelled(report))` → `PstOutcome::Cancelled { report }` | C3 |
| Results | Perintah import | Teks statis + `JobReport.output_name` | |

Data yang **tidak** ditampilkan karena tidak ada di core: perkiraan jumlah setelah filter, perkiraan waktu selesai, isi lampiran, gambar inline, alasan kegagalan per item di UI (ada di log).

### 5.2 Usulan core

Status: C1–C5 sudah ada di core (APIN-497) dan dipakai UI sesuai §4.2, §4.3, §4.6. Kolom "Tanpa usulan ini" tinggal catatan sejarah.

| No | Usulan | Alasan | Tanpa usulan ini |
|---|---|---|---|
| C1 | `Filter` menerima seleksi folder persis, tidak rekursif (misalnya `folders_exact: Vec<u32>`), atau `select_folders` dengan semantik "hanya folder ini" | Seleksi pohon bebas (induk ya, anak tidak, cucu ya) tidak bisa diwakili oleh `folders`/`exclude_folders` rekursif yang pengecualiannya menang | UI mengunci turunan folder yang dikosongkan (§4.3) |
| C2 | `convert_pst` menerima nama dasar keluaran (mis. membuka `convert_named` atau field `ConvertOptions.output_stem`) | Dua PST bernama sama dari folder berbeda menulis `.tgz` yang sama; `convert_folder` sudah memberi sufiks `-2`, `convert_pst` tidak | Baris kedua ditolak di Files (`files.sameOutputName`) |
| C3 | Saat batal, kembalikan `JobReport` berstatus `cancelled` (mis. `Ok(report)` dengan `status: Cancelled`, atau `Error::Cancelled(Box<JobReport>)`) dan beri tahu apakah log batal berhasil ditulis | Results bisa menampilkan berapa item sudah diproses sebelum batal. Sesudah C3 tersedia, `Open log` untuk PST yang batal ditampilkan bila laporan batal menyatakan log berhasil ditulis | Results hanya `results.cancelled.item`, tanpa `Open log` untuk PST yang batal (§4.6) |
| C4 | `SkippedFolder` dan `Failure` punya field jenis terstruktur (mis. `kind: "non_mail" \| "unreadable"`, `container_class`) selain `reason` berbahasa Indonesia | UI tidak menampilkan teks core apa adanya | Results hanya menulis "Not converted" tanpa alasan |
| C5 | (opsional) Varian `Write` membawa jenis IO terserialisasi (`storage_full`) | Pesan disk penuh tanpa Tauri membaca `io::Error` | Tauri memeriksa `source.kind() == StorageFull` sendiri |

### 5.3 Pemetaan error

| `yubin_core::Error` | Di mana | Key | Perilaku |
|---|---|---|---|
| `Open` | `find_psts`, `inspect_pst`, `PstSession::open`, `convert_pst` | `error.open` | Baris/folder ditolak; batch lanjut |
| `NotPst` | buka/konversi | `error.notPst` | idem |
| `Pst` | buka/konversi | `error.pst` | idem |
| `Panicked` | buka/preview/konversi | `error.panicked` | idem; di preview hanya pesan itu |
| `Write`, kind `StorageFull` | konversi | `error.diskFull` | Batch berhenti |
| `Write`, lainnya | konversi | `error.write` | Batch berhenti |
| `OutputExists` | konversi | `error.outputExists` | PST itu gagal; lanjut |
| `NoPstFound` | (tidak dipakai; `find_psts` kosong) | `start.noPst.*` | Banner Start |
| `Item` | `message_preview` | `preview.message.error` | Pesan itu saja |
| `UnknownMessage` | `message_preview` | `preview.message.error` | idem |
| `UnknownFolder` | `list_messages`, konversi | `error.unknownFolder` | Muat ulang inspect; PST gagal di batch |
| `InvalidRequest` | sesi | `error.internal` | Bug UI; tampil umum |
| `FolderFilterInBatch` | (tidak terjadi; `convert_folder` tidak dipakai) | `error.internal` | |
| `Internal` | mana saja | `error.internal` | |
| `SessionClosed` | sesi | `error.sessionClosed` | Buka ulang sekali dulu |
| `Cancelled` | konversi | `convert.status.cancelled` | Bukan error di UI |

Kode error (`UiError.code`, bukan teks) dipetakan ke key tabel di atas: `open`, `not_pst`, `pst`, `panicked`, `write`, `output_exists`, `unknown_folder`, `session_closed` ke key bernama sama; `storage_full` → `error.diskFull` (C5); `item` dan `unknown_message` → `preview.message.error`; `invalid_request`, `folder_filter_in_batch`, `internal`, kode lapisan Tauri (`batch_running`, `open_failed`, `store`), dan kode yang tidak dikenal → `error.internal`. Teks bebas core (`FolderReport.error`, `Failure.reason`, `SkippedFolder.reason`) tidak pernah dirender atau dicatat.

## 6. String i18n (EN)

Semua teks UI lewat key ini; tidak ada string tertanam di komponen. `{x}` = parameter; angka diformat locale (`1,204`). Bahasa Indonesia menyusul dengan key yang sama.

| Key | Teks |
|---|---|
| `app.name` | YubinShift |
| `nav.steps.label` | Steps |
| `nav.step.files` | Files |
| `nav.step.preview` | Preview |
| `nav.step.options` | Options |
| `nav.step.convert` | Convert |
| `nav.step.results` | Results |
| `common.back` | Back |
| `common.next` | Next |
| `common.remove` | Remove {file} |
| `common.tryAgain` | Try again |
| `common.none` | — |
| `common.dismiss` | Dismiss |
| `start.title` | Convert Outlook PST files for Zimbra |
| `start.lead` | Add the PST files you want to convert. You can preview them before converting. |
| `start.addFiles.title` | Add PST files |
| `start.addFiles.body` | Pick one or more .pst files. |
| `start.addFolder.title` | Add a folder |
| `start.addFolder.body` | Adds every .pst file directly in the folder. Subfolders are not searched. |
| `start.offline` | Everything runs on this computer. Nothing is uploaded. |
| `start.footer.hint` | Add at least one PST file to continue. |
| `start.noPst.title` | No PST files in this folder |
| `start.noPst.body` | {folder} has no .pst files directly inside it. Subfolders are not searched. |
| `start.chooseAnotherFolder` | Choose another folder |
| `files.title` | Files to convert |
| `files.addFiles` | Add PST files |
| `files.addFolder` | Add folder |
| `files.count` | {usable} of {total} files can be converted. |
| `files.col.file` | File |
| `files.col.format` | Format |
| `files.col.size` | Size |
| `files.col.items` | Email items |
| `files.col.notes` | Notes |
| `files.col.actions` | Actions |
| `files.format.unicode` | Unicode |
| `files.format.ansi` | ANSI |
| `files.reading` | Reading folders… |
| `files.items.tooltip` | {total} items in the file, including calendar, contacts and other non-email folders. |
| `files.note.password` | Password-protected |
| `files.note.password.help` | YubinShift can read this file without the password. The password only locks the file in Outlook; the data inside is not encrypted with it. The log records that the file had a password. |
| `files.note.ansi` | Older format (ANSI) |
| `files.note.ansi.help` | Made by Outlook 97–2002. Non-Latin text in the preview message list may look garbled. The message view and the converted email are not affected. |
| `files.note.noEmail` | No email to convert |
| `files.note.noEmail.help` | This file has no items in email folders. It will be skipped. |
| `files.duplicatePath` | Already in the list: {file} |
| `files.preview` | Preview |
| `files.footer.hint` | Files that can't be converted are skipped. |
| `files.noneUsable` | None of these files can be converted. Add another PST file or remove the ones with problems. |
| `preview.title` | Preview |
| `preview.fileSelect.label` | Previewing file |
| `preview.selection` | {selected} of {folders} folders selected · up to {items} items |
| `preview.tree.label` | Folders |
| `preview.tree.notConverted` | Not converted |
| `preview.tree.kind.calendar` | Calendar |
| `preview.tree.kind.contacts` | Contacts |
| `preview.tree.kind.tasks` | Tasks |
| `preview.tree.kind.notes` | Notes |
| `preview.tree.kind.journal` | Journal |
| `preview.tree.kind.other` | Not an email folder |
| `preview.tree.unreadable` | Can't be read |
| `preview.list.label` | Messages in {folder} |
| `preview.list.zimbraPath` | Zimbra folder: {path} |
| `preview.list.notConverted` | Not converted. {kind} items are not part of this version. |
| `preview.list.unfiltered` | Shows every message in this folder. Date and subject filters apply during conversion. |
| `preview.list.ansiNotice` | This file uses the older ANSI format. Non-Latin text in this list may look garbled. The message view and the converted email are not affected. |
| `preview.list.loading` | Loading messages… |
| `preview.list.empty` | This folder is empty. |
| `preview.list.error` | Couldn't read the messages in this folder. |
| `preview.list.range` | {from}–{to} of {total} |
| `preview.list.prevPage` | Previous page |
| `preview.list.nextPage` | Next page |
| `preview.list.noSubject` | (no subject) |
| `preview.list.noSender` | (no sender) |
| `preview.list.unread` | Unread |
| `preview.list.hasAttachments` | Has attachments |
| `preview.list.notConvertedItem` | Not converted |
| `preview.message.placeholder` | Select a message to read it. |
| `preview.message.loading` | Loading message… |
| `preview.message.error` | This message can't be shown. Conversion will try it again; if it fails there too, the log lists it. |
| `preview.message.from` | From |
| `preview.message.to` | To |
| `preview.message.cc` | Cc |
| `preview.message.bcc` | Bcc |
| `preview.message.date` | Date |
| `preview.message.received` | Received |
| `preview.message.unread` | Unread |
| `preview.message.externalBlocked` | External content is blocked. Images, fonts and links from the internet are not loaded, so the sender can't tell you opened this message. |
| `preview.message.inlineImage` | Inline image |
| `preview.message.bodyFrame` | Message body |
| `preview.message.noBody` | This message has no body. |
| `preview.message.attachments` | Attachments ({count}) |
| `preview.message.att.inline` | Inline |
| `preview.message.att.embedded` | Attached email |
| `preview.message.att.byReference` | Not included: linked file |
| `preview.message.att.skipped` | Not included |
| `preview.message.notes` | Conversion notes ({count}) |
| `preview.note.date_missing` | No date found. The converted message uses a fallback date. |
| `preview.note.sender_no_smtp` | The sender has no email address in the PST. |
| `preview.note.recipient_no_smtp` | Some recipients have no email address in the PST. |
| `preview.note.html_from_rtf` | The body was converted from Outlook rich text. |
| `preview.note.text_from_rtf` | The body was converted from Outlook rich text to plain text. |
| `preview.note.rtf_attached` | The original rich text is attached to the converted message. |
| `preview.note.rtf_decompress_failed` | The rich text body couldn't be read. |
| `preview.note.rtf_deencapsulation_failed` | The rich text body couldn't be turned into HTML. |
| `preview.note.embedded_too_deep` | An attached email is nested too deeply and is left out. |
| `preview.note.attachment_by_reference` | An attachment is a link to a file outside the PST and is left out. |
| `preview.note.other` | Other: {key} |
| `preview.footer.hint` | Only checked folders are converted. Checking a folder also checks its subfolders. |
| `preview.footer.noneSelected` | Check at least one folder to continue. |
| `options.title` | Options |
| `options.destination.title` | Destination |
| `options.destination.label` | Save .tgz files to |
| `options.destination.choose` | Choose… |
| `options.destination.empty` | No folder chosen |
| `options.destination.required` | Choose a destination folder. |
| `options.destination.exists` | Already in this folder: {files} |
| `options.destination.existsHelp` | These files will fail unless you replace the existing ones. |
| `options.overwrite.label` | Replace existing files |
| `options.format.title` | Output format |
| `options.format.meta.label` | Email with Zimbra metadata (recommended) |
| `options.format.meta.help` | Keeps read and unread status, flags, drafts and empty folders. Importing the same file again does not create duplicates. Tested with Zimbra 10.1. |
| `options.format.emlOnly.label` | Email only (.eml) |
| `options.format.emlOnly.help` | Use this only if your Zimbra server rejects the recommended format. All email arrives as read, flags and drafts are lost, empty folders are not created, and importing the file twice creates duplicates. |
| `options.filter.title` | Filters (all files) |
| `options.filter.date.label` | Received between |
| `options.filter.date.from` | From |
| `options.filter.date.to` | To |
| `options.filter.date.help` | Both dates are included. Leave a date empty for no limit. |
| `options.filter.date.invalid` | The end date must be on or after the start date. |
| `options.filter.subject.label` | Subject contains |
| `options.filter.subject.placeholder` | Type a word and press Enter |
| `options.filter.subject.help` | Converts messages whose subject contains any of these words. Not case-sensitive. |
| `options.filter.subject.remove` | Remove keyword {word} |
| `options.filter.clear` | Clear filters |
| `options.summary.title` | What will be converted |
| `options.summary.folders` | {selected} of {folders} folders |
| `options.summary.items` | up to {items} items |
| `options.summary.total` | Total |
| `options.summary.filterNote` | Date and subject filters are applied during conversion, so the final count can be lower. |
| `options.summary.output` | → {file} |
| `options.summary.excluded` | Not converted: {files} |
| `options.summary.replacing` | {count} existing files will be replaced. |
| `options.start` | Start conversion |
| `convert.title` | Converting {current} of {total} files |
| `convert.overall` | {done} of {total} items · {elapsed} elapsed |
| `convert.folder` | Folder: {path} |
| `convert.items` | {done} of {total} items |
| `convert.progress.allFiles` | All files |
| `convert.progress.valueText` | {done} of {total} items |
| `convert.status.waiting` | Waiting |
| `convert.status.converting` | Converting |
| `convert.status.done` | Done · {written} written · {failed} failed |
| `convert.status.doneWithFailures` | Done with failures · {written} written · {failed} failed |
| `convert.status.failed` | Failed: {reason} |
| `convert.status.cancelled` | Cancelled |
| `convert.status.notStarted` | Not started |
| `convert.footer.hint` | Keep the app open until the conversion ends. |
| `convert.cancel` | Cancel conversion |
| `convert.cancel.title` | Cancel the conversion? |
| `convert.cancel.body` | Conversion stops after the current message. Files already finished are kept, and files that haven't started are skipped. |
| `convert.cancel.keep` | Keep converting |
| `convert.cancel.confirm` | Cancel conversion |
| `convert.cancelling` | Stopping after the current message… |
| `convert.cancellingButton` | Cancelling… |
| `convert.quit.title` | Quit while converting? |
| `convert.quit.body` | Conversion stops after the current message, then YubinShift closes. Files already finished are kept, and files that haven't started are skipped. |
| `convert.quit.confirm` | Cancel and quit |
| `convert.quit.stopping` | Stopping… |
| `results.title.finished` | Conversion finished |
| `results.title.problems` | Conversion finished with problems |
| `results.title.cancelled` | Conversion cancelled |
| `results.title.stopped` | Conversion stopped |
| `results.stopped.body` | YubinShift couldn't write to the destination folder, so the remaining files were not converted. |
| `results.summary` | {converted} converted, {failed} failed, {notStarted} not started. Saved to {folder} |
| `results.summaryCancelled` | {converted} converted, {failed} failed, {cancelled} cancelled, {notStarted} not started. Saved to {folder} |
| `results.openFolder` | Open destination folder |
| `results.openLog` | Open log |
| `results.written` | Written |
| `results.skippedFilter` | Skipped by filter |
| `results.skippedNotEmail` | Not email |
| `results.failed` | Failed |
| `results.duration` | Took {duration} |
| `results.failedHelp` | {count} items couldn't be converted. The log lists each one with the reason. |
| `results.folders` | Folders ({count}) |
| `results.folders.col.folder` | Folder |
| `results.folders.col.items` | Items |
| `results.notConvertedFolder` | Not converted: {folder} |
| `results.notConvertedFolderKind` | Not converted: {folder} ({kind}) |
| `results.cancelled.item` | Cancelled. No new .tgz file was created for this file. |
| `results.finishedBeforeCancel` | Finished before the cancel took effect. |
| `results.cancelled.kept` | The existing {file} was not changed. |
| `results.notStarted` | Not started |
| `results.import.title` | Import into Zimbra |
| `results.import.step1` | Copy the .tgz file to a computer that can reach your Zimbra server. |
| `results.import.step2` | On the Zimbra server, import it into the mailbox as the zimbra user. Replace user@example.invalid with that mailbox and the path with the file's location. |
| `results.import.step2.rest` | The same import works over REST: POST the file to /home/<account>/?fmt=tgz&resolve=skip. |
| `results.import.step3` | Zimbra doesn't report skipped messages. After the import, compare each folder's message count in Zimbra with the log. |
| `results.import.copy` | Copy command |
| `results.import.copied` | Copied |
| `results.import.largeWarning` | Large files haven't been tested yet. A long import can hit upload or time limits on the server or on a proxy in front of it. |
| `results.import.metaNote` | If an import stops partway, run it again. Messages already imported are skipped. |
| `results.import.emlOnlyWarning` | Email-only files create duplicates when imported twice. If an import stops partway, delete what was imported before trying again. |
| `results.startOver` | Start over |
| `error.open` | Can't open this file. Check that it still exists and isn't open in another program. |
| `error.notPst` | This isn't a PST file that YubinShift can read. |
| `error.pst` | This PST file is damaged and can't be read. |
| `error.panicked` | YubinShift hit an error while reading this file. |
| `error.write` | Couldn't write to the destination folder. Check that you can save files there. |
| `error.diskFull` | The destination drive is full. Free up space or choose another folder. |
| `error.outputExists` | {file} already exists in the destination folder. |
| `error.unknownFolder` | A folder in this file changed since it was opened. Open the file again. |
| `error.sessionClosed` | The file was closed. Open the preview again. |
| `error.internal` | Something went wrong in YubinShift. Try again; if it keeps happening, report it with the log. |

## 7. Tema terang/gelap

- Tema mengikuti sistem (`prefers-color-scheme`); tidak ada tombol tema di v1 (D6). Iframe body HTML selalu berlatar putih dan teks hitam bawaan email, dengan bingkai, karena warna email tidak bisa diandalkan di latar gelap.
- Token (CSS variable; nama yang sama dipakai Tailwind/shadcn di implementasi):

| Token | Terang | Gelap | Pemakaian |
|---|---|---|---|
| `--bg` | `#F5F6F8` | `#12161C` | Latar jendela |
| `--surface` | `#FFFFFF` | `#1A2029` | Panel, kartu |
| `--surface-2` | `#EDF0F4` | `#232A35` | Header tabel, baris terpilih (+ garis kiri) |
| `--border` | `#7A8494` | `#66748A` | Batas kontrol (input, checkbox) |
| `--divider` | `#D9DEE5` | `#2E3744` | Garis pemisah dekoratif |
| `--text` | `#1B2230` | `#E6EAF0` | Teks utama |
| `--text-muted` | `#545F6E` | `#A7B1BE` | Teks sekunder |
| `--primary` | `#2B4C7E` | `#8DB0E6` | Tombol utama, langkah aktif |
| `--on-primary` | `#FFFFFF` | `#0E1520` | Teks di tombol utama |
| `--accent` | `#B4442C` | `#F0957E` | Tanda merek saja (bukan status) |
| `--focus` | `#1F6FEB` | `#79B0FF` | Ring fokus |
| `--danger` | `#B42318` | `#F28B82` | Error, aksi bahaya |
| `--warning` | `#8A5300` | `#E6B44C` | Peringatan |
| `--success` | `#1E7A46` | `#6FCF97` | Selesai |
| `--info-bg` | `#E7EFFA` | `#1D2A3D` | Banner info |
| `--warning-bg` | `#FFF3DA` | `#33290F` | Banner peringatan |
| `--danger-bg` | `#FDECEA` | `#3A1E1C` | Banner error |

- Kontras diperiksa dengan `contrast-check.py` (antislop-human). Semua lolos AA:

| Pasangan | Terang | Gelap |
|---|---|---|
| `--text` di `--bg` / `--surface` / `--surface-2` | 14.73 / 15.93 / 13.94 | 15.03 / 13.56 / 11.96 |
| `--text-muted` di `--bg` / `--surface` / `--surface-2` | 6.00 / 6.48 / 5.67 | 8.36 / 7.54 / 6.65 |
| `--primary` (teks/tautan) di `--surface` | 8.61 | 7.40 |
| `--on-primary` di `--primary` | 8.61 | 8.27 |
| `--danger` di `--surface` / `--danger-bg` | 6.57 / 5.75 | 6.85 / 6.36 |
| `--warning` di `--surface` / `--warning-bg` | 6.33 / 5.75 | 8.57 / 7.51 |
| `--success` di `--surface` | 5.35 | 8.61 |
| `--text` / `--text-muted` di `--info-bg` | 13.75 / 5.60 | 11.99 / 6.67 |
| `--border` (non-teks, min 3:1) di `--surface` / `--bg` / `--surface-2` | 3.78 / 3.50 / 3.31 | 3.45 / 3.83 / 3.05 |
| `--focus` (non-teks) di `--surface` / `--bg` | 4.63 / 4.29 | 7.38 / 8.18 |

- Status tidak pernah hanya warna: selalu ikon + teks (Done, Failed, Waiting, Not converted, Password-protected).
- Font: font sistem (`"Segoe UI", -apple-system, BlinkMacSystemFont, Ubuntu, "Noto Sans", "DejaVu Sans", system-ui, sans-serif`); angka di tabel/progress `font-variant-numeric: tabular-nums`. Tidak ada font dari luar. Ukuran dasar 14px, judul langkah 20px.
- `prefers-reduced-motion: reduce`: spinner diganti ikon statis + teks, bar progress tanpa animasi garis.
- Kursor: `pointer` untuk semua kontrol aktif, `not-allowed` untuk yang nonaktif.

## 8. Keterbatasan yang diketahui

- **PST ANSI**: kolom `subject`/`sender` di daftar pesan di-decode Windows-1252, jadi teks non-Latin bisa rusak (APIN-490). Detail pesan dan `.eml` tidak terdampak. UI hanya memberi tahu (`files.note.ansi.help`, `preview.list.ansiNotice`), tanpa workaround.
- **Tanggal di daftar** = `PR_MESSAGE_DELIVERY_TIME`; filter dan `.meta` memakai rantai cadangan (`mime::meta_date_unix`). Pesan yang daftarnya `—` tetap bisa lolos filter tanggal.
- **Gambar inline dan lampiran** tidak bisa dibuka di Preview (core tidak mengirim datanya).
- **Arsip besar** belum diuji import-nya di Zimbra; panduan hanya memberi peringatan tanpa angka.

## 9. Keputusan owner

Lihat komentar final APIN-495 (D1–D7). Ringkasnya: D1 seleksi folder (C1), D2 nama keluaran sama (C2), D3 laporan batal (C3), D4 berhenti saat `Write`, D5 PST tanpa email dilewati, D6 tema ikut sistem, D7 simpan folder tujuan terakhir.
