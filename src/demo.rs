use crate::calendar::{Appointment, EventForm};
use crate::mail::{
    recipients, Attachment, Compose, ComposeKind, Detail, Flag, Folder, FolderEntry, InboxTab,
    Message, Recipient, Upload,
};
use crate::service::{save_file, Change, Messages, Reply, Request};
use anyhow::{ensure, Context, Result};
use chrono::{Duration, Local, Utc};
use std::io::Write;
use std::sync::Arc;

struct Letter {
    folder: Folder,
    message: Message,
    text: String,
    styles: Vec<u8>,
    files: Vec<Upload>,
}

pub struct Demo {
    letters: Vec<Letter>,
    folders: Vec<Folder>,
    events: Vec<Appointment>,
    counter: u64,
}

fn me() -> Recipient {
    Recipient::new(Some("Jamie Morgan".into()), "jamie@example.org".into())
}

fn preview(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(180)
        .collect()
}

impl Demo {
    pub fn new() -> Self {
        let mut demo = Self {
            letters: Vec::new(),
            folders: Folder::ALL
                .into_iter()
                .chain([Folder::Custom("Projects".into())])
                .collect(),
            events: Vec::new(),
            counter: 100,
        };
        let items = [
            ("Sam Rivera", "Friday handover", "Hi Jamie,\n\nThe revised drawings are ready for review. Could you check the connector labels before Friday?\n\nI’ve attached the checklist for the handover. Let me know if you spot anything else that needs a second look.\n\nThanks,\nSam", 9, false),
            ("Jo Chen", "Lunch on Thursday?", "I’m free at noon on Thursday. Shall we try the little place by the station?\n\nJo", 42, false),
            ("Alex Green", "Meeting notes", "We agreed to keep the first prototype small. The next review is on Monday.\n\nAlex", 93, true),
            ("Nora Patel", "September field notes", "A few highlights from the coast, including the first day of our field study. I’ll share the photo album when the rest of the team is back.", 164, true),
            ("Mika Park", "Studio keys", "The spare keys are at reception. You can pick them up any time after 9 tomorrow.", 1382, false),
            ("River Workshop", "Your booking is confirmed", "Thanks for booking a place at our printmaking workshop. We provide ink, paper and tools. Bring a sketch if you have one.", 1540, true),
            ("Malik Jones", "A quick thank you", "Thanks for helping us make the open day happen! We’ll share the final list with the group next week.", 2980, true),
            ("Elena García", "Revised schedule", "The new timetable is ready. Could we move the afternoon session up by thirty minutes?", 3880, true),
        ];
        for (index, (name, subject, text, minutes, read)) in items.into_iter().enumerate() {
            let from = Recipient::new(
                Some(name.into()),
                format!(
                    "{}@example.org",
                    name.split_whitespace().next().unwrap().to_lowercase()
                ),
            );
            let files = if index == 0 {
                vec![Upload {
                    name: "Handover checklist.txt".into(),
                    data: Arc::from(
                        &b"Review drawings\nCheck connector labels\nConfirm delivery date\n"[..],
                    ),
                }]
            } else {
                Vec::new()
            };
            let message = Message {
                id: index.to_string(),
                subject: Some(subject.into()),
                from: Some(from),
                to_recipients: vec![me()],
                cc_recipients: if index == 2 {
                    vec![Recipient::new(
                        Some("Jo Chen".into()),
                        "jo@example.org".into(),
                    )]
                } else {
                    Vec::new()
                },
                body_preview: Some(preview(text)),
                received_date_time: Some(Utc::now() - Duration::minutes(minutes)),
                has_attachments: !files.is_empty(),
                is_read: read,
                size: Some(
                    text.len() as u64 + files.iter().map(|f| f.data.len() as u64).sum::<u64>(),
                ),
                tab: Some(if matches!(index, 5 | 7) {
                    InboxTab::Other
                } else {
                    InboxTab::Focused
                }),
                flag: (index == 2).then(|| Flag {
                    flag_status: "flagged".into(),
                }),
                ..Default::default()
            };
            demo.letters.push(Letter {
                folder: Folder::Inbox,
                message,
                text: text.into(),
                styles: Vec::new(),
                files,
            });
        }
        let today = Local::now().date_naive();
        for (index, (title, days, hour, location)) in [
            ("Project check-in", 0, 10, "Studio 2"),
            ("Lunch with Jo", 0, 12, "Station café"),
            ("Drawing review", 1, 14, "Meeting room A"),
            ("Weekly planning", 4, 9, "Main office"),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(start) = (today + Duration::days(days))
                .and_hms_opt(hour, 0, 0)
                .and_then(|d| d.and_local_timezone(Local).earliest())
            else {
                continue;
            };
            demo.events.push(Appointment {
                id: index.to_string(),
                title: title.into(),
                start,
                end: start + Duration::hours(1),
                location: location.into(),
                notes: String::new(),
                all_day: false,
                organizer: Some(me()),
                attendees: Vec::new(),
                personal: true,
                repeat: Default::default(),
                teams: false,
            });
        }
        demo
    }

    fn letter(&mut self, id: &str) -> Result<&mut Letter> {
        self.letters
            .iter_mut()
            .find(|l| l.message.id == id)
            .context("Message not found.")
    }

    fn write(&mut self, form: Compose, send: bool) -> Result<Reply> {
        form.validate(send)?;
        let mut files = form.files;
        let mut text = form.text;
        if let ComposeKind::Forward(id) | ComposeKind::Reply(id) | ComposeKind::ReplyAll(id) =
            &form.kind
        {
            let original = self.letter(id)?;
            text.push_str(&format!(
                "\n\nFrom {}\n\n{}",
                original.message.sender(),
                original.text
            ));
            if matches!(form.kind, ComposeKind::Forward(_)) {
                files.extend(original.files.clone());
            }
        }
        self.counter += 1;
        let id = if let ComposeKind::Draft(draft) = form.kind {
            let index = self
                .letters
                .iter()
                .position(|l| l.message.id == draft && l.message.is_draft)
                .context("Draft not found.")?;
            let mut retained = self.letters.remove(index).files;
            retained.extend(files);
            files = retained;
            draft
        } else {
            self.counter.to_string()
        };
        let message = Message {
            id,
            subject: Some(form.subject),
            from: Some(me()),
            to_recipients: recipients(&form.to)?,
            cc_recipients: recipients(&form.cc)?,
            bcc_recipients: recipients(&form.bcc)?,
            body_preview: Some(preview(&text)),
            received_date_time: Some(Utc::now()),
            has_attachments: !files.is_empty(),
            is_read: true,
            is_draft: !send,
            ..Default::default()
        };
        let folder = if send { Folder::Sent } else { Folder::Drafts };
        self.letters.insert(
            0,
            Letter {
                folder,
                message,
                text,
                styles: form.styles,
                files,
            },
        );
        Ok(Reply::Written(send))
    }

    fn save_event(&mut self, form: EventForm) -> Result<Reply> {
        let (start, end) = form.times()?;
        if let Some(original) = form.original {
            let item = self
                .events
                .iter_mut()
                .find(|e| e.id == original)
                .context("Event not found.")?;
            item.start = start;
            item.end = end;
            item.title = form.title;
            item.location = form.location;
            item.notes = form.notes;
            item.teams = form.teams;
            item.attendees = recipients(&form.attendees)?;
            item.all_day = form.all_day;
            item.repeat = form.repeat;
        } else {
            self.counter += 1;
            self.events.push(Appointment {
                id: self.counter.to_string(),
                title: form.title,
                start,
                end,
                location: form.location,
                notes: form.notes,
                all_day: form.all_day,
                organizer: Some(me()),
                attendees: recipients(&form.attendees)?,
                personal: true,
                repeat: form.repeat,
                teams: form.teams,
            });
        }
        Ok(Reply::SavedEvent(start.date_naive()))
    }

    pub fn perform(&mut self, request: Request) -> Result<Reply> {
        match request {
            Request::Profile => Ok(Reply::Profile(me().email().into())),
            Request::CreateFolder(name) => {
                let folder = Folder::Custom(name);
                ensure!(!self.folders.contains(&folder), "Folder already exists.");
                self.folders.push(folder.clone());
                Ok(Reply::FolderCreated(folder))
            }
            Request::List {
                folder, query, tab, ..
            } => {
                for letter in &mut self.letters {
                    if letter
                        .message
                        .snoozed_until
                        .is_some_and(|date| date <= Utc::now())
                    {
                        letter.message.snoozed_until = None;
                        if letter.folder == Folder::Snoozed {
                            letter.folder = Folder::Inbox;
                        }
                    }
                }
                let tab = (folder == Folder::Inbox && query.is_empty())
                    .then_some(tab.unwrap_or(InboxTab::Focused));
                let folders = self
                    .folders
                    .iter()
                    .map(|f| FolderEntry {
                        folder: f.clone(),
                        unread: Some(
                            self.letters
                                .iter()
                                .filter(|l| &l.folder == f && !l.message.is_read)
                                .count(),
                        ),
                    })
                    .collect();
                let items = self
                    .letters
                    .iter()
                    .filter(|l| {
                        if query.is_empty() {
                            l.folder == folder
                                && tab
                                    .is_none_or(|t| t == l.message.tab.unwrap_or(InboxTab::Focused))
                        } else {
                            crate::search::matches(&query, &l.message, &l.text)
                        }
                    })
                    .map(|l| l.message.clone())
                    .collect();
                Ok(Reply::Messages(
                    Messages {
                        folder,
                        folders,
                        tab,
                        query,
                        items,
                        next: None,
                    },
                    false,
                ))
            }
            Request::Open(id) | Request::Expand(id) => {
                let letter = self.letter(&id)?;
                letter.message.is_read = true;
                let attachments = letter
                    .files
                    .iter()
                    .enumerate()
                    .map(|(i, f)| Attachment {
                        id: i.to_string(),
                        name: f.name.clone(),
                        size: f.data.len() as u64,
                    })
                    .collect();
                Ok(Reply::Opened(Detail {
                    id,
                    read: Some(true),
                    text: letter.text.clone(),
                    styles: letter.styles.clone(),
                    content: if letter.styles.iter().any(|s| *s != 0) {
                        crate::mail::runs(&letter.text, &letter.styles)
                            .map(|(text, bits)| crate::mail::Part {
                                text: text.to_owned(),
                                bold: bits & crate::mail::BOLD != 0,
                                italic: bits & crate::mail::ITALIC != 0,
                                underline: bits & crate::mail::UNDERLINE != 0,
                                ..Default::default()
                            })
                            .collect()
                    } else {
                        Vec::new()
                    },
                    attachments,
                    ..Default::default()
                }))
            }
            Request::Change(id, change) => {
                let letter = self.letter(&id)?;
                match change {
                    Change::Read(value) => letter.message.is_read = value,
                    Change::Flag(on) => {
                        letter.message.flag = on.then(|| Flag {
                            flag_status: "flagged".into(),
                        })
                    }
                    Change::Move(ref to) => {
                        letter.message.snoozed_until = None;
                        letter.folder = to.clone();
                    }
                    Change::Pin(on) => letter.message.pinned = on,
                    Change::Category(ref name, on) => letter.message.categorize(name, on),
                    Change::Snooze(when) => {
                        letter.message.snoozed_until = Some(when.wake().to_utc());
                        letter.folder = Folder::Snoozed;
                    }
                    Change::Report { .. } => letter.folder = Folder::Junk,
                }
                Ok(Reply::Changed(id, change))
            }
            Request::Write(form, send) => self.write(*form, send),
            Request::Download {
                message,
                file,
                path,
            } => {
                let item = self
                    .letter(&message)?
                    .files
                    .get(file.parse::<usize>()?)
                    .context("File not found.")?;
                save_file(&path, |out| Ok(out.write_all(&item.data)?))?;
                Ok(Reply::Downloaded(path))
            }
            Request::Week(date) | Request::PrefetchWeek { date, .. } => {
                let week = crate::calendar::monday(date);
                let mut events: Vec<_> = self
                    .events
                    .iter()
                    .flat_map(|e| e.occurrences(week))
                    .collect();
                events.sort_by_key(|e| e.start);
                Ok(Reply::Week(date, events))
            }
            Request::SaveEvent(form) => self.save_event(form),
            Request::RemoveEvent(original) => {
                let index = self
                    .events
                    .iter()
                    .position(|e| e.id == original)
                    .context("Event not found.")?;
                ensure!(
                    self.events[index].personal,
                    "Only personal events can be removed."
                );
                self.events.remove(index);
                Ok(Reply::RemovedEvent)
            }
            Request::ViewOutlook
            | Request::Mcp(_)
            | Request::Signature
            | Request::Suggest(..)
            | Request::Offline(_)
            | Request::Schedule(_)
            | Request::Show(_)
            | Request::Render(_)
            | Request::Draw { .. }
            | Request::LayoutReport(_)
            | Request::Back
            | Request::Sort(_)
            | Request::ConfirmSend => {
                anyhow::bail!("The demo works offline.")
            }
            Request::Disconnect => Ok(Reply::Disconnected),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edited_draft_goes_to_sent_once_and_keeps_attachments() {
        let mut demo = Demo::new();
        let compose = Compose {
            to: "a@example.org".into(),
            subject: "Test".into(),
            text: "Body".into(),
            files: demo.letters[0].files.clone(),
            ..Default::default()
        };
        demo.write(compose, false).unwrap();
        let mut draft = Compose::edit(&demo.letters[0].message, &Detail::default());
        draft.text = "Updated".into();
        demo.write(draft.clone(), true).unwrap();
        assert_eq!(demo.letters[0].folder, Folder::Sent);
        assert_eq!(demo.letters[0].files.len(), 1);
        assert_eq!(demo.letters[0].text, "Updated");
        assert!(demo.write(draft, true).is_err());
    }
}
