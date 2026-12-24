use super::wire::Keys;
use anyhow::{Context, Result, ensure};
use bluer::Address;
use tokio::time::{Duration, timeout};
use zbus::{Connection, Proxy};
use zeroize::Zeroizing;

const APP: &str = "PlasmaPods";

pub enum Operation<'a> {
    Load,
    Save(&'a Keys),
    Delete,
}

pub async fn access(bus: &Connection, addr: Address, op: Operation<'_>) -> Result<Option<Keys>> {
    timeout(Duration::from_secs(60), async {
        let proxy = Proxy::new(
            bus,
            "org.kde.kwalletd6",
            "/modules/kwalletd6",
            "org.kde.KWallet",
        )
        .await?;
        let wallet: String = proxy.call("localWallet", &()).await?;
        let handle: i32 = proxy.call("open", &(wallet, 0_i64, APP)).await?;
        ensure!(handle >= 0);
        let result = entry(&proxy, handle, &addr.to_string(), op).await;
        let _: zbus::Result<i32> = proxy.call("close", &(handle, false, APP)).await;
        result
    })
    .await?
}

async fn entry(
    proxy: &Proxy<'_>,
    handle: i32,
    id: &str,
    op: Operation<'_>,
) -> Result<Option<Keys>> {
    let params = (handle, APP, id, APP);
    match op {
        Operation::Save(keys) => write(proxy, handle, id, keys.bytes()).await?,
        Operation::Load => {
            let value: Vec<u8> = proxy.call("readEntry", &params).await?;
            let value = Zeroizing::new(value);
            if !value.is_empty() {
                let bytes = value.as_slice().try_into()?;
                return Ok(Some(
                    Keys::checked(Zeroizing::new(bytes)).context("Invalid proximity data")?,
                ));
            }
        }
        Operation::Delete => remove(proxy, handle, id).await?,
    }
    Ok(None)
}

async fn remove(proxy: &Proxy<'_>, handle: i32, id: &str) -> Result<()> {
    // Both hasEntry and keyDoesNotExist can report absence on a lookup error.
    let params = (handle, APP, id, APP);
    let status: i32 = proxy.call("removeEntry", &params).await?;
    if status == 0 {
        return Ok(());
    }
    ensure!(proxy.call::<_, _, bool>("isOpen", &handle).await?);
    // KWallet 6.13 reports an absent entry in an existing folder as -3.
    if status == -3 {
        return Ok(());
    }
    // Recent backends return -1 for absence and failure alike. Require a
    // confirmed write and removal of an empty entry at the same address.
    ensure!(status == -1);
    write(proxy, handle, id, &[]).await?;
    let retry: i32 = proxy.call("removeEntry", &params).await?;
    ensure!(retry == 0);
    Ok(())
}

async fn write(proxy: &Proxy<'_>, handle: i32, id: &str, value: &[u8]) -> Result<()> {
    let folder = (handle, APP, APP);
    if !proxy.call::<_, _, bool>("hasFolder", &folder).await? {
        ensure!(proxy.call::<_, _, bool>("createFolder", &folder).await?);
    }
    let status: i32 = proxy
        .call("writeEntry", &(handle, APP, id, value, APP))
        .await?;
    ensure!(status == 0);
    Ok(())
}
