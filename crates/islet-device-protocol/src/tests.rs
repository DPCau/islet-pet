use super::*;

#[test]
fn strict_semantic_messages_round_trip() {
    let snapshot = Message::StateSnapshot(Snapshot {
        mood: Mood::Waiting,
        active_sessions: 3,
        unread: 7,
    });
    let messages = [
        snapshot.clone(),
        Message::StateAck,
        Message::InteractionOffer(Offer {
            offer_id: 7,
            expires_in_ms: 1000,
            kind: OfferKind::Question(4),
        }),
        Message::InteractionAnswer(Answer {
            offer_id: 7,
            choice: Choice::Select(3),
        }),
    ];
    for message in messages {
        let packet = Packet::new(42, 5, message);
        assert_eq!(Packet::decode(&packet.encode().unwrap()), Ok(packet));
    }
    let payload = Packet::new(42, 5, snapshot).encode().unwrap();
    assert_eq!(
        std::str::from_utf8(&payload).unwrap(),
        r#"{"v":1,"epoch":42,"revision":5,"message":{"type":"state.snapshot","data":{"mood":"waiting","activeSessions":3,"unread":7}}}"#
    );
}

#[test]
fn state_snapshot_matches_p4_full_width_vector() {
    let packet = Packet::new(
        u64::MAX,
        (1 << 53) + 1,
        Message::StateSnapshot(Snapshot {
            mood: Mood::Waiting,
            active_sessions: u16::MAX,
            unread: u32::MAX,
        }),
    );
    assert_eq!(
        packet.encode().unwrap(),
        br#"{"v":1,"epoch":18446744073709551615,"revision":9007199254740993,"message":{"type":"state.snapshot","data":{"mood":"waiting","activeSessions":65535,"unread":4294967295}}}"#
    );
}

#[test]
fn minimum_att_state_ack_matches_wire_vector_with_full_width_integers() {
    // Independent receiver implementations must not decode these through a double.
    let packet = Packet::new(u64::MAX, (1 << 53) + 1, Message::StateAck);
    let json = br#"{"v":1,"epoch":18446744073709551615,"revision":9007199254740993,"message":{"type":"state.ack"}}"#;
    let chunks: [&[u8]; 8] = [
        br#"{"v":1,"epoch"#,
        br#"":18446744073"#,
        br#"709551615,"re"#,
        br#"vision":90071"#,
        br#"99254740993,""#,
        br#"message":{"ty"#,
        br#"pe":"state.ac"#,
        br#"k"}}"#,
    ];
    let frames: Vec<_> = chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let header = [0xa1, 0x78, 0x56, 0x34, 0x12, index as u8, 0x08];
            [header.as_slice(), chunk].concat()
        })
        .collect();
    assert_eq!(packet.encode().unwrap(), json);
    assert_eq!(fragment(json, 0x1234_5678, 20).unwrap(), frames);

    let mut receiver = Reassembler::default();
    for frame in &frames[..7] {
        assert_eq!(receiver.push(frame), Ok(None));
    }
    let payload = receiver.push(&frames[7]).unwrap().unwrap();
    assert_eq!(Packet::decode(&payload), Ok(packet));
}

#[test]
fn rejects_unknown_fields_invalid_version_and_unbounded_values() {
    for payload in [
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"state.ack"},"token":"secret"}"#,
        r#"{"v":1,"epoch":0,"revision":5,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":4,"revision":0,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"state.ack","data":{}}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"state.snapshot","data":{"mood":"idle","activeSessions":0,"unread":0,"bubble":"output"}}}"#,
        r#"{"v":1,"epoch":42,"revision":5,"message":{"type":"interaction.answer","data":{"offerId":7,"choice":{"type":"confirm","text":"output"}}}}"#,
    ] {
        assert_eq!(
            Packet::decode(payload.as_bytes()),
            Err(Error::InvalidMessage),
            "{payload}"
        );
    }
    assert_eq!(
        Packet::decode(br#"{"v":2,"epoch":4,"revision":5,"message":{"type":"state.ack"}}"#),
        Err(Error::UnsupportedVersion)
    );
    for (offer_id, expires_in_ms, kind) in [
        (0, 1000, OfferKind::Attention),
        (1, 0, OfferKind::Permission),
        (1, MAX_OFFER_MS + 1, OfferKind::Attention),
        (1, 1000, OfferKind::Question(0)),
        (1, 1000, OfferKind::Question(MAX_OPTIONS + 1)),
    ] {
        let packet = Packet::new(
            1,
            1,
            Message::InteractionOffer(Offer {
                offer_id,
                expires_in_ms,
                kind,
            }),
        );
        assert_eq!(packet.encode(), Err(Error::InvalidMessage));
    }
    assert_eq!(
        Packet::decode(&[0; MAX_MESSAGE_BYTES + 1]),
        Err(Error::InvalidSize)
    );
}

#[test]
fn rejects_lossy_or_ambiguous_epoch_and_revision() {
    for payload in [
        r#"{"v":1,"epoch":18446744073709551616,"revision":1,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":1,"revision":9007199254740993.0,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":1,"revision":1e1,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":"1","revision":1,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":-1,"revision":1,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":1,"epoch":2,"revision":1,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":1,"revision":1,"revision":2,"message":{"type":"state.ack"}}"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":{"type":"state.ack","type":"state.snapshot"}}"#,
    ] {
        assert_eq!(
            Packet::decode(payload.as_bytes()),
            Err(Error::InvalidMessage),
            "{payload}"
        );
    }
}

#[test]
fn requires_named_objects_at_every_protocol_level() {
    for payload in [
        r#"[1,4,5,{"type":"state.ack"}]"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":["state.ack"]}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":"state.ack"}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"state.snapshot","data":["idle",0,0]}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.offer","data":[7,1000,{"type":"permission"}]}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.offer","data":{"offerId":7,"expiresInMs":1000,"kind":["question",3]}}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.offer","data":{"offerId":7,"expiresInMs":1000,"kind":"permission"}}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.answer","data":[7,{"type":"confirm"}]}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.answer","data":{"offerId":7,"choice":["select",1]}}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.answer","data":{"offerId":7,"choice":"confirm"}}}"#,
    ] {
        assert_eq!(
            Packet::decode(payload.as_bytes()),
            Err(Error::InvalidMessage),
            "{payload}"
        );
    }
}

#[test]
fn unit_variants_require_omitted_content() {
    for payload in [
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"state.ack","data":null}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.offer","data":{"offerId":7,"expiresInMs":1000,"kind":{"type":"permission","optionCount":null}}}}"#,
        r#"{"v":1,"epoch":4,"revision":5,"message":{"type":"interaction.answer","data":{"offerId":7,"choice":{"type":"confirm","index":null}}}}"#,
    ] {
        assert_eq!(
            Packet::decode(payload.as_bytes()),
            Err(Error::InvalidMessage),
            "{payload}"
        );
    }
}

#[test]
fn choices_are_bound_to_the_offer_and_its_type() {
    let mut offer = Offer {
        offer_id: 4,
        expires_in_ms: 1000,
        kind: OfferKind::Question(2),
    };
    assert!(offer.accepts(Answer {
        offer_id: 4,
        choice: Choice::Select(1)
    }));
    assert!(!offer.accepts(Answer {
        offer_id: 4,
        choice: Choice::Select(2)
    }));
    assert!(!offer.accepts(Answer {
        offer_id: 5,
        choice: Choice::Select(1)
    }));
    assert!(!offer.accepts(Answer {
        offer_id: 4,
        choice: Choice::AllowOnce
    }));
    offer.kind = OfferKind::Permission;
    assert!(offer.accepts(Answer {
        offer_id: 4,
        choice: Choice::AllowOnce
    }));
    assert!(!offer.accepts(Answer {
        offer_id: 4,
        choice: Choice::Confirm
    }));
}

#[test]
fn fragmentation_handles_mtu_boundaries_and_full_payload() {
    for mtu in [MIN_VALUE_BYTES, 61, MAX_VALUE_BYTES] {
        for len in [1, 13, 14, MAX_MESSAGE_BYTES] {
            let payload = vec![0xbb; len];
            let fragments = fragment(&payload, 0x1234_5678, mtu).unwrap();
            assert_eq!(&fragments[0][..6], &[0xa1, 0x78, 0x56, 0x34, 0x12, 0]);
            let mut assembler = Reassembler::default();
            let count = fragments.len();
            for (index, frame) in fragments.iter().enumerate() {
                assert!(frame.len() <= mtu);
                let result = assembler.push(frame).unwrap();
                assert_eq!(
                    result.as_deref(),
                    (index + 1 == count).then_some(payload.as_slice())
                );
            }
        }
    }
    assert_eq!(fragment(b"data", 1, 19), Err(Error::InvalidFragment));
    assert_eq!(fragment(b"data", 0, 20), Err(Error::InvalidFragment));
}

#[test]
fn rejects_mismatched_or_missing_fragments_and_recovers_on_new_start() {
    let frames = fragment(&[0; 27], 1, 20).unwrap();
    let other = fragment(&[1; 27], 2, 20).unwrap();
    let mut assembler = Reassembler::default();
    assert_eq!(assembler.push(&frames[1]), Err(Error::OutOfOrder));
    assert_eq!(assembler.push(&frames[0]), Ok(None));
    assert_eq!(assembler.push(&other[1]), Err(Error::OutOfOrder));
    assert_eq!(assembler.push(&frames[1]), Err(Error::OutOfOrder));
    assert_eq!(assembler.push(&frames[0]), Ok(None));
    assert_eq!(
        assembler.push(&frames[1][..19]),
        Err(Error::InvalidFragment)
    );
    assert_eq!(assembler.push(&frames[0]), Ok(None));
    assert_eq!(assembler.push(&other[0]), Ok(None));
    assert_eq!(assembler.push(&other[1]), Ok(None));
    assert_eq!(assembler.push(&other[2]), Ok(Some(vec![1; 27])));
}
