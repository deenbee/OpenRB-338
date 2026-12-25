//! What the file browser shows of a folder's files, on plain data: the search words, the date
//! ranges, the rack filter and the order.

use std::cmp::Ordering;
use std::time::SystemTime;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate};

use super::scan::Entry;

/// `text` as the search compares it: lowercase and without accents (also the separate accent
/// marks of names written by macOS).
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '\u{300}'..='\u{36f}' => {}
            'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' => out.push('a'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ď' | 'đ' | 'ð' => out.push('d'),
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'ĥ' | 'ħ' => out.push('h'),
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' => out.push('i'),
            'ĵ' => out.push('j'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' => out.push('o'),
            'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ţ' | 'ť' | 'ŧ' | 'ț' => out.push('t'),
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' => out.push('u'),
            'ŵ' => out.push('w'),
            'ý' | 'ÿ' | 'ŷ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            _ => out.push(c),
        }
    }
    out
}

/// The local calendar day of `t`, and the text the list shows for it.
pub fn local_day(t: SystemTime) -> (NaiveDate, String) {
    let t = DateTime::<Local>::from(t);
    (t.date_naive(), t.format("%Y-%m-%d %H:%M").to_string())
}

/// The date filter. The ranges are whole calendar days of the local time, so a day with a
/// daylight saving change counts as one day. Each ends with today: a file dated later is in
/// none of them, only under any date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateFilter {
    #[default]
    Any,
    Today,
    /// Today and the 6 days before it.
    Week,
    /// Today and the 29 days before it.
    Month,
    /// Since January 1.
    Year,
}

impl DateFilter {
    pub const ALL: [DateFilter; 5] = [
        DateFilter::Any,
        DateFilter::Today,
        DateFilter::Week,
        DateFilter::Month,
        DateFilter::Year,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DateFilter::Any => "Any date",
            DateFilter::Today => "Today",
            DateFilter::Week => "Last 7 days",
            DateFilter::Month => "Last 30 days",
            DateFilter::Year => "This year",
        }
    }

    /// The first day of the range when today is `today`; `None` for any date.
    pub fn first_day(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            DateFilter::Any => None,
            DateFilter::Today => Some(today),
            DateFilter::Week => today.checked_sub_days(Days::new(6)),
            DateFilter::Month => today.checked_sub_days(Days::new(29)),
            DateFilter::Year => today.with_ordinal(1),
        }
    }
}

/// Whether a song is wanted by what is beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RackFilter {
    #[default]
    All,
    With,
    Without,
}

impl RackFilter {
    pub const ALL: [RackFilter; 3] = [RackFilter::All, RackFilter::With, RackFilter::Without];

    pub fn label(self) -> &'static str {
        match self {
            RackFilter::All => "All",
            RackFilter::With => "With rack",
            RackFilter::Without => "Without rack",
        }
    }
}

/// The column the list is ordered by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    #[default]
    Name,
    Date,
    Size,
}

impl SortKey {
    /// The word of the settings file.
    pub fn key(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Date => "date",
            SortKey::Size => "size",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [SortKey::Name, SortKey::Date, SortKey::Size]
            .into_iter()
            .find(|k| k.key() == key)
    }

    /// Whether a first click on the heading sorts downward: the newest and the largest first.
    pub fn starts_descending(self) -> bool {
        self != SortKey::Name
    }
}

/// What the list is narrowed to.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// The folded words; a name must hold every one of them.
    words: Vec<String>,
    pub date: DateFilter,
    pub rack: RackFilter,
}

impl Query {
    pub fn new(text: &str, date: DateFilter, rack: RackFilter) -> Self {
        Self {
            words: fold(text).split_whitespace().map(str::to_string).collect(),
            date,
            rack,
        }
    }

    /// Whether nothing is narrowed.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.date == DateFilter::Any && self.rack == RackFilter::All
    }

    /// Whether `e` is listed when today is `today`. The date and rack filters are about files:
    /// folders stay, to walk through them.
    pub fn matches(&self, e: &Entry, today: NaiveDate) -> bool {
        if !self.words.iter().all(|w| e.folded.contains(w.as_str())) {
            return false;
        }
        if e.dir {
            return true;
        }
        let dated = self
            .date
            .first_day(today)
            .is_none_or(|first| e.day.is_some_and(|d| d >= first && d <= today));
        dated
            && match self.rack {
                RackFilter::All => true,
                RackFilter::With => e.rack,
                RackFilter::Without => !e.rack,
            }
    }
}

/// The order of the list: folders first (by name when sorting by size), then by `key`, equal
/// ones by name.
pub fn compare(a: &Entry, b: &Entry, key: SortKey, descending: bool) -> Ordering {
    let by_name = || a.lower.cmp(&b.lower).then_with(|| a.folder.cmp(&b.folder));
    let turn = |o: Ordering| if descending { o.reverse() } else { o };
    b.dir.cmp(&a.dir).then_with(|| match key {
        SortKey::Name => turn(by_name()),
        SortKey::Date => turn(a.modified.cmp(&b.modified)).then_with(by_name),
        SortKey::Size if a.dir => by_name(),
        SortKey::Size => turn(a.size.cmp(&b.size)).then_with(by_name),
    })
}

/// The indices of `entries` that `query` keeps, in order.
pub fn view(
    entries: &[Entry],
    query: &Query,
    key: SortKey,
    descending: bool,
    today: NaiveDate,
) -> Vec<usize> {
    let mut out: Vec<usize> = (0..entries.len())
        .filter(|&i| query.matches(&entries[i], today))
        .collect();
    out.sort_by(|&a, &b| compare(&entries[a], &entries[b], key, descending));
    out
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::{NaiveTime, TimeZone};

    use super::*;

    fn file(name: &str) -> Entry {
        Entry::plain(name, false)
    }

    fn on(name: &str, t: SystemTime) -> Entry {
        let mut e = file(name);
        e.set_modified(t);
        e
    }

    /// The instant of `day` at `h:m:s` local time.
    fn local(day: NaiveDate, h: u32, m: u32, s: u32) -> SystemTime {
        let time = NaiveTime::from_hms_opt(h, m, s).unwrap();
        let mut at = day.and_time(time);
        // a clock that jumps forward skips some times: the next one there is
        loop {
            if let Some(t) = Local.from_local_datetime(&at).earliest() {
                return SystemTime::from(t);
            }
            at += chrono::TimeDelta::minutes(15);
        }
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn words_match_without_case_or_accents_in_any_order() {
        let e = file("Canción del Año - Ácido 303.rbs");
        for q in ["cancion", "ACIDO ano", "303 canción", "cion  del", "ÁÑO"] {
            let q = Query::new(q, DateFilter::Any, RackFilter::All);
            assert!(q.matches(&e, day(2026, 1, 1)), "{q:?}");
        }
        // a name as macOS writes it: the accent apart
        let e = file("Cancio\u{301}n.rbs");
        let q = Query::new("canción", DateFilter::Any, RackFilter::All);
        assert!(q.matches(&e, day(2026, 1, 1)));
        for q in ["techno", "acido 909", "cancionx"] {
            let q = Query::new(q, DateFilter::Any, RackFilter::All);
            assert!(!q.matches(&e, day(2026, 1, 1)), "{q:?}");
        }
    }

    /// Both sides of the first instant of each range, in the machine's local time.
    #[test]
    fn date_ranges_start_at_local_midnight() {
        // a month after the European and American spring changes, and over New Year
        for today in [day(2026, 4, 15), day(2026, 11, 3), day(2026, 1, 3)] {
            for (filter, first) in [
                (DateFilter::Today, today),
                (
                    DateFilter::Week,
                    today.checked_sub_days(Days::new(6)).unwrap(),
                ),
                (
                    DateFilter::Month,
                    today.checked_sub_days(Days::new(29)).unwrap(),
                ),
                (DateFilter::Year, day(today.year(), 1, 1)),
            ] {
                assert_eq!(filter.first_day(today), Some(first), "{filter:?}");
                let q = Query::new("", filter, RackFilter::All);
                let start = local(first, 0, 0, 0);
                // the first instant may not exist where the clock jumps at midnight
                let inside = on("in", start);
                let outside = on("out", start - Duration::from_secs(1));
                assert!(q.matches(&inside, today), "{filter:?} {today}");
                assert!(!q.matches(&outside, today), "{filter:?} {today}");
                assert!(q.matches(&on("late", local(today, 23, 59, 59)), today));
                // a file dated after today is in no range
                let tomorrow = today.checked_add_days(Days::new(1)).unwrap();
                let future = on("future", local(tomorrow, 0, 0, 0));
                assert!(!q.matches(&future, today), "{filter:?} {today}");
                let any = Query::new("", DateFilter::Any, RackFilter::All);
                assert!(any.matches(&future, today));
            }
        }
        let q = Query::new("", DateFilter::Any, RackFilter::All);
        assert!(q.matches(&on("old", SystemTime::UNIX_EPOCH), day(2026, 1, 1)));
    }

    #[test]
    fn date_and_rack_filters_keep_folders() {
        let q = Query::new("", DateFilter::Today, RackFilter::With);
        let today = day(2026, 6, 1);
        assert!(q.matches(&Entry::plain("sub", true), today));
        let mut e = on("a.rbs", local(today, 12, 0, 0));
        assert!(!q.matches(&e, today));
        e.rack = true;
        assert!(q.matches(&e, today));
        let q = Query::new("", DateFilter::Any, RackFilter::Without);
        assert!(!q.matches(&e, today));
    }

    #[test]
    fn every_column_sorts_both_ways_with_folders_first() {
        let t = |s| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let mut entries = vec![on("b", t(30)), on("a", t(20)), on("C", t(10))];
        for (e, size) in entries.iter_mut().zip([1, 3, 2]) {
            e.size = size;
        }
        let mut folder = Entry::plain("zz", true);
        folder.set_modified(t(5));
        entries.push(folder);
        let mut other = Entry::plain("yy", true);
        other.set_modified(t(50));
        entries.push(other);
        let names = |key, desc| {
            let q = Query::default();
            view(&entries, &q, key, desc, day(2026, 1, 1))
                .into_iter()
                .map(|i| entries[i].name.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(names(SortKey::Name, false), "yy zz a b C");
        assert_eq!(names(SortKey::Name, true), "zz yy C b a");
        assert_eq!(names(SortKey::Date, false), "zz yy C a b");
        assert_eq!(names(SortKey::Date, true), "yy zz b a C");
        assert_eq!(names(SortKey::Size, false), "yy zz b C a");
        assert_eq!(names(SortKey::Size, true), "yy zz a C b");
    }
}
