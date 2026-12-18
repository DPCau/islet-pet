use std::io;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};

/// A connected, trusted device link. The platform transport owns pairing and peer verification.
/// Operations must be nonblocking. A write commits one ordered GATT value to the transport.
pub trait DeviceTransport: Send {
    /// Negotiated maximum GATT value length in either direction, fixed for this link.
    fn value_bytes(&self) -> usize;
    fn write_frame(&mut self, frame: &[u8]) -> io::Result<()>;
    fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>>;
}

/// In-memory duplex transport implementing the same ordered value boundary as GATT.
pub struct FakeTransport {
    value_bytes: usize,
    incoming: Receiver<Vec<u8>>,
    outgoing: SyncSender<Vec<u8>>,
}

impl FakeTransport {
    pub fn pair(value_bytes: usize) -> (Self, Self) {
        let (desktop_tx, device_rx) = mpsc::sync_channel(320);
        let (device_tx, desktop_rx) = mpsc::sync_channel(320);
        (
            Self {
                value_bytes,
                incoming: desktop_rx,
                outgoing: desktop_tx,
            },
            Self {
                value_bytes,
                incoming: device_rx,
                outgoing: device_tx,
            },
        )
    }
}

impl DeviceTransport for FakeTransport {
    fn value_bytes(&self) -> usize {
        self.value_bytes
    }

    fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
        if frame.len() > self.value_bytes {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.outgoing
            .try_send(frame.to_vec())
            .map_err(|error| match error {
                TrySendError::Full(_) => io::ErrorKind::WouldBlock.into(),
                TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe.into(),
            })
    }

    fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self.incoming.try_recv() {
            Ok(frame) => Ok(Some(frame)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }
}
