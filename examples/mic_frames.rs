//! Offline lab only. Synthetic type 0x58 packets, following LibrePods #655.
use std::io::{self, Write};

const AUDIO: [u8; 8] = [4, 0, 4, 0, 0x58, 0, 1, 0];

fn units(packet: &[u8]) -> Option<Vec<&[u8]>> {
    if !packet.starts_with(&AUDIO) {
        return None;
    }
    let mut payload = packet.get(22..)?;
    let mut result = Vec::new();
    while !payload.is_empty() {
        let (_, record) = payload.split_at_checked(4)?; // device timestamp
        let (&len, rest) = record.split_first()?;
        let (unit, remaining) = rest.split_at_checked(len.into())?;
        if unit.is_empty() {
            return None;
        }
        result.push(unit);
        payload = remaining;
    }
    (!result.is_empty()).then_some(result)
}

// FLV audio tags carry raw AAC access units and an explicit AudioSpecificConfig.
fn tag(out: &mut impl Write, ms: u32, kind: u8, data: &[u8]) -> io::Result<()> {
    let size = data.len() as u32 + 2;
    out.write_all(&[8])?;
    out.write_all(&size.to_be_bytes()[1..])?;
    out.write_all(&ms.to_be_bytes()[1..])?;
    out.write_all(&[0, 0, 0, 0, 0xaf, kind])?;
    out.write_all(data)?;
    out.write_all(&(size + 11).to_be_bytes())
}

fn synthetic() -> Vec<u8> {
    let mut packet = AUDIO.to_vec();
    packet.resize(22, 0);
    for timestamp in [0u32, 480] {
        packet.extend(timestamp.to_le_bytes());
        packet.push(6);
        packet.extend([0; 6]);
    }
    packet
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(b"FLV\x01\x04\0\0\0\x09\0\0\0\0")?;
    tag(&mut out, 0, 0, &[0xf8, 0xe6, 0x30, 0])?;
    let packet = synthetic();
    let frames = units(&packet).expect("valid synthetic packet");
    for (i, unit) in frames.iter().cycle().take(400).enumerate() {
        tag(&mut out, i as u32 * 15 / 2, 1, unit)?;
    }
    Ok(())
}

#[test]
fn emits_only_whole_packets() {
    let mut packet = synthetic();
    packet[27] = 5;
    let frames = units(&packet).unwrap();
    assert_eq!(frames, [&[5, 0, 0, 0, 0, 0], &[0; 6]]);
    for end in 0..packet.len() {
        // A complete first record alone is a valid packet too.
        assert_eq!(units(&packet[..end]).is_some(), end == 33);
    }
    packet[37] = 0;
    assert!(units(&packet).is_none());
    packet[37] = 6;
    packet[6] = 2;
    assert!(units(&packet).is_none());
}
