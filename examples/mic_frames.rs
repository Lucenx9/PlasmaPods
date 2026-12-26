//! Offline lab only. Synthetic type 0x58 packets, following LibrePods #655.
use std::io;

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
    framing::header(&mut out)?;
    let packet = synthetic();
    let frames = units(&packet).expect("valid synthetic packet");
    for (i, (_, unit)) in frames.iter().cycle().take(400).enumerate() {
        framing::frame(&mut out, i as u64, unit)?;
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
