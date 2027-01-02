use super::{Microphone, Phase, START, STOP, Transport, tests::armed};
use crate::session::lifecycle::pulse;
use anyhow::{Result, ensure};
use std::{cell::RefCell, fs};
use tokio::time::{Duration, sleep, timeout};

const REOPENED: &str = "42 1\n42 0\n";

#[derive(Default)]
pub(super) struct Headset {
    pub(super) sent: RefCell<Vec<Vec<u8>>>,
    pub(super) fail: bool,
    pub(super) other_pair: bool,
}

impl Transport for Headset {
    async fn transmit(&self, packet: &[u8]) -> Result<()> {
        self.sent.borrow_mut().push(packet.to_vec());
        ensure!(!self.fail);
        Ok(())
    }
    fn pair(&self) -> Option<bluer::Address> {
        let pair = if self.other_pair {
            "00:11:22:33:44:66"
        } else {
            "00:11:22:33:44:55"
        };
        Some(pair.parse().unwrap())
    }
}

pub(super) fn suspends() -> String {
    fs::read_to_string("suspends").unwrap_or_default()
}

pub(super) async fn capture(mic: &mut Microphone, link: &Headset) {
    mic.advance(Phase::Starting, link).await;
    mic.advance(Phase::Active, link).await;
}

async fn wait_for(file: &str) -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while !fs::exists(file).unwrap() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    Ok(())
}

// After capture the AirPods can play from only one ear until A2DP restarts.
#[test]
fn ending_a_call_restarts_playback_after_the_airpods_stop() -> Result<()> {
    pulse::isolated(end_call)
}

#[tokio::main(flavor = "current_thread")]
async fn end_call() -> Result<()> {
    fs::write("volume", "32768\n")?;
    // One failed read must not skip the restart.
    fs::write("fail-read", "")?;
    fs::write("hold-default", "")?;
    for idle in [Phase::Ready, Phase::Unmanaged] {
        let link = Headset::default();
        let (mut mic, _packets) = armed();
        capture(&mut mic, &link).await;
        mic.advance(idle, &link).await;
        assert_eq!(*link.sent.borrow(), [START, STOP]);
        assert!(mic.worker.is_some(), "the app's source must stay");
        sleep(Duration::from_millis(700)).await;
        assert_eq!(suspends(), "", "restarted before the AirPods stopped");
        // The daemon can lose the link and exit before the restart is due.
        mic.released().finish_reopening().await;
        assert_eq!(suspends(), REOPENED);
        assert!(
            !fs::exists("held-default")?,
            "another query let the output's state go stale"
        );
        fs::remove_file("suspends")?;
    }
    Ok(())
}

#[test]
fn a_new_call_postpones_the_playback_restart() -> Result<()> {
    pulse::isolated(call_again)
}

#[tokio::main(flavor = "current_thread")]
async fn call_again() -> Result<()> {
    fs::write("volume", "32768\n")?;
    let mut link = Headset::default();
    let (mut mic, _packets) = armed();
    capture(&mut mic, &link).await;
    mic.advance(Phase::Ready, &link).await;
    capture(&mut mic, &link).await;
    sleep(Duration::from_millis(1300)).await;
    assert_eq!(suspends(), "", "playback was interrupted during a call");
    mic.advance(Phase::Ready, &link).await;
    // A failed third call cannot take over the previous call's restart.
    link.fail = true;
    mic.advance(Phase::Starting, &link).await;
    assert_eq!(*link.sent.borrow(), [START, STOP].repeat(3));
    mic.finish_reopening().await;
    assert_eq!(suspends(), REOPENED);
    Ok(())
}

#[test]
fn a_postponed_restart_survives_a_failed_stop_before_audio() -> Result<()> {
    pulse::isolated(postponed_then_failed_stop)
}

#[tokio::main(flavor = "current_thread")]
async fn postponed_then_failed_stop() -> Result<()> {
    fs::write("volume", "32768\n")?;
    for (idle, release) in [
        (Phase::Ready, false),
        (Phase::Ready, true),
        (Phase::Standby, false),
        (Phase::Standby, true),
    ] {
        let mut link = Headset::default();
        let (mut mic, _packets) = armed();
        capture(&mut mic, &link).await;
        mic.advance(idle, &link).await;
        // The link fails before the second recording sees audio, with or without a new START.
        mic.advance(Phase::Starting, &link).await;
        link.fail = true;
        if release {
            mic.released().finish_reopening().await;
        } else {
            mic.advance(Phase::Ready, &link).await;
            mic.finish_reopening().await;
        }
        assert_eq!(suspends(), REOPENED, "{idle:?}, release={release}");
        fs::remove_file("suspends")?;
    }
    Ok(())
}

#[test]
fn a_new_call_cancels_a_restart_still_reading_the_output() -> Result<()> {
    pulse::isolated(call_during_read)
}

#[tokio::main(flavor = "current_thread")]
async fn call_during_read() -> Result<()> {
    fs::write("volume", "32768\n")?;
    fs::write("hold-read", "")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    capture(&mut mic, &link).await;
    mic.advance(Phase::Ready, &link).await;
    wait_for("held-read").await?;
    capture(&mut mic, &link).await;
    fs::remove_file("hold-read")?;
    sleep(Duration::from_millis(500)).await;
    assert_eq!(suspends(), "", "playback was interrupted during a call");
    Ok(())
}

#[test]
fn a_new_call_waits_for_suspended_playback_to_resume() -> Result<()> {
    pulse::isolated(call_during_suspend)
}

#[tokio::main(flavor = "current_thread")]
async fn call_during_suspend() -> Result<()> {
    fs::write("volume", "32768\n")?;
    enum Action {
        Start,
        LeaveEarly,
        LeaveSuspended,
        Exit,
    }
    use Action::*;
    for action in [Start, LeaveEarly, LeaveSuspended, Exit] {
        let link = Headset::default();
        let (mut mic, packets) = armed();
        capture(&mut mic, &link).await;
        mic.advance(Phase::Ready, &link).await;
        if !matches!(action, LeaveEarly) {
            fs::write("hold-suspend", "")?;
            wait_for("held-suspend").await?;
            fs::remove_file("held-suspend")?;
        }
        {
            let start = mic.advance(Phase::Starting, &link);
            tokio::pin!(start);
            assert!(futures_util::poll!(&mut start).is_pending());
            assert_eq!(*link.sent.borrow(), [START, STOP]);
            if matches!(action, LeaveEarly | LeaveSuspended) {
                drop(packets);
            }
            if !matches!(action, LeaveEarly) {
                fs::remove_file("hold-suspend")?;
            }
            if !matches!(action, Exit) {
                start.await;
            }
        }
        if matches!(action, Start) {
            assert_eq!(*link.sent.borrow(), [START, STOP, START]);
        } else {
            assert_eq!(*link.sent.borrow(), [START, STOP]);
            mic.finish_reopening().await;
        }
        assert_eq!(suspends(), REOPENED, "the output stayed suspended");
        fs::remove_file("suspends")?;
    }
    Ok(())
}

#[test]
fn a_call_on_another_pair_keeps_the_playback_restart() -> Result<()> {
    pulse::isolated(switch_pair)
}

#[tokio::main(flavor = "current_thread")]
async fn switch_pair() -> Result<()> {
    fs::write("volume", "32768\n")?;
    let (mut mic, _packets) = armed();
    for other_pair in [false, true] {
        let link = Headset {
            other_pair,
            ..Default::default()
        };
        capture(&mut mic, &link).await;
        mic.advance(Phase::Ready, &link).await;
    }
    mic.finish_reopening().await;
    assert_eq!(suspends(), REOPENED);
    Ok(())
}

#[test]
fn intact_playback_is_not_restarted() -> Result<()> {
    pulse::isolated(leave_playback)
}

#[tokio::main(flavor = "current_thread")]
async fn leave_playback() -> Result<()> {
    fs::write("volume", "32768\n")?;
    // Neither START nor STOP reached the AirPods.
    let link = Headset {
        fail: true,
        ..Default::default()
    };
    let (mut mic, _packets) = armed();
    mic.advance(Phase::Starting, &link).await;
    assert_eq!(*link.sent.borrow(), [START, STOP]);
    mic.finish_reopening().await;
    assert_eq!(suspends(), "");
    // A suspended output opens a new stream the next time it plays.
    fs::write("state", "SUSPENDED\n")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    capture(&mut mic, &link).await;
    mic.stop(&link).await;
    mic.finish_reopening().await;
    assert_eq!(suspends(), "");
    Ok(())
}

#[test]
fn only_a_confirmed_hd_session_can_restart_stereo_early() -> Result<()> {
    pulse::isolated(confirmed_stop)
}

#[tokio::main(flavor = "current_thread")]
async fn confirmed_stop() -> Result<()> {
    const RUNNING: &[u8] = &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x32];
    const STOPPED: &[u8] = &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x19];
    fs::write("volume", "32768\n")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    mic.advance(Phase::Starting, &link).await;
    mic.uplink_report(RUNNING);
    assert_eq!(serde_json::to_value(&mic)?["hdMic"], "starting");
    mic.advance(Phase::Active, &link).await;
    mic.advance(Phase::Ready, &link).await;
    mic.uplink_report(&[4, 0, 4, 0, 0x0e, 0, 2, 0, 0, 0, 0, 1, 2]);
    mic.uplink_report(&[STOPPED, &[0]].concat());
    sleep(Duration::from_millis(100)).await;
    assert_eq!(suspends(), "");
    mic.uplink_report(STOPPED);
    timeout(Duration::from_millis(600), mic.finish_reopening()).await?;
    assert_eq!(suspends(), REOPENED);

    fs::remove_file("suspends")?;
    // Two probes close before either reply arrives. Only the first STOP is answered.
    for _ in 0..2 {
        mic.advance(Phase::Starting, &link).await;
        mic.advance(Phase::Ready, &link).await;
    }
    mic.uplink_report(STOPPED);
    capture(&mut mic, &link).await;
    mic.uplink_report(RUNNING);
    mic.advance(Phase::Ready, &link).await;
    mic.uplink_report(STOPPED);
    sleep(Duration::from_millis(200)).await;
    assert_eq!(
        suspends(),
        "",
        "stale confirmation carried into the next call"
    );
    mic.finish_reopening().await;
    assert_eq!(suspends(), REOPENED);
    Ok(())
}
