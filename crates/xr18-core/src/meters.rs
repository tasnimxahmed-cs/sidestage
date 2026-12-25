//! Meter packets: a count, then that many signed 16-bit values in 1/256 dB.

/// Pre-fader level of every channel, return and bus, plus main and monitor.
pub const LEVELS: u8 = 1;
/// Levels in and out of the four effects, with ten meters of their own in between.
pub const EFFECTS: u8 = 3;
/// Gain reduction of every gate and compressor.
pub const DYNAMICS: u8 = 6;

/// Decodes a meter blob to raw 1/256 dB steps.
///
/// Behringer's document does not state the byte order, so it is read from the
/// packet: only one interpretation of the leading count can match the length.
pub fn decode(blob: &[u8]) -> Option<Vec<i16>> {
    let (head, body) = blob.split_at_checked(4)?;
    let head: [u8; 4] = head.try_into().ok()?;
    if body.is_empty() || !body.len().is_multiple_of(2) {
        return None;
    }
    // The body may carry two bytes of padding when the count is odd.
    let slots = body.len() / 2;
    let fits = |count: u32| {
        let count = count as usize;
        (count == slots || count + 1 == slots).then_some(count)
    };
    let pairs = body.chunks_exact(2).map(|p| [p[0], p[1]]);
    if let Some(count) = fits(u32::from_le_bytes(head)) {
        Some(pairs.take(count).map(i16::from_le_bytes).collect())
    } else {
        let count = fits(u32::from_be_bytes(head))?;
        Some(pairs.take(count).map(i16::from_be_bytes).collect())
    }
}

pub fn encode(values: &[i16]) -> Vec<u8> {
    let mut out = (values.len() as u32).to_le_bytes().to_vec();
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_either_byte_order() {
        let values = [-5120_i16, 0, 256, -32768];
        assert_eq!(decode(&encode(&values)).unwrap(), values);

        let mut big = 4_u32.to_be_bytes().to_vec();
        big.extend(values.iter().flat_map(|v| v.to_be_bytes()));
        assert_eq!(decode(&big).unwrap(), values);
    }

    #[test]
    fn odd_counts_may_be_padded() {
        let mut blob = encode(&[1, 2, 3]);
        blob.extend([0, 0]);
        assert_eq!(decode(&blob).unwrap(), [1, 2, 3]);
    }

    #[test]
    fn rejects_nonsense() {
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[1, 0, 0]), None);
        assert_eq!(decode(&[9, 0, 0, 0, 1, 2]), None);
    }
}
