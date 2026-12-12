use anyhow::{Context, Result, ensure};
use plasmapods::{Device, Discharge};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::ErrorKind,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 48;
const INTERVAL: u64 = 180;

#[derive(Clone, Serialize, Deserialize)]
struct Sample {
    at: u64,
    levels: [Option<u8>; 3],
}

#[derive(Default, Serialize)]
pub struct View {
    samples: VecDeque<Sample>,
    consumption: [Option<u64>; 2],
    minutes: [Option<u64>; 2],
    unavailable: bool,
}

#[derive(Default)]
struct Log {
    samples: VecDeque<Sample>,
    discharge: Discharge,
    unavailable: bool,
}

#[derive(Default)]
pub struct History(HashMap<String, Log>);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn path(key: &str) -> Result<PathBuf> {
    let address: bluer::Address = key.parse()?;
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")));
    Ok(root
        .context("Battery history unavailable")?
        .join("plasmapods/history")
        .join(format!("{address}.json")))
}

fn load(key: &str) -> Result<VecDeque<Sample>> {
    let data = match fs::read(path(key)?) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(VecDeque::new()),
        result => result?,
    };
    let samples: VecDeque<Sample> = serde_json::from_slice(&data)?;
    ensure!(samples.len() <= LIMIT, "Battery history unavailable");
    Ok(samples)
}

fn save(key: &str, samples: &VecDeque<Sample>) -> Result<()> {
    let file = path(key)?;
    let dir = file.parent().context("Battery history unavailable")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, samples)?;
    temp.persist(file)?;
    Ok(())
}

impl History {
    fn log(&mut self, key: &str, demo: bool) -> &mut Log {
        self.0.entry(key.to_owned()).or_insert_with(|| {
            let mut log = Log::default();
            if !demo {
                match load(key) {
                    Ok(samples) => log.samples = samples,
                    Err(_) => log.unavailable = true,
                }
            }
            log
        })
    }

    pub fn disconnect(&mut self) {
        for log in self.0.values_mut() {
            log.discharge = Discharge::default();
        }
    }

    pub fn record(&mut self, key: &str, device: &Device, demo: bool) -> Result<()> {
        let log = self.log(key, demo);
        ensure!(!log.unavailable, "Battery history unavailable");
        let at = now();
        log.discharge
            .record(device, std::time::Duration::from_secs(at));
        if device.levels == [None; 3]
            || log
                .samples
                .back()
                .is_some_and(|s| at >= s.at && at - s.at < INTERVAL)
        {
            return Ok(());
        }
        log.samples.push_back(Sample {
            at,
            levels: device.levels,
        });
        if log.samples.len() > LIMIT {
            log.samples.pop_front();
        }
        if !demo && save(key, &log.samples).is_err() {
            log.unavailable = true;
            anyhow::bail!("Battery history unavailable");
        }
        Ok(())
    }

    pub fn view(&mut self, key: Option<&str>, enabled: bool, demo: bool) -> View {
        let Some(key) = key.filter(|_| enabled) else {
            return View::default();
        };
        let log = self.log(key, demo);
        let at = now();
        let estimates = [0, 1].map(|i| {
            log.discharge
                .estimate(i, std::time::Duration::from_secs(at))
        });
        View {
            samples: log.samples.clone(),
            consumption: estimates.map(|e| e.map(|(rate, _)| rate)),
            minutes: estimates.map(|e| e.map(|(_, minutes)| minutes)),
            unavailable: log.unavailable,
        }
    }

    pub fn clear(&mut self, key: &str, demo: bool) -> Result<()> {
        if !demo {
            match fs::remove_file(path(key)?) {
                Ok(()) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(_) => anyhow::bail!("Battery history unavailable"),
            }
        }
        self.0.remove(key);
        Ok(())
    }
}
