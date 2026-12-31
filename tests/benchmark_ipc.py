"""Run release demo IPC and idle measurements on a private D-Bus."""

import argparse
from contextlib import contextmanager
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import time

import dbus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

from resources import cpu_seconds


NAME = "io.github.Lucenx9.PlasmaPods"
BINARY = Path(__file__).resolve().parents[1] / "target/release/plasmapods"
POLL_RETURN = re.compile(r"(?:epoll_\w+\(.*\)|<\.\.\. epoll_\w+ resumed>.*)\s+=\s+\d+")


def report(label, values):
    values = sorted(values)
    stats = " ".join(f"{name}={values[math.ceil(q * len(values)) - 1] / 1e6:.3f} ms"
                     for name, q in (("p50", .5), ("p95", .95), ("p99", .99), ("max", 1)))
    print(f"{label}: n={len(values)} {stats}", flush=True)


@dataclass
class Demo:
    proc: Path
    service: dbus.Interface
    snapshot: str


def wait_for_owner(bus, present=True):
    loop = GLib.MainLoop()
    owner = []

    def ownership(name):
        if bool(name) == present:
            owner.append(name)
            loop.quit()

    subscription = bus.watch_name_owner(NAME, ownership)
    timer = GLib.timeout_add_seconds(10, loop.quit)
    try:
        loop.run()
    finally:
        subscription.cancel()
        if owner:
            GLib.source_remove(timer)
    if not owner:
        action = "acquire" if present else "release"
        raise TimeoutError(f"Demo did not {action} its bus name")
    return owner[0]


def stop(child):
    if child.poll() is None:
        os.killpg(child.pid, signal.SIGTERM)
    try:
        child.wait(timeout=5)
    except subprocess.TimeoutExpired:
        os.killpg(child.pid, signal.SIGKILL)
        child.wait()
        raise


@contextmanager
def daemon(bus, control, prefix=()):
    with subprocess.Popen([*prefix, BINARY, "--demo", "A3048"], start_new_session=True) as child:
        try:
            owner = wait_for_owner(bus)
            pid = control.GetConnectionUnixProcessID(owner)
            service = dbus.Interface(bus.get_object(owner, "/PlasmaPods", introspect=False), NAME)
            snapshot = str(service.Wait("", timeout=5))
            state = json.loads(snapshot)
            assert state["demo"] and state["status"] == "ready", state["status"]
            yield Demo(Path(f"/proc/{pid}"), service, snapshot)
        finally:
            stop(child)
            wait_for_owner(bus, present=False)


def set_and_observe(service, previous, pair, value):
    loop = GLib.MainLoop()
    calls = {}
    errors = []

    def observed(kind, payload):
        calls[kind] = (time.perf_counter_ns() - start, str(payload))
        if len(calls) == 2:
            loop.quit()

    def failed(error):
        errors.append(error)
        loop.quit()

    service.Wait(previous, reply_handler=lambda payload: observed("wait", payload),
                 error_handler=failed, timeout=5)
    start = time.perf_counter_ns()
    service.SetFor(pair, "level", str(value), reply_handler=lambda reply: observed("set", reply),
                   error_handler=failed, timeout=5)
    loop.run()
    if errors:
        raise errors[0]
    response_ns, revision = calls["set"]
    propagation_ns, snapshot = calls["wait"]
    state = json.loads(snapshot)
    assert state["device"]["settings"]["level"] == value and state["revision"] >= int(revision)
    return response_ns, propagation_ns, snapshot


def ipc(service, snapshot, count):
    pair = json.loads(snapshot)["current"]
    result, propagation, samples = [], [], []
    for i in range(count + 30):
        response_ns, propagation_ns, snapshot = set_and_observe(service, snapshot, pair, i % 2)
        start = time.perf_counter_ns()
        assert service.Wait("", timeout=5) == snapshot
        elapsed = time.perf_counter_ns() - start
        if i >= 30:
            result.append(response_ns)
            propagation.append(propagation_ns)
            samples.append(elapsed)
    report("SetFor D-Bus response", result)
    report("SetFor to held Wait snapshot", propagation)
    report("Immediate Wait D-Bus response", samples)
    return snapshot


def idle(demo, seconds, trace=None):
    loop = GLib.MainLoop()
    renewals, failures = [], []
    collecting = True

    def watch(previous):
        demo.service.Wait(previous, reply_handler=renew, error_handler=failed, timeout=20)

    def renew(reply):
        if collecting:
            renewals.append(reply)
            watch(reply)

    def failed(error):
        failures.append(error)
        loop.quit()

    def poll_returns():
        return sum(bool(POLL_RETURN.search(line)) for line in trace.read_text().splitlines())

    watch(demo.snapshot)
    start = time.perf_counter()
    cpu = cpu_seconds(demo.proc)
    before = poll_returns() if trace else None
    timer = GLib.timeout_add(seconds * 1000, loop.quit)
    loop.run()
    collecting = False
    if failures:
        GLib.source_remove(timer)
        raise failures[0]
    elapsed = time.perf_counter() - start
    cpu_percent = 100 * (cpu_seconds(demo.proc) - cpu) / elapsed
    if trace:
        print(f"Idle with one Wait: {poll_returns() - before} epoll returns in {elapsed:.2f} s, "
              f"{len(renewals)} renewals (strace)")
        return
    status = (demo.proc / "status").read_text().splitlines()
    stats = ", ".join(line for line in status if line.startswith(("VmRSS:", "VmHWM:", "Threads:")))
    print(f"Idle with one Wait: {elapsed:.2f} s, {cpu_percent:.3f}% of one CPU, {stats}, "
          f"FDs={len(list((demo.proc / 'fd').iterdir()))}, {len(renewals)} renewals")


def benchmark(samples, idle_seconds, restarts, trace):
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus(private=True)
    control = dbus.Interface(bus.get_object("org.freedesktop.DBus", "/org/freedesktop/DBus"),
                             "org.freedesktop.DBus")
    assert list(control.ListActivatableNames()) == ["org.freedesktop.DBus"]
    assert os.environ["DBUS_SYSTEM_BUS_ADDRESS"] == os.environ["DBUS_SESSION_BUS_ADDRESS"]
    assert not control.NameHasOwner(NAME)
    with daemon(bus, control) as demo:
        demo.snapshot = ipc(demo.service, demo.snapshot, samples)
        idle(demo, idle_seconds)
    restart_samples = []
    for _ in range(restarts):
        start = time.perf_counter_ns()
        with daemon(bus, control):
            restart_samples.append(time.perf_counter_ns() - start)
    report("New demo process to first ready snapshot", restart_samples)
    if trace:
        path = Path(os.environ["XDG_RUNTIME_DIR"], "poll.trace")
        prefix = ("strace", "-f", "-qq", "-e", "trace=epoll_wait,epoll_pwait,epoll_pwait2", "-o", path)
        with daemon(bus, control, prefix) as demo:
            idle(demo, idle_seconds, path)
    bus.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--samples", type=int, default=1000)
    parser.add_argument("--idle-seconds", type=int, default=40)
    parser.add_argument("--restarts", type=int, default=20)
    parser.add_argument("--trace-wakeups", action="store_true")
    args = parser.parse_args()
    if min(args.samples, args.idle_seconds, args.restarts) <= 0 or not __debug__:
        parser.error("use positive counts and run Python with assertions enabled")
    child = ("import os, sys; sys.path.insert(0, 'tests'); from benchmark_ipc import benchmark; "
             "os.environ['DBUS_SYSTEM_BUS_ADDRESS'] = os.environ['DBUS_SESSION_BUS_ADDRESS']; "
             "benchmark(int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), sys.argv[4] == 'yes')")
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=tmp, XDG_DATA_HOME=tmp, XDG_STATE_HOME=tmp,
                   XDG_RUNTIME_DIR=tmp, PIPEWIRE_REMOTE=f"{tmp}/no-pipewire", PULSE_SERVER=f"unix:{tmp}/no-pulse")
        subprocess.run(["dbus-run-session", "--config-file=tests/session.conf", "--", sys.executable,
                        "-B", "-c", child, str(args.samples), str(args.idle_seconds), str(args.restarts),
                        "yes" if args.trace_wakeups else "no"], cwd=BINARY.parents[2], env=env, check=True)
