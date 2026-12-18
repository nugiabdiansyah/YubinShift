//! Fixture PST sintetis, dibuat oleh kode tes lewat writer `pstsmith` (tanpa file biner PST di
//! repo). Semua nama, alamat, dan isi dikarang (`example.test`). Dipakai lewat
//! `#[path = "../../../tests/fixtures/synthetic.rs"] mod synthetic;` dari tes integrasi core
//! dan CLI. Isi dan lisensinya dijelaskan di `tests/fixtures/README.md`.
#![allow(dead_code)]

use pstsmith::{
    UnicodePstAttachedMessage, UnicodePstAttachment, UnicodePstBatchMessage, UnicodePstImportance,
    UnicodePstMessage, UnicodePstNamedProperty, UnicodePstProperty, UnicodePstPropertyName,
    UnicodePstRecipient, UnicodePstRecipientType, UnicodePstSender, UnicodePstValue,
    UnicodePstWriter, guid_bytes,
};
use std::{cell::Cell, io, path::Path};

const FT_2024: i64 = 133_485_408_000_000_000; // 2024-01-01T00:00:00Z
const HOUR: i64 = 36_000_000_000;

/// Detik epoch untuk `FT_2024 + h * HOUR`.
pub fn unix_of_hour(h: i64) -> i64 {
    (FT_2024 + h * HOUR) / 10_000_000 - 11_644_473_600
}

thread_local!(static CTR: Cell<u64> = const { Cell::new(1) });

fn next_id() -> &'static str {
    let n = CTR.with(|c| {
        let v = c.get();
        c.set(v + 1);
        v
    });
    Box::leak(format!("<syn-{n}@example.test>").into_boxed_str())
}

fn to_list() -> [UnicodePstRecipient<'static>; 3] {
    let r = |name, email, recipient_type| UnicodePstRecipient {
        name,
        email,
        recipient_type,
        properties: &[],
    };
    [
        r(
            "Budi Contoh",
            "budi@example.test",
            UnicodePstRecipientType::To,
        ),
        r(
            "Citra 日本",
            "citra@example.test",
            UnicodePstRecipientType::Cc,
        ),
        r(
            "Dewi Rahasia",
            "dewi@example.test",
            UnicodePstRecipientType::Bcc,
        ),
    ]
}

fn base<'a>(
    subject: &'a str,
    body: &'a str,
    hour: i64,
    recips: &'a [UnicodePstRecipient<'a>],
) -> UnicodePstMessage<'a> {
    let t = FT_2024 + hour * HOUR;
    UnicodePstMessage {
        message_class: "IPM.Note",
        subject,
        sender: Some(UnicodePstSender {
            name: "Alice Contoh",
            email: "alice@example.test",
            address_type: "SMTP",
        }),
        recipients: recips,
        body,
        html_body: None,
        message_id: Some(next_id()),
        delivery_time: Some(t),
        creation_time: t,
        last_modification_time: t,
        unsent: false,
        properties: &[],
        named_properties: &[],
        search_key: None,
        is_read: true,
        importance: UnicodePstImportance::Normal,
        client_submit_time: Some(t - HOUR / 60),
        categories: &[],
        transport_headers: None,
    }
}

fn att<'a>(filename: &'a str, mime: &'a str, data: &'a [u8]) -> UnicodePstAttachment<'a> {
    UnicodePstAttachment {
        filename,
        mime_type: mime,
        content_id: None,
        data,
        stream: None,
        hidden: false,
        attached_message: None,
    }
}

/// Isi lampiran besar yang dihasilkan deterministik (bukan acak).
pub fn big_attachment() -> Vec<u8> {
    (0..300 * 1024u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect()
}

const NONE: [UnicodePstAttachment<'static>; 0] = [];

fn put(
    w: &mut UnicodePstWriter,
    folder: &[&str],
    m: UnicodePstMessage<'_>,
    atts: &[UnicodePstAttachment<'_>],
) -> io::Result<()> {
    w.append_many_in_folder_with_attachments(
        folder,
        &[UnicodePstBatchMessage {
            message: m,
            attachments: atts,
        }],
    )
}

/// Tulis fixture ke `path`. Jumlah item per folder (untuk tes):
/// Inbox 9, Inbox/Proyek 2026 1, Sent Items 1, Deleted Items 1, Drafts 1, `Arsip – 日本語` 1,
/// `A/B folder` 1, folder bernama panjang di bawah Inbox 1, `Parent Kosong/Anak` 1,
/// Contacts 1 (kontak, di luar lingkup v1).
pub fn build(path: &Path) -> io::Result<()> {
    CTR.with(|c| c.set(1));
    let mut w = UnicodePstWriter::create(path)?;
    w.set_store_display_name("Synthetic Fixture")?;
    fill(&mut w)?;
    w.close()
}

fn fill(w: &mut UnicodePstWriter) -> io::Result<()> {
    let to = to_list();

    // ---- Inbox ----
    let m1 = base(
        "Plain text only",
        "Halo,\r\nini pesan teks biasa.\r\n",
        0,
        &to,
    );
    let mut m2 = base("Rapat – 会議 ✓ HTML", "Versi teks dari HTML", 1, &to);
    m2.html_body = Some("<html><body><p>Halo <b>dunia</b> – 会議 ✓</p></body></html>");
    m2.is_read = false;

    let big = big_attachment();
    let mut m3 = base("Dengan lampiran", "Lihat lampiran.", 2, &to);
    m3.html_body = Some("<html><body><p>Gambar: <img src=\"cid:logo123\"></p></body></html>");
    let m3_att = [
        att("catatan.txt", "text/plain", b"isi lampiran teks\r\n"),
        att("data biner ü.bin", "application/octet-stream", &big),
        UnicodePstAttachment {
            content_id: Some("logo123"),
            hidden: true,
            ..att("logo.png", "image/png", b"\x89PNG\r\n\x1a\nfake")
        },
        att("kosong.dat", "application/octet-stream", b""),
    ];

    let inner_to = [UnicodePstRecipient {
        name: "Eko",
        email: "eko@example.test",
        recipient_type: UnicodePstRecipientType::To,
        properties: &[],
    }];
    let inner = base("Pesan tersemat", "Isi pesan tersemat", -24, &inner_to);
    let m4 = base(
        "Meneruskan pesan sebagai lampiran",
        "Lihat pesan terlampir.",
        3,
        &to,
    );
    let m4_att = [UnicodePstAttachment {
        attached_message: Some(Box::new(UnicodePstAttachedMessage {
            message: inner,
            attachments: vec![att(
                "nested.txt",
                "text/plain",
                b"lampiran di dalam pesan tersemat",
            )],
        })),
        ..att("Pesan tersemat", "", b"")
    }];

    let headers = "Received: from mx.example.test by mail.example.test; Mon, 1 Jan 2024 04:00:00 +0000\r\nFrom: Alice Contoh <alice@example.test>\r\nTo: Budi Contoh <budi@example.test>\r\nSubject: =?UTF-8?B?QmFsYXNhbjogaGVhZGVyIGFzbGk=?=\r\nDate: Mon, 1 Jan 2024 11:00:00 +0700\r\nMessage-ID: <orig-123@example.test>\r\nIn-Reply-To: <parent-1@example.test>\r\nReferences: <root-0@example.test> <parent-1@example.test>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"b1\"\r\nX-Custom: keep-me\r\n\r\n";
    let thread_props = [
        UnicodePstProperty {
            id: 0x1042,
            value: UnicodePstValue::Unicode("<parent-1@example.test>"),
        },
        UnicodePstProperty {
            id: 0x1039,
            value: UnicodePstValue::Unicode("<root-0@example.test> <parent-1@example.test>"),
        },
    ];
    let mut m5 = base("Balasan: header asli", "Isi balasan", 4, &to);
    m5.transport_headers = Some(headers);
    m5.message_id = Some("<orig-123@example.test>");
    m5.properties = &thread_props;

    let rtf_html = r"{\rtf1\ansi\ansicpg1252\fromhtml1 \deff0{\fonttbl{\f0\fswiss Arial;}}{\*\htmltag19 <html>}{\*\htmltag34 <body>}{\*\htmltag64 <p>}\htmlrtf {\htmlrtf0 Halo dari RTF \'e9 \u26085?\htmlrtf }\htmlrtf0 {\*\htmltag72 </p>}{\*\htmltag42 </body>}{\*\htmltag27 </html>}}";
    let rtf_html_c = compressed_rtf::compress_rtf(rtf_html).map_err(io::Error::other)?;
    let rtf_props = [UnicodePstProperty {
        id: 0x1009,
        value: UnicodePstValue::Binary(&rtf_html_c),
    }];
    let mut m6 = base("RTF berisi HTML", "Halo dari RTF é 日", 5, &to);
    m6.properties = &rtf_props;

    let rtf_native = r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Calibri;}}\f0\fs22 Teks {\b tebal} RTF asli\par Baris dua\par}";
    let rtf_native_c = compressed_rtf::compress_rtf(rtf_native).map_err(io::Error::other)?;
    let rtf_native_props = [UnicodePstProperty {
        id: 0x1009,
        value: UnicodePstValue::Binary(&rtf_native_c),
    }];
    let mut m7 = base("RTF asli", "Teks tebal RTF asli\r\nBaris dua", 6, &to);
    m7.properties = &rtf_native_props;

    let flag_props = [
        UnicodePstProperty {
            id: 0x1090,
            value: UnicodePstValue::Integer32(2),
        },
        UnicodePstProperty {
            id: 0x1081,
            value: UnicodePstValue::Integer32(104),
        },
    ];
    let mut m8 = base("Diberi flag dan diteruskan", "flag", 7, &to);
    m8.properties = &flag_props;

    // RTF "MELA" dengan RawSize yang tidak cocok: memicu panic di compressed-rtf bila dipanggil
    // tanpa validasi. Tanpa body teks, jadi RTF dipakai sebagai cadangan teks.
    let mut mela = vec![0u8; 16];
    mela[0..4].copy_from_slice(&24u32.to_le_bytes());
    mela[4..8].copy_from_slice(&1000u32.to_le_bytes());
    mela[8..12].copy_from_slice(b"MELA");
    mela.extend_from_slice(br"{\rtf1 isi cadangan}");
    let mela_props = [UnicodePstProperty {
        id: 0x1009,
        value: UnicodePstValue::Binary(&mela),
    }];
    let mut m9 = base("RTF MELA rusak", "", 8, &to);
    m9.properties = &mela_props;

    w.append_many_in_folder_with_attachments(
        &["Inbox"],
        &[
            UnicodePstBatchMessage {
                message: m1,
                attachments: &NONE,
            },
            UnicodePstBatchMessage {
                message: m2,
                attachments: &NONE,
            },
            UnicodePstBatchMessage {
                message: m3,
                attachments: &m3_att,
            },
            UnicodePstBatchMessage {
                message: m4,
                attachments: &m4_att,
            },
            UnicodePstBatchMessage {
                message: m5,
                attachments: &NONE,
            },
            UnicodePstBatchMessage {
                message: m6,
                attachments: &NONE,
            },
            UnicodePstBatchMessage {
                message: m7,
                attachments: &NONE,
            },
            UnicodePstBatchMessage {
                message: m8,
                attachments: &NONE,
            },
            UnicodePstBatchMessage {
                message: m9,
                attachments: &NONE,
            },
        ],
    )?;

    // ---- folder lain ----
    put(
        w,
        &["Inbox", "Proyek 2026"],
        base("Di subfolder", "subfolder", 9, &to),
        &NONE,
    )?;
    put(
        w,
        &["Sent Items"],
        base("Terkirim", "pesan terkirim", 10, &to),
        &NONE,
    )?;
    put(
        w,
        &["Deleted Items"],
        base("Terhapus", "pesan terhapus", 11, &to),
        &NONE,
    )?;
    let mut draft = base("Draf tanpa pengirim", "draf", 12, &to);
    draft.sender = None;
    draft.delivery_time = None;
    draft.client_submit_time = None;
    draft.unsent = true;
    put(w, &["Drafts"], draft, &NONE)?;
    put(
        w,
        &["Arsip – 日本語"],
        base("Folder non-ASCII", "x", 13, &to),
        &NONE,
    )?;
    put(
        w,
        &["A/B folder"],
        base("Folder bergaris miring", "x", 14, &to),
        &NONE,
    )?;
    put(
        w,
        &[
            "Inbox",
            "Laporan tahunan 日本語 ☕ café Laporan tahunan 日本語 ☕ café Laporan tahunan 日本語 ☕ café",
        ],
        base("Path lebih dari 100 byte", "x", 15, &to),
        &NONE,
    )?;
    put(
        w,
        &["Parent Kosong", "Anak"],
        base("Anak dari folder kosong", "x", 16, &to),
        &NONE,
    )?;

    // ---- kontak: di luar lingkup v1 ----
    let addr = guid_bytes(0x0006_2004, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    let cprops = [
        UnicodePstProperty {
            id: 0x3A06,
            value: UnicodePstValue::Unicode("Fajar"),
        },
        UnicodePstProperty {
            id: 0x3A11,
            value: UnicodePstValue::Unicode("Kontak"),
        },
    ];
    let cnamed = [UnicodePstNamedProperty {
        set: addr,
        name: UnicodePstPropertyName::Lid(0x8083),
        value: UnicodePstValue::Unicode("fajar@example.test"),
    }];
    let mut c = base("Fajar Kontak", "", 0, &[]);
    c.message_class = "IPM.Contact";
    c.sender = None;
    c.properties = &cprops;
    c.named_properties = &cnamed;
    put(w, &["Contacts"], c, &NONE)?;
    Ok(())
}

/// Hari (UTC) tengah hari `day` sejak 2024-01-01 (boleh negatif), dalam jam sejak 2024-01-01.
/// Tengah hari supaya tanggal kalender tidak bergeser di zona waktu lokal sampai ±11 jam.
const fn noon(day: i64) -> i64 {
    day * 24 + 12
}

/// Pesan di folder `Laporan Harian` (nama folder atas): (hari sejak 2024-01-01, subjek).
pub const DAILY: [(i64, &str); 8] = [
    (-1, "Laporan 2023-12-31"),
    (0, "Laporan 2024-01-01"),
    (14, "Slip GAJI Januari"),
    (30, "Laporan 2024-01-31"),
    (31, "Laporan 2024-02-01"),
    (45, "Rapat Straße Februari"),
    (60, "Laporan 2024-03-01"),
    (90, "Tanpa kata kunci"),
];

/// Jumlah pesan di folder `Paging` pada fixture yang diperluas.
pub const PAGING_COUNT: usize = 250;

/// Fixture yang diperluas: isi `build` ditambah
/// - `Laporan Harian` (8 pesan tengah hari UTC, tersebar 2023-12-31 sampai 2024-03-30, lihat
///   `DAILY`) dengan subfolder `Laporan Harian/Arsip` (2 pesan),
/// - `Paging` (`PAGING_COUNT` pesan, subjek `Item 001`...) untuk uji paging.
///
/// Jumlah item: total `inspect` 18 + 8 + 2 + 250 = 278.
pub fn build_extended(path: &Path) -> io::Result<()> {
    CTR.with(|c| c.set(1));
    let mut w = UnicodePstWriter::create(path)?;
    w.set_store_display_name("Synthetic Fixture")?;
    fill(&mut w)?;
    let to = to_list();
    for (day, subject) in DAILY {
        put(
            &mut w,
            &["Laporan Harian"],
            base(subject, "isi harian", noon(day), &to),
            &NONE,
        )?;
    }
    for (day, subject) in [(20, "Arsip A"), (21, "Arsip B")] {
        put(
            &mut w,
            &["Laporan Harian", "Arsip"],
            base(subject, "isi arsip", noon(day), &to),
            &NONE,
        )?;
    }
    let subjects: Vec<String> = (1..=PAGING_COUNT).map(|i| format!("Item {i:03}")).collect();
    let batch: Vec<UnicodePstBatchMessage<'_>> = subjects
        .iter()
        .enumerate()
        .map(|(i, subject)| UnicodePstBatchMessage {
            message: base(subject, "isi paging", noon(i as i64 % 100), &to),
            attachments: &NONE,
        })
        .collect();
    w.append_many_in_folder_with_attachments(&["Paging"], &batch)?;
    w.close()
}
