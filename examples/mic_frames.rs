//! Offline lab only. Synthetic type 0x58 packets, following LibrePods #655.
use std::io::{self, Write};

#[path = "../src/microphone/framing.rs"]
mod framing;
use framing::{AUDIO, units};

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
    header(&mut out)?;
    let packet = synthetic();
    let frames = units(&packet).expect("valid synthetic packet");
    for (i, (_, unit)) in frames.iter().cycle().take(400).enumerate() {
        frame(&mut out, i as u64, unit)?;
    }
    Ok(())
}

#[test]
fn emits_only_whole_packets() {
    let mut packet = synthetic();
    packet[27] = 5;
    let frames = units(&packet).unwrap();
    assert_eq!(frames, [(0, &[5, 0, 0, 0, 0, 0][..]), (480, &[0; 6])]);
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

// FLV audio tags carry raw AAC access units and an explicit AudioSpecificConfig.
fn tag(out: &mut impl Write, ms: u32, kind: u8, data: &[u8]) -> io::Result<()> {
    let size = data.len() as u32 + 2;
    out.write_all(&[8])?;
    out.write_all(&size.to_be_bytes()[1..])?;
    out.write_all(&ms.to_be_bytes()[1..])?;
    out.write_all(&[ms.to_be_bytes()[0], 0, 0, 0, 0xaf, kind])?;
    out.write_all(data)?;
    out.write_all(&(size + 11).to_be_bytes())
}

fn header(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"FLV\x01\x04\0\0\0\x09\0\0\0\0")?;
    tag(out, 0, 0, &framing::AAC_ELD)
}

fn frame(out: &mut impl Write, index: u64, data: &[u8]) -> io::Result<()> {
    tag(out, (index * 15 / 2) as u32, 1, data)
}
