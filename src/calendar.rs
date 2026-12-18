use crate::graph::ItemVersion;
use crate::mail::Recipient;
use crate::session::random_id;
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::Deserialize;

pub fn monday(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

fn local_time(time: NaiveDateTime) -> Result<DateTime<Local>> {
    Local.from_local_datetime(&time).single().context(
        "This time is missing or ambiguous because the clocks change. Choose another local time.",
    )
}

pub fn week_bounds(week: NaiveDate) -> Result<(DateTime<Utc>, DateTime<Utc>)> {
    let midnight =
        |date: NaiveDate| local_time(date.and_hms_opt(0, 0, 0).unwrap()).map(|t| t.to_utc());
    Ok((midnight(week)?, midnight(week + Duration::weeks(1))?))
}

#[derive(Clone, Debug)]
pub struct Appointment {
    pub id: String,
    pub etag: Option<String>,
    pub title: String,
    pub start: DateTime<Local>,
    pub end: DateTime<Local>,
    pub location: String,
    pub notes: String,
    pub all_day: bool,
    pub organizer: Option<Recipient>,
    pub attendees: Vec<Recipient>,
    pub personal: bool,
    pub link: Option<String>,
}

impl Appointment {
    pub fn version(&self) -> ItemVersion {
        ItemVersion {
            id: self.id.clone(),
            etag: self.etag.clone(),
        }
    }

    pub fn on_day(&self, date: NaiveDate) -> bool {
        let start = date.and_hms_opt(0, 0, 0).unwrap();
        self.end.naive_local() > start && self.start.naive_local() < start + Duration::days(1)
    }

    pub fn hours(&self) -> String {
        if self.all_day {
            return "All day".into();
        }
        let end = if self.end.date_naive() == self.start.date_naive() {
            "%H:%M"
        } else {
            "%a %H:%M"
        };
        format!("{} – {}", self.start.format("%H:%M"), self.end.format(end))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEvent {
    id: String,
    #[serde(rename = "@odata.etag")]
    etag: Option<String>,
    subject: Option<String>,
    start: EventTime,
    end: EventTime,
    is_all_day: bool,
    is_organizer: bool,
    pub is_cancelled: bool,
    #[serde(rename = "type")]
    event_type: String,
    location: Option<Location>,
    body_preview: Option<String>,
    organizer: Option<Recipient>,
    #[serde(default)]
    attendees: Vec<Recipient>,
    web_link: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Location {
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventTime {
    date_time: String,
    time_zone: String,
}

impl EventTime {
    fn local(&self, all_day: bool) -> Result<DateTime<Local>> {
        let time = self.date_time.parse::<NaiveDateTime>()?;
        if all_day {
            return local_time(time.date().and_hms_opt(0, 0, 0).unwrap());
        }
        ensure!(
            self.time_zone == "UTC",
            "Expected UTC from the calendar service."
        );
        Ok(time.and_utc().with_timezone(&Local))
    }
}

impl TryFrom<GraphEvent> for Appointment {
    type Error = anyhow::Error;
    fn try_from(event: GraphEvent) -> Result<Self> {
        Ok(Self {
            id: event.id,
            etag: event.etag,
            title: event
                .subject
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "(No title)".into()),
            start: event.start.local(event.is_all_day)?,
            end: event.end.local(event.is_all_day)?,
            location: event
                .location
                .and_then(|loc| loc.display_name)
                .unwrap_or_default(),
            notes: event.body_preview.unwrap_or_default(),
            all_day: event.is_all_day,
            personal: event.is_organizer
                && event.attendees.is_empty()
                && event.event_type == "singleInstance"
                && !event.is_all_day,
            organizer: event.organizer,
            attendees: event.attendees,
            link: event.web_link,
        })
    }
}

#[derive(Clone)]
pub struct EventForm {
    pub original: Option<ItemVersion>,
    pub transaction_id: String,
    pub title: String,
    pub date: String,
    pub start: String,
    pub end_date: String,
    pub end: String,
    pub location: String,
    pub notes: String,
}

impl EventForm {
    pub fn new(date: NaiveDate) -> Result<Self> {
        Ok(Self {
            original: None,
            transaction_id: random_id()?,
            title: String::new(),
            date: date.to_string(),
            start: "09:00".into(),
            end_date: date.to_string(),
            end: "10:00".into(),
            location: String::new(),
            notes: String::new(),
        })
    }

    pub fn edit(item: &Appointment) -> Self {
        Self {
            original: Some(item.version()),
            transaction_id: String::new(),
            title: item.title.clone(),
            date: item.start.date_naive().to_string(),
            start: item.start.format("%H:%M").to_string(),
            end_date: item.end.date_naive().to_string(),
            end: item.end.format("%H:%M").to_string(),
            location: item.location.clone(),
            notes: item.notes.clone(),
        }
    }

    pub fn times(&self) -> Result<(DateTime<Local>, DateTime<Local>)> {
        ensure!(!self.title.trim().is_empty(), "Give this event a title.");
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
        let start = parse(&self.date, &self.start)?;
        let end = parse(&self.end_date, &self.end)?;
        ensure!(end > start, "The end must come after the start.");
        Ok((start, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_date_ranges_across_year_boundaries() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let mut form = EventForm::new(date).unwrap();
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
        let mut form = EventForm::new(Local::now().date_naive()).unwrap();
        form.title = "Planning".into();
        for date in ["+262142-12-31", "0000-01-01"] {
            form.date = date.into();
            form.end_date = date.into();
            assert!(form.times().is_err(), "accepted {date}");
        }
    }

    #[test]
    fn converts_graph_fractional_seconds_as_utc() {
        let time = EventTime {
            date_time: "2026-08-20T13:15:00.0000000".into(),
            time_zone: "UTC".into(),
        };
        assert_eq!(
            time.local(false).unwrap().to_utc().to_rfc3339(),
            "2026-08-20T13:15:00+00:00"
        );
    }
}
