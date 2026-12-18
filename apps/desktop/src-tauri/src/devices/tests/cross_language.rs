use super::*;
use islet_device_protocol::{MAX_MESSAGE_BYTES, MAX_VALUE_BYTES};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

struct Board(Child);

impl Board {
    fn start(executable: &Path, value_limit: usize) -> Self {
        Self(
            Command::new(executable)
                .arg(value_limit.to_string())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("start host build of the board receiver"),
        )
    }

    fn pump_checked(
        &mut self,
        peer: &mut FakeTransport,
        drop_ack: bool,
    ) -> (Option<Snapshot>, usize, usize) {
        let mut applied = None;
        let mut acks = 0;
        let mut rejected = 0;
        while let Some(frame) = peer.read_frame().unwrap() {
            let input = self.0.stdin.as_mut().unwrap();
            input
                .write_all(&u16::try_from(frame.len()).unwrap().to_le_bytes())
                .unwrap();
            input.write_all(&frame).unwrap();
            input.flush().unwrap();

            let output = self.0.stdout.as_mut().unwrap();
            let mut header = [0u8; 3];
            output
                .read_exact(&mut header)
                .expect("board must report a result for each frame");
            assert!(header[0] <= 1 && header[1] <= 1);
            rejected += usize::from(header[0]);
            if header[1] == 1 {
                assert!(applied.is_none(), "at most one snapshot per desktop poll");
                let mut fields = [0; 7];
                output.read_exact(&mut fields).unwrap();
                applied = Some(Snapshot {
                    mood: match fields[0] {
                        0 => Mood::Idle,
                        1 => Mood::Working,
                        2 => Mood::Waiting,
                        3 => Mood::Celebrating,
                        4 => Mood::Failed,
                        other => panic!("unexpected mood in board callback: {other}"),
                    },
                    active_sessions: u16::from_le_bytes(fields[1..3].try_into().unwrap()),
                    unread: u32::from_le_bytes(fields[3..7].try_into().unwrap()),
                });
            }
            acks += usize::from(header[2] != 0);
            for _ in 0..header[2] {
                let mut length = [0u8; 2];
                output.read_exact(&mut length).unwrap();
                let length = usize::from(u16::from_le_bytes(length));
                assert!((1..=peer.value_bytes()).contains(&length));
                let mut ack_frame = vec![0; length];
                output.read_exact(&mut ack_frame).unwrap();
                if !drop_ack {
                    peer.write_frame(&ack_frame).unwrap();
                }
            }
        }
        (applied, acks, rejected)
    }

    fn pump(&mut self, peer: &mut FakeTransport, drop_ack: bool) -> (Option<Snapshot>, usize) {
        let (applied, acks, rejected) = self.pump_checked(peer, drop_ack);
        assert_eq!(rejected, 0, "board must accept the desktop frames");
        (applied, acks)
    }

    fn finish(mut self) {
        drop(self.0.stdin.take());
        assert!(self.0.wait().unwrap().success());
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
#[ignore = "explicit interoperability check; requires a host C compiler (CC or cc)"]
fn c_receiver_interop() {
    let project =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../firmware/esp32-p4-companion");
    let temp = tempfile::tempdir().unwrap();
    let executable = temp
        .path()
        .join(format!("board_receiver{}", std::env::consts::EXE_SUFFIX));
    let cc = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let result = Command::new(cc)
        .current_dir(&project)
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic",
            "-Wconversion",
            "-I",
            "main",
            "main/device_frames.c",
            "main/device_snapshot.c",
            "main/device_receiver.c",
            "tests/device_receiver_pipe.c",
            "-o",
        ])
        .arg(&executable)
        .output()
        .expect("start a GCC/Clang-compatible host C compiler");
    assert!(
        result.status.success(),
        "board receiver test build failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );

    for limit in [MIN_VALUE_BYTES, MAX_VALUE_BYTES] {
        let now = Instant::now();
        let mut manager = DeviceManager::default();
        let (transport, mut peer) = FakeTransport::pair(limit);
        let mut board = Board::start(&executable, limit);
        manager.attach(transport).unwrap();
        manager.observe_state((1 << 53) + 1, IDLE);
        manager.poll(now).unwrap();
        assert_eq!(board.pump(&mut peer, true), (Some(IDLE), 1));
        manager.poll(now + ACK_RETRY / 2).unwrap();
        assert_eq!(board.pump(&mut peer, false), (None, 0));
        manager.poll(now + ACK_RETRY).unwrap();
        assert_eq!(board.pump(&mut peer, false), (None, 1));
        manager.poll(now + ACK_RETRY * 2).unwrap();
        assert_eq!(board.pump(&mut peer, false), (None, 0));

        let working = Snapshot {
            mood: Mood::Working,
            active_sessions: 0xbafe,
            unread: 0xfedcba98,
        };
        manager.observe_state(u64::MAX, working);
        manager.poll(now + ACK_RETRY * 2).unwrap();
        assert_eq!(board.pump(&mut peer, false), (Some(working), 1));
        manager.poll(now + ACK_RETRY * 3).unwrap();
        assert_eq!(board.pump(&mut peer, false), (None, 0));
        board.finish();

        manager.disconnect();
        let (transport, mut peer) = FakeTransport::pair(limit);
        let mut board = Board::start(&executable, limit);
        manager.attach(transport).unwrap();
        manager.poll(now + ACK_RETRY * 3).unwrap();
        assert_eq!(board.pump(&mut peer, false), (Some(working), 1));
        manager.poll(now + ACK_RETRY * 4).unwrap();
        assert_eq!(board.pump(&mut peer, false), (None, 0));
        board.finish();

        check_snapshot_shapes(&executable, limit);
    }
}

fn check_snapshot_shapes(executable: &Path, limit: usize) {
    let (mut sender, mut peer) = FakeTransport::pair(limit);
    let mut board = Board::start(executable, limit);
    let mut transfer_id = 1;
    let mut send = |payload: &[u8]| {
        for frame in fragment(payload, transfer_id, limit).unwrap() {
            sender.write_frame(&frame).unwrap();
        }
        transfer_id += 1;
        board.pump_checked(&mut peer, false)
    };

    for payload in [
        r#"[1,1,1,{"type":"state.snapshot","data":{"mood":"idle","activeSessions":0,"unread":0}}]"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":["state.snapshot",{"mood":"idle","activeSessions":0,"unread":0}]}"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":{"type":"state.snapshot","data":["idle",0,0]}}"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":{"type":"state.snapshot","data":{"mood":"idle","m\u006fod":"idle","activeSessions":0,"unread":0}}}"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":{"type":"state.snapshot","data":{"mood":"idle","activeSessions":65536,"unread":0}}}"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":{"type":"state.snapshot","data":{"mood":"idle","activeSessions":0,"unread":4294967296}}}"#,
        r#"{"v":1,"epoch":1,"revision":1,"message":{"type":"state.snapshot","data":{"mood":"idle","activeSessions":0,"unread":0e0}}}"#,
    ] {
        assert_eq!(
            Packet::decode(payload.as_bytes()),
            Err(Error::InvalidMessage),
            "{payload}"
        );
        assert_eq!(send(payload.as_bytes()), (None, 0, 1), "{payload}");
    }

    // A rejected packet must not pin the epoch or prevent the next valid snapshot.
    let snapshot = Snapshot {
        mood: Mood::Waiting,
        active_sessions: u16::MAX,
        unread: u32::MAX,
    };
    let mut payload = br#" {"message":{"data":{"unread":4294967295,"mood":"\u0077aiting","activeSessions":65535},"type":"state\u002esnapshot"},"revision":9007199254740993,"\u0065poch":18446744073709551615,"v":1}"#.to_vec();
    payload.resize(MAX_MESSAGE_BYTES, b' ');
    let revision = (1 << 53) + 1;
    let expected = Packet::new(u64::MAX, revision, Message::StateSnapshot(snapshot));
    assert_eq!(Packet::decode(&payload), Ok(expected));
    assert_eq!(send(&payload), (Some(snapshot), 1, 0));

    let mut ack = Reassembler::default();
    let mut decoded = Vec::new();
    while let Some(frame) = sender.read_frame().unwrap() {
        if let Some(payload) = ack.push(&frame).unwrap() {
            decoded.push(Packet::decode(&payload).unwrap());
        }
    }
    assert_eq!(
        decoded,
        [Packet::new(u64::MAX, revision, Message::StateAck)]
    );
    board.finish();
}
