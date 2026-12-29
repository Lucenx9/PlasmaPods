//! Repeat the last unit in place of units that the timestamps show were lost.
//! The voice keeps its timing, and the decoder blends the repeats together.
//! The playout buffer leaves repeats out when they would delay or replace voice.
use zeroize::Zeroizing;

// Two packets. Longer gaps already fade to silence in the playout buffer.
const LONGEST: u32 = 8;
const NEXT: u32 = LONGEST + 1;

type Unit<'a> = (u32, &'a [u8]);

struct Last {
    stamp: u32,
    step: u32,
    unit: Zeroizing<Vec<u8>>,
    // It continued the packet before it.
    steady: bool,
}

#[derive(Default)]
pub(super) struct Losses {
    last: Option<Last>,
    // Counted by the caller once the decoder has taken them.
    pub(super) units: usize,
    pub(super) repeats: usize,
}

impl Losses {
    /// The next packet starts a new timeline.
    pub(super) fn forget(&mut self) {
        self.last = None;
    }

    /// The unit to send first and how many times, given the units of a packet.
    pub(super) fn before(&mut self, units: &[Unit]) -> (Zeroizing<Vec<u8>>, usize) {
        let (Some((first, _)), Some((stamp, unit)), Some(step)) =
            (units.first(), units.last(), step(units))
        else {
            self.last = None;
            return Default::default();
        };
        let last = self.last.take();
        let missing = last
            .as_ref()
            .filter(|last| last.step == step)
            .and_then(|last| missing(first.wrapping_sub(last.stamp), step));
        self.last = Some(Last {
            stamp: *stamp,
            step,
            unit: unit.to_vec().into(),
            steady: missing.is_some(),
        });
        // L2CAP keeps packets in order, so anything that does not continue the
        // timeline starts a new one. Trust it once a second packet follows.
        match (last, missing) {
            (Some(last), Some(times)) if last.steady => (last.unit, times),
            _ => Default::default(),
        }
    }
}

// A gap that is not a whole number of units is a new stream, not a loss.
fn missing(gap: u32, step: u32) -> Option<usize> {
    match (gap % step, gap / step) {
        (0, units @ 1..=NEXT) => Some(units as usize - 1),
        _ => None,
    }
}

// The clock's rate is not documented, so measure it within the packet.
fn step(units: &[Unit]) -> Option<u32> {
    let mut steps = units
        .windows(2)
        .map(|pair| pair[1].0.wrapping_sub(pair[0].0));
    let step = steps.next()?;
    (step as i32 > 0 && steps.all(|other| other == step)).then_some(step)
}

impl Drop for Losses {
    fn drop(&mut self) {
        if self.units > 0 {
            eprintln!(
                "HD microphone: {} AAC units sent to the decoder, plus {} repeats for lost ones",
                self.units, self.repeats
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BLOCK, Block, CADENCE, Tag, playout::Playout};
    use super::*;
    use std::time::{Duration, Instant};

    // Four units of each numbered packet at 180 ticks per unit.
    fn stamps(packet: u32) -> [u32; 4] {
        [0, 1, 2, 3].map(|unit| (packet * 4 + unit) * 180)
    }

    fn repeats(losses: &mut Losses, stamps: &[u32]) -> usize {
        let units: Vec<Unit> = stamps.iter().map(|stamp| (*stamp, &[7u8][..])).collect();
        let (unit, times) = losses.before(&units);
        assert!(times == 0 || *unit == [7]);
        times
    }

    fn after(first: [u32; 4], second: &[u32]) -> usize {
        let mut losses = Losses::default();
        let packet = 4 * first[1].wrapping_sub(first[0]);
        for units in [first.map(|stamp| stamp.wrapping_sub(packet)), first] {
            assert_eq!(repeats(&mut losses, &units), 0);
        }
        repeats(&mut losses, second)
    }

    #[test]
    fn whole_units_missing_from_the_timeline_are_repeated() {
        for step in [180, 480] {
            let packet = |start: u32| [0, 1, 2, 3].map(|i| start.wrapping_add(i * step));
            let lost = |lost: u32| after(packet(0), &packet((4 + lost) * step));
            assert_eq!([0, 1, 4, 8].map(lost), [0, 1, 4, 8]);
            assert_eq!(lost(9), 0, "a pause is not a loss");
            // The timestamp wraps around within the lost packet.
            let start = 0u32.wrapping_sub(5 * step);
            assert_eq!(after(packet(start), &packet(3 * step)), 4);
        }
    }

    #[test]
    fn other_timestamps_never_add_audio() {
        let first = [0, 180, 360, 540];
        for second in [
            &[0, 0, 0, 0][..],         // no clock
            &[540, 720, 900, 1080],    // the last unit again
            &[180, 360, 540, 720],     // backwards
            &[1000, 1180, 1360, 1540], // not a whole number of units
            &[1440, 1620, 1700, 1880], // an irregular clock
            &[1080, 1170, 1260, 1350], // another clock
            &[1440],                   // too short to measure the clock
        ] {
            assert_eq!(after(first, second), 0, "{second:?}");
        }
        assert_eq!(after([5; 4], &[5; 4]), 0);
        // Only a regular packet says where the next one belongs.
        assert_eq!(after([0, 180, 360, 0], &[720, 900, 1080, 1260]), 0);
    }

    #[test]
    fn only_a_steady_timeline_has_losses() {
        let mut losses = Losses::default();
        for (packet, lost) in [
            (0, 0),
            (2, 0),
            (4, 4),
            (4, 0),
            (5, 0),
            (3, 0),
            (6, 0),
            (8, 4),
        ] {
            assert_eq!(repeats(&mut losses, &stamps(packet)), lost, "{packet}");
        }
        // One odd timestamp in a packet that arrived.
        assert_eq!(
            repeats(&mut losses, &[36, 37, 38, 0].map(|unit| unit * 180)),
            0
        );
        assert_eq!(repeats(&mut losses, &stamps(10)), 0);
    }

    #[test]
    fn a_restarted_clock_repeats_only_its_own_units() {
        for start in 0..8 {
            let mut losses = Losses::default();
            let mut send = |packet, unit: u8| {
                let unit = [unit];
                let units = stamps(packet).map(|stamp| (stamp + start * 180, &unit[..]));
                let (last, times) = losses.before(&units);
                (last.first().copied(), times)
            };
            send(1, 1);
            send(2, 1);
            assert_eq!(send(0, 2).1, 0);
            for packet in 1..=2 {
                assert_eq!(send(packet, 2).1, 0, "{start} {packet}");
            }
            // The first loss falls where the old clock stopped.
            assert_eq!(send(4, 3), (Some(2), 4));
        }
    }

    struct Pump {
        playout: Playout,
        waiting: u64,
        heard: Vec<u8>,
    }

    impl Pump {
        // The service drains the buffer after each decoded block.
        fn drain(&mut self, now: Instant) {
            while let Some(pcm) = self.playout.next(self.waiting, now) {
                self.waiting += pcm.len() as u64;
                self.heard.push(*pcm.last().unwrap());
            }
        }

        fn packet(&mut self, packet: u32, repeats: usize, now: Instant) {
            let repeats = std::iter::repeat_n((200, true), repeats);
            for (sound, repeat) in repeats.chain((1..=4).map(|unit| (packet * 4 + unit, false))) {
                let pcm = [sound as u8; BLOCK];
                let tag = Tag {
                    kind: if repeat {
                        Block::Repeat
                    } else {
                        Block::Decoded
                    },
                    mute: 0,
                };
                if self.playout.push_decoded((&pcm, tag), self.waiting, now) {
                    self.drain(now);
                }
            }
        }
    }

    // The blocks heard when packets arrive at these times. Unit n sounds as n + 1.
    fn play(arrivals: &[(u64, u32)], conceal: bool) -> Vec<u8> {
        let start = Instant::now();
        let mut pump = Pump {
            playout: Playout::new(start),
            waiting: 0,
            heard: Vec::new(),
        };
        let mut losses = Losses::default();
        let mut arrivals = arrivals.iter().copied().peekable();
        // PipeWire takes 7.5 ms of audio at a time.
        for tick in 0.. {
            let now = start + CADENCE * tick;
            let due = |(at, _): &(u64, u32)| start + Duration::from_millis(*at) <= now;
            while let Some((_, packet)) = arrivals.next_if(due) {
                let times = repeats(&mut losses, &stamps(packet));
                pump.packet(packet, if conceal { times } else { 0 }, now);
            }
            pump.drain(now);
            pump.waiting = pump.waiting.saturating_sub(BLOCK as u64);
            if arrivals.peek().is_none() && pump.heard.last() == Some(&0) {
                break;
            }
        }
        pump.heard
    }

    // Packets every 30 ms, without the lost ones. Those sent during a stall arrive
    // together at its end.
    fn arrivals(lost: &[u32], stall: std::ops::Range<u64>) -> Vec<(u64, u32)> {
        (0..30)
            .filter(|packet| !lost.contains(packet))
            .map(|packet| (u64::from(packet) * 30, packet))
            .map(|(at, packet)| (if stall.contains(&at) { stall.end } else { at }, packet))
            .collect()
    }

    // How many blocks precede this sound. A slow start leaves a smaller reserve.
    fn position(sound: u8, slow: u64, lost: &[u32], stall: std::ops::Range<u64>) -> usize {
        let mut arrivals = arrivals(lost, stall);
        for (at, _) in &mut arrivals[1..] {
            *at += slow;
        }
        let mut heard = play(&arrivals, true).into_iter();
        heard.position(|other| other == sound).unwrap()
    }

    #[test]
    fn a_lost_packet_keeps_the_voice_on_time() {
        for (slow, lost, next, most) in [
            (0, &[10][..], 11, 5),
            (0, &[10, 11], 12, 2),
            (0, &[10, 15, 20], 11, 5),
            (60, &[10], 11, 3),
        ] {
            // The next packet can be late too, so that silence has already played.
            // After 100 ms the buffer starts again instead.
            for (late, packet) in
                (0..most).flat_map(|late| [12, 21, 28].map(|packet| (late * 15 / 2, packet)))
            {
                let sound = packet * 4 + 1;
                let heard = position(sound, slow, lost, next * 30..next * 30 + late);
                let expected = position(sound, slow, &[], 0..0);
                assert_eq!(heard, expected, "{slow} {lost:?} {late} {packet}");
            }
        }
    }

    #[test]
    fn lost_packet_keeps_its_time_after_the_opening_burst() {
        // Three packets arrive together after a stall. Playback resumes,
        // then the next packet goes missing.
        let mut packets = arrivals(&[], 180..300);
        for (at, packet) in &mut packets[9..] {
            *at = 300 + u64::from(*packet - 8) * 30;
        }
        // Sound 41 begins packet 10.
        let next = |packets: &[_]| play(packets, true).iter().position(|&sound| sound == 41);
        let expected = next(&packets).unwrap();
        packets.remove(9);
        assert_eq!(next(&packets), Some(expected));
    }

    #[test]
    fn repeats_never_replace_voice_that_arrived() {
        let check = |arrivals: &[(u64, u32)]| {
            let heard = play(arrivals, true);
            let mut voice = play(arrivals, false).into_iter().filter(|sound| *sound > 0);
            assert!(voice.all(|sound| heard.contains(&sound)), "{arrivals:?}");
        };
        // At startup one decoder burst can fill the whole buffer.
        check(&[0, 1, 2, 3, 4, 6].map(|packet| (0, packet)));
        check(&[0, 1, 3, 4, 5, 6].map(|packet| (0, packet)));
        // Any two of packets 7 to 10 lost, held back by up to two stalls.
        for (from, first, second) in [180, 210].into_iter().flat_map(|from| {
            let stalls = |to: u64| (0..=to).step_by(30);
            stalls(180).flat_map(move |first| stalls(90).map(move |second| (from, first, second)))
        }) {
            let middle = from + first;
            for lost in (7..11).flat_map(|one| (one..11).map(move |two| [one, two])) {
                let mut arrivals = arrivals(&lost, from..middle);
                arrivals.truncate(16);
                for (at, _) in &mut arrivals {
                    if (middle + 1..middle + second).contains(at) {
                        *at = middle + second;
                    }
                }
                check(&arrivals);
            }
        }
    }
}
