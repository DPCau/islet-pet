//! Typed application messages carried by Islet Pet's companion GATT service.

mod fragments;

pub use fragments::{fragment, Reassembler, MAX_VALUE_BYTES, MIN_VALUE_BYTES};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const SERVICE_UUID: &str = "8ab13ae0-cb61-4d17-a3e1-3204e5c6ea45";
pub const DESKTOP_WRITE_UUID: &str = "8ab13ae1-cb61-4d17-a3e1-3204e5c6ea45";
pub const DEVICE_INDICATE_UUID: &str = "8ab13ae2-cb61-4d17-a3e1-3204e5c6ea45";
pub const VERSION: u8 = 1;
pub const MAX_MESSAGE_BYTES: usize = 2048;
pub const MAX_OPTIONS: u8 = 8;
pub const MAX_OFFER_MS: u32 = 120_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidSize,
    InvalidMessage,
    UnsupportedVersion,
    InvalidFragment,
    OutOfOrder,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Packet {
    pub v: u8,
    pub epoch: u64,
    pub revision: u64,
    pub message: Message,
}

impl Packet {
    pub fn new(epoch: u64, revision: u64, message: Message) -> Self {
        Self {
            v: VERSION,
            epoch,
            revision,
            message,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let payload = serde_json::to_vec(self).map_err(|_| Error::InvalidMessage)?;
        check_size(&payload)?;
        Ok(payload)
    }

    pub fn decode(payload: &[u8]) -> Result<Self, Error> {
        check_size(payload)?;
        let shape = serde_json::from_slice(payload).map_err(|_| Error::InvalidMessage)?;
        if !has_named_shape(&shape) {
            return Err(Error::InvalidMessage);
        }
        // Parse the original bytes, not the Value: the typed decoder checks for
        // duplicate fields and retains the original integer tokens.
        let packet: Self = serde_json::from_slice(payload).map_err(|_| Error::InvalidMessage)?;
        packet.validate()?;
        Ok(packet)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.v != VERSION {
            return Err(Error::UnsupportedVersion);
        }
        if self.epoch == 0 || self.revision == 0 {
            return Err(Error::InvalidMessage);
        }
        match &self.message {
            Message::InteractionOffer(offer) => offer.validate(),
            Message::InteractionAnswer(answer)
                if answer.offer_id == 0
                    || matches!(answer.choice, Choice::Select(index) if index >= MAX_OPTIONS) =>
            {
                Err(Error::InvalidMessage)
            }
            _ => Ok(()),
        }
    }
}

// Serde's derived structs and adjacently tagged enums can accept positional
// arrays, and unit variants can accept explicit null content. The v1 JSON
// format requires named objects and omission of inapplicable content.
fn has_named_shape(json: &serde_json::Value) -> bool {
    let Some(message) = json.get("message").and_then(serde_json::Value::as_object) else {
        return false;
    };
    match message.get("type").and_then(serde_json::Value::as_str) {
        Some("state.ack") => !message.contains_key("data"),
        Some("state.snapshot") => message
            .get("data")
            .is_some_and(serde_json::Value::is_object),
        Some("interaction.offer") => {
            tagged_field(message.get("data"), "kind", "question", "optionCount")
        }
        Some("interaction.answer") => {
            tagged_field(message.get("data"), "choice", "select", "index")
        }
        _ => false,
    }
}

fn tagged_field(
    data: Option<&serde_json::Value>,
    field: &str,
    variant: &str,
    content: &str,
) -> bool {
    let Some(object) = data
        .and_then(|data| data.get(field))
        .and_then(serde_json::Value::as_object)
    else {
        return false;
    };
    let has_content = object.get("type").and_then(serde_json::Value::as_str) == Some(variant);
    object.contains_key(content) == has_content
}

fn check_size(payload: &[u8]) -> Result<(), Error> {
    if payload.is_empty() || payload.len() > MAX_MESSAGE_BYTES {
        return Err(Error::InvalidSize);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", deny_unknown_fields)]
pub enum Message {
    #[serde(rename = "state.snapshot")]
    StateSnapshot(Snapshot),
    #[serde(rename = "state.ack")]
    StateAck,
    #[serde(rename = "interaction.offer")]
    InteractionOffer(Offer),
    #[serde(rename = "interaction.answer")]
    InteractionAnswer(Answer),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub mood: Mood,
    pub active_sessions: u16,
    pub unread: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Idle,
    Working,
    Waiting,
    Celebrating,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Offer {
    pub offer_id: u32,
    pub expires_in_ms: u32,
    pub kind: OfferKind,
}

impl Offer {
    fn validate(&self) -> Result<(), Error> {
        if self.offer_id == 0 || !(1..=MAX_OFFER_MS).contains(&self.expires_in_ms) {
            return Err(Error::InvalidMessage);
        }
        if matches!(self.kind, OfferKind::Question(count) if !(1..=MAX_OPTIONS).contains(&count)) {
            return Err(Error::InvalidMessage);
        }
        Ok(())
    }

    pub fn accepts(self, answer: Answer) -> bool {
        if self.offer_id == 0 || self.offer_id != answer.offer_id {
            return false;
        }
        match (self.kind, answer.choice) {
            (_, Choice::Dismiss) | (OfferKind::Attention, Choice::Confirm) => true,
            (OfferKind::Permission, Choice::AllowOnce | Choice::Deny) => true,
            (OfferKind::Question(count), Choice::Select(index)) => index < count,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "optionCount",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum OfferKind {
    Attention,
    Permission,
    Question(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answer {
    pub offer_id: u32,
    pub choice: Choice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "index",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Choice {
    Confirm,
    Dismiss,
    AllowOnce,
    Deny,
    Select(u8),
}

#[cfg(test)]
mod tests;
