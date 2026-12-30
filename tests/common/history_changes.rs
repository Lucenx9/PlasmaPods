use super::*;

impl History {
    pub(crate) fn demo_discharge(&mut self, key: &str) -> (u64, &mut Discharge) {
        let log = self.log(key, true);
        (log.samples[0].at, &mut log.discharge)
    }
}

fn charged() -> Device {
    Device {
        levels: [Some(70), Some(60), None],
        ..Default::default()
    }
}

#[test]
fn backward_clock_does_not_append_an_older_sample() -> Result<()> {
    let mut history = History::default();
    let future = now() + 30;
    history.log("demo", true).samples.push_back(Sample {
        at: future,
        levels: [None; 3],
    });
    history.record("demo", &charged(), true)?;
    assert_eq!(history.view(Some("demo"), true, true).samples.len(), 1);
    Ok(())
}

#[test]
fn corrected_clock_does_not_block_new_samples() -> Result<()> {
    let mut history = History::default();
    let before = now();
    for at in [before - 600, before + 7200] {
        history.log("demo", true).samples.push_back(Sample {
            at,
            levels: [None; 3],
        });
    }
    history.record("demo", &charged(), true)?;
    let samples = history.view(Some("demo"), true, true).samples;
    assert_eq!(samples.len(), 3);
    assert_eq!(samples[2].levels, charged().levels);
    assert!((before..=now()).contains(&samples[2].at));
    Ok(())
}

#[test]
fn failed_write_keeps_the_last_saved_sample() {
    let mut history = History::default();
    let log = history.log("invalid-address", true);
    for at in 1..=LIMIT as u64 {
        log.samples.push_back(Sample {
            at,
            levels: [None; 3],
        });
    }
    assert!(
        history
            .record("invalid-address", &charged(), false)
            .is_err()
    );
    let view = history.view(Some("invalid-address"), true, false);
    assert!(view.unavailable);
    assert_eq!(view.samples.front().unwrap().at, 1);
}

#[test]
fn failed_erasure_marks_history_unavailable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let bad_root = tmp.path().join("not-a-directory");
    fs::write(&bad_root, "")?;
    let mut history = History::default();
    history.log("demo", true);
    assert!(history.erase_from(Ok(bad_root)).is_err());
    assert!(history.view(Some("demo"), false, false).unavailable);
    history.erase_from(Ok(tmp.path().to_owned()))?;
    assert!(!history.view(Some("demo"), false, false).unavailable);
    Ok(())
}

#[test]
fn failed_erasure_preserves_retry_for_an_unloaded_pair() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let blocked = ["00:11:22:33:44:55", "00:11:22:33:44:56"];
    let file = |key: &str| tmp.path().join(format!("{key}.json"));
    for key in blocked {
        fs::create_dir(file(key))?;
    }
    let removable = "00:11:22:33:44:57";
    fs::write(file(removable), "[]")?;
    let mut history = History::default();
    history.record(removable, &charged(), true)?;
    assert!(history.erase_from(Ok(tmp.path().to_owned())).is_err());
    assert!(!file(removable).exists());
    let cleared = history.view(Some(removable), true, true);
    assert!(!cleared.unavailable && cleared.samples.is_empty());
    for key in blocked {
        assert!(history.view(Some(key), false, true).unavailable);
        fs::remove_dir(file(key))?;
    }
    history.erase_from(Ok(tmp.path().to_owned()))?;
    for key in blocked {
        assert!(!history.view(Some(key), false, true).unavailable);
    }
    Ok(())
}

#[test]
fn full_history_is_written_as_one_json_buffer() -> Result<()> {
    #[derive(Default)]
    struct Writes(Vec<Vec<u8>>);

    impl Write for Writes {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.push(buf.to_vec());
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let samples = (0..LIMIT)
        .map(|i| Sample {
            at: 1_790_000_000 + i as u64 * INTERVAL,
            levels: [Some(100), Some(90), None],
        })
        .collect();
    let mut writes = Writes::default();
    write_samples(&mut writes, &samples)?;
    assert_eq!(writes.0.len(), 1);
    assert_eq!(writes.0[0], serde_json::to_vec(&samples)?);
    Ok(())
}
