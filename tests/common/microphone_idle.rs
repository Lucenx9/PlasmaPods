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

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn refused_stream() -> anyhow::Result<()> {
    use super::{Input, Stream, properties};

    let (_output, input) = Input::pipe()?;
    for source in [Some(input), None] {
        let result = Stream::open(properties("Lab", None, None), source).await;
        let error = result.err().expect("unsafe stream opened");
        assert_eq!(
            error.to_string(),
            std::env::var("PLASMAPODS_EXPECTED_ERROR")?
        );
    }
    Ok(())
}

// Separate private sockets let us start without a server and then kill
// our own server without affecting the other recordings.
#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn server_loss() -> anyhow::Result<()> {
    use super::{Capture, Microphone, Phase, serve};
    use tokio::{
        process::Command,
        sync::mpsc,
        time::{Duration, sleep, timeout},
    };

    let runtime = std::env::var("PLASMAPODS_MIC_LAB")?;
    let socket = format!("{runtime}/pipewire-0");
    assert_eq!(runtime, std::env::var("PIPEWIRE_RUNTIME_DIR")?);
    assert_eq!(socket, std::env::var("PIPEWIRE_REMOTE")?);
    assert!(!std::fs::exists(&socket)?);

    let (events, mut phases) = mpsc::channel(1);
    let (_input, packets) = mpsc::channel(1);
    let source = || Capture::new("Lab".into(), None, &Microphone::default());
    let absent = serve(packets, events.clone(), Phase::Ready, source());
    assert!(timeout(Duration::from_secs(2), absent).await?.is_err());
    assert!(phases.try_recv().is_err());

    for generation in 1..=2 {
        let mut server = Command::new("pipewire")
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        timeout(Duration::from_secs(2), async {
            // A killed server can leave its socket path behind.
            while tokio::net::UnixStream::connect(&socket).await.is_err() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        let (events, mut phases) = mpsc::channel(1);
        let (input, packets) = mpsc::channel(8);
        let worker = tokio::spawn(serve(packets, events, Phase::Ready, source()));
        assert_eq!(
            phases.recv().await,
            Some(Phase::Ready),
            "server {generation}"
        );
        let recording = if std::env::var_os("PLASMAPODS_ACTIVE_READER").is_some() {
            let reader = super::tests::consumer(64000).await?;
            assert_eq!(phases.recv().await, Some(Phase::Starting));
            let feed = super::tests::stream(input, 400);
            assert_eq!(phases.recv().await, Some(Phase::Active));
            Some((reader, feed))
        } else {
            None
        };
        server.kill().await?;
        assert!(timeout(Duration::from_secs(2), worker).await??.is_err());
        assert_eq!(phases.recv().await, None);
        if let Some((mut reader, feed)) = recording {
            timeout(Duration::from_secs(2), feed).await??;
            timeout(Duration::from_secs(2), reader.wait()).await??;
        }
    }
    Ok(())
}
