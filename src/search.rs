use crate::mail::Message;
use anyhow::{ensure, Context, Result};
use chrono::{Local, NaiveDate};

#[derive(Default)]
pub struct Search {
    pub keywords: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub category: String,
    pub after: String,
    pub before: String,
    pub attachments: bool,
    pub flagged: bool,
}

impl Search {
    pub fn query(&self) -> Result<String> {
        let mut parts = vec![self.keywords.trim().to_owned()];
        for (key, value) in [
            ("from", &self.from),
            ("to", &self.to),
            ("subject", &self.subject),
            ("category", &self.category),
        ] {
            if !value.trim().is_empty() {
                ensure!(!value.contains('"'), "Remove quotation marks from filters.");
                parts.push(format!("{key}:\"{}\"", value.trim()));
            }
        }
        if self.attachments {
            parts.push("hasattachment:yes".into());
        }
        if self.flagged {
            parts.push("isflagged:yes".into());
        }
        if !(self.after.is_empty() && self.before.is_empty()) {
            let parse = |s: &str| {
                NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
                    .context("Use dates in YYYY-MM-DD format.")
            };
            let from = if self.after.is_empty() {
                NaiveDate::from_ymd_opt(1900, 1, 1).unwrap()
            } else {
                parse(&self.after)?
            };
            let to = if self.before.is_empty() {
                Local::now().date_naive()
            } else {
                parse(&self.before)?
            };
            ensure!(from <= to, "The end date must be on or after the start.");
            parts.push(format!(
                "received:{}..{}",
                from.format("%m/%d/%Y"),
                to.format("%m/%d/%Y")
            ));
        }
        Ok(parts.join(" ").trim().to_owned())
    }
}

// Use the same query produced by the filter panel when searching a local mailbox.
pub fn matches(query: &str, msg: &Message, text: &str) -> bool {
    let mut quoted = false;
    let query = query.to_lowercase();
    query
        .split(|c: char| {
            if c == '"' {
                quoted = !quoted;
            }
            !quoted && c.is_whitespace()
        })
        .filter(|s| !s.is_empty())
        .all(|part| {
            let (key, value) = part.split_once(':').unwrap_or(("", part));
            let v = value.trim_matches('"');
            let contains = |s: &str| s.to_lowercase().contains(v);
            match key {
                "from" => msg
                    .from
                    .iter()
                    .any(|p| contains(p.name()) || contains(p.email())),
                "to" => msg
                    .to_recipients
                    .iter()
                    .any(|p| contains(p.name()) || contains(p.email())),
                "subject" => contains(msg.title()),
                "category" => msg.categories.iter().any(|c| contains(c)),
                "hasattachment" => msg.has_attachments == (v == "yes"),
                "isflagged" => msg.flagged() == (v == "yes"),
                "received" => {
                    let (from, to) = v.split_once("..").unwrap_or((v, v));
                    let parse = |s| NaiveDate::parse_from_str(s, "%m/%d/%Y").ok();
                    match (parse(from), parse(to), msg.received_date_time) {
                        (Some(a), Some(b), Some(date)) => {
                            (a..=b).contains(&date.with_timezone(&Local).date_naive())
                        }
                        _ => false,
                    }
                }
                _ => {
                    msg.matches(part.trim_matches('"'))
                        || text.to_lowercase().contains(part.trim_matches('"'))
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advanced_filters_combine_as_one_mailbox_query() {
        let mut filter = Search {
            subject: "Project review".into(),
            attachments: true,
            after: "2026-01-03".into(),
            before: "2026-01-04".into(),
            ..Default::default()
        };
        let msg = Message {
            subject: Some("Project review today".into()),
            has_attachments: true,
            received_date_time: Some("2026-01-03T12:30:00Z".parse().unwrap()),
            ..Default::default()
        };
        let query = filter.query().unwrap();
        assert_eq!(
            query,
            r#"subject:"Project review" hasattachment:yes received:01/03/2026..01/04/2026"#
        );
        assert!(matches(&query, &msg, ""));
        filter.flagged = true;
        assert!(!matches(&filter.query().unwrap(), &msg, ""));
        filter.before = "2026-01-02".into();
        assert!(filter.query().is_err());
    }
}
