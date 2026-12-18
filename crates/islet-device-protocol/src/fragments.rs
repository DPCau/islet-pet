use crate::{check_size, Error, MAX_MESSAGE_BYTES};

// GATT characteristic value size after ATT overhead, including this header.
pub const MIN_VALUE_BYTES: usize = 20;
pub const MAX_VALUE_BYTES: usize = 512;
const HEADER_BYTES: usize = 7;
const FRAME_VERSION: u8 = 0xa1;
const MAX_PARTS: usize = MAX_MESSAGE_BYTES.div_ceil(MIN_VALUE_BYTES - HEADER_BYTES);

pub fn fragment(
    payload: &[u8],
    transfer_id: u32,
    value_bytes: usize,
) -> Result<Vec<Vec<u8>>, Error> {
    check_size(payload)?;
    if !(MIN_VALUE_BYTES..=MAX_VALUE_BYTES).contains(&value_bytes) || transfer_id == 0 {
        return Err(Error::InvalidFragment);
    }
    let capacity = value_bytes - HEADER_BYTES;
    let count = payload.len().div_ceil(capacity) as u8;
    Ok(payload
        .chunks(capacity)
        .enumerate()
        .map(|(index, chunk)| {
            let mut frame = Vec::with_capacity(HEADER_BYTES + chunk.len());
            frame.push(FRAME_VERSION);
            frame.extend_from_slice(&transfer_id.to_le_bytes());
            frame.extend_from_slice(&[index as u8, count]);
            frame.extend_from_slice(chunk);
            frame
        })
        .collect())
}

#[derive(Default)]
pub struct Reassembler {
    pending: Option<Pending>,
}

struct Pending {
    transfer_id: u32,
    count: u8,
    next: u8,
    chunk_bytes: usize,
    payload: Vec<u8>,
}

impl Reassembler {
    /// GATT values arrive in order. A new first fragment restarts the stream.
    /// Invalid input discards any partial message. Use one instance per link direction.
    pub fn push(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        let mut previous = self.pending.take();
        if !(HEADER_BYTES + 1..=MAX_VALUE_BYTES).contains(&frame.len()) || frame[0] != FRAME_VERSION
        {
            return Err(Error::InvalidFragment);
        }
        let transfer_id = u32::from_le_bytes(frame[1..5].try_into().unwrap());
        let (index, count) = (frame[5], frame[6]);
        let chunk = &frame[HEADER_BYTES..];
        if transfer_id == 0 || index >= count || usize::from(count) > MAX_PARTS {
            return Err(Error::InvalidFragment);
        }
        if index == 0 {
            if count > 1
                && (frame.len() < MIN_VALUE_BYTES
                    || (usize::from(count) - 1) * chunk.len() >= MAX_MESSAGE_BYTES)
            {
                return Err(Error::InvalidFragment);
            }
            previous = Some(Pending {
                transfer_id,
                count,
                next: 0,
                chunk_bytes: chunk.len(),
                payload: Vec::new(),
            });
        }
        let mut pending = previous.ok_or(Error::OutOfOrder)?;
        if (pending.transfer_id, pending.count, pending.next) != (transfer_id, count, index) {
            return Err(Error::OutOfOrder);
        }
        let last = index + 1 == count;
        if chunk.len() > pending.chunk_bytes
            || (!last && chunk.len() != pending.chunk_bytes)
            || pending.payload.len() + chunk.len() > MAX_MESSAGE_BYTES
        {
            return Err(Error::InvalidFragment);
        }
        pending.payload.extend_from_slice(chunk);
        if last {
            return Ok(Some(pending.payload));
        }
        pending.next += 1;
        self.pending = Some(pending);
        Ok(None)
    }
}
