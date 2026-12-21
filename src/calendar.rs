use crate::mail::Recipient;
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone};

pub fn monday(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

pub fn month_weeks(date: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let first = date.with_day(1).unwrap();
    let next = first + chrono::Months::new(1);
    (0..6)
        .map(move |i| monday(first) + Duration::weeks(i))
        .take_while(move |week| *week < next)
}

fn local_time(time: NaiveDateTime) -> Result<DateTime<Local>> {
    Local.from_local_datetime(&time).single().context(
        "This time is missing or ambiguous because the clocks change. Choose another local time.",
    )
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Appointment {
    pub id: String,
    pub title: String,
    pub start: DateTime<Local>,
    pub end: DateTime<Local>,
    pub location: String,
    pub notes: String,
    pub all_day: bool,
    #[serde(skip)]
    pub organizer: Option<Recipient>,
    #[serde(skip)]
    pub attendees: Vec<Recipient>,
    #[serde(skip)]
    pub personal: bool,
    #[serde(default)]
    pub teams: bool,
    #[serde(default)]
    pub repeat: Repeat,
}

impl Appointment {
    pub fn on_day(&self, date: NaiveDate) -> bool {
        let start = date.and_hms_opt(0, 0, 0).unwrap();
        self.end.naive_local() > start && self.start.naive_local() < start + Duration::days(1)
    }

    pub fn occurrences(&self, week: NaiveDate) -> Vec<Self> {
        if self.repeat == Repeat::Never {
            return if self.start.date_naive() < week + Duration::weeks(1)
                && self.end.naive_local() > week.and_time(chrono::NaiveTime::MIN)
            {
                vec![self.clone()]
            } else {
                Vec::new()
            };
        }
        let origin = self.start.date_naive();
        let length = self.end.naive_local() - self.start.naive_local();
        let days = length.num_days().clamp(0, 366) + 1;
        (-days..7)
            .filter_map(|offset| {
                let date = week + Duration::days(offset);
                if date < origin
                    || !match self.repeat {
                        Repeat::Daily => true,
                        Repeat::Weekly => date.weekday() == origin.weekday(),
                        Repeat::Monthly => date.day() == origin.day(),
                        Repeat::Yearly => {
                            date.day() == origin.day() && date.month() == origin.month()
                        }
                        Repeat::Never => false,
                    }
                {
                    return None;
                }
                let at = date.and_time(self.start.time());
                let start = local_time(at).ok()?;
                let end = local_time(at + length).ok()?;
                if end.naive_local() <= week.and_time(chrono::NaiveTime::MIN) {
                    return None;
                }
                Some(Self {
                    start,
                    end,
                    ..self.clone()
                })
            })
            .collect()
    }

    pub fn hours(&self) -> String {
        if self.all_day {
            return crate::text::t("All day").into();
        }
        let day = if self.end.date_naive() == self.start.date_naive() {
            String::new()
        } else {
            crate::text::date(self.end.date_naive(), "%a ")
        };
        format!(
            "{} – {day}{}",
            self.start.format("%H:%M"),
            self.end.format("%H:%M")
        )
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Repeat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Does not repeat",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
            Self::Yearly => "Yearly",
        }
    }
}

#[derive(Clone)]
pub struct EventForm {
    pub original: Option<String>,
    pub original_date: Option<NaiveDate>,
    pub title: String,
    pub date: String,
    pub start: String,
    pub end_date: String,
    pub end: String,
    pub location: String,
    pub notes: String,
    pub all_day: bool,
    pub attendees: String,
    pub teams: bool,
    pub repeat: Repeat,
    pub scheduling: bool,
}

impl EventForm {
    pub fn new(date: NaiveDate) -> Self {
        Self {
            original: None,
            original_date: None,
            title: String::new(),
            date: date.to_string(),
            start: "09:00".into(),
            end_date: date.to_string(),
            end: "10:00".into(),
            location: String::new(),
            notes: String::new(),
            all_day: false,
            attendees: String::new(),
            teams: false,
            repeat: Repeat::Never,
            scheduling: false,
        }
    }

    pub fn edit(item: &Appointment) -> Self {
        Self {
            original: Some(item.id.clone()),
            original_date: Some(item.start.date_naive()),
            title: item.title.clone(),
            date: item.start.date_naive().to_string(),
            start: item.start.format("%H:%M").to_string(),
            end_date: item.end.date_naive().to_string(),
            end: item.end.format("%H:%M").to_string(),
            location: item.location.clone(),
            notes: item.notes.clone(),
            all_day: item.all_day,
            attendees: crate::mail::addresses(&item.attendees),
            teams: item.teams,
            repeat: item.repeat,
            scheduling: false,
        }
    }

    pub fn moved(item: &Appointment, date: NaiveDate, minute: u32) -> Result<Self> {
        let at = date
            .and_hms_opt(minute / 60, minute % 60, 0)
            .context("Choose a time within the day.")?;
        let start = local_time(at)?;
        let end = start + (item.end - item.start);
        let mut form = Self::edit(item);
        form.date = date.to_string();
        form.start = start.format("%H:%M").to_string();
        form.end_date = end.date_naive().to_string();
        form.end = end.format("%H:%M").to_string();
        Ok(form)
    }

    pub fn times(&self) -> Result<(DateTime<Local>, DateTime<Local>)> {
        ensure!(!self.title.trim().is_empty(), "Give this event a title.");
        crate::mail::recipients(&self.attendees)?;
        let parse = |date: &str, time: &str| {
            let time = NaiveDateTime::parse_from_str(
                &format!("{} {}", date.trim(), time.trim()),
                "%Y-%m-%d %H:%M",
            )
            .context("Enter dates as YYYY-MM-DD and times as HH:MM.")?;
            ensure!(
                (1..=9999).contains(&time.year()),
                "Use a year from 0001 to 9999."
            );
            local_time(time)
        };
        let start = parse(&self.date, if self.all_day { "00:00" } else { &self.start })?;
        let mut end = parse(
            &self.end_date,
            if self.all_day { "00:00" } else { &self.end },
        )?;
        if self.all_day && end == start {
            end = local_time(end.naive_local() + Duration::days(1))?;
        }
        ensure!(end > start, "The end must come after the start.");
        Ok((start, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn month_grid_starts_on_monday_and_spans_the_last_week() {
        for (year, month, rows) in [
            (2026, 2, 5),
            (2024, 2, 5),
            (2026, 8, 6),
            (2026, 12, 5),
            (2027, 2, 4),
        ] {
            let date = NaiveDate::from_ymd_opt(year, month, 15).unwrap();
            let weeks = month_weeks(date).collect::<Vec<_>>();
            assert_eq!(weeks.len(), rows);
            assert_eq!(weeks[0].weekday(), chrono::Weekday::Mon);
            assert!(weeks[0] <= date.with_day(1).unwrap());
            assert!(
                weeks[rows - 1] + Duration::weeks(1)
                    >= date.with_day(1).unwrap() + chrono::Months::new(1)
            );
        }
    }
    #[test]
    fn validates_date_ranges_across_year_boundaries() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut form = EventForm::new(date);
        form.title = "Handover".into();
        form.start = "23:00".into();
        form.end = "00:30".into();
        assert!(form.times().is_err());
        form.end_date = "2027-01-01".into();
        assert!(form.times().is_ok());
        assert_eq!(monday(date).to_string(), "2026-12-28");
    }
    #[test]
    fn event_years_must_fit_the_calendar_date_format() {
        let mut form = EventForm::new(Local::now().date_naive());
        form.title = "Planning".into();
        for date in ["+262142-12-31", "0000-01-01"] {
            form.date = date.into();
            form.end_date = date.into();
            assert!(form.times().is_err(), "accepted {date}");
        }
    }
}
