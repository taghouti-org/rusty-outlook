use eframe::egui::{ColorImage, Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventAction {
    Open,
    Edit,
    Remove,
}

#[derive(Clone, Debug)]
pub enum View {
    Original(String),
    Invitation(String),
    Draft(String),
    Prepared(&'static str),
    People,
    Tasks,
    Rules,
    Calendars,
    Appointment {
        date: chrono::NaiveDate,
        id: String,
        action: EventAction,
    },
    ReviewEvent(chrono::NaiveDate),
    Shared(String),
}

impl View {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Original(_) => "Original message",
            Self::Invitation(_) => "Meeting invitation",
            Self::Draft(_) => "Edit draft",
            Self::Prepared(title) => title,
            Self::People => "People",
            Self::Tasks => "Microsoft To Do",
            Self::Rules => "Inbox rules",
            Self::Calendars => "Shared calendars",
            Self::Appointment {
                action: EventAction::Edit,
                ..
            } => "Edit in Outlook Calendar",
            Self::Appointment {
                action: EventAction::Remove,
                ..
            } => "Review before removing in Outlook",
            Self::Appointment { .. } => "Event and meeting responses",
            Self::ReviewEvent(_) => "Review and save in Outlook Calendar",
            Self::Shared(_) => "Shared mailbox",
        }
    }

    pub fn read_only(&self) -> bool {
        matches!(self, Self::Original(_))
    }
}

pub enum Input {
    Pointer {
        position: [f32; 2],
        kind: Pointer,
        modifiers: Modifiers,
    },
    Key(Key, Modifiers),
    Text(String),
    Copy,
}

#[derive(Clone, Copy)]
pub enum Pointer {
    Move(bool),
    Down(u8),
    Up(u8),
    Scroll([f32; 2]),
}

pub struct Update {
    pub size: [u32; 2],
    pub events: Vec<Input>,
}

pub struct Frame {
    pub pixels: ColorImage,
    pub copied: Option<String>,
}

/// A message drawn as HTML by the browser, cut into tiles so tall ones fit in textures.
pub struct Document {
    pub width: u32,
    pub tiles: Vec<Tile>,
    pub links: Vec<Link>,
    pub truncated: bool,
}

pub struct Tile {
    pub size: [u32; 2],
    pub pixels: Option<ColorImage>,
    pub texture: Option<eframe::egui::TextureHandle>,
}

#[derive(serde::Deserialize)]
pub struct Link {
    pub area: [f32; 4],
    pub url: String,
}
