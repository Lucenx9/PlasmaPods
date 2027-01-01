use super::{Duration, Instant, Playback, Speech};
use crate::audio::Conversation;

mod mpris;

#[tokio::test]
async fn speech_reports_refresh_only_an_active_conversation() -> anyhow::Result<()> {
    let (mut daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let worker = Conversation::new("00:11:22:33:44:55".parse()?);
    let mut playback = Playback::default();
    let update = Speech {
        mode: 2,
        start: false,
        limit: 1,
        resume: true,
    };
    playback.conversation(&bus, &worker, update).await?;
    assert!(playback.speech.is_none());

    for start in [false, true] {
        let now = Instant::now();
        playback.speech = Some((now - Duration::from_secs(240), None));
        playback
            .conversation(&bus, &worker, Speech { start, ..update })
            .await?;
        assert!(playback.speech.as_ref().unwrap().0 >= now);
    }

    let expired = Instant::now() - Duration::from_secs(301);
    playback.speech = Some((expired, None));
    playback.conversation(&bus, &worker, update).await?;
    assert_eq!(playback.speech.as_ref().unwrap().0, expired);
    playback
        .conversation(
            &bus,
            &worker,
            Speech {
                limit: 100,
                ..update
            },
        )
        .await?;
    assert!(playback.speech.is_none());
    assert!(calls.try_recv().is_err());
    daemon.kill().await?;
    Ok(())
}
