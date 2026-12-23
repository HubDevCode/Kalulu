//! Le date di Spotify, senza una libreria apposta.

pub const DAY: i64 = 24 * 3_600_000;

/// Millisecondi dal 1970 di `2026-01-31` o `2026-01-31T10:20:30Z`. `None` se manca il giorno.
pub fn parse_iso(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let bytes = text.as_bytes();
    if bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Algoritmo di Howard Hinnant: l'anno comincia a marzo, così il giorno bisestile è l'ultimo.
    let y = if month <= 2 { year - 1 } else { year };
    let (era, year_of_era) = (y.div_euclid(400), y.rem_euclid(400));
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100
        + day_of_year
        - 719_468;
    let time = || Some((number(11..13)? * 3600 + number(14..16)? * 60 + number(17..19)?) * 1000);
    let millis = || number(20..23).filter(|_| bytes.get(19) == Some(&b'.'));
    Some(days * DAY + time().unwrap_or(0) + millis().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legge_le_date() {
        assert_eq!(parse_iso("1970-01-01"), Some(0));
        assert_eq!(parse_iso("2026-12-01T00:00:00Z"), Some(20_788 * DAY));
        assert_eq!(
            parse_iso("2024-02-29T12:30:15.250Z"),
            Some(1_709_209_815_250)
        );
        assert_eq!(parse_iso("2026"), None);
        assert_eq!(parse_iso("2026-13-01"), None);
    }
}
