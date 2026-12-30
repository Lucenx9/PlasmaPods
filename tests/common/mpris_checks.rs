use super::mpris::Transport;
use tokio::sync::mpsc::Receiver;
use tokio::time::{Duration, timeout};
use zbus::{Connection, object_server::InterfaceRef};

pub async fn transport(player: &Connection) -> zbus::Result<InterfaceRef<Transport>> {
    player
        .object_server()
        .interface("/org/mpris/MediaPlayer2")
        .await
}

pub async fn assert_no_call(calls: &mut Receiver<&'static str>, scenario: &str) {
    match timeout(Duration::from_millis(150), calls.recv()).await {
        Err(_) => (),
        Ok(Some(call)) => panic!("{scenario}: unexpected MPRIS call: {call}"),
        Ok(None) => panic!("{scenario}: MPRIS call channel closed"),
    }
}
