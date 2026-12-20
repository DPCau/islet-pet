//! Optional companion device link. Host checks stay local to the desktop.

mod companion;
mod connection;
pub(crate) mod firmware;
mod host_status;
pub(crate) mod secure;
pub(crate) mod tasks;

mod discovery;
pub(crate) mod render;
mod transport;

pub use connection::{DeviceLink, DeviceLinkState, DeviceLinkView};
pub(crate) use discovery::SelectedTarget;
pub use discovery::{
    DeviceDiscovery, DeviceDiscoveryView, DiscoveredDeviceView, SelectedDeviceView,
};
use islet_core::{AppSnapshot, PetMood};
use islet_device_protocol::{
    fragment, Answer, Error, Message, Mood, Offer, OfferKind, Packet, Reassembler, Snapshot,
};
use std::io;
use std::time::{Duration, Instant};
pub use transport::{DeviceTransport, FakeTransport};

const ACK_RETRY: Duration = Duration::from_secs(1);
const MAX_FRAMES_PER_POLL: usize = 160;

#[derive(Default)]
pub struct DeviceManager {
    capture_sequence: u64,
    latest: Option<(u64, Snapshot)>,
    link: Option<Link>,
}

struct Link {
    transport: Box<dyn DeviceTransport>,
    value_bytes: usize,
    epoch: u64,
    next_transfer_id: u32,
    next_offer_id: u32,
    received: Reassembler,
    sent_snapshot: Option<(u64, Instant)>,
    acked_revision: Option<u64>,
    pending_offer: Option<PendingOffer>,
}

struct PendingOffer {
    revision: u64,
    offer: Offer,
    expires_at: Instant,
}

impl DeviceManager {
    /// Accepts captures in sequence and advances the device revision only on a visible change.
    pub fn observe(&mut self, capture_sequence: u64, snapshot: &AppSnapshot) {
        self.observe_state(capture_sequence, project(snapshot));
    }

    pub fn attach(&mut self, transport: impl DeviceTransport + 'static) -> Result<(), Error> {
        let value_bytes = transport.value_bytes();
        fragment(b"x", 1, value_bytes)?;
        self.link = Some(Link {
            transport: Box::new(transport),
            value_bytes,
            epoch: loop {
                let epoch = rand::random();
                if epoch != 0 {
                    break epoch;
                }
            },
            next_transfer_id: 1,
            next_offer_id: 1,
            received: Reassembler::default(),
            sent_snapshot: None,
            acked_revision: None,
            pending_offer: None,
        });
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.link = None;
    }

    /// Returns whether the device transport still has an interaction offer in flight.
    pub fn has_pending_work(&self) -> bool {
        self.link.as_ref().is_some_and(|link| {
            link.pending_offer.is_some()
                || link
                    .sent_snapshot
                    .is_some_and(|(revision, _)| link.acked_revision != Some(revision))
        })
    }

    /// Runs bounded transport work and consumes at most one local interaction answer.
    /// Callers decide how to use that answer. This layer has no host answer route.
    pub fn poll(&mut self, now: Instant) -> io::Result<Option<Answer>> {
        let Some(link) = &mut self.link else {
            return Ok(None);
        };
        let result = link.poll(now, self.latest);
        if result.is_err() {
            self.disconnect();
        }
        result
    }

    pub fn offer(&mut self, kind: OfferKind, expires_in_ms: u32, now: Instant) -> io::Result<u32> {
        let link = self.link.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let revision = self
            .latest
            .map(|(revision, _)| revision)
            .filter(|revision| link.acked_revision == Some(*revision))
            .ok_or(io::ErrorKind::WouldBlock)?;
        link.expire_offer(now);
        if link.pending_offer.is_some() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let offer_id = link.next_offer_id;
        let next_offer_id = offer_id.checked_add(1).ok_or(io::ErrorKind::InvalidInput)?;
        let offer = Offer {
            offer_id,
            expires_in_ms,
            kind,
        };
        let bytes = Packet::new(link.epoch, revision, Message::InteractionOffer(offer))
            .encode()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        if let Err(error) = link.write(&bytes) {
            self.disconnect();
            return Err(error);
        }
        link.next_offer_id = next_offer_id;
        link.pending_offer = Some(PendingOffer {
            revision,
            offer,
            expires_at: now + Duration::from_millis(u64::from(expires_in_ms)),
        });
        Ok(offer_id)
    }

    fn observe_state(&mut self, capture_sequence: u64, snapshot: Snapshot) {
        if self.capture_sequence >= capture_sequence {
            return;
        }
        self.capture_sequence = capture_sequence;
        if self.latest.is_some_and(|(_, current)| current == snapshot) {
            return;
        }
        self.latest = Some((capture_sequence, snapshot));
        if let Some(link) = &mut self.link {
            link.pending_offer = None;
        }
    }
}

impl Link {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let frames =
            fragment(bytes, self.next_transfer_id, self.value_bytes).map_err(invalid_data)?;
        self.next_transfer_id = self.next_transfer_id.wrapping_add(1).max(1);
        for frame in frames {
            self.transport.write_frame(&frame)?;
        }
        Ok(())
    }

    fn expire_offer(&mut self, now: Instant) {
        if self
            .pending_offer
            .as_ref()
            .is_some_and(|pending| now >= pending.expires_at)
        {
            self.pending_offer = None;
        }
    }

    fn poll(
        &mut self,
        now: Instant,
        latest: Option<(u64, Snapshot)>,
    ) -> io::Result<Option<Answer>> {
        self.expire_offer(now);
        let mut answer = None;
        for _ in 0..MAX_FRAMES_PER_POLL {
            let Some(frame) = self.transport.read_frame()? else {
                break;
            };
            if frame.len() > self.value_bytes {
                return Err(invalid_data(Error::InvalidFragment));
            }
            let Some(bytes) = self.received.push(&frame).map_err(invalid_data)? else {
                continue;
            };
            let packet = Packet::decode(&bytes).map_err(invalid_data)?;
            if packet.epoch != self.epoch {
                continue;
            }
            match packet.message {
                Message::StateAck => {
                    if self
                        .sent_snapshot
                        .is_some_and(|(sent, _)| sent == packet.revision)
                    {
                        self.acked_revision = Some(packet.revision);
                        #[cfg(debug_assertions)]
                        eprintln!(
                            "[islet-pet] Device acknowledged snapshot {}",
                            packet.revision
                        );
                    }
                }
                Message::InteractionAnswer(received) => {
                    if self.pending_offer.as_ref().is_some_and(|pending| {
                        packet.revision == pending.revision && pending.offer.accepts(received)
                    }) {
                        self.pending_offer = None;
                        answer = Some(received);
                    }
                }
                _ => return Err(invalid_data(Error::InvalidMessage)),
            }
        }
        if let Some((revision, snapshot)) = latest {
            let due = self.sent_snapshot.is_none_or(|(sent, at)| {
                sent != revision || now.saturating_duration_since(at) >= ACK_RETRY
            });
            if self.acked_revision != Some(revision) && due {
                let bytes = Packet::new(self.epoch, revision, Message::StateSnapshot(snapshot))
                    .encode()
                    .map_err(invalid_data)?;
                self.write(&bytes)?;
                self.sent_snapshot = Some((revision, now));
            }
        }
        Ok(answer)
    }
}

fn invalid_data(error: Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn project(snapshot: &AppSnapshot) -> Snapshot {
    Snapshot {
        mood: match snapshot.pet.mood {
            PetMood::Idle => Mood::Idle,
            PetMood::Working => Mood::Working,
            PetMood::Waiting => Mood::Waiting,
            PetMood::Celebrating => Mood::Celebrating,
            PetMood::Failed => Mood::Failed,
        },
        active_sessions: u16::try_from(snapshot.sessions.iter().filter(|s| !s.ended).count())
            .unwrap_or(u16::MAX),
        unread: snapshot.unread,
    }
}

#[cfg(test)]
mod tests;
