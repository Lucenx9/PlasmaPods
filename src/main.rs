mod battery_provider;
mod bluetooth;
mod history;
mod ipc;
#[cfg(test)]
#[path = "../tests/common/measure.rs"]
mod measure;
mod microphone;
mod preferences;
mod profiles;
mod proximity;
mod session;
mod updates;
use anyhow::{Context, Result, bail};
use plasmapods::Model;
use tokio::sync::{mpsc, watch};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let demo = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => None,
        [arg] if arg == "--demo" => Some(vec![
            Model::lookup("A3048").context("Missing Pro 2 profile")?,
        ]),
        [arg, numbers @ ..] if arg == "--demo" => Some(
            numbers
                .iter()
                .map(|n| Model::lookup(n).context("Unknown demo model"))
                .collect::<Result<Vec<_>>>()?,
        ),
        _ => bail!("Usage: plasmapods [--demo [MODEL_NUMBER ...]]"),
    };
    let (state, snapshot) = watch::channel(ipc::Published::default());
    let (actions, requests) = mpsc::channel(8);
    let bus = ipc::serve(snapshot, actions, demo.is_some()).await?;
    session::run(demo, state, requests, &bus).await
}
