mod bluetooth;
mod ipc;
mod session;
use anyhow::{Context, Result, bail};
use plasmapods::Model;
use tokio::sync::{mpsc, watch};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let demo = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => None,
        [arg] if arg == "--demo" => Some(Model::lookup("A3048").context("Missing Pro 2 profile")?),
        [arg, number] if arg == "--demo" => {
            Some(Model::lookup(number).context("Unknown demo model")?)
        }
        _ => bail!("Usage: plasmapods [--demo [MODEL_NUMBER]]"),
    };
    let (state, snapshot) = watch::channel(ipc::Published::default());
    let (actions, requests) = mpsc::channel(8);
    let bus = ipc::serve(snapshot, actions).await?;
    session::run(demo, state, requests, &bus).await
}
