use super::*;
use crate::{
    calendar::EventForm,
    mail::recipients,
    view::{EventAction, View},
};

impl OutlookSession {
    pub(super) fn open_appointment(
        &mut self,
        date: NaiveDate,
        id: &str,
        action: EventAction,
    ) -> Result<()> {
        self.week(date)?;
        let result = self.page()?.run(
            "event",
            id,
            json!({"edit":action==EventAction::Edit,"remove":action==EventAction::Remove}),
        )?;
        ensure!(
            result["state"] == "opened",
            "Outlook could not identify this event. Refresh Calendar before trying again."
        );
        Ok(())
    }

    pub(super) fn review_event(&mut self, form: EventForm) -> Result<Reply> {
        let (start, end) = form.times()?;
        let editing = form.original.is_some();
        if let Some(id) = &form.original {
            let from = form
                .original_date
                .context("Open the original event first.")?;
            self.open_appointment(from, id, EventAction::Edit)?;
        } else {
            // Keep event text and addresses out of browser history and URLs.
            let mut url = self.url("calendar", "deeplink/compose");
            let separator = if url.contains('?') { '&' } else { '?' };
            let time = |t: chrono::DateTime<Local>| {
                if form.all_day {
                    t.format("%Y-%m-%d").to_string()
                } else {
                    t.to_utc().format("%Y-%m-%dT%H:%M:%SZ").to_string()
                }
            };
            url.push_str(&format!(
                "{separator}startdt={}&enddt={}&allday={}",
                time(start),
                time(end),
                form.all_day
            ));
            self.page()?.open_tool(&url)?;
        }
        let attendees = recipients(&form.attendees)?
            .into_iter()
            .map(|p| p.email().to_owned())
            .collect::<Vec<_>>();
        let data = json!({"fill":true,"editing":editing,"title":form.title,"location":form.location,
            "notes":form.notes,"start":form.start,"end":form.end,"day":form.date,"until":form.end_date,
            "attendees":attendees,"teams":form.teams,"repeat":form.repeat,"scheduling":form.scheduling});
        let start_wait = Instant::now();
        let result = (|| -> Result<()> {
            loop {
                let state = self.page()?.run("event", "", data.clone())?;
                if state["state"] == "review" {
                    return Ok(());
                }
                ensure!(
                    start_wait.elapsed() < Duration::from_secs(8),
                    "Calendar did not open an editor. Your changes are still in Rusty Outlook."
                );
                std::thread::sleep(Duration::from_millis(200));
            }
        })();
        if let Err(error) = result {
            self.page()?.close_tool();
            if editing {
                self.discard_calendar();
            }
            return Err(error);
        }
        Ok(self.embed(View::ReviewEvent(start.date_naive())))
    }
}
