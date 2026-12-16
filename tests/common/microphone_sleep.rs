use super::wait_for_sleep;
use futures_util::stream;
use zbus::Message;

fn signal() -> zbus::message::Builder<'static> {
    Message::signal(
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "PrepareForSleep",
    )
}

#[tokio::test]
async fn only_suspend_is_a_clean_stop() -> anyhow::Result<()> {
    let resume = signal().build(&(false,))?;
    let suspend = signal().build(&(true,))?;
    let invalid = signal().build(&("true",))?;
    let valid = stream::iter([resume.clone(), suspend.clone()]);
    wait_for_sleep(valid).await?;
    let malformed = stream::iter([resume, invalid, suspend]);
    assert!(wait_for_sleep(malformed).await.is_err());
    assert!(wait_for_sleep(stream::empty()).await.is_err());
    Ok(())
}
