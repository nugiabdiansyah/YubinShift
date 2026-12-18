//! Konversi epoch UTC ↔ tanggal sipil tanpa dependency: format RFC 3339 untuk log dan pembacaan
//! `Date` RFC 2822 untuk preview. Algoritma `days_from_civil`/`civil_from_days` (domain publik).

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `2024-01-01T00:00:00Z` untuk epoch detik UTC.
pub fn format_rfc3339_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn zone_minutes(z: &str) -> Option<i64> {
    let named = match z.to_ascii_lowercase().as_str() {
        "gmt" | "ut" | "utc" | "z" => Some(0),
        "est" | "cdt" => Some(-300),
        "edt" => Some(-240),
        "cst" | "mdt" => Some(-360),
        "mst" | "pdt" => Some(-420),
        "pst" => Some(-480),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let sign = match z.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = &z[1..];
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hh: i64 = digits[..2].parse().ok()?;
    let mm: i64 = digits[2..].parse().ok()?;
    Some(sign * (hh * 60 + mm))
}

/// Nilai header `Date` RFC 2822 (`Mon, 1 Jan 2024 11:00:00 +0700`) menjadi epoch UTC.
/// `None` bila tidak bisa dibaca.
pub fn parse_rfc2822(value: &str) -> Option<i64> {
    // Komentar `(...)` di akhir dibuang.
    let v = value.split('(').next().unwrap_or("").trim();
    let v = match v.split_once(',') {
        Some((_, rest)) => rest.trim(),
        None => v,
    };
    let mut it = v.split_whitespace();
    let day: u32 = it.next()?.parse().ok()?;
    let mon_s = it.next()?.to_ascii_lowercase();
    let mon = u32::try_from(MONTHS.iter().position(|m| mon_s.starts_with(m))?).ok()? + 1;
    let year_s = it.next()?;
    let mut year: i64 = year_s.parse().ok()?;
    if year_s.len() <= 2 {
        year += if year < 50 { 2000 } else { 1900 };
    } else if year_s.len() == 3 {
        year += 1900;
    }
    let mut hms = it.next()?.split(':');
    let h: i64 = hms.next()?.parse().ok()?;
    let mi: i64 = hms.next()?.parse().ok()?;
    let s: i64 = hms.next().map_or(Some(0), |s| s.parse().ok())?;
    let zone = zone_minutes(it.next().unwrap_or("+0000"))?;
    if !(1..=31).contains(&day) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let days = days_from_civil(year, mon, day);
    Some(days * 86_400 + h * 3600 + mi * 60 + s - zone * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rfc3339() {
        assert_eq!(format_rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_rfc3339_utc(1_704_067_200), "2024-01-01T00:00:00Z");
        assert_eq!(format_rfc3339_utc(1_709_164_799), "2024-02-28T23:59:59Z");
        assert_eq!(format_rfc3339_utc(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(format_rfc3339_utc(-1), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn parses_rfc2822() {
        assert_eq!(
            parse_rfc2822("Mon, 1 Jan 2024 11:00:00 +0700"),
            Some(1_704_067_200 + 4 * 3600)
        );
        assert_eq!(parse_rfc2822("1 Jan 2024 00:00 GMT"), Some(1_704_067_200));
        assert_eq!(
            parse_rfc2822("Tue, 02 Jan 24 00:00:00 -0100 (CET)"),
            Some(1_704_067_200 + 86_400 + 3600)
        );
        assert_eq!(parse_rfc2822("bukan tanggal"), None);
        assert_eq!(parse_rfc2822("32 Jan 2024 00:00:00 +0000"), None);
    }
}
