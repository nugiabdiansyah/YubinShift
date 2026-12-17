//! RTF terkompresi (`PR_RTF_COMPRESSED`), de-enkapsulasi HTML dari RTF (MS-OXRTFEX), dan
//! ekstraksi teks. Aturan: ADR 0001, bagian "Body" dan syarat 4.
//!
//! `compressed_rtf::decompress_rtf` bisa panic pada data rusak, jadi data divalidasi dulu dan
//! pemanggilannya tetap dibungkus `catch_unwind`.

use std::panic::{AssertUnwindSafe, catch_unwind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtfError {
    TooShort,
    UnknownType,
    SizeMismatch,
    Corrupt,
}

/// Dekompresi RTF MS-OXRTFCP. Hasilnya byte RTF (bukan string).
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, RtfError> {
    let (Some(size), Some(raw), Some(kind)) = (
        data.get(0..4).and_then(le_u32),
        data.get(4..8).and_then(le_u32),
        data.get(8..12),
    ) else {
        return Err(RtfError::TooShort);
    };
    if data.len() < 16 {
        return Err(RtfError::TooShort);
    }
    let total = (size as usize)
        .checked_add(4)
        .ok_or(RtfError::SizeMismatch)?;
    if kind == b"MELA" {
        // Tidak terkompresi: ambil sendiri, jangan lewat crate (panic bila RawSize tidak cocok).
        let end = 16usize.saturating_add(raw as usize).min(data.len());
        return data
            .get(16..end)
            .map(<[u8]>::to_vec)
            .ok_or(RtfError::Corrupt);
    }
    if kind != b"LZFu" {
        return Err(RtfError::UnknownType);
    }
    let slice = data.get(..total).ok_or(RtfError::SizeMismatch)?;
    let res = catch_unwind(AssertUnwindSafe(|| compressed_rtf::decompress_rtf(slice)));
    match res {
        // Crate memetakan byte 1:1 ke U+0000..U+00FF.
        Ok(Ok(s)) => Ok(s.chars().map(|c| c as u32 as u8).collect()),
        _ => Err(RtfError::Corrupt),
    }
}

fn le_u32(b: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(b.try_into().ok()?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtfKind {
    /// `\fromhtml1`: HTML dibungkus di dalam RTF.
    FromHtml,
    /// `\fromtext`: RTF hasil teks biasa.
    FromText,
    Native,
}

pub fn kind(rtf: &[u8]) -> RtfKind {
    let head = rtf.get(..rtf.len().min(1024)).unwrap_or_default();
    let has = |needle: &[u8]| head.windows(needle.len()).any(|w| w == needle);
    if has(b"\\fromhtml1") {
        RtfKind::FromHtml
    } else if has(b"\\fromtext") {
        RtfKind::FromText
    } else {
        RtfKind::Native
    }
}

/// Codepage dari `\ansicpgN` di header RTF.
pub fn ansi_codepage(rtf: &[u8]) -> Option<u16> {
    let head = rtf.get(..rtf.len().min(400))?;
    let head = String::from_utf8_lossy(head);
    let p = head.find("\\ansicpg")? + 8;
    head[p..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Html,
    Text,
}

#[derive(Clone, Copy)]
struct Group {
    skip: bool,
    tag: bool,
    htmlrtf: bool,
    uc: usize,
}

struct Out {
    buf: Vec<u8>,
    mode: Mode,
    enc: &'static encoding_rs::Encoding,
}

impl Out {
    fn byte(&mut self, b: u8) {
        match self.mode {
            Mode::Html => self.buf.push(b),
            Mode::Text => {
                let one = [b];
                self.buf
                    .extend_from_slice(self.enc.decode(&one).0.as_bytes());
            }
        }
    }
    fn unicode(&mut self, cp: i64) {
        let cp = if cp < 0 { cp + 65536 } else { cp };
        match self.mode {
            Mode::Html => self.buf.extend_from_slice(format!("&#{cp};").as_bytes()),
            Mode::Text => {
                let c = u32::try_from(cp)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or('\u{FFFD}');
                let mut tmp = [0u8; 4];
                self.buf
                    .extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
            }
        }
    }
    fn raw(&mut self, s: &[u8]) {
        self.buf.extend_from_slice(s);
    }
}

fn run(rtf: &[u8], mode: Mode, enc: &'static encoding_rs::Encoding) -> Option<Vec<u8>> {
    let mut st = vec![Group {
        skip: false,
        tag: false,
        htmlrtf: false,
        uc: 1,
    }];
    let mut out = Out {
        buf: Vec::with_capacity(rtf.len() / 2),
        mode,
        enc,
    };
    let mut i = 0;
    let mut pending_star = false;
    let mut skip_chars = 0usize;
    let mut first_in_group = false;
    // Di mode Html: teks di luar tag hanya keluar bila tidak dalam \htmlrtf. Di mode Text:
    // grup htmltag dilewati, \htmlrtf diabaikan.
    let emit = |g: &Group| !g.skip && (mode == Mode::Text || g.tag || !g.htmlrtf);
    while i < rtf.len() {
        let b = *rtf.get(i)?;
        let g = *st.last()?;
        match b {
            b'{' => {
                st.push(g);
                first_in_group = true;
                pending_star = false;
                i += 1;
            }
            b'}' => {
                st.pop();
                if st.is_empty() {
                    break;
                }
                i += 1;
                first_in_group = false;
            }
            b'\\' => {
                let n = *rtf.get(i + 1)?;
                if n == b'\'' {
                    let hex = std::str::from_utf8(rtf.get(i + 2..i + 4)?).ok()?;
                    let v = u8::from_str_radix(hex, 16).ok()?;
                    if skip_chars > 0 {
                        skip_chars -= 1;
                    } else if emit(&g) {
                        out.byte(v);
                    }
                    i += 4;
                    first_in_group = false;
                    continue;
                }
                if !n.is_ascii_alphabetic() {
                    if n == b'*' {
                        pending_star = true;
                    } else if emit(&g) && matches!(n, b'\\' | b'{' | b'}') {
                        out.byte(n);
                    } else if emit(&g) && n == b'~' {
                        match mode {
                            Mode::Html => out.raw(b"&nbsp;"),
                            Mode::Text => out.raw(b" "),
                        }
                    }
                    i += 2;
                    continue;
                }
                let mut j = i + 1;
                while rtf.get(j).is_some_and(u8::is_ascii_alphabetic) {
                    j += 1;
                }
                let word = rtf.get(i + 1..j)?;
                let mut k = j;
                if rtf.get(k).is_some_and(|c| *c == b'-' || c.is_ascii_digit()) {
                    k += 1;
                    while rtf.get(k).is_some_and(u8::is_ascii_digit) {
                        k += 1;
                    }
                }
                let param: Option<i64> = std::str::from_utf8(rtf.get(j..k)?)
                    .ok()
                    .and_then(|s| s.parse().ok());
                if rtf.get(k) == Some(&b' ') {
                    k += 1;
                }
                let top = st.last_mut()?;
                let dest_start = first_in_group;
                first_in_group = false;
                match word {
                    b"htmltag" if pending_star => {
                        top.tag = true;
                        top.skip = mode == Mode::Text;
                    }
                    b"mhtmltag" if pending_star => top.skip = true,
                    _ if pending_star && dest_start => top.skip = true,
                    b"fonttbl" | b"colortbl" | b"stylesheet" | b"info" | b"pict" => {
                        top.skip = true;
                    }
                    b"htmlrtf" => top.htmlrtf = param != Some(0),
                    b"uc" => top.uc = usize::try_from(param.unwrap_or(1)).unwrap_or(0),
                    b"u" => {
                        if emit(top) {
                            out.unicode(param.unwrap_or(0));
                        }
                        skip_chars = top.uc;
                    }
                    b"par" | b"line" if emit(top) => out.raw(b"\r\n"),
                    b"tab" if emit(top) => out.raw(b"\t"),
                    _ => {}
                }
                pending_star = false;
                i = k;
            }
            b'\r' | b'\n' => i += 1,
            _ => {
                first_in_group = false;
                if skip_chars > 0 {
                    skip_chars -= 1;
                } else if emit(&g) {
                    out.byte(b);
                }
                i += 1;
            }
        }
    }
    Some(out.buf)
}

/// De-enkapsulasi HTML (MS-OXRTFEX) dari RTF `\fromhtml1`. Hasil: byte HTML dalam codepage
/// `\ansicpgN`, karakter `\uN` menjadi `&#N;`. `None` bila bukan RTF `\fromhtml1` atau RTF rusak.
pub fn deencapsulate_html(rtf: &[u8]) -> Option<Vec<u8>> {
    if kind(rtf) != RtfKind::FromHtml {
        return None;
    }
    run(rtf, Mode::Html, encoding_rs::WINDOWS_1252)
}

/// Teks polos dari RTF (cadangan bila `PR_BODY` tidak ada).
pub fn plain_text(rtf: &[u8]) -> Option<String> {
    let enc = ansi_codepage(rtf)
        .and_then(codepage::to_encoding)
        .unwrap_or(encoding_rs::WINDOWS_1252);
    let bytes = run(rtf, Mode::Text, enc)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML_RTF: &str = r"{\rtf1\ansi\ansicpg1252\fromhtml1 \deff0{\fonttbl{\f0\fswiss Arial;}}{\*\htmltag19 <html>}{\*\htmltag34 <body>}{\*\htmltag64 <p>}\htmlrtf {\htmlrtf0 Halo dari RTF \'e9 \u26085?\htmlrtf }\htmlrtf0 {\*\htmltag72 </p>}{\*\htmltag42 </body>}{\*\htmltag27 </html>}}";

    #[test]
    fn deencapsulates_html() {
        let out = deencapsulate_html(HTML_RTF.as_bytes()).expect("html");
        let s = String::from_utf8_lossy(&out).into_owned();
        assert!(
            s.contains("<html>") && s.contains("<p>") && s.contains("</html>"),
            "{s}"
        );
        assert!(s.contains("Halo dari RTF"), "{s}");
        assert!(s.contains("&#26085;"), "{s}");
        assert_eq!(ansi_codepage(HTML_RTF.as_bytes()), Some(1252));
    }

    #[test]
    fn native_rtf_is_not_html() {
        let rtf = br"{\rtf1\ansi\deff0 Teks {\b tebal}\par}";
        assert_eq!(kind(rtf), RtfKind::Native);
        assert!(deencapsulate_html(rtf).is_none());
    }

    #[test]
    fn plain_text_from_rtf() {
        let rtf = br"{\rtf1\ansi\ansicpg1252{\fonttbl{\f0 Calibri;}}\f0 Teks {\b tebal} caf\'e9 \u26085?\par Baris dua}";
        let t = plain_text(rtf).expect("text");
        assert!(t.contains("Teks tebal caf\u{e9} \u{65e5}"), "{t:?}");
        assert!(t.contains("\r\nBaris dua"), "{t:?}");
        assert!(!t.contains("Calibri"));
    }

    #[test]
    fn rejects_short_and_inconsistent_data_without_panic() {
        assert_eq!(decompress(b"abc"), Err(RtfError::TooShort));
        assert_eq!(decompress(&[0u8; 15]), Err(RtfError::TooShort));
        let mut bad = vec![0u8; 20];
        bad[8..12].copy_from_slice(b"WXYZ");
        assert_eq!(decompress(&bad), Err(RtfError::UnknownType));
        // LZFu dengan CompSize lebih besar dari data.
        let mut lz = vec![0u8; 20];
        lz[0..4].copy_from_slice(&1000u32.to_le_bytes());
        lz[8..12].copy_from_slice(b"LZFu");
        assert_eq!(decompress(&lz), Err(RtfError::SizeMismatch));
    }

    #[test]
    fn mela_with_wrong_raw_size_does_not_panic() {
        // RawSize (1000) lebih besar dari data: crate akan panic, kita memotong sendiri.
        let mut d = vec![0u8; 16];
        d[0..4].copy_from_slice(&20u32.to_le_bytes());
        d[4..8].copy_from_slice(&1000u32.to_le_bytes());
        d[8..12].copy_from_slice(b"MELA");
        d.extend_from_slice(b"{\\rtf1 hi}");
        assert_eq!(decompress(&d).expect("mela"), b"{\\rtf1 hi}");
    }

    #[test]
    fn lzfu_roundtrip() {
        let c = compressed_rtf::compress_rtf(HTML_RTF).expect("compress");
        assert_eq!(decompress(&c).expect("lzfu"), HTML_RTF.as_bytes());
    }
}
