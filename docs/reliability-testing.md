# Isolated reliability tests

Run `./scripts/check` for the regular Rust, D-Bus and English and Italian widget tests. The commands below use private buses, synthetic Bluetooth frames and private audio servers. Results are software measurements.

## Release benchmarks and stress tests

Use the pinned Rust toolchain on Linux. Record the commit, CPU, kernel, Rust and audio stack versions with the results. Run the workloads on an otherwise idle host. Each latency distribution uses nearest-rank percentiles. The elapsed times include the simulated client and scheduler overhead.

```sh
cargo test --release --locked --bin plasmapods -- --ignored --nocapture --exact \
  session::connection::session_loop::stress::repeated_lifecycle_and_battery_reports
cargo build --release --locked --bin plasmapods
/usr/bin/python3 tests/benchmark_ipc.py --trace-wakeups
./scripts/mic-lab --benchmark
```

- The live-session test runs 1,000 simulated Bluetooth disconnection and reconnection cycles, 10,000 synthetic battery Readings and 4,000 listening mode changes. It also replaces the BlueZ owner 20 times and keeps a connection open through a 60-second soak. Set `PLASMAPODS_SOAK_SECONDS` to extend the soak or `PLASMAPODS_LINK_CYCLES` for a shorter latency run. It measures latency from frame submission to a published snapshot, and from reconnect or owner replacement to `ready`. It checks that each departed AACP socket closes and that all command slots are available after disconnect.
- The D-Bus benchmark uses one persistent client and a release demo process. It reports `SetFor` round-trip latency, the time from the command to the matching held `Wait` response and the round-trip latency of immediate `Wait` calls. It starts and reaps 20 new demo processes and measures idle CPU, RSS, descriptors and threads during a 40-second window with a `Wait` client. `--trace-wakeups` requires `strace` and counts the daemon's completed `epoll` waits in a separate idle run. Debian's `python3-dbus` and `python3-gi` provide the client bindings.
- The microphone lab runs 1,000 START and STOP cycles. Each cycle includes a cold activation and a reopening of the same stream in standby. It measures recorder launch to the first decoded block reported by the capture worker. It verifies one synthetic START and STOP per two readers, joins the packet feeds and checks that the graph has no remaining PlasmaPods nodes. Set `PLASMAPODS_MIC_CYCLES` to a smaller positive count for a shorter run. `./scripts/mic-check` lists the lab dependencies and exercises private PipeWire and WirePlumber recovery independently of the benchmark.
- The Rust workloads print RSS, process FD and thread counts, and Tokio live task counts at stable lifecycle boundaries. Counts include the in-process fixtures and the runtime. Compare counts at the same lifecycle boundary. RSS high-water marks can reflect allocator retention as well as live state.

## Version compatibility

Run this with the offscreen Qt dependencies used by `tests/qml.sh`. Both runners accept `QMLTESTRUNNER` as the path to a locally installed Qt runner. The harness uses the tagged Beta 5 widget against the current demo service and the current widget against the tagged Beta 5 service.

```sh
legacy=$(mktemp -d)
git archive v0.1.0-beta.5 | tar -x -C "$legacy"
cargo build --locked --manifest-path "$legacy/Cargo.toml" --bin plasmapods
cargo build --locked
bash tests/version-skew.sh "$legacy/target/debug/plasmapods"
```

The demo confirms writes immediately. `tests/pending_edits.rs` verifies what Pending edits serialize while Readings are outstanding, and `tests/qml/tst_listeningmode.qml` controls the order of the widget's legacy and current replies.
