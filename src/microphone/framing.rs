//! The offline fixture and the live stream use exactly the same framing.

pub const AAC_ELD: [u8; 4] = [0xf8, 0xe6, 0x30, 0];
pub const AUDIO: [u8; 8] = [4, 0, 4, 0, 0x58, 0, 1, 0];

/// Each unit follows its timestamp. The clock's rate is not documented.
pub fn units(packet: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    if !packet.starts_with(&AUDIO) {
        return None;
    }
    let mut payload = packet.get(22..)?;
    let mut result = Vec::new();
    while !payload.is_empty() {
        let (stamp, record) = payload.split_first_chunk()?;
        let (&len, rest) = record.split_first()?;
        let (unit, remaining) = rest.split_at_checked(len.into())?;
        if unit.is_empty() {
            return None;
        }
        result.push((u32::from_le_bytes(*stamp), unit));
        payload = remaining;
    }
    (!result.is_empty()).then_some(result)
}
