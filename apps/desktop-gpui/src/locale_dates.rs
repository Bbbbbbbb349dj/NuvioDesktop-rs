//! Dates of the calendar in the interface language (`DateSkeletonDisplay.desktop.kt`). The names
//! and patterns come from `tools/calendar-dates.mjs`.
use gpui::App;
use nuvio_trackers::calendar::{iso_date_from_epoch_day, iso_day_of_week};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Deserialize)]
struct Language {
    /// The day weeks begin with; Monday is 1.
    first: i32,
    /// Its own digits, when it has some.
    digits: String,
    weekdays: [String; 7],
    months: [String; 12],
    month_year: [String; 12],
    long_weekdays: [String; 7],
    long: [String; 12],
    short_weekdays: [String; 7],
    short: [String; 12],
}

/// A way to write a day, as the release's date skeletons name it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Skeleton {
    /// `EEE`
    Weekday,
    /// `MMM`
    Month,
    /// `MMMMy`
    MonthOfYear,
    /// `EEEEMMMMd`
    Day,
    /// `EEEMMMd`
    ShortDay,
}

fn language(code: &str) -> &'static Language {
    static LANGUAGES: OnceLock<HashMap<String, Language>> = OnceLock::new();
    let languages = LANGUAGES.get_or_init(|| {
        serde_json::from_str(include_str!("calendar_dates.json")).expect("the dates of each language")
    });
    languages.get(code).unwrap_or(&languages["en"])
}

fn in_language(language: &Language, epoch_day: i64, skeleton: Skeleton) -> String {
    let date = iso_date_from_epoch_day(epoch_day);
    let mut parts = date.split('-').map(|part| part.parse::<usize>().unwrap_or(1));
    let (year, month, day) = (
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(1).clamp(1, 12) - 1,
        parts.next().unwrap_or(1),
    );
    let weekday = iso_day_of_week(epoch_day) as usize - 1;
    let number = |number: usize| -> String {
        let digits: Vec<char> = language.digits.chars().collect();
        let own = |digit: char| {
            let value = digit.to_digit(10).unwrap_or_default() as usize;
            digits.get(value).copied().unwrap_or(digit)
        };
        number.to_string().chars().map(own).collect()
    };
    let (pattern, weekdays) = match skeleton {
        Skeleton::Weekday => return language.weekdays[weekday].clone(),
        Skeleton::Month => return language.months[month].clone(),
        Skeleton::MonthOfYear => (&language.month_year[month], &language.weekdays),
        Skeleton::Day => (&language.long[month], &language.long_weekdays),
        Skeleton::ShortDay => (&language.short[month], &language.short_weekdays),
    };
    pattern
        .replace("{E}", &weekdays[weekday])
        .replace("{d}", &number(day))
        .replace("{y}", &number(year))
}

pub(crate) fn date_text(cx: &App, epoch_day: i64, skeleton: Skeleton) -> String {
    in_language(language(crate::locale::code(cx)), epoch_day, skeleton)
}

/// `firstDayOfWeek`: Monday is 1 and Sunday 7.
pub(crate) fn first_weekday(cx: &App) -> i32 {
    language(crate::locale::code(cx)).first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_reads_as_its_language_writes_it() {
        let day = nuvio_core::release_date::iso_epoch_day("2026-12-20").unwrap();
        let say = |code: &str, skeleton| in_language(language(code), day, skeleton);
        assert_eq!(say("en", Skeleton::Day), "Sunday, December 20");
        assert_eq!(say("en", Skeleton::ShortDay), "Sun, Dec 20");
        assert_eq!(say("en", Skeleton::MonthOfYear), "December 2026");
        assert_eq!(say("pt", Skeleton::Day), "domingo, 20 de dezembro");
        assert_eq!(say("pt", Skeleton::Weekday), "dom.");
        assert_eq!(say("de", Skeleton::Day), "Sonntag, 20. Dezember");
        assert_eq!(say("ja", Skeleton::Month), "12月");
        assert_eq!(say("bn", Skeleton::MonthOfYear), "ডিসেম্বর ২০২৬");
        assert_eq!(say("none", Skeleton::Month), "Dec");
    }

    #[test]
    fn every_interface_language_is_there() {
        for (code, _) in crate::locale::OPTIONS
            .iter()
            .filter(|(code, _)| *code != "device")
        {
            let known = *code == "en" || !std::ptr::eq(language(code), language("en"));
            assert!(known, "{code}");
        }
        assert_eq!((language("en").first, language("pt").first), (7, 1));
    }
}
