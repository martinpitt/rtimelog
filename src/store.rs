// Copyright (C) 2022 Martin Pitt <martin@piware.de>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

extern crate chrono;
extern crate dirs;

use std::collections::HashSet;
use std::env;
use std::fmt;
use std::fmt::Write as _; // import without risk of name clashing
use std::fs::{self, File};
use std::io::{self, prelude::*};
use std::path::PathBuf;

use chrono::{prelude::*, Duration, Local, NaiveDate, NaiveDateTime};

/**
 * Single timelog entry
 */
const TIME_FMT: &str = "%Y-%m-%d %H:%M";

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub stop: NaiveDateTime,
    pub task: String,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.stop.format(TIME_FMT), self.task)
    }
}

/**
 * Timelog file with an entry that is earlier than its predecessor
 */
#[derive(Debug, PartialEq, Eq)]
pub struct OutOfOrderError {
    // 1-based
    pub line_no: usize,
    pub line: String,
}

impl fmt::Display for OutOfOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {} goes back in time: {}", self.line_no, self.line)
    }
}

impl std::error::Error for OutOfOrderError {}

/**
 * Collection of all entries
 */

#[derive(Default, Debug)]
pub struct Timelog {
    entries: Vec<Entry>,
    pub filename: Option<PathBuf>,
}

impl Timelog {
    pub fn new_from_file(path: &PathBuf) -> Result<Timelog, OutOfOrderError> {
        Ok(Timelog {
            entries: Timelog::parse(&Timelog::read(path))?,
            filename: Some(path.clone()),
        })
    }

    #[cfg(test)]
    pub fn new_from_string(contents: &str) -> Timelog {
        Timelog {
            entries: Timelog::parse(contents).unwrap(),
            filename: None,
        }
    }

    pub fn get_default_file() -> PathBuf {
        let mut legacy_dir = dirs::home_dir().unwrap();
        legacy_dir.push(".gtimelog");
        let mut log_path = if legacy_dir.is_dir() {
            legacy_dir
        } else {
            let mut data_dir = match env::var_os("XDG_DATA_HOME") {
                Some(val) => PathBuf::from(val.into_string().unwrap()),
                None => dirs::data_dir().unwrap(),
            };
            data_dir.push("gtimelog");
            data_dir
        };
        log_path.push("timelog.txt");
        log_path
    }

    fn read(path: &PathBuf) -> String {
        match File::open(path) {
            Ok(mut f) => {
                let mut contents = String::new();
                f.read_to_string(&mut contents)
                    .unwrap_or_else(|e| panic!("Failed to read {}: {:?}", path.display(), e));
                contents
            }

            Err(e) => {
                if e.kind() == io::ErrorKind::NotFound {
                    println!("No existing {}, starting new log", path.display());
                    String::new()
                } else {
                    panic!("Could not open {}: {:?}", path.display(), e);
                }
            }
        }
    }

    fn parse(raw: &str) -> Result<Vec<Entry>, OutOfOrderError> {
        let mut entries = Vec::new();
        let mut prev: Option<NaiveDateTime> = None;

        for (i, line) in raw.lines().enumerate() {
            if let Some(e) = Timelog::parse_line(line) {
                // require a monotonously increasing file
                if prev.is_some() && e.stop < prev.unwrap() {
                    return Err(OutOfOrderError {
                        line_no: i + 1,
                        line: line.trim().to_string(),
                    });
                }
                prev = Some(e.stop);
                entries.push(e);
            }
        }
        Ok(entries)
    }

    fn parse_line(line: &str) -> Option<Entry> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }

        if let Some((time, task)) = line.split_once(": ") {
            if let Ok(dt) = NaiveDateTime::parse_from_str(time, TIME_FMT) {
                Some(Entry {
                    stop: dt,
                    task: task.to_string(),
                })
            } else {
                eprintln!("WARNING: ignoring line with invalid date in timelog: {line}");
                None
            }
        } else {
            eprintln!("WARNING: ignoring invalid line in timelog: {line}");
            None
        }
    }

    fn format_store(&self) -> String {
        let mut output = String::new();
        let mut prev: Option<NaiveDate> = None;

        for entry in &self.entries {
            // leave an empty line between days
            if prev.is_some() && prev.unwrap() != entry.stop.date() {
                output.push('\n');
            }
            prev = Some(entry.stop.date());
            writeln!(output, "{entry}").expect("failed to format entry");
        }

        output
    }

    pub fn save(&self) -> Result<(), io::Error> {
        assert!(self.filename.is_some());
        let filename = self.filename.as_ref().unwrap();
        if let Some(parent) = filename.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut f = File::create(filename)?;
        write!(f, "{}", self.format_store())?;
        Ok(())
    }

    #[cfg(test)]
    pub fn get_all(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn get_time_range(&self, begin: NaiveDateTime, end: NaiveDateTime) -> &[Entry] {
        let first = self
            .entries
            .iter()
            .position(move |e| e.stop >= begin)
            .unwrap_or(self.entries.len());
        let last = self
            .entries
            .iter()
            .position(move |e| e.stop > end)
            .unwrap_or(self.entries.len());

        &self.entries[first..last]
    }

    // get entries for n most recent days including given day
    pub fn get_n_days(&self, day: &NaiveDate, n: u32) -> &[Entry] {
        let eod = day.and_hms_opt(23, 59, 59).unwrap();
        self.get_time_range(eod - Duration::days(n as i64), eod)
    }

    pub fn get_day_as_string(day: &NaiveDate) -> String {
        day.format("%A, %F (week %-V)").to_string()
    }

    // get entries for n most recent weeks including week of given day
    pub fn get_n_weeks(&self, day: &NaiveDate, n: u32) -> &[Entry] {
        // Monday of the following week
        let days_to_eow = 7 - day.weekday().num_days_from_monday();
        let eow = (*day + Duration::days(days_to_eow.into()))
            .and_hms_opt(0, 0, 0)
            .unwrap();
        self.get_time_range(eow - Duration::weeks(n as i64), eow)
    }

    pub fn get_week_as_string(day: &NaiveDate) -> String {
        let week_begin = *day - Duration::days(day.weekday().num_days_from_monday().into());
        let week_end = week_begin + Duration::days(6);
        let this_week = if week_begin.month() == week_end.month() {
            format!("{}-{}", week_begin.format("%B %-d"), week_end.day())
        } else {
            format!(
                "{}-{}",
                week_begin.format("%B %-d"),
                week_end.format("%B %-d")
            )
        };
        // ISO year and week, like the Monday to Sunday range of get_n_weeks()
        format!("{} ({})", day.format("%G, week %-V"), this_week)
    }

    pub fn get_history(entries: &[Entry]) -> Vec<&String> {
        let mut seen = HashSet::new();
        entries
            .iter()
            .map(|e| &e.task)
            .filter(|&t| {
                if seen.contains(&t) {
                    false
                } else {
                    seen.insert(t);
                    true
                }
            })
            .collect()
    }

    pub fn add(&mut self, task: String) {
        let now = Local::now();
        let naivenow = NaiveDate::from_ymd_opt(now.year(), now.month(), now.day())
            .unwrap()
            .and_hms_opt(now.hour(), now.minute(), now.second())
            .unwrap();
        self.entries.push(Entry {
            task,
            stop: naivenow,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use pretty_assertions::assert_eq;

    const TWO_DAYS: &str = "
2022-06-09 06:02: arrived
2022-06-09 06:27: email
2022-06-09 06:32: **tea
2022-06-09 12:00: work

2022-06-10 07:00: arrived
2022-06-10 12:05: rtimelog: code
2022-06-10 12:30: **lunch
2022-06-10 14:00: rtimelog: code
2022-06-10 15:00: bug triage
2022-06-10 16:00: customer joe: support
";

    const TWO_WEEKS: &str = "
2022-06-01 06:00: arrived
2022-06-01 07:00: workw1
2022-06-01 07:10: ** tea

2022-06-03 06:00: arrived
2022-06-03 07:00: workw1
2022-06-03 07:10: ** tea

2022-06-08 06:00: arrived
2022-06-08 07:00: workw2
2022-06-08 07:10: ** tea

2022-06-09 06:00: arrived
2022-06-09 07:00: workw2

2022-06-10 06:00: arrived
2022-06-10 07:00: workw2
";

    #[test]
    fn test_parse_line_valid() {
        let e1 = Timelog::parse_line("2022-05-31 13:59: email").unwrap();
        assert_eq!(e1.task, "email");
        assert_eq!(e1.stop.format(TIME_FMT).to_string(), "2022-05-31 13:59");

        let e2 = Timelog::parse_line("2022-05-31 14:07: read docs").unwrap();
        assert_eq!(e2.task, "read docs");
        assert_eq!(e2.stop.format(TIME_FMT).to_string(), "2022-05-31 14:07");

        assert_eq!(e2.stop.signed_duration_since(e1.stop), Duration::minutes(8));
    }

    #[test]
    fn test_parse_line_invalid() {
        assert_eq!(Timelog::parse_line(""), None);
        assert_eq!(Timelog::parse_line("  "), None);
        assert_eq!(Timelog::parse_line("a"), None);
        // no ': -'
        assert_eq!(Timelog::parse_line("2022-05-31 13:59 email"), None);
        // invalid time
        assert_eq!(Timelog::parse_line("2022-05-31 25:61: email"), None);
        // invalid date
        assert_eq!(Timelog::parse_line("2022-13-32 13:59: email"), None);
    }

    #[test]
    fn test_parse_valid() {
        let entries = Timelog::parse("").unwrap();
        assert_eq!(entries.len(), 0);

        let entries = Timelog::parse(TWO_DAYS).unwrap();
        assert_eq!(entries.len(), 10);
        assert_eq!(&format!("{}", entries[0]), "2022-06-09 06:02: arrived");
        assert_eq!(
            &format!("{}", entries[9]),
            "2022-06-10 16:00: customer joe: support"
        );
    }

    #[test]
    fn test_parse_out_of_order() {
        assert_eq!(
            Timelog::parse(
                "
2022-06-09 06:02: arrived
2022-06-09 06:10: ** tea
2022-06-08 07:32: huh, previous day
",
            ),
            Err(OutOfOrderError {
                line_no: 4,
                line: "2022-06-08 07:32: huh, previous day".to_string()
            })
        );
    }

    #[test]
    fn test_constructor() {
        let tl = Timelog::new_from_string("");
        assert_eq!(tl.get_all().next(), None);

        let tl = Timelog::new_from_file(&PathBuf::from("/nonexisting")).unwrap();
        assert_eq!(tl.get_all().next(), None);

        let tl = Timelog::new_from_string(TWO_DAYS);
        let mut entries = tl.get_all();
        assert_eq!(
            &format!("{}", entries.next().unwrap()),
            "2022-06-09 06:02: arrived"
        );
        let mut entries = entries.skip(8);
        assert_eq!(
            &format!("{}", entries.next().unwrap()),
            "2022-06-10 16:00: customer joe: support"
        );
        assert_eq!(entries.next(), None);
    }

    #[test]
    fn test_get_n_days() {
        let tl = Timelog::new_from_string("");
        assert_eq!(
            tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 8).unwrap(), 1),
            &[]
        );

        let tl = Timelog::new_from_string(TWO_DAYS);
        assert_eq!(
            tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 8).unwrap(), 1),
            &[]
        );

        let entries = tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 9).unwrap(), 1);
        assert_eq!(entries.len(), 4);
        assert_eq!(&format!("{}", entries[0]), "2022-06-09 06:02: arrived");
        assert_eq!(&format!("{}", entries[3]), "2022-06-09 12:00: work");

        // no earlier entries, same entries as above
        let entries2 = tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 9).unwrap(), 2);
        assert_eq!(entries2, entries);

        let entries = tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 10).unwrap(), 1);
        assert_eq!(entries.len(), 6);
        assert_eq!(&format!("{}", entries[0]), "2022-06-10 07:00: arrived");
        assert_eq!(
            &format!("{}", entries[5]),
            "2022-06-10 16:00: customer joe: support"
        );

        // last two days includes 2022-06-09
        let entries2 = tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 10).unwrap(), 2);
        assert_eq!(entries2.len(), 10);
        assert_eq!(entries2[4..], entries[..]);
        assert_eq!(&format!("{}", entries2[1]), "2022-06-09 06:27: email");
    }

    #[test]
    fn test_get_n_weeks() {
        let tl = Timelog::new_from_string("");
        assert_eq!(
            tl.get_n_weeks(&NaiveDate::from_ymd_opt(2022, 6, 2).unwrap(), 1),
            &[]
        );

        let tl = Timelog::new_from_string(TWO_WEEKS);
        // select Wed, data has Tue and Thu
        let entries_w1_1 = tl.get_n_weeks(&NaiveDate::from_ymd_opt(2022, 6, 2).unwrap(), 1);
        assert_eq!(entries_w1_1.len(), 6);
        assert_eq!(&format!("{}", entries_w1_1[0]), "2022-06-01 06:00: arrived");
        assert_eq!(&format!("{}", entries_w1_1[5]), "2022-06-03 07:10: ** tea");

        // previous week has no entries
        let entries_w1_2 = tl.get_n_weeks(&NaiveDate::from_ymd_opt(2022, 6, 2).unwrap(), 2);
        assert_eq!(entries_w1_2, entries_w1_1);

        // select Tue, data has Wed to Fri
        let entries_w2_1 = tl.get_n_weeks(&NaiveDate::from_ymd_opt(2022, 6, 7).unwrap(), 1);
        assert_eq!(entries_w2_1.len(), 7);
        assert_eq!(&format!("{}", entries_w2_1[0]), "2022-06-08 06:00: arrived");
        assert_eq!(&format!("{}", entries_w2_1[6]), "2022-06-10 07:00: workw2");

        // previous week has entries
        let entries_w2_2 = tl.get_n_weeks(&NaiveDate::from_ymd_opt(2022, 6, 7).unwrap(), 2);
        assert_eq!(entries_w2_2.len(), 13);
        assert_eq!(entries_w2_2[0..6], entries_w1_1[..]);
        assert_eq!(entries_w2_2[6..], entries_w2_1[..]);
    }

    #[test]
    fn test_get_day_week_as_string() {
        let day = NaiveDate::from_ymd_opt(2022, 6, 10).unwrap();
        assert_eq!(
            Timelog::get_day_as_string(&day),
            "Friday, 2022-06-10 (week 23)"
        );
        assert_eq!(
            Timelog::get_week_as_string(&day),
            "2022, week 23 (June 6-12)"
        );

        // ISO weeks start on Monday; week 1 is the one with the first Thursday of the year
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(
            Timelog::get_day_as_string(&day(2026, 12, 19)),
            "Saturday, 2026-12-19 (week 51)"
        );
        assert_eq!(
            Timelog::get_week_as_string(&day(2026, 12, 19)),
            "2026, week 51 (December 14-20)"
        );
        // the last week of 2026 ends in 2027
        assert_eq!(
            Timelog::get_day_as_string(&day(2027, 1, 3)),
            "Sunday, 2027-01-03 (week 53)"
        );
        for d in [day(2026, 12, 28), day(2026, 12, 31), day(2027, 1, 3)] {
            assert_eq!(
                Timelog::get_week_as_string(&d),
                "2026, week 53 (December 28-January 3)"
            );
        }
        // week across a month boundary, with single digit days
        assert_eq!(
            Timelog::get_week_as_string(&day(2026, 7, 1)),
            "2026, week 27 (June 29-July 5)"
        );
        assert_eq!(
            Timelog::get_week_as_string(&day(2026, 3, 4)),
            "2026, week 10 (March 2-8)"
        );
        assert_eq!(
            Timelog::get_day_as_string(&day(2027, 1, 4)),
            "Monday, 2027-01-04 (week 1)"
        );
        assert_eq!(
            Timelog::get_week_as_string(&day(2027, 1, 4)),
            "2027, week 1 (January 4-10)"
        );
        // the first week of 2026 starts in 2025
        assert_eq!(
            Timelog::get_day_as_string(&day(2025, 12, 29)),
            "Monday, 2025-12-29 (week 1)"
        );
    }

    #[test]
    fn test_get_n_weeks_year_end() {
        // 2022 has 52 ISO weeks, 2026 has 53; ISO week 2026-W53 is Mon 2026-12-28 to Sun 2027-01-03
        let tl = Timelog::new_from_string(
            "
2022-12-31 07:00: arrived
2022-12-31 08:00: w2022-52
2026-12-27 07:00: arrived
2026-12-27 08:00: w2026-52
2026-12-28 07:00: arrived
2026-12-28 08:00: w2026-53 first
2027-01-03 07:00: arrived
2027-01-03 08:00: w2026-53 last
2027-01-04 07:00: arrived
2027-01-04 08:00: w2027-01
",
        );
        let tasks = |y, m, d, n| -> Vec<&str> {
            tl.get_n_weeks(&NaiveDate::from_ymd_opt(y, m, d).unwrap(), n)
                .iter()
                .map(|e| e.task.as_str())
                .filter(|t| *t != "arrived")
                .collect()
        };

        assert_eq!(tasks(2022, 12, 31, 1), ["w2022-52"]);
        assert_eq!(tasks(2026, 12, 27, 1), ["w2026-52"]);
        let w53 = ["w2026-53 first", "w2026-53 last"];
        // first, middle, and last day of the week
        assert_eq!(tasks(2026, 12, 28, 1), w53);
        assert_eq!(tasks(2027, 1, 1, 1), w53);
        assert_eq!(tasks(2027, 1, 3, 1), w53);
        assert_eq!(tasks(2027, 1, 4, 1), ["w2027-01"]);
        assert_eq!(
            tasks(2027, 1, 4, 3),
            ["w2026-52", "w2026-53 first", "w2026-53 last", "w2027-01"]
        );
    }

    #[test]
    fn test_format_store() {
        let tl = Timelog::new_from_string(TWO_DAYS);
        // simple roundtrip; but our constant starts with an empty line
        assert_eq!(tl.format_store(), TWO_DAYS.trim_start());
    }

    #[test]
    fn test_get_history() {
        let tl = Timelog::new_from_string("");
        assert!(Timelog::get_history(
            tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 8).unwrap(), 1)
        )
        .is_empty());

        let tl = Timelog::new_from_string(TWO_DAYS);
        let entries = tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 10).unwrap(), 1);
        assert_eq!(
            Timelog::get_history(entries),
            // no duplicate "rtimelog: code"
            vec![
                "arrived",
                "rtimelog: code",
                "**lunch",
                "bug triage",
                "customer joe: support"
            ]
        );
    }

    #[test]
    fn test_add() {
        let mut tl = Timelog::new_from_string("");
        tl.add("think hard".to_string());
        assert_eq!(tl.entries.len(), 1);
        assert_eq!(tl.entries[0].task, "think hard");
    }
}
