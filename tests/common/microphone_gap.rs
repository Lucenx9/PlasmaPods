use super::*;

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn same_reader_gets_voice_after_a_radio_gap() -> Result<()> {
    let _bus = lab().await?;
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, requested) = watch::channel(false);
    let worker = tokio::spawn(run(packets, events, None, Some(demand)));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(48000).await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    let mut out = reader.stdout.take().unwrap();
    let recording = tokio::spawn(async move {
        let mut pcm = Vec::new();
        out.read_to_end(&mut pcm).await.map(|_| pcm)
    });

    // Prime the decoder with silence so only the resumed stream can supply the tone.
    stream(input.clone(), 40).await?;
    assert_eq!(phases.recv().await, Some(Phase::Active));
    sleep(Duration::from_millis(1200)).await;
    if worker.is_finished() {
        worker.await??;
        anyhow::bail!("Source closed during the gap");
    }
    // The continuous audio tests exercise packet jitter separately.
    send_tone(&input, 0).await?;
    assert!(*requested.borrow());
    assert_eq!(phases.try_recv(), Err(mpsc::error::TryRecvError::Empty));

    // A permanent loss must still close the source while the app is listening.
    let error = timeout(Duration::from_secs(4), worker).await??.unwrap_err();
    assert_eq!(error.to_string(), "PCM timeout");
    reader.kill().await?;
    check_tone(&recording.await??, 48000)
}
