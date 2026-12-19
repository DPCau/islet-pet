use super::*;
use islet_device_protocol::{Choice, MIN_VALUE_BYTES};

mod cross_language;

const IDLE: Snapshot = Snapshot {
    mood: Mood::Idle,
    active_sessions: 0,
    unread: 0,
};

fn receive(peer: &mut FakeTransport) -> Option<Packet> {
    let mut receiver = Reassembler::default();
    while let Some(frame) = peer.read_frame().unwrap() {
        if let Some(payload) = receiver.push(&frame).unwrap() {
            return Some(Packet::decode(&payload).unwrap());
        }
    }
    None
}

fn send(peer: &mut FakeTransport, packet: Packet) {
    for frame in fragment(&packet.encode().unwrap(), 1, peer.value_bytes()).unwrap() {
        peer.write_frame(&frame).unwrap();
    }
}

fn connect(manager: &mut DeviceManager, now: Instant) -> (FakeTransport, Packet) {
    let (transport, mut peer) = FakeTransport::pair(MIN_VALUE_BYTES);
    manager.attach(transport).unwrap();
    manager.poll(now).unwrap();
    let packet = receive(&mut peer).unwrap();
    (peer, packet)
}

fn ack(peer: &mut FakeTransport, packet: &Packet) {
    send(
        peer,
        Packet::new(packet.epoch, packet.revision, Message::StateAck),
    );
}

#[test]
fn snapshot_retries_until_matching_ack_and_restarts_on_reconnect() {
    let mut manager = DeviceManager::default();
    let now = Instant::now();
    manager.observe_state(1, IDLE);
    let (mut peer, first) = connect(&mut manager, now);
    assert_eq!(first.message, Message::StateSnapshot(IDLE));
    assert!(manager.has_pending_work());
    send(
        &mut peer,
        Packet::new(first.epoch, first.revision + 1, Message::StateAck),
    );
    manager.poll(now).unwrap();
    assert_eq!(receive(&mut peer), None);
    manager.poll(now + ACK_RETRY).unwrap();
    assert_eq!(receive(&mut peer), Some(first.clone()));
    ack(&mut peer, &first);
    manager.poll(now + ACK_RETRY * 2).unwrap();
    assert!(!manager.has_pending_work());
    assert_eq!(receive(&mut peer), None);

    drop(peer);
    assert_eq!(
        manager.poll(now).unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
    let (mut peer, new) = connect(&mut manager, now);
    assert_ne!(first.epoch, new.epoch);
    ack(&mut peer, &first);
    manager.poll(now + ACK_RETRY).unwrap();
    assert_eq!(receive(&mut peer), Some(new));
}

#[test]
fn captures_are_ordered_and_only_changed_device_state_requires_a_new_ack() {
    let mut manager = DeviceManager::default();
    let now = Instant::now();
    manager.observe_state(1, IDLE);
    let (mut peer, first) = connect(&mut manager, now);
    ack(&mut peer, &first);
    manager.observe_state(4, IDLE);
    let working = Snapshot {
        mood: Mood::Working,
        active_sessions: 1,
        unread: 2,
    };
    manager.observe_state(3, working);
    manager.poll(now).unwrap();
    assert_eq!(receive(&mut peer), None);
    manager.observe_state(5, working);
    manager.poll(now).unwrap();
    let current = receive(&mut peer).unwrap();
    assert_eq!(current.revision, 5);
    assert_eq!(current.message, Message::StateSnapshot(working));
    ack(&mut peer, &first);
    manager.poll(now + ACK_RETRY).unwrap();
    assert_eq!(receive(&mut peer), Some(current));
}

#[test]
fn answers_are_single_use_and_bound_to_epoch_revision_offer_type_and_deadline() {
    let mut manager = DeviceManager::default();
    let now = Instant::now();
    manager.observe_state(1, IDLE);
    let (mut peer, first) = connect(&mut manager, now);
    assert_eq!(
        manager
            .offer(OfferKind::Attention, 50, now)
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
    ack(&mut peer, &first);
    manager.poll(now).unwrap();
    let id = manager.offer(OfferKind::Attention, 50, now).unwrap();
    assert_eq!(
        receive(&mut peer).unwrap().message,
        Message::InteractionOffer(Offer {
            offer_id: id,
            expires_in_ms: 50,
            kind: OfferKind::Attention,
        })
    );
    let answer = Answer {
        offer_id: id,
        choice: Choice::Confirm,
    };
    let valid = Packet::new(
        first.epoch,
        first.revision,
        Message::InteractionAnswer(answer),
    );
    for packet in [
        Packet {
            epoch: first.epoch.wrapping_add(1).max(1),
            ..valid.clone()
        },
        Packet {
            revision: 2,
            ..valid.clone()
        },
        Packet::new(
            first.epoch,
            1,
            Message::InteractionAnswer(Answer {
                choice: Choice::AllowOnce,
                ..answer
            }),
        ),
        Packet::new(
            first.epoch,
            1,
            Message::InteractionAnswer(Answer {
                offer_id: id + 1,
                ..answer
            }),
        ),
    ] {
        send(&mut peer, packet);
    }
    assert_eq!(manager.poll(now).unwrap(), None);
    send(&mut peer, valid.clone());
    send(&mut peer, valid);
    assert_eq!(manager.poll(now).unwrap(), Some(answer));
    assert_eq!(manager.poll(now).unwrap(), None);

    let id = manager.offer(OfferKind::Permission, 50, now).unwrap();
    let permission = Packet::new(
        first.epoch,
        1,
        Message::InteractionAnswer(Answer {
            offer_id: id,
            choice: Choice::AllowOnce,
        }),
    );
    send(&mut peer, permission);
    assert_eq!(manager.poll(now + Duration::from_millis(50)).unwrap(), None);
}

#[test]
fn new_device_state_invalidates_pending_offer_and_bad_input_closes_link() {
    let mut manager = DeviceManager::default();
    let now = Instant::now();
    manager.observe_state(1, IDLE);
    let (mut peer, first) = connect(&mut manager, now);
    ack(&mut peer, &first);
    manager.poll(now).unwrap();
    let offer_id = manager.offer(OfferKind::Permission, 50, now).unwrap();
    manager.observe_state(2, Snapshot { unread: 1, ..IDLE });
    send(
        &mut peer,
        Packet::new(
            first.epoch,
            first.revision,
            Message::InteractionAnswer(Answer {
                offer_id,
                choice: Choice::AllowOnce,
            }),
        ),
    );
    assert_eq!(manager.poll(now).unwrap(), None);
    peer.write_frame(b"bad").unwrap();
    assert_eq!(
        manager.poll(now).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(
        manager
            .offer(OfferKind::Permission, 50, now)
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotConnected
    );
}

#[test]
fn inbound_frames_must_fit_the_link_value_limit() {
    struct NarrowLink(FakeTransport);

    impl DeviceTransport for NarrowLink {
        fn value_bytes(&self) -> usize {
            MIN_VALUE_BYTES
        }

        fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
            assert!(frame.len() <= self.value_bytes());
            self.0.write_frame(frame)
        }

        fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>> {
            self.0.read_frame()
        }
    }

    let mut manager = DeviceManager::default();
    let now = Instant::now();
    manager.observe_state(1, IDLE);
    // The test transport deliberately exposes frames larger than it advertised.
    let (transport, mut peer) = FakeTransport::pair(MIN_VALUE_BYTES + 1);
    manager.attach(NarrowLink(transport)).unwrap();
    manager.link.as_mut().unwrap().epoch = 1;
    manager.poll(now).unwrap();
    let first = receive(&mut peer).unwrap();
    let ack_packet = Packet::new(first.epoch, first.revision, Message::StateAck);
    let bytes = ack_packet.encode().unwrap();

    let valid = fragment(&bytes, 1, MIN_VALUE_BYTES).unwrap();
    assert_eq!(valid[0].len(), MIN_VALUE_BYTES);
    assert!(valid.last().unwrap().len() < MIN_VALUE_BYTES);
    for frame in valid {
        peer.write_frame(&frame).unwrap();
    }
    assert_eq!(manager.poll(now + ACK_RETRY).unwrap(), None);
    assert_eq!(receive(&mut peer), None, "valid ACK stops retries");

    let oversized = fragment(&bytes, 2, MIN_VALUE_BYTES + 1).unwrap();
    assert_eq!(oversized[0].len(), MIN_VALUE_BYTES + 1);
    peer.write_frame(&oversized[0]).unwrap();
    let reconnect_at = now + ACK_RETRY * 2;
    assert_eq!(
        manager.poll(reconnect_at).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(manager.link.is_none());

    let (mut peer, after_reconnect) = connect(&mut manager, reconnect_at);
    assert_eq!(after_reconnect.message, first.message);
    ack(&mut peer, &after_reconnect);
    manager.poll(reconnect_at + ACK_RETRY).unwrap();
    assert_eq!(receive(&mut peer), None);
}

#[test]
fn desktop_projection_excludes_untrusted_strings() {
    let mut core = islet_core::CoreState::new();
    let event = serde_json::from_value(serde_json::json!({
        "id": "private-event", "sessionId": "private-session", "host": "generic",
        "kind": "prompt.submitted", "cwd": "/private/path", "title": "private title",
        "payload": { "message": "private message" }
    }))
    .unwrap();
    core.apply(event, 100);
    let mut manager = DeviceManager::default();
    manager.observe(1, &core.snapshot(100));
    let (_, packet) = connect(&mut manager, Instant::now());
    assert_eq!(
        packet.message,
        Message::StateSnapshot(Snapshot {
            mood: Mood::Working,
            active_sessions: 1,
            unread: 0,
        })
    );
    assert!(!std::str::from_utf8(&packet.encode().unwrap())
        .unwrap()
        .contains("private"));
}
