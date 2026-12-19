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

use std::fmt;

use chrono::{Duration, NaiveDateTime};

use crate::store::Entry;

/**
 * Grouping: How Activities combines Entrys
 */
#[derive(PartialEq, Debug, Clone, Copy, strum::VariantArray, strum::Display)]
#[strum(serialize_all = "lowercase")]
pub enum Grouping {
    // every Entry separately, with its time period
    Chronological,
    // Entrys with the same task
    Grouped,
    // Entrys with the same value before the first ": "; all slack in one group
    Project,
}

impl Grouping {
    // name of the Activity to which an Entry's task gets accounted
    fn activity_name<'a>(&self, task: &'a str) -> &'a str {
        match self {
            Grouping::Chronological | Grouping::Grouped => task,
            Grouping::Project => {
                if task.contains("**") {
                    "**"
                } else if let Some((project, _)) = task.split_once(": ") {
                    project.trim()
                } else if let Some(project) = task.strip_suffix(':') {
                    project.trim()
                } else {
                    "(no project)"
                }
            }
        }
    }
}

/**
 * Activity: Duration of all Entrys in the same group
 */
pub struct Activity {
    name: String,
    duration: Duration,
    // (start, stop) for Grouping::Chronological
    period: Option<(NaiveDateTime, NaiveDateTime)>,
}

impl fmt::Display for Activity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:>2} h {:>2} min",
            self.duration.num_hours(),
            self.duration.num_minutes() % 60,
        )?;
        if let Some((start, stop)) = self.period {
            write!(f, " ({}-{})", start.format("%H:%M"), stop.format("%H:%M"))?;
        }
        write!(f, ": {}", self.name)
    }
}

/**
 * Activities: Collection of Activity with total durations
 */
pub struct Activities {
    activities: Vec<Activity>,
    total_work: Duration,
    total_slack: Duration,
}

impl Activities {
    pub fn new_from_entries(entries: &[Entry], grouping: Grouping) -> Activities {
        // don't use a hashmap here, we do want to keep this sorted by "first occurrence of task"
        let mut activities = Vec::new();
        let mut total_work = Duration::minutes(0);
        let mut total_slack = Duration::minutes(0);
        let mut prev_stop: Option<NaiveDateTime> = None;

        for entry in entries {
            match prev_stop {
                Some(prev_stop_time) => {
                    // continue if not the same day
                    // first entry of every day gets ignored
                    if prev_stop_time.date() != entry.stop.date() {
                        prev_stop = Some(entry.stop);
                        continue;
                    }

                    let duration = entry.stop.signed_duration_since(prev_stop_time);
                    if entry.task.contains("**") {
                        total_slack += duration;
                    } else {
                        total_work += duration;
                    }

                    let name = grouping.activity_name(&entry.task);
                    let existing = match grouping {
                        Grouping::Chronological => None,
                        // meh quadratic loop, but not important
                        Grouping::Grouped | Grouping::Project => activities
                            .iter_mut()
                            .find(|a: &&mut Activity| a.name == name),
                    };
                    match existing {
                        Some(a) => a.duration += duration,
                        None => activities.push(Activity {
                            name: name.to_string(),
                            duration,
                            period: (grouping == Grouping::Chronological)
                                .then_some((prev_stop_time, entry.stop)),
                        }),
                    }

                    prev_stop = Some(entry.stop);
                }
                None => {
                    // first entry's task is ignored, it just provides the start time
                    prev_stop = Some(entry.stop);
                }
            }
        }

        Activities {
            activities,
            total_work,
            total_slack,
        }
    }
}

impl fmt::Display for Activities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut day = None;
        for a in &self.activities {
            // chronological: header for every day
            if let Some((start, _)) = a.period {
                if day != Some(start.date()) {
                    if day.is_some() {
                        writeln!(f)?;
                    }
                    writeln!(f, "{}", start.format("%A, %Y-%m-%d"))?;
                    day = Some(start.date());
                }
            }
            writeln!(f, "{a}")?;
        }
        writeln!(f, "-------")?;
        writeln!(
            f,
            "Total work done: {} h {} min",
            self.total_work.num_hours(),
            self.total_work.num_minutes() % 60
        )?;
        writeln!(
            f,
            "Total slacking: {} h {} min",
            self.total_slack.num_hours(),
            self.total_slack.num_minutes() % 60
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Timelog;
    use chrono::NaiveDate;
    use pretty_assertions::assert_eq;

    const ONE_DAY: &str = "
2022-06-10 07:00: arrived
2022-06-10 08:45: gtimelog: code
2022-06-10 09:00: ** tea
2022-06-10 12:05: gtimelog: code
2022-06-10 12:35: customer joe: inquiry
2022-06-10 13:15: ** lunch
2022-06-10 14:00: code
2022-06-10 15:00: bug triage
2022-06-10 15:10: ** tea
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
2022-06-10 07:10: ** tea
";

    fn activities_one_day(grouping: Grouping) -> Activities {
        let tl = Timelog::new_from_string(ONE_DAY);
        Activities::new_from_entries(
            tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 6, 10).unwrap(), 1),
            grouping,
        )
    }

    // second week of TWO_WEEKS
    fn activities_one_week(grouping: Grouping) -> Activities {
        let tl = Timelog::new_from_string(TWO_WEEKS);
        Activities::new_from_entries(
            tl.get_n_weeks(&NaiveDate::from_ymd_opt(2022, 6, 7).unwrap(), 1),
            grouping,
        )
    }

    #[test]
    fn test_activity_name() {
        for grouping in [Grouping::Chronological, Grouping::Grouped] {
            assert_eq!(grouping.activity_name("code"), "code");
            assert_eq!(grouping.activity_name("rtimelog: code"), "rtimelog: code");
            assert_eq!(grouping.activity_name("** tea"), "** tea");
        }

        let p = Grouping::Project;
        assert_eq!(p.activity_name("rtimelog: code"), "rtimelog");
        assert_eq!(p.activity_name(" rtimelog : code: more"), "rtimelog");
        assert_eq!(p.activity_name("rtimelog:"), "rtimelog");
        assert_eq!(p.activity_name("code"), "(no project)");
        // needs a space after the colon
        assert_eq!(p.activity_name("see https://example.com"), "(no project)");
        // all slack is one group
        assert_eq!(p.activity_name("** tea"), "**");
        assert_eq!(p.activity_name("**"), "**");
        assert_eq!(p.activity_name("private: ** errand"), "**");
    }

    #[test]
    fn test_activity_display() {
        let activity = |minutes| Activity {
            name: "code this".to_string(),
            duration: Duration::minutes(minutes),
            period: None,
        };
        assert_eq!(&format!("{}", activity(3)), " 0 h  3 min: code this");
        assert_eq!(&format!("{}", activity(59)), " 0 h 59 min: code this");
        assert_eq!(&format!("{}", activity(60)), " 1 h  0 min: code this");
        assert_eq!(
            &format!("{}", activity(23 * 60 + 1)),
            "23 h  1 min: code this"
        );

        let day = NaiveDate::from_ymd_opt(2022, 6, 10).unwrap();
        assert_eq!(
            &format!(
                "{}",
                Activity {
                    period: Some((
                        day.and_hms_opt(9, 5, 0).unwrap(),
                        day.and_hms_opt(10, 0, 0).unwrap()
                    )),
                    ..activity(55)
                }
            ),
            " 0 h 55 min (09:05-10:00): code this"
        );
    }

    #[test]
    fn test_activities_empty() {
        for grouping in [
            Grouping::Chronological,
            Grouping::Grouped,
            Grouping::Project,
        ] {
            let a = Activities::new_from_entries(&[], grouping);
            assert_eq!(a.activities.len(), 0);
            assert_eq!(a.total_work, Duration::minutes(0));
            assert_eq!(a.total_slack, Duration::minutes(0));
            assert_eq!(
                format!("{}", a),
                "-------
Total work done: 0 h 0 min
Total slacking: 0 h 0 min
"
            );
        }
    }

    #[test]
    fn test_activities_daily() {
        let a = activities_one_day(Grouping::Grouped);
        assert_eq!(a.total_work, Duration::minutes(475));
        assert_eq!(a.total_slack, Duration::minutes(65));
        assert_eq!(a.activities.len(), 7);
        assert_eq!(a.activities[0].name, "gtimelog: code");
        // first block 1:45, second block 3:05
        assert_eq!(
            a.activities[0].duration,
            Duration::hours(4) + Duration::minutes(50)
        );

        assert_eq!(
            format!("{}", a),
            " 4 h 50 min: gtimelog: code
 0 h 25 min: ** tea
 0 h 30 min: customer joe: inquiry
 0 h 40 min: ** lunch
 0 h 45 min: code
 1 h  0 min: bug triage
 0 h 50 min: customer joe: support
-------
Total work done: 7 h 55 min
Total slacking: 1 h 5 min\n"
        )
    }

    #[test]
    fn test_activities_daily_chronological() {
        let a = activities_one_day(Grouping::Chronological);
        assert_eq!(a.total_work, Duration::minutes(475));
        assert_eq!(a.total_slack, Duration::minutes(65));
        assert_eq!(
            format!("{}", a),
            "Friday, 2022-06-10
 1 h 45 min (07:00-08:45): gtimelog: code
 0 h 15 min (08:45-09:00): ** tea
 3 h  5 min (09:00-12:05): gtimelog: code
 0 h 30 min (12:05-12:35): customer joe: inquiry
 0 h 40 min (12:35-13:15): ** lunch
 0 h 45 min (13:15-14:00): code
 1 h  0 min (14:00-15:00): bug triage
 0 h 10 min (15:00-15:10): ** tea
 0 h 50 min (15:10-16:00): customer joe: support
-------
Total work done: 7 h 55 min
Total slacking: 1 h 5 min
"
        )
    }

    #[test]
    fn test_activities_daily_project() {
        let a = activities_one_day(Grouping::Project);
        assert_eq!(a.total_work, Duration::minutes(475));
        assert_eq!(a.total_slack, Duration::minutes(65));
        assert_eq!(
            format!("{}", a),
            " 4 h 50 min: gtimelog
 1 h  5 min: **
 1 h 20 min: customer joe
 1 h 45 min: (no project)
-------
Total work done: 7 h 55 min
Total slacking: 1 h 5 min
"
        )
    }

    #[test]
    fn test_activities_weekly() {
        let a = activities_one_week(Grouping::Grouped);
        assert_eq!(a.total_work, Duration::hours(3));
        assert_eq!(a.total_slack, Duration::minutes(20));
        assert_eq!(a.activities.len(), 2);
        assert_eq!(a.activities[0].name, "workw2");
        assert_eq!(a.activities[0].duration, Duration::hours(3));
        assert_eq!(a.activities[1].name, "** tea");
        assert_eq!(a.activities[1].duration, Duration::minutes(20));

        assert_eq!(
            format!("{}", a),
            " 3 h  0 min: workw2
 0 h 20 min: ** tea
-------
Total work done: 3 h 0 min
Total slacking: 0 h 20 min
"
        );
    }

    #[test]
    fn test_activities_same_day_of_month() {
        let tl = Timelog::new_from_string(
            "
2022-06-10 07:00: arrived
2022-06-10 08:00: work june
2022-07-10 07:00: arrived
2022-07-10 08:00: work july
",
        );
        let a = Activities::new_from_entries(
            tl.get_n_days(&NaiveDate::from_ymd_opt(2022, 7, 10).unwrap(), 31),
            Grouping::Grouped,
        );
        assert_eq!(
            format!("{}", a),
            " 1 h  0 min: work june
 1 h  0 min: work july
-------
Total work done: 2 h 0 min
Total slacking: 0 h 0 min
"
        );
    }

    #[test]
    fn test_activities_weekly_chronological() {
        assert_eq!(
            format!("{}", activities_one_week(Grouping::Chronological)),
            "Wednesday, 2022-06-08
 1 h  0 min (06:00-07:00): workw2
 0 h 10 min (07:00-07:10): ** tea

Thursday, 2022-06-09
 1 h  0 min (06:00-07:00): workw2

Friday, 2022-06-10
 1 h  0 min (06:00-07:00): workw2
 0 h 10 min (07:00-07:10): ** tea
-------
Total work done: 3 h 0 min
Total slacking: 0 h 20 min
"
        );
    }
}
