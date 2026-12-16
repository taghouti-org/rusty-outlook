use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use serde::Deserialize;

const INBOX: &str = "https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub subject: Option<String>,
    pub from: Option<Recipient>,
    pub received_date_time: String,
    pub is_read: bool,
    pub body: Body,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    pub email_address: Address,
}

#[derive(Default, Deserialize)]
pub struct Address {
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Deserialize)]
pub struct Body {
    pub content: String,
}

impl Message {
    pub fn title(&self) -> &str {
        self.subject.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("(No subject)")
    }

    pub fn sender(&self) -> &str {
        self.from.as_ref().and_then(|r| {
            let addr = &r.email_address;
            addr.name.as_deref().filter(|s| !s.is_empty()).or(addr.address.as_deref())
        }).unwrap_or("Unknown sender")
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        self.title().to_lowercase().contains(&query) || self.sender().to_lowercase().contains(&query)
    }
}

#[derive(Deserialize)]
pub struct Page {
    pub value: Vec<Message>,
    #[serde(rename = "@odata.nextLink")]
    pub next: Option<String>,
}

fn graph_url(raw: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(raw)?;
    if url.scheme() != "https" || url.host_str() != Some("graph.microsoft.com")
        || url.port_or_known_default() != Some(443) || !url.username().is_empty() || url.password().is_some() {
        bail!("Invalid Graph continuation URL");
    }
    Ok(url)
}

pub fn inbox(http: &Client, token: &str, next: Option<&str>) -> Result<Page> {
    let request = match next {
        Some(link) => http.get(graph_url(link)?),
        None => http.get(INBOX).query(&[
            ("$top", "25"),
            ("$orderby", "receivedDateTime desc"),
            ("$select", "id,subject,from,receivedDateTime,isRead,body"),
        ]),
    };
    let response = request.bearer_auth(token)
        .header("Prefer", r#"outlook.body-content-type="text""#)
        .send().context("Could not reach Microsoft Graph")?;
    if response.status().as_u16() == 401 {
        bail!("Session expired. Disconnect and sign in again.");
    }
    if !response.status().is_success() {
        bail!("Graph returned HTTP {} while loading the inbox.", response.status());
    }
    Ok(response.json()?)
}

pub fn demo() -> Vec<Message> {
    [
        ("Friday handover", "Sam Rivera", "14:20", false,
         "The revised drawings are ready for review.\n\nCould you check the connector labels before Friday?\n\nSam"),
        ("Lunch on Thursday?", "Jo Chen", "11:05", false,
         "I'm free at noon on Thursday. Shall we try the little place by the station?\n\nJo"),
        ("Meeting notes", "Alex Green", "09:15", true,
         "We agreed to keep the first prototype small. The next review is on Monday.\n\nAlex"),
    ].into_iter().map(|(subject, sender, time, is_read, content)| Message {
        id: subject.into(), subject: Some(subject.into()),
        from: Some(Recipient { email_address: Address { name: Some(sender.into()), address: None } }),
        received_date_time: format!("2026-12-15T{time}:00Z"), is_read,
        body: Body { content: content.into() },
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_matches_sender_or_subject_case_insensitively() {
        let messages = demo();
        assert!(messages[0].matches(" sam "));
        assert!(messages[0].matches("HANDOVER"));
        assert!(!messages[0].matches("Thursday"));
    }
    #[test]
    fn paging_keeps_the_token_on_graph() {
        assert!(graph_url(INBOX).is_ok());
        assert!(graph_url("https://graph.microsoft.com.example.org/next").is_err());
        assert!(graph_url("http://graph.microsoft.com/next").is_err());
        assert!(graph_url("https://graph.microsoft.com:8443/next").is_err());
    }
}
