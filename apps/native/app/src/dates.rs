//! Dates and times as the web writes them, in the member's language and at their place.

use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

use crate::words::{DAYS, HALVES, Language, MONTHS, Word};

/// A date of the server's, here. What cannot be read is no date.
fn here(date: &str, zone: TimeZone) -> Option<ZonedDateTime> {
    Some(date.parse::<Timestamp>().ok()?.to_zoned_datetime(zone))
}

fn name(names: Word, index: i8, language: Language) -> &'static str {
    let mut names = names.to(language).split(' ');
    names.nth(index as usize).unwrap_or_default()
}

/// `March 5, 2026`
pub fn day(date: &str, language: Language) -> Option<String> {
    Some(day_of(&here(date, TimeZone::system())?, language))
}

fn day_of(date: &ZonedDateTime, language: Language) -> String {
    let (day, year) = (date.day(), date.year());
    let month = name(MONTHS, date.month() - 1, language);
    match language {
        Language::English => format!("{month} {day}, {year}"),
        Language::Turkish => format!("{day} {month} {year}"),
    }
}

/// `Thu 02:05 PM`
pub fn weekday_and_time(date: &str, language: Language) -> Option<String> {
    Some(weekday_and_time_of(
        &here(date, TimeZone::system())?,
        language,
    ))
}

fn weekday_and_time_of(date: &ZonedDateTime, language: Language) -> String {
    let day = name(DAYS, date.weekday().to_sunday_zero_offset(), language);
    let (hour, minute) = (date.hour(), date.minute());
    match language {
        Language::English => {
            let half = name(HALVES, hour / 12, language);
            format!("{day} {:02}:{minute:02} {half}", (hour + 11) % 12 + 1)
        }
        Language::Turkish => format!("{day} {hour:02}:{minute:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `Intl.DateTimeFormat` writes them, three hours east of the server.
    #[test]
    fn dates_are_written_as_on_the_web() {
        let zone = || TimeZone::fixed(jiff::tz::offset(3));
        let at = |date| here(date, zone()).unwrap();
        let late = at("2026-03-05T22:30:00.000Z");
        assert_eq!(day_of(&late, Language::English), "March 6, 2026");
        assert_eq!(day_of(&late, Language::Turkish), "6 Mart 2026");
        let written = |date, language| weekday_and_time_of(&at(date), language);
        for (date, en, tr) in [
            ("2026-03-05T22:30:00.000Z", "Fri 01:30 AM", "Cum 01:30"),
            ("2026-03-05T09:05:00.000Z", "Thu 12:05 PM", "Per 12:05"),
            ("2026-03-07T21:00:00.000Z", "Sun 12:00 AM", "Paz 00:00"),
            ("2026-03-07T20:59:00.000Z", "Sat 11:59 PM", "Cmt 23:59"),
        ] {
            assert_eq!(written(date, Language::English), en);
            assert_eq!(written(date, Language::Turkish), tr);
        }
        assert!(here("yesterday", zone()).is_none());
    }
}
