use super::discard_available;
use std::io::{ErrorKind, Read, Result};

struct InterruptedPipe(u8);

impl Read for InterruptedPipe {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0 += 1;
        match self.0 {
            1 => Err(ErrorKind::Interrupted.into()),
            2 => {
                buf[0] = 1;
                Ok(1)
            }
            3 => Err(ErrorKind::WouldBlock.into()),
            _ => panic!("read past idle"),
        }
    }
}

#[test]
fn interrupted_drain_discards_the_remaining_samples() -> Result<()> {
    let mut pipe = InterruptedPipe(0);
    discard_available(&mut pipe)?;
    assert_eq!(pipe.0, 3);
    Ok(())
}
