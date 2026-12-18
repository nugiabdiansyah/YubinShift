//! Tanggal CLI: `YYYY-MM-DD` dibaca sebagai tengah malam zona waktu lokal lalu dikonversi ke
//! epoch UTC. Core hanya menerima epoch UTC.

use chrono::{DateTime, Local, LocalResult, NaiveDate, NaiveDateTime, TimeZone};

/// `YYYY-MM-DD` yang ketat (empat digit tahun, dua digit bulan dan hari).
pub fn parse_date(s: &str) -> Result<NaiveDate, String> {
    let b = s.as_bytes();
    let shape_ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !shape_ok {
        return Err("format tanggal harus YYYY-MM-DD".into());
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| "tanggal tidak valid".into())
}

/// Tengah malam `date` di zona waktu lokal, sebagai epoch UTC.
pub fn local_midnight_utc(date: NaiveDate) -> i64 {
    midnight_utc(date, |ndt| Local.from_local_datetime(&ndt))
}

/// Inti penghitungan, dengan pencarian zona waktu yang bisa diganti di tes:
/// - waktu lokal tunggal: dipakai;
/// - ambigu (jam mundur karena DST): instan paling awal;
/// - tidak ada (celah DST): instan valid paling awal sesudahnya, dicari per detik sampai 24 jam.
fn midnight_utc<Tz: TimeZone>(
    date: NaiveDate,
    lookup: impl Fn(NaiveDateTime) -> LocalResult<DateTime<Tz>>,
) -> i64 {
    let midnight = date.and_time(chrono::NaiveTime::MIN);
    match lookup(midnight) {
        LocalResult::Single(t) => t.timestamp(),
        LocalResult::Ambiguous(a, b) => a.timestamp().min(b.timestamp()),
        LocalResult::None => {
            for secs in 1..=24 * 3600 {
                let t = midnight + chrono::Duration::seconds(secs);
                match lookup(t) {
                    LocalResult::Single(t) => return t.timestamp(),
                    LocalResult::Ambiguous(a, b) => return a.timestamp().min(b.timestamp()),
                    LocalResult::None => {}
                }
            }
            // Tidak mungkin pada zona waktu nyata; anggap UTC daripada gagal.
            midnight.and_utc().timestamp()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, NaiveTime, Utc};

    fn d(s: &str) -> NaiveDate {
        parse_date(s).expect("tanggal")
    }

    #[test]
    fn parses_strict_dates() {
        assert!(parse_date("2024-01-31").is_ok());
        for bad in [
            "2024-1-31",
            "24-01-31",
            "2024/01/31",
            "2024-02-30",
            "",
            "2024-01-31x",
            "+024-01-31",
        ] {
            assert!(parse_date(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn fixed_offset_midnight_is_shifted_to_utc() {
        let wib = FixedOffset::east_opt(7 * 3600).expect("offset");
        let t = midnight_utc(d("2024-01-01"), |n| wib.from_local_datetime(&n));
        assert_eq!(
            t,
            1_704_067_200 - 7 * 3600,
            "2024-01-01 00:00 WIB = 2023-12-31 17:00Z"
        );
        let utc = midnight_utc(d("2024-01-01"), |n| Utc.from_local_datetime(&n));
        assert_eq!(utc, 1_704_067_200);
    }

    #[test]
    fn missing_midnight_uses_the_first_valid_instant_after_the_gap() {
        // Celah: 00:00:00 sampai 00:59:59 tidak ada (seperti DST yang melompat tengah malam).
        let utc = Utc;
        let t = midnight_utc(d("2024-03-10"), |n| {
            if n.time() < NaiveTime::from_hms_opt(1, 0, 0).expect("t") {
                LocalResult::None
            } else {
                utc.from_local_datetime(&n)
            }
        });
        assert_eq!(
            t,
            d("2024-03-10")
                .and_hms_opt(1, 0, 0)
                .expect("t")
                .and_utc()
                .timestamp()
        );
    }

    #[test]
    fn ambiguous_midnight_uses_the_earlier_instant() {
        let plus2 = FixedOffset::east_opt(2 * 3600).expect("o");
        let plus1 = FixedOffset::east_opt(3600).expect("o");
        let t = midnight_utc(d("2024-10-27"), |n| {
            LocalResult::Ambiguous(
                plus2.from_local_datetime(&n).single().expect("a"),
                plus1.from_local_datetime(&n).single().expect("b"),
            )
        });
        let want = d("2024-10-27")
            .and_time(NaiveTime::MIN)
            .and_utc()
            .timestamp()
            - 2 * 3600;
        assert_eq!(t, want);
    }
}
